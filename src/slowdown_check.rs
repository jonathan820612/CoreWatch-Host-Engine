//! On-Demand "Why is my PC slow?" Diagnostics & Before/After Verifier (`v2.3.0`)
//!
//! Strictly on-demand (zero idle threads, zero timers, zero background disk writes).
//! Correlates live telemetry (`FastSample` + `Details`), `historian.rs` 24h peaks & wear drift,
//! live process CPU/RAM pressure (`sysinfo`), `startup.rs` enabled startup load, and
//! thermal/power throttle state with structured Before/After verification deltas.

use crate::{
    details::Details, fast::FastSample, historian::HistorianEngine, startup, thermal::ThermalEngine,
};
use serde::{Deserialize, Serialize};
use std::{
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlowdownBaseline {
    pub captured_at_ms: u64,
    pub cpu_pct: f32,
    pub ram_pct: f32,
    pub commit_pct: Option<f32>,
    pub cpu_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub startup_enabled: usize,
    pub process_count: usize,
    pub throttle_state: String,
    pub power_plan: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessHog {
    pub pid: u32,
    pub name: String,
    pub cpu_pct: f32,
    pub ram_mb: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlowdownFinding {
    pub id: String,
    pub severity: &'static str,
    pub category: &'static str,
    pub title: String,
    pub detail: String,
    pub action_label: &'static str,
    pub drill_view: &'static str,
    pub drill_arg: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MetricDiff {
    pub label: String,
    pub before: String,
    pub after: String,
    pub delta: String,
    pub improved: bool,
    pub unchanged: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlowdownReport {
    pub captured_at_ms: u64,
    pub score: u8,
    pub severity: &'static str,
    pub verdict: String,
    pub summary: String,
    pub baseline: SlowdownBaseline,
    pub diffs: Vec<MetricDiff>,
    pub top_cpu: Vec<ProcessHog>,
    pub top_ram: Vec<ProcessHog>,
    pub startup_enabled_names: Vec<String>,
    pub startup_missing_count: usize,
    pub historian_note: String,
    pub peak_24h_cpu_pct: Option<f32>,
    pub peak_24h_ram_pct: Option<f32>,
    pub findings: Vec<SlowdownFinding>,
}

pub struct AnalysisInput<'a> {
    pub fast: Option<&'a FastSample>,
    pub details: Option<&'a Details>,
    pub historian: &'a HistorianEngine,
    pub thermal: Option<&'a ThermalEngine>,
    pub baseline: Option<SlowdownBaseline>,
    pub smoke_test: bool,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn sample_live_processes(
    smoke_test: bool,
) -> (
    usize,
    Vec<ProcessHog>,
    Vec<ProcessHog>,
    Option<f32>,
    Option<f32>,
) {
    let mut sys = System::new();
    let kind = ProcessRefreshKind::nothing().with_cpu().with_memory();
    sys.refresh_cpu_all();
    sys.refresh_memory();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    // Brief delta window so CPU % values reflect real current load on demand.
    thread::sleep(Duration::from_millis(if smoke_test { 60 } else { 220 }));
    sys.refresh_cpu_usage();
    sys.refresh_memory();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);

    let cores = sys.cpus().len().max(1) as f32;
    let total_mem = sys.total_memory();
    let ram_pct = (total_mem > 0).then(|| (sys.used_memory() as f32 / total_mem as f32) * 100.0);
    let global_cpu = sys.global_cpu_usage();
    let cpu_pct = global_cpu
        .is_finite()
        .then_some(global_cpu.clamp(0.0, 100.0));

    let mut hogs: Vec<ProcessHog> = sys
        .processes()
        .values()
        .filter(|p| {
            let pid = p.pid().as_u32();
            if pid <= 4 {
                return false;
            }
            let raw = p.name().to_string_lossy();
            let base = raw
                .strip_suffix(".exe")
                .or_else(|| raw.strip_suffix(".EXE"))
                .unwrap_or(raw.as_ref());
            !base.eq_ignore_ascii_case("idle")
                && !base.eq_ignore_ascii_case("system")
                && !base.eq_ignore_ascii_case("memory compression")
        })
        .map(|p| ProcessHog {
            pid: p.pid().as_u32(),
            name: p.name().to_string_lossy().into_owned(),
            cpu_pct: ((p.cpu_usage() / cores) * 10.0).round() / 10.0,
            ram_mb: p.memory() / (1024 * 1024),
        })
        .collect();

    let count = hogs.len();
    hogs.sort_by(|a, b| {
        b.cpu_pct
            .total_cmp(&a.cpu_pct)
            .then_with(|| b.ram_mb.cmp(&a.ram_mb))
    });
    let top_cpu: Vec<ProcessHog> = hogs.iter().take(5).cloned().collect();

    hogs.sort_by(|a, b| {
        b.ram_mb
            .cmp(&a.ram_mb)
            .then_with(|| b.cpu_pct.total_cmp(&a.cpu_pct))
    });
    let top_ram: Vec<ProcessHog> = hogs.into_iter().take(5).collect();

    (count, top_cpu, top_ram, cpu_pct, ram_pct)
}

#[derive(Debug)]
pub struct PureInputs {
    pub captured_at_ms: u64,
    pub cpu_pct: f32,
    pub ram_pct: f32,
    pub commit_pct: Option<f32>,
    pub cpu_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub throttle_state: String,
    pub throttle_detail: Option<String>,
    pub power_plan: String,
    pub pending_reboot: bool,
    pub has_default_route: bool,
    pub full_volumes: Vec<(String, u8)>,
    pub unhealthy_volumes: Vec<(String, String)>,
    pub thermal_score: Option<u8>,
    pub gpu_throttle: Option<String>,
    pub thermal_issue: Option<(String, String)>,
    pub startup_enabled: usize,
    pub startup_missing: usize,
    pub startup_enabled_names: Vec<String>,
    pub process_count: usize,
    pub top_cpu: Vec<ProcessHog>,
    pub top_ram: Vec<ProcessHog>,
    pub historian_note: String,
    pub peak_24h_cpu_pct: Option<f32>,
    pub peak_24h_ram_pct: Option<f32>,
    pub baseline: Option<SlowdownBaseline>,
}

pub fn build_report(input: PureInputs) -> SlowdownReport {
    let mut score: i32 = 100;
    let mut findings: Vec<SlowdownFinding> = Vec::new();

    // 1. Thermal & Power Throttling
    let throttle_lower = input.throttle_state.to_ascii_lowercase();
    let is_throttled = !input.throttle_state.is_empty()
        && !throttle_lower.contains("none")
        && throttle_lower != "unknown";
    if is_throttled {
        let thermal_hit = throttle_lower.contains("thermal") || throttle_lower.contains("prochot");
        score -= if thermal_hit { 28 } else { 18 };
        findings.push(SlowdownFinding {
            id: "throttle-active".into(),
            severity: if thermal_hit { "crit" } else { "warn" },
            category: "Thermal / Power",
            title: format!("Active CPU Throttling ({})", input.throttle_state),
            detail: input.throttle_detail.clone().unwrap_or_else(|| {
                "Windows performance counters report CPU frequency capping due to thermal or power limits.".into()
            }),
            action_label: "Open Thermal Lab →",
            drill_view: "thermal",
            drill_arg: None,
        });
    }

    if let Some(ref gpu_cap) = input.gpu_throttle {
        score -= 12;
        findings.push(SlowdownFinding {
            id: "gpu-throttle".into(),
            severity: "warn",
            category: "Thermal / Power",
            title: format!("GPU Clock Slowdown ({gpu_cap})"),
            detail: "NVML reports active GPU clock limitation due to thermal or board power caps."
                .into(),
            action_label: "Open Thermal Lab →",
            drill_view: "thermal",
            drill_arg: None,
        });
    }

    if input
        .power_plan
        .to_ascii_lowercase()
        .contains("power saver")
    {
        score -= 12;
        findings.push(SlowdownFinding {
            id: "power-saver".into(),
            severity: "warn",
            category: "Thermal / Power",
            title: "Windows Power Saver Plan Active".into(),
            detail:
                "Power Saver aggressively throttles CPU boost clocks and background responsiveness."
                    .into(),
            action_label: "Switch Mode →",
            drill_view: "profiles",
            drill_arg: None,
        });
    }

    if let Some((t_title, t_detail)) = input.thermal_issue
        && input.thermal_score.is_some_and(|s| s < 85)
    {
        score -= 14;
        findings.push(SlowdownFinding {
            id: "cooling-degraded".into(),
            severity: if input.thermal_score.is_some_and(|s| s < 65) {
                "crit"
            } else {
                "warn"
            },
            category: "Thermal / Power",
            title: t_title,
            detail: t_detail,
            action_label: "Run Fan Check →",
            drill_view: "thermal",
            drill_arg: None,
        });
    } else if let Some(temp) = input.cpu_temp_c
        && temp >= 88.0
    {
        score -= 14;
        findings.push(SlowdownFinding {
            id: "cpu-temp-hot".into(),
            severity: if temp >= 95.0 { "crit" } else { "warn" },
            category: "Thermal / Power",
            title: format!("High CPU Package Temperature ({temp:.0} °C)"),
            detail:
                "Sustained high CPU heat reduces boost headroom and triggers fan/thermal limits."
                    .into(),
            action_label: "Open Thermal Lab →",
            drill_view: "thermal",
            drill_arg: None,
        });
    }

    // 2. Live CPU & Process Pressure
    let heavy_cpu: Vec<&ProcessHog> = input.top_cpu.iter().filter(|p| p.cpu_pct >= 12.0).collect();
    if input.cpu_pct >= 80.0 || !heavy_cpu.is_empty() {
        let crit = input.cpu_pct >= 90.0;
        score -= if crit {
            24
        } else if input.cpu_pct >= 70.0 {
            14
        } else {
            8
        };
        let lead = input.top_cpu.first().map_or_else(
            || "Background workloads".into(),
            |p| format!("{} (PID {}, {:.1}% CPU)", p.name, p.pid, p.cpu_pct),
        );
        findings.push(SlowdownFinding {
            id: "cpu-pressure".into(),
            severity: if crit { "crit" } else { "warn" },
            category: "CPU / Processes",
            title: format!("High CPU Utilization ({:.0}%)", input.cpu_pct),
            detail: format!(
                "Top active consumer: {lead}. Consider inspecting or lowering background priority."
            ),
            action_label: "Inspect Processes →",
            drill_view: "tasks",
            drill_arg: None,
        });
    }

    // 3. Memory & Pagefile Commit Pressure
    let commit_val = input.commit_pct.unwrap_or(0.0);
    if input.ram_pct >= 85.0 || commit_val >= 88.0 {
        let crit = input.ram_pct >= 93.0 || commit_val >= 95.0;
        score -= if crit { 25 } else { 15 };
        let top_mem = input.top_ram.first().map_or_else(
            || "memory consumers".into(),
            |p| format!("{} ({} MiB)", p.name, p.ram_mb),
        );
        findings.push(SlowdownFinding {
            id: "memory-pressure".into(),
            severity: if crit { "crit" } else { "warn" },
            category: "Memory",
            title: format!("Memory Pressure (RAM {:.0}% · Commit {:.0}%)", input.ram_pct, commit_val),
            detail: format!("Heavy paging causes hitching and slow app switching. Largest RAM consumer: {top_mem}."),
            action_label: "Sort by RAM →",
            drill_view: "tasks",
            drill_arg: None,
        });
    }

    // 4. Startup Clutter
    if input.startup_enabled >= 12 || input.startup_missing > 0 {
        let penalty = if input.startup_enabled >= 20 {
            14
        } else if input.startup_enabled >= 12 {
            8
        } else {
            4
        };
        score -= penalty;
        findings.push(SlowdownFinding {
            id: "startup-load".into(),
            severity: "warn",
            category: "Startup",
            title: format!(
                "{} Enabled Startup App(s){}",
                input.startup_enabled,
                if input.startup_missing > 0 {
                    format!(" ({} broken)", input.startup_missing)
                } else {
                    String::new()
                }
            ),
            detail:
                "Excess login items slow boot times and leave background updaters resident in RAM."
                    .into(),
            action_label: "Review Startup →",
            drill_view: "startup",
            drill_arg: None,
        });
    }

    // 5. Storage Space & Health
    for (mount, pct) in &input.full_volumes {
        let crit = *pct >= 96;
        score -= if crit { 16 } else { 10 };
        findings.push(SlowdownFinding {
            id: format!("disk-full-{mount}"),
            severity: if crit { "crit" } else { "warn" },
            category: "Storage",
            title: format!("Drive {mount} Near Capacity ({pct}% full)"),
            detail: "Nearly full SSDs suffer severe write-amplification slowdowns and starved pagefile space.".into(),
            action_label: "Free Space in Disk Map →",
            drill_view: "diskmap",
            drill_arg: Some(mount.clone()),
        });
    }
    for (mount, health) in &input.unhealthy_volumes {
        score -= 20;
        findings.push(SlowdownFinding {
            id: format!("disk-health-{mount}"),
            severity: "crit",
            category: "Storage",
            title: format!("Drive {mount} SMART Alert ({health})"),
            detail: "Degraded storage health can cause I/O stalls and system freezes. Back up important files.".into(),
            action_label: "Check WriteWatch / SMART →",
            drill_view: "writewatch",
            drill_arg: None,
        });
    }

    // 6. Network / Pending Reboot
    if !input.has_default_route {
        score -= 8;
        findings.push(SlowdownFinding {
            id: "network-uplink".into(),
            severity: "warn",
            category: "Network",
            title: "No Active Default Network Route".into(),
            detail:
                "Apps attempting online checks or auth handshakes can hang waiting on timeouts."
                    .into(),
            action_label: "Run 4-Stage Check →",
            drill_view: "network",
            drill_arg: Some("diagnostics".into()),
        });
    }
    if input.pending_reboot {
        score -= 5;
        findings.push(SlowdownFinding {
            id: "pending-reboot".into(),
            severity: "warn",
            category: "System",
            title: "Windows Servicing Reboot Pending".into(),
            detail: "Pending driver/update commits keep background TrustedInstaller locks active until restart.".into(),
            action_label: "Check UltimaDiagX →",
            drill_view: "diagx",
            drill_arg: None,
        });
    }

    // 7. Historian 24h Spikes (if quiet right now, highlight historical spikes)
    if let (Some(p_cpu), Some(p_ram)) = (input.peak_24h_cpu_pct, input.peak_24h_ram_pct)
        && input.cpu_pct < 70.0
        && input.ram_pct < 85.0
        && (p_cpu >= 88.0 || p_ram >= 90.0)
    {
        findings.push(SlowdownFinding {
            id: "historian-spike".into(),
            severity: "info",
            category: "24h Trend",
            title: format!("Recent 24h Resource Spike (Peak CPU {p_cpu:.0}% · RAM {p_ram:.0}%)"),
            detail: "System load is calm right now, but Historian recorded high saturation in the last 24h.".into(),
            action_label: "Check SSD Writers →",
            drill_view: "writewatch",
            drill_arg: None,
        });
    }

    let final_score = score.clamp(0, 100) as u8;
    let severity = if final_score < 60 || findings.iter().any(|f| f.severity == "crit") {
        "crit"
    } else if final_score < 85 || findings.iter().any(|f| f.severity == "warn") {
        "warn"
    } else {
        "ok"
    };

    let verdict = match severity {
        "crit" => format!(
            "Active Bottleneck Detected ({} issue{})",
            findings.len(),
            if findings.len() == 1 { "" } else { "s" }
        ),
        "warn" => format!(
            "Moderate Pressure ({} finding{})",
            findings.len(),
            if findings.len() == 1 { "" } else { "s" }
        ),
        _ => "System Responsive — No Bottlenecks Detected".into(),
    };

    let summary = if let Some(first) = findings.first().filter(|f| f.severity != "info") {
        format!(
            "Primary factor: {}. Live load is {:.0}% CPU, {:.0}% RAM, and {} enabled startup app(s).",
            first.title, input.cpu_pct, input.ram_pct, input.startup_enabled
        )
    } else {
        format!(
            "CPU ({:.0}%), memory ({:.0}% RAM), thermals, storage, and {} startup item(s) all look healthy.",
            input.cpu_pct, input.ram_pct, input.startup_enabled
        )
    };

    let current_baseline = SlowdownBaseline {
        captured_at_ms: input.captured_at_ms,
        cpu_pct: (input.cpu_pct * 10.0).round() / 10.0,
        ram_pct: (input.ram_pct * 10.0).round() / 10.0,
        commit_pct: input.commit_pct.map(|v| (v * 10.0).round() / 10.0),
        cpu_temp_c: input.cpu_temp_c.map(|v| (v * 10.0).round() / 10.0),
        gpu_temp_c: input.gpu_temp_c.map(|v| (v * 10.0).round() / 10.0),
        startup_enabled: input.startup_enabled,
        process_count: input.process_count,
        throttle_state: input.throttle_state,
        power_plan: input.power_plan,
    };

    let diffs = input
        .baseline
        .map(|prev| compute_before_after(&prev, &current_baseline))
        .unwrap_or_default();

    SlowdownReport {
        captured_at_ms: input.captured_at_ms,
        score: final_score,
        severity,
        verdict,
        summary,
        baseline: current_baseline,
        diffs,
        top_cpu: input.top_cpu,
        top_ram: input.top_ram,
        startup_enabled_names: input.startup_enabled_names,
        startup_missing_count: input.startup_missing,
        historian_note: input.historian_note,
        peak_24h_cpu_pct: input.peak_24h_cpu_pct,
        peak_24h_ram_pct: input.peak_24h_ram_pct,
        findings,
    }
}

fn compute_before_after(before: &SlowdownBaseline, after: &SlowdownBaseline) -> Vec<MetricDiff> {
    let mut diffs = Vec::new();
    let num_diff = |label: &str, b: f32, a: f32, unit: &str| -> MetricDiff {
        let d = a - b;
        let unchanged = d.abs() < 0.5;
        MetricDiff {
            label: label.into(),
            before: format!("{b:.0}{unit}"),
            after: format!("{a:.0}{unit}"),
            delta: if unchanged {
                "0".into()
            } else if d > 0.0 {
                format!("+{d:.0}{unit}")
            } else {
                format!("{d:.0}{unit}")
            },
            improved: d <= -1.0,
            unchanged,
        }
    };

    diffs.push(num_diff("CPU Load", before.cpu_pct, after.cpu_pct, "%"));
    diffs.push(num_diff("RAM Usage", before.ram_pct, after.ram_pct, "%"));
    if let (Some(bc), Some(ac)) = (before.commit_pct, after.commit_pct) {
        diffs.push(num_diff("Commit Load", bc, ac, "%"));
    }
    if let (Some(bt), Some(at)) = (before.cpu_temp_c, after.cpu_temp_c) {
        diffs.push(num_diff("CPU Temp", bt, at, " °C"));
    }
    if let (Some(bg), Some(ag)) = (before.gpu_temp_c, after.gpu_temp_c) {
        diffs.push(num_diff("GPU Temp", bg, ag, " °C"));
    }
    let sd = after.startup_enabled as isize - before.startup_enabled as isize;
    diffs.push(MetricDiff {
        label: "Startup Enabled".into(),
        before: before.startup_enabled.to_string(),
        after: after.startup_enabled.to_string(),
        delta: if sd == 0 {
            "0".into()
        } else if sd > 0 {
            format!("+{sd}")
        } else {
            sd.to_string()
        },
        improved: sd < 0,
        unchanged: sd == 0,
    });
    let throttle_improved = before.throttle_state != after.throttle_state
        && after.throttle_state.to_ascii_lowercase().contains("none");
    diffs.push(MetricDiff {
        label: "Throttle State".into(),
        before: before.throttle_state.clone(),
        after: after.throttle_state.clone(),
        delta: if before.throttle_state == after.throttle_state {
            "Unchanged".into()
        } else if throttle_improved {
            "Cleared".into()
        } else {
            "Changed".into()
        },
        improved: throttle_improved,
        unchanged: before.throttle_state == after.throttle_state,
    });
    diffs
}

pub fn run(input: AnalysisInput<'_>) -> SlowdownReport {
    let captured_at_ms = now_ms();
    let (process_count, top_cpu, top_ram, live_cpu_pct, live_ram_pct) =
        sample_live_processes(input.smoke_test);

    let startup_list = startup::list();
    let enabled_entries: Vec<_> = startup_list.entries.iter().filter(|e| e.enabled).collect();
    let startup_enabled = enabled_entries.len();
    let startup_missing = startup_list
        .entries
        .iter()
        .filter(|e| !e.file_exists)
        .count();
    let startup_enabled_names: Vec<String> = enabled_entries
        .iter()
        .take(10)
        .map(|e| e.name.clone())
        .collect();

    let cpu_pct = live_cpu_pct
        .or_else(|| input.fast.and_then(|f| f.cpu_percent))
        .unwrap_or(0.0);
    let ram_pct = live_ram_pct
        .or_else(|| {
            input
                .fast
                .and_then(|f| f.ram.as_ref())
                .filter(|r| r.total > 0)
                .map(|r| (r.used as f32 / r.total as f32) * 100.0)
        })
        .unwrap_or(0.0);
    let commit_pct = input
        .fast
        .and_then(|f| f.commit.as_ref())
        .filter(|c| c.total > 0)
        .map(|c| (c.used as f32 / c.total as f32) * 100.0);

    let cpu_temp_c = input
        .details
        .and_then(|d| d.field("cpuTemp"))
        .and_then(|s| s.parse::<f32>().ok());
    let gpu_temp_c = input
        .details
        .and_then(|d| d.field("gpuTemp"))
        .and_then(|s| s.parse::<f32>().ok());
    let throttle_state = input
        .details
        .and_then(|d| d.field("throttle"))
        .unwrap_or("None reported")
        .to_owned();
    let throttle_detail = input
        .details
        .and_then(|d| d.field("throttleDetail"))
        .map(str::to_owned);
    let power_plan = input
        .details
        .and_then(|d| d.field("powerPlan"))
        .unwrap_or("Unknown")
        .to_owned();
    let pending_reboot = input
        .details
        .and_then(|d| d.field("pendingReboot"))
        .is_some_and(|v| v == "Yes");
    let has_default_route = input.details.is_none_or(|d| d.dns_uplink.is_some());

    let mut full_volumes = Vec::new();
    let mut unhealthy_volumes = Vec::new();
    if let Some(d) = input.details {
        for v in &d.volumes {
            if v.drive_type == "Local Volume" && v.total > 0 {
                let pct = ((v.used as f64 / v.total as f64) * 100.0).round() as u8;
                if pct >= 90 {
                    full_volumes.push((v.mount.clone(), pct));
                }
            }
            if let Some(h) = v.health
                && !matches!(h, "Healthy" | "OK" | "Unknown")
            {
                unhealthy_volumes.push((v.mount.clone(), h.to_owned()));
            }
        }
    }

    let (thermal_score, gpu_throttle, thermal_issue) = input
        .thermal
        .map(|th| {
            let snap = th.snapshot();
            let issue = snap
                .findings
                .first()
                .map(|f| (f.title.clone(), f.detail.clone()));
            (
                Some(snap.overall_health_score),
                snap.gpu_throttle_reason,
                issue,
            )
        })
        .unwrap_or((None, None, None));

    let hist = input.historian.query("24h");
    let peak_24h_cpu_pct = hist.points.iter().map(|p| p.cpu_pct).reduce(f32::max);
    let peak_24h_ram_pct = hist.points.iter().map(|p| p.ram_pct).reduce(f32::max);
    let historian_note = if hist.points.is_empty() {
        hist.stats.wear_note
    } else {
        format!(
            "24h Peak CPU {:.0}% · Peak RAM {:.0}% · {}",
            peak_24h_cpu_pct.unwrap_or(0.0),
            peak_24h_ram_pct.unwrap_or(0.0),
            hist.stats.wear_note
        )
    };

    build_report(PureInputs {
        captured_at_ms,
        cpu_pct,
        ram_pct,
        commit_pct,
        cpu_temp_c,
        gpu_temp_c,
        throttle_state,
        throttle_detail,
        power_plan,
        pending_reboot,
        has_default_route,
        full_volumes,
        unhealthy_volumes,
        thermal_score,
        gpu_throttle,
        thermal_issue,
        startup_enabled,
        startup_missing,
        startup_enabled_names,
        process_count,
        top_cpu,
        top_ram,
        historian_note,
        peak_24h_cpu_pct,
        peak_24h_ram_pct,
        baseline: input.baseline,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_bottlenecks_and_verifies_before_after_improvements() {
        let base_report = build_report(PureInputs {
            captured_at_ms: 1_000,
            cpu_pct: 88.0,
            ram_pct: 91.0,
            commit_pct: Some(92.0),
            cpu_temp_c: Some(91.0),
            gpu_temp_c: Some(72.0),
            throttle_state: "Thermal".into(),
            throttle_detail: Some("PROCHOT active".into()),
            power_plan: "Power Saver".into(),
            pending_reboot: false,
            has_default_route: true,
            full_volumes: vec![("C:".into(), 95)],
            unhealthy_volumes: Vec::new(),
            thermal_score: Some(72),
            gpu_throttle: None,
            thermal_issue: Some(("Pump RPM Low".into(), "Pump slowing down".into())),
            startup_enabled: 16,
            startup_missing: 1,
            startup_enabled_names: vec!["HeavyUpdater".into()],
            process_count: 180,
            top_cpu: vec![ProcessHog {
                pid: 4242,
                name: "indexer.exe".into(),
                cpu_pct: 64.0,
                ram_mb: 1200,
            }],
            top_ram: vec![ProcessHog {
                pid: 1234,
                name: "browser.exe".into(),
                cpu_pct: 12.0,
                ram_mb: 8200,
            }],
            historian_note: "Peak 91°C".into(),
            peak_24h_cpu_pct: Some(94.0),
            peak_24h_ram_pct: Some(93.0),
            baseline: None,
        });
        assert_eq!(base_report.severity, "crit");
        assert!(base_report.score < 50);
        assert!(
            base_report
                .findings
                .iter()
                .any(|f| f.id == "throttle-active")
        );
        assert!(
            base_report
                .findings
                .iter()
                .any(|f| f.id == "memory-pressure")
        );
        assert!(base_report.findings.iter().any(|f| f.id == "startup-load"));
        assert!(base_report.findings.iter().any(|f| f.id == "disk-full-C:"));

        let after_report = build_report(PureInputs {
            captured_at_ms: 2_000,
            cpu_pct: 18.0,
            ram_pct: 62.0,
            commit_pct: Some(60.0),
            cpu_temp_c: Some(58.0),
            gpu_temp_c: Some(49.0),
            throttle_state: "None reported".into(),
            throttle_detail: None,
            power_plan: "Balanced".into(),
            pending_reboot: false,
            has_default_route: true,
            full_volumes: Vec::new(),
            unhealthy_volumes: Vec::new(),
            thermal_score: Some(100),
            gpu_throttle: None,
            thermal_issue: None,
            startup_enabled: 8,
            startup_missing: 0,
            startup_enabled_names: Vec::new(),
            process_count: 150,
            top_cpu: Vec::new(),
            top_ram: Vec::new(),
            historian_note: "Stable".into(),
            peak_24h_cpu_pct: Some(94.0),
            peak_24h_ram_pct: Some(93.0),
            baseline: Some(base_report.baseline),
        });
        assert_eq!(after_report.severity, "ok");
        assert_eq!(after_report.score, 100);
        let cpu_diff = after_report
            .diffs
            .iter()
            .find(|d| d.label == "CPU Load")
            .unwrap();
        assert!(cpu_diff.improved);
        assert_eq!(cpu_diff.delta, "-70%");
        let thr_diff = after_report
            .diffs
            .iter()
            .find(|d| d.label == "Throttle State")
            .unwrap();
        assert!(thr_diff.improved);
        assert_eq!(thr_diff.delta, "Cleared");
    }
}
