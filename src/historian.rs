//! Long-Term Telemetry Historian & Wear Trend Engine (RustCoreWatch v2.0)
//!
//! Zero external crates — maintains a compact, bounded 3-tier ring log (`telemetry-historian.json`):
//! - High-resolution: last 24 hours (~15–60s cadence, capped at 1,440 samples)
//! - Medium-resolution: last 7 days (~5 min downsampled buckets, capped at 2,016 samples)
//! - Long-term: last 30 days (~30 min downsampled buckets, capped at 1,440 samples)
//!
//! Computes wear trend slopes (thermal drift, pump/fan RPM drift) and supports 1-click CSV export.

use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const HISTORIAN_FILE: &str = "telemetry-historian.json";
const MAX_24H: usize = 1_440;
const MAX_7D: usize = 2_016;
const MAX_30D: usize = 1_440;
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct HistorianPoint {
    pub ts_ms: u64,
    pub cpu_pct: f32,
    pub ram_pct: f32,
    pub cpu_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub gpu_power_w: Option<f32>,
    pub storage_max_c: Option<f32>,
    pub pump_rpm: Option<u32>,
    pub top_fan_rpm: Option<u32>,
    pub cooling_health: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct HistorianStore {
    high_24h: Vec<HistorianPoint>,
    med_7d: Vec<HistorianPoint>,
    long_30d: Vec<HistorianPoint>,
    #[serde(skip)]
    dirty: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistorianStats {
    pub sample_count: usize,
    pub avg_cpu_temp: Option<f32>,
    pub peak_cpu_temp: Option<f32>,
    pub avg_gpu_temp: Option<f32>,
    pub peak_gpu_temp: Option<f32>,
    pub avg_pump_rpm: Option<u32>,
    pub min_cooling_health: u8,
    pub temp_drift_c: Option<f32>,
    pub pump_drift_pct: Option<f32>,
    pub wear_note: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistorianQuery {
    pub range: String,
    pub points: Vec<HistorianPoint>,
    pub stats: HistorianStats,
    pub total_stored: usize,
}

pub struct HistorianEngine {
    file: Option<PathBuf>,
    store: Mutex<HistorianStore>,
    privacy: Mutex<crate::preferences::Privacy>,
    last_record: Mutex<Option<Instant>>,
    last_save: Mutex<Instant>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn push_bucketed(
    list: &mut Vec<HistorianPoint>,
    pt: &HistorianPoint,
    bucket_ms: u64,
    retention_ms: u64,
    cap: usize,
) {
    let cutoff = pt.ts_ms.saturating_sub(retention_ms);
    list.retain(|p| p.ts_ms >= cutoff);
    if let Some(last) = list.last_mut()
        && pt.ts_ms.saturating_sub(last.ts_ms) < bucket_ms
    {
        // Smooth rolling merge inside the active bucket
        last.cpu_pct = ((last.cpu_pct + pt.cpu_pct) * 0.5 * 10.0).round() / 10.0;
        last.ram_pct = ((last.ram_pct + pt.ram_pct) * 0.5 * 10.0).round() / 10.0;
        if let Some(c) = pt.cpu_temp_c {
            last.cpu_temp_c = Some(last.cpu_temp_c.map_or(c, |p| p.max(c)));
        }
        if let Some(g) = pt.gpu_temp_c {
            last.gpu_temp_c = Some(last.gpu_temp_c.map_or(g, |p| p.max(g)));
        }
        if let Some(w) = pt.gpu_power_w {
            last.gpu_power_w = Some(last.gpu_power_w.map_or(w, |p| p.max(w)));
        }
        if let Some(s) = pt.storage_max_c {
            last.storage_max_c = Some(last.storage_max_c.map_or(s, |p| p.max(s)));
        }
        if let Some(p) = pt.pump_rpm {
            last.pump_rpm = Some(last.pump_rpm.map_or(p, |prev| (prev + p) / 2));
        }
        if let Some(f) = pt.top_fan_rpm {
            last.top_fan_rpm = Some(last.top_fan_rpm.map_or(f, |prev| prev.max(f)));
        }
        last.cooling_health = last.cooling_health.min(pt.cooling_health);
        return;
    }
    list.push(pt.clone());
    if list.len() > cap {
        let excess = list.len() - cap;
        list.drain(0..excess);
    }
}

pub fn compute_stats(points: &[HistorianPoint]) -> HistorianStats {
    if points.is_empty() {
        return HistorianStats {
            sample_count: 0,
            avg_cpu_temp: None,
            peak_cpu_temp: None,
            avg_gpu_temp: None,
            peak_gpu_temp: None,
            avg_pump_rpm: None,
            min_cooling_health: 100,
            temp_drift_c: None,
            pump_drift_pct: None,
            wear_note: "Collecting long-term telemetry samples (records every 30s automatically)."
                .into(),
        };
    }

    let cpu_vals: Vec<f32> = points.iter().filter_map(|p| p.cpu_temp_c).collect();
    let gpu_vals: Vec<f32> = points.iter().filter_map(|p| p.gpu_temp_c).collect();
    let pump_vals: Vec<u32> = points
        .iter()
        .filter_map(|p| p.pump_rpm)
        .filter(|&r| r > 0)
        .collect();

    let avg_f32 = |v: &[f32]| -> Option<f32> {
        (!v.is_empty()).then(|| ((v.iter().sum::<f32>() / v.len() as f32) * 10.0).round() / 10.0)
    };
    let peak_f32 = |v: &[f32]| -> Option<f32> {
        v.iter()
            .copied()
            .reduce(f32::max)
            .map(|x| (x * 10.0).round() / 10.0)
    };

    let avg_cpu_temp = avg_f32(&cpu_vals);
    let peak_cpu_temp = peak_f32(&cpu_vals);
    let avg_gpu_temp = avg_f32(&gpu_vals);
    let peak_gpu_temp = peak_f32(&gpu_vals);
    let avg_pump_rpm = (!pump_vals.is_empty()).then(|| {
        (pump_vals.iter().map(|&r| u64::from(r)).sum::<u64>() / pump_vals.len() as u64) as u32
    });
    let min_cooling_health = points
        .iter()
        .map(|p| p.cooling_health)
        .filter(|&h| h > 0)
        .min()
        .unwrap_or(100);

    // Compare first-half average vs second-half average to spot gradual thermal or pump wear drift
    let temp_series = if cpu_vals.len() >= 6 {
        &cpu_vals
    } else {
        &gpu_vals
    };
    let temp_drift_c = if temp_series.len() >= 6 {
        let mid = temp_series.len() / 2;
        let first = temp_series[..mid].iter().sum::<f32>() / mid as f32;
        let second = temp_series[mid..].iter().sum::<f32>() / (temp_series.len() - mid) as f32;
        Some(((second - first) * 10.0).round() / 10.0)
    } else {
        None
    };

    let pump_drift_pct = if pump_vals.len() >= 6 {
        let mid = pump_vals.len() / 2;
        let first = pump_vals[..mid]
            .iter()
            .map(|&r| f32::from(r as u16))
            .sum::<f32>()
            / mid as f32;
        let second = pump_vals[mid..]
            .iter()
            .map(|&r| f32::from(r as u16))
            .sum::<f32>()
            / (pump_vals.len() - mid) as f32;
        if first >= 400.0 {
            Some((((second - first) / first) * 100.0 * 10.0).round() / 10.0)
        } else {
            None
        }
    } else {
        None
    };

    let wear_note = if let Some(pd) = pump_drift_pct
        && pd <= -12.0
    {
        format!("Pump RPM trend dropped {pd:.1}% over this window — inspect pump power/impeller.")
    } else if let Some(td) = temp_drift_c
        && td >= 6.0
    {
        format!(
            "Average temperature rose +{td:.1}°C across this window — check dust filters and airflow."
        )
    } else if points.len() < 6 {
        format!(
            "{} sample(s) recorded — wear drift trends unlock after 6+ intervals.",
            points.len()
        )
    } else {
        "Thermal & cooling wear profile is stable with no degradation trend detected.".into()
    };

    HistorianStats {
        sample_count: points.len(),
        avg_cpu_temp,
        peak_cpu_temp,
        avg_gpu_temp,
        peak_gpu_temp,
        avg_pump_rpm,
        min_cooling_health,
        temp_drift_c,
        pump_drift_pct,
        wear_note,
    }
}

impl HistorianEngine {
    pub fn open(data_dir: Option<&Path>) -> Self {
        let file = data_dir.map(|d| d.join(HISTORIAN_FILE));
        let store = file
            .as_ref()
            .and_then(|p| fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<HistorianStore>(&b).ok())
            .unwrap_or_default();
        Self {
            file,
            store: Mutex::new(store),
            privacy: Mutex::new(crate::preferences::Privacy::default()),
            last_record: Mutex::new(None),
            last_save: Mutex::new(Instant::now()),
        }
    }

    pub fn configure(&self, next: crate::preferences::Privacy) {
        let mut privacy = self.privacy.lock().unwrap_or_else(|e| e.into_inner());
        *privacy = next;
        let mut store = self.store.lock().unwrap_or_else(|e| e.into_inner());
        if Self::trim(&mut store, next.history_days, now_ms()) {
            store.dirty = true;
            if self.persist_locked(&store) {
                store.dirty = false;
            }
        }
    }

    fn trim(store: &mut HistorianStore, days: u8, now: u64) -> bool {
        let cutoff = now.saturating_sub(u64::from(days) * DAY_MS);
        let mut changed = false;
        for points in [&mut store.high_24h, &mut store.med_7d, &mut store.long_30d] {
            let before = points.len();
            points.retain(|point| point.ts_ms >= cutoff);
            changed |= points.len() != before;
        }
        changed
    }

    /// Records a telemetry sample if at least 30 seconds have elapsed since the previous sample.
    pub fn maybe_record(&self, mut point: HistorianPoint) {
        let privacy = self.privacy.lock().unwrap_or_else(|e| e.into_inner());
        if !privacy.record_history {
            return;
        }
        {
            let mut last = self.last_record.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(prev) = *last
                && prev.elapsed() < Duration::from_secs(30)
            {
                return;
            }
            *last = Some(Instant::now());
        }
        if point.ts_ms == 0 {
            point.ts_ms = now_ms();
        }
        let mut store = self.store.lock().unwrap_or_else(|e| e.into_inner());
        push_bucketed(&mut store.high_24h, &point, 60_000, DAY_MS, MAX_24H);
        push_bucketed(&mut store.med_7d, &point, 5 * 60_000, 7 * DAY_MS, MAX_7D);
        push_bucketed(
            &mut store.long_30d,
            &point,
            30 * 60_000,
            30 * DAY_MS,
            MAX_30D,
        );
        Self::trim(&mut store, privacy.history_days, point.ts_ms);
        store.dirty = true;

        let mut last_save = self.last_save.lock().unwrap_or_else(|e| e.into_inner());
        if last_save.elapsed() >= Duration::from_secs(600) {
            *last_save = Instant::now();
            if self.persist_locked(&store) {
                store.dirty = false;
            }
        }
    }

    pub fn flush(&self) {
        let mut store = self.store.lock().unwrap_or_else(|e| e.into_inner());
        if store.dirty && self.persist_locked(&store) {
            store.dirty = false;
        }
    }

    fn persist_locked(&self, store: &HistorianStore) -> bool {
        if let Some(ref path) = self.file
            && let Ok(bytes) = serde_json::to_vec(store)
        {
            crate::secrets::write_bytes_atomic(path, &bytes);
            return true;
        }
        false
    }

    pub fn query(&self, range: &str) -> HistorianQuery {
        let store = self.store.lock().unwrap_or_else(|e| e.into_inner());
        let (canonical, points) = match range {
            "7d" => ("7d", store.med_7d.clone()),
            "30d" => ("30d", store.long_30d.clone()),
            _ => ("24h", store.high_24h.clone()),
        };
        let total_stored = store.high_24h.len() + store.med_7d.len() + store.long_30d.len();
        let stats = compute_stats(&points);
        HistorianQuery {
            range: canonical.to_owned(),
            points,
            stats,
            total_stored,
        }
    }

    pub fn export_csv(&self, range: &str) -> String {
        let q = self.query(range);
        let mut out = String::from(
            "timestamp_ms,cpu_pct,ram_pct,cpu_temp_c,gpu_temp_c,gpu_power_w,storage_max_c,pump_rpm,top_fan_rpm,cooling_health\n",
        );
        for p in &q.points {
            let opt_f = |v: Option<f32>| v.map_or_else(String::new, |x| format!("{x:.1}"));
            let opt_u = |v: Option<u32>| v.map_or_else(String::new, |x| x.to_string());
            out.push_str(&format!(
                "{},{:.1},{:.1},{},{},{},{},{},{},{}\n",
                p.ts_ms,
                p.cpu_pct,
                p.ram_pct,
                opt_f(p.cpu_temp_c),
                opt_f(p.gpu_temp_c),
                opt_f(p.gpu_power_w),
                opt_f(p.storage_max_c),
                opt_u(p.pump_rpm),
                opt_u(p.top_fan_rpm),
                p.cooling_health
            ));
        }
        out
    }

    pub fn clear(&self) {
        let mut store = self.store.lock().unwrap_or_else(|e| e.into_inner());
        if store.high_24h.is_empty() && store.med_7d.is_empty() && store.long_30d.is_empty() {
            return;
        }
        store.high_24h.clear();
        store.med_7d.clear();
        store.long_30d.clear();
        store.dirty = true;
        if self.persist_locked(&store) {
            store.dirty = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn privacy_opt_out_stops_recording_and_shorter_retention_persists() {
        let directory = tempfile::tempdir().unwrap();
        let engine = HistorianEngine::open(Some(directory.path()));
        let old = HistorianPoint {
            ts_ms: now_ms() - 2 * DAY_MS,
            ..Default::default()
        };
        engine.maybe_record(old);
        assert!(!engine.store.lock().unwrap().long_30d.is_empty());
        engine.configure(crate::preferences::Privacy {
            record_history: false,
            history_days: 1,
            ..Default::default()
        });
        *engine.last_record.lock().unwrap() = None;
        engine.maybe_record(HistorianPoint::default());
        assert!(engine.store.lock().unwrap().high_24h.is_empty());
        let reopened = HistorianEngine::open(Some(directory.path()));
        assert!(reopened.store.lock().unwrap().long_30d.is_empty());
    }

    #[test]
    fn historian_buckets_and_detects_thermal_wear_drift() {
        let mut pts = Vec::new();
        for i in 0..10u64 {
            pts.push(HistorianPoint {
                ts_ms: 1_700_000_000_000 + i * 60_000,
                cpu_pct: 25.0,
                ram_pct: 45.0,
                cpu_temp_c: Some(if i < 5 { 48.0 } else { 58.0 }),
                gpu_temp_c: Some(40.0),
                gpu_power_w: Some(30.0),
                storage_max_c: Some(42.0),
                pump_rpm: Some(if i < 5 { 2000 } else { 1600 }),
                top_fan_rpm: Some(1100),
                cooling_health: 100,
            });
        }
        let stats = compute_stats(&pts);
        assert_eq!(stats.sample_count, 10);
        assert_eq!(stats.temp_drift_c, Some(10.0));
        assert_eq!(stats.pump_drift_pct, Some(-20.0));
        assert!(stats.wear_note.contains("Pump RPM trend dropped"));
    }
}
