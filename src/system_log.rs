use crate::{event_log, secrets};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use sysinfo::{Disks, ProcessRefreshKind, ProcessesToUpdate, System};

const CHANNELS: &[(&str, &str, usize)] = &[
    ("System", "SYS", 8),
    ("Application", "APP", 4),
    ("Microsoft-Windows-Windows Defender/Operational", "DEF", 2),
    ("Microsoft-Windows-NetworkProfile/Operational", "NET", 2),
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveLogEntry {
    pub seq: u64,
    pub time_ms: u64,
    pub level: &'static str,
    pub source: String,
    pub tag: String,
    pub message: String,
    pub external: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalLogSource {
    pub id: String,
    pub name: String,
    pub kind: String, // "file" | "event_channel" | "url"
    pub target: String,
    pub enabled: bool,
    #[serde(default)]
    pub status: String,
}

#[derive(Default)]
struct TailState {
    seeded: bool,
    seq: u64,
    high_water: HashMap<&'static str, u64>,
    known_pids: HashMap<u32, String>,
    known_services: HashMap<String, u32>,
    known_mounts: HashSet<String>,
    sys: Option<System>,
    sources_loaded: bool,
    sources_path: Option<PathBuf>,
    external_sources: Vec<ExternalLogSource>,
    file_offsets: HashMap<String, u64>,
    ext_channel_water: HashMap<String, u64>,
    url_seen: HashMap<String, Vec<String>>,
    url_next_poll: HashMap<String, Instant>,
}

#[derive(Default)]
pub struct SystemLogTailer {
    state: Mutex<TailState>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn event_level_str(level: u8) -> &'static str {
    match level {
        1 => "crit",
        2 => "err",
        3 => "warn",
        _ => "info",
    }
}

fn clean_single_line(raw: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(max_chars + 4));
    let mut prev_space = false;
    for ch in raw.chars() {
        let mapped = if ch.is_whitespace() { ' ' } else { ch };
        if mapped == ' ' {
            if !prev_space && !out.is_empty() {
                out.push(' ');
            }
            prev_space = true;
        } else {
            out.push(mapped);
            prev_space = false;
        }
        if out.chars().count() >= max_chars {
            out.push('…');
            break;
        }
    }
    out.trim().to_owned()
}

fn format_event_message(record: &event_log::Record) -> String {
    let provider = record
        .provider
        .strip_prefix("Microsoft-Windows-")
        .unwrap_or(&record.provider);
    let body = record
        .message
        .as_deref()
        .map(|m| clean_single_line(m, 180))
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| format!("Event #{} logged by {provider}", record.event_id));
    format!("{provider} (#{}): {body}", record.event_id)
}

fn service_state_name(state: u32) -> &'static str {
    match state {
        1 => "Stopped",
        2 => "Starting",
        3 => "Stopping",
        4 => "Running",
        5 => "Resuming",
        6 => "Pausing",
        7 => "Paused",
        _ => "Unknown",
    }
}

/// Fast native Win32 SCM pass returning `(service_name -> dwCurrentState)` (~1–2ms, zero subprocess).
fn snapshot_service_states() -> HashMap<String, u32> {
    use std::ptr;
    use windows_sys::Win32::{
        Foundation::{ERROR_MORE_DATA, GetLastError},
        System::Services::{
            CloseServiceHandle, ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW,
            OpenSCManagerW, SC_ENUM_PROCESS_INFO, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_STATE_ALL,
            SERVICE_WIN32,
        },
    };
    let mut out = HashMap::new();
    unsafe {
        let scm = OpenSCManagerW(ptr::null(), ptr::null(), SC_MANAGER_ENUMERATE_SERVICE);
        if scm.is_null() {
            return out;
        }
        let mut needed = 0u32;
        let mut count = 0u32;
        let mut resume = 0u32;
        let ok = EnumServicesStatusExW(
            scm,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_STATE_ALL,
            ptr::null_mut(),
            0,
            &mut needed,
            &mut count,
            &mut resume,
            ptr::null(),
        );
        if ok == 0 && GetLastError() == ERROR_MORE_DATA && needed > 0 && needed < 4 * 1024 * 1024 {
            let mut buf = vec![0u8; needed as usize];
            if EnumServicesStatusExW(
                scm,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                buf.as_mut_ptr(),
                needed,
                &mut needed,
                &mut count,
                &mut resume,
                ptr::null(),
            ) != 0
            {
                let entries = std::slice::from_raw_parts(
                    buf.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
                    count as usize,
                );
                for entry in entries {
                    if !entry.lpServiceName.is_null() {
                        let mut len = 0usize;
                        while *entry.lpServiceName.add(len) != 0 && len < 260 {
                            len += 1;
                        }
                        let name = String::from_utf16_lossy(std::slice::from_raw_parts(
                            entry.lpServiceName,
                            len,
                        ));
                        out.insert(name, entry.ServiceStatusProcess.dwCurrentState);
                    }
                }
            }
        }
        CloseServiceHandle(scm);
    }
    out
}

fn snapshot_pids(sys: &mut System) -> HashMap<u32, String> {
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    sys.processes()
        .iter()
        .map(|(pid, proc)| (pid.as_u32(), proc.name().to_string_lossy().into_owned()))
        .collect()
}

fn snapshot_mounts() -> HashSet<String> {
    Disks::new_with_refreshed_list()
        .list()
        .iter()
        .map(|d| d.mount_point().to_string_lossy().into_owned())
        .collect()
}

fn infer_log_level(line: &str) -> &'static str {
    let lower = line.to_ascii_lowercase();
    if lower.contains("fatal")
        || lower.contains("panic")
        || lower.contains("crit")
        || lower.contains("error")
        || lower.contains("exception")
        || lower.contains("failed")
    {
        "err"
    } else if lower.contains("warn")
        || lower.contains("timeout")
        || lower.contains("denied")
        || lower.contains("retry")
    {
        "warn"
    } else if lower.contains("ready")
        || lower.contains("started")
        || lower.contains("connected")
        || lower.contains("success")
    {
        "ok"
    } else {
        "info"
    }
}

fn default_sources_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| {
        PathBuf::from(d)
            .join("com.corewatch.rust.dashboard")
            .join("console-log-sources.json")
    })
}

fn ensure_sources_loaded(st: &mut TailState) {
    if st.sources_loaded {
        return;
    }
    st.sources_loaded = true;
    let path = st.sources_path.clone().or_else(default_sources_path);
    if let Some(p) = path {
        st.sources_path = Some(p.clone());
        if let Ok(raw) = fs::read_to_string(&p)
            && let Ok(list) = serde_json::from_str::<Vec<ExternalLogSource>>(&raw)
        {
            st.external_sources = list;
        }
    }
}

fn persist_sources(st: &TailState) {
    if let Some(path) = st.sources_path.as_ref() {
        crate::secrets::write_json_atomic(path, &st.external_sources);
    }
}

fn short_source_badge(name: &str, kind: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(8)
        .collect();
    if clean.is_empty() {
        match kind {
            "event_channel" => "EVT".into(),
            "url" => "URL".into(),
            _ => "FILE".into(),
        }
    } else {
        clean.to_ascii_uppercase()
    }
}

fn tail_file_lines(path: &Path, offset: &mut Option<u64>) -> Result<Vec<String>, String> {
    let mut file = File::open(path).map_err(|e| format!("Cannot open file: {e}"))?;
    let len = file
        .metadata()
        .map_err(|e| format!("Metadata error: {e}"))?
        .len();
    let max_chunk: u64 = 64 * 1024;
    let initial = offset.is_none();
    let start = match *offset {
        None => len.saturating_sub(max_chunk),
        Some(prev) if len < prev => 0, // File rotated or truncated
        Some(prev) if len == prev => return Ok(Vec::new()),
        Some(prev) => prev.max(len.saturating_sub(max_chunk)),
    };
    file.seek(SeekFrom::Start(start))
        .map_err(|e| format!("Seek failed: {e}"))?;
    let mut buf = Vec::new();
    file.take(max_chunk)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Read failed: {e}"))?;
    *offset = Some(start + buf.len() as u64);
    let text = String::from_utf8_lossy(&buf);
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| clean_single_line(l, 220))
        .filter(|l| !l.is_empty())
        .collect();
    if initial && lines.len() > 16 {
        lines = lines.split_off(lines.len() - 16);
    } else if lines.len() > 24 {
        lines = lines.split_off(lines.len() - 24);
    }
    Ok(lines)
}

impl SystemLogTailer {
    #[cfg(test)]
    pub fn with_sources_path(path: PathBuf) -> Self {
        let st = TailState {
            sources_path: Some(path),
            ..Default::default()
        };
        Self {
            state: Mutex::new(st),
        }
    }

    pub fn list_sources(&self) -> Vec<ExternalLogSource> {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        ensure_sources_loaded(&mut st);
        st.external_sources.clone()
    }

    pub fn add_source(
        &self,
        name: String,
        kind: String,
        target: String,
    ) -> Result<Vec<ExternalLogSource>, String> {
        let kind = kind.trim().to_ascii_lowercase();
        let target = target.trim().to_owned();
        if target.is_empty() {
            return Err("Enter a file path, Windows Event Log channel, or URL.".into());
        }
        match kind.as_str() {
            "file" => {
                let p = Path::new(&target);
                if !p.is_absolute() {
                    return Err("Log file path must be an absolute path.".into());
                }
                if !p.is_file() {
                    return Err(format!("Log file not found: {target}"));
                }
            }
            "event_channel" => {
                if target.len() > 160 || target.chars().any(char::is_control) {
                    return Err("Invalid Windows Event Log channel name.".into());
                }
            }
            "url" => {
                if !target.starts_with("http://") && !target.starts_with("https://") {
                    return Err("Log URL must start with http:// or https://.".into());
                }
            }
            _ => return Err(format!("Unsupported log source kind: {kind}")),
        }
        let clean_name = name.trim();
        let display_name = if clean_name.is_empty() {
            match kind.as_str() {
                "file" => Path::new(&target)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("LogFile")
                    .to_owned(),
                "event_channel" => target
                    .split('/')
                    .next()
                    .unwrap_or(&target)
                    .strip_prefix("Microsoft-Windows-")
                    .unwrap_or(&target)
                    .to_owned(),
                _ => "WebLog".into(),
            }
        } else {
            clean_name.chars().take(32).collect()
        };

        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        ensure_sources_loaded(&mut st);
        if st.external_sources.len() >= 20 {
            return Err("Maximum of 20 linked log sources reached.".into());
        }
        if st
            .external_sources
            .iter()
            .any(|s| s.kind == kind && s.target.eq_ignore_ascii_case(&target))
        {
            return Err("That log source is already linked.".into());
        }
        let id = format!("src-{}-{}", now_ms(), st.external_sources.len() + 1);
        st.external_sources.push(ExternalLogSource {
            id,
            name: display_name,
            kind,
            target,
            enabled: true,
            status: "Linked".into(),
        });
        persist_sources(&st);
        Ok(st.external_sources.clone())
    }

    pub fn toggle_source(&self, id: &str, enabled: bool) -> Result<Vec<ExternalLogSource>, String> {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        ensure_sources_loaded(&mut st);
        let Some(src) = st.external_sources.iter_mut().find(|s| s.id == id) else {
            return Err("Log source not found.".into());
        };
        src.enabled = enabled;
        src.status = if enabled { "Watching" } else { "Paused" }.into();
        if !enabled {
            st.file_offsets.remove(id);
            st.ext_channel_water.remove(id);
            st.url_seen.remove(id);
            st.url_next_poll.remove(id);
        }
        persist_sources(&st);
        Ok(st.external_sources.clone())
    }

    pub fn remove_source(&self, id: &str) -> Vec<ExternalLogSource> {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        ensure_sources_loaded(&mut st);
        st.external_sources.retain(|s| s.id != id);
        st.file_offsets.remove(id);
        st.ext_channel_water.remove(id);
        st.url_seen.remove(id);
        st.url_next_poll.remove(id);
        persist_sources(&st);
        st.external_sources.clone()
    }

    pub fn poll_external(&self) -> Vec<LiveLogEntry> {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        ensure_sources_loaded(&mut st);
        self.poll_external_locked(&mut st)
    }

    fn poll_external_locked(&self, st: &mut TailState) -> Vec<LiveLogEntry> {
        let mut out = Vec::new();
        let sources: Vec<ExternalLogSource> = st
            .external_sources
            .iter()
            .filter(|s| s.enabled)
            .cloned()
            .collect();
        if sources.is_empty() {
            return out;
        }
        let mut reader: Option<event_log::Reader> = None;
        let t_now = now_ms();

        for src in sources {
            let badge = short_source_badge(&src.name, &src.kind);
            let mut new_status: Option<String> = None;
            match src.kind.as_str() {
                "file" => {
                    let mut off = st.file_offsets.get(&src.id).copied();
                    match tail_file_lines(Path::new(&src.target), &mut off) {
                        Ok(lines) => {
                            if let Some(o) = off {
                                st.file_offsets.insert(src.id.clone(), o);
                            }
                            new_status = Some("Watching".into());
                            for line in lines {
                                st.seq += 1;
                                out.push(LiveLogEntry {
                                    seq: st.seq,
                                    time_ms: t_now,
                                    level: infer_log_level(&line),
                                    source: badge.clone(),
                                    tag: src.name.clone(),
                                    message: line,
                                    external: true,
                                });
                            }
                        }
                        Err(e) => {
                            new_status = Some(e);
                        }
                    }
                }
                "event_channel" => {
                    if reader.is_none() {
                        reader = event_log::Reader::open().ok();
                    }
                    if let Some(ref mut rdr) = reader {
                        let prev = st.ext_channel_water.get(&src.id).copied();
                        let filter = match prev {
                            Some(last) if last > 0 => format!("*[System[EventRecordID>{last}]]"),
                            _ => "*".to_owned(),
                        };
                        match event_log::Query::open(&src.target, &filter) {
                            Ok(mut query) => {
                                let mut max_rec = prev.unwrap_or(0);
                                let limit = if prev.is_none() { 8 } else { 12 };
                                let mut rows = Vec::new();
                                for _ in 0..limit {
                                    match query.next(rdr) {
                                        Ok(Some(rec)) => {
                                            if rec.key.record > max_rec {
                                                max_rec = rec.key.record;
                                            }
                                            rows.push(rec);
                                        }
                                        _ => break,
                                    }
                                }
                                st.ext_channel_water.insert(src.id.clone(), max_rec);
                                rows.sort_by_key(|r| r.key.time_ms);
                                for rec in rows {
                                    st.seq += 1;
                                    out.push(LiveLogEntry {
                                        seq: st.seq,
                                        time_ms: rec.key.time_ms,
                                        level: event_level_str(rec.level),
                                        source: badge.clone(),
                                        tag: format!("#{}", rec.event_id),
                                        message: format_event_message(&rec),
                                        external: true,
                                    });
                                }
                                new_status = Some("Watching".into());
                            }
                            Err(e) => {
                                new_status = Some(format!("Channel error: {e}"));
                            }
                        }
                    }
                }
                "url" => {
                    let now_inst = Instant::now();
                    if st
                        .url_next_poll
                        .get(&src.id)
                        .is_some_and(|next| now_inst < *next)
                    {
                        continue;
                    }
                    st.url_next_poll
                        .insert(src.id.clone(), now_inst + Duration::from_secs(10));
                    match secrets::http_request(
                        "GET",
                        &src.target,
                        &[],
                        None,
                        4000,
                        false,
                        128 * 1024,
                    ) {
                        Ok(resp) if (200..300).contains(&resp.status) => {
                            let text = String::from_utf8_lossy(&resp.body);
                            let mut lines: Vec<String> = text
                                .lines()
                                .map(|l| clean_single_line(l, 220))
                                .filter(|l| !l.is_empty())
                                .collect();
                            if lines.len() > 40 {
                                lines = lines.split_off(lines.len() - 40);
                            }
                            let prev = st.url_seen.get(&src.id).cloned().unwrap_or_default();
                            let fresh: Vec<String> = if prev.is_empty() {
                                lines.iter().rev().take(10).rev().cloned().collect()
                            } else if let Some(last_prev) = prev.last() {
                                if let Some(pos) = lines.iter().rposition(|l| l == last_prev) {
                                    lines[pos + 1..].to_vec()
                                } else {
                                    lines
                                        .iter()
                                        .filter(|l| !prev.contains(l))
                                        .cloned()
                                        .collect()
                                }
                            } else {
                                Vec::new()
                            };
                            st.url_seen.insert(src.id.clone(), lines);
                            new_status = Some(format!("HTTP {}", resp.status));
                            for line in fresh.into_iter().take(16) {
                                st.seq += 1;
                                out.push(LiveLogEntry {
                                    seq: st.seq,
                                    time_ms: t_now,
                                    level: infer_log_level(&line),
                                    source: badge.clone(),
                                    tag: src.name.clone(),
                                    message: line,
                                    external: true,
                                });
                            }
                        }
                        Ok(resp) => {
                            new_status = Some(format!("HTTP {}", resp.status));
                        }
                        Err(e) => {
                            new_status = Some(e);
                        }
                    }
                }
                _ => {}
            }
            if let Some(status_text) = new_status
                && let Some(item) = st.external_sources.iter_mut().find(|s| s.id == src.id)
            {
                item.status = status_text;
            }
        }
        out
    }

    pub fn reset(&self) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.seeded = false;
        st.high_water.clear();
        st.known_pids.clear();
        st.known_services.clear();
        st.known_mounts.clear();
        st.sys = None;
    }

    pub fn poll(&self, seed: bool, smoke_test: bool) -> Vec<LiveLogEntry> {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        ensure_sources_loaded(&mut st);
        if smoke_test {
            st.seeded = true;
            st.seq += 1;
            let t = now_ms();
            return vec![
                LiveLogEntry {
                    seq: st.seq,
                    time_ms: t,
                    level: "ok",
                    source: "SYS".into(),
                    tag: "Live Console".into(),
                    message: "Live System Console armed — streaming Windows Event Logs, processes, services & storage events.".into(),
                    external: false,
                },
                LiveLogEntry {
                    seq: st.seq + 1,
                    time_ms: t,
                    level: "info",
                    source: "PROC".into(),
                    tag: "Process".into(),
                    message: "Process & SCM service differential watcher active (smoke mode).".into(),
                    external: false,
                },
            ];
        }

        let mut entries: Vec<LiveLogEntry> = Vec::new();
        let doing_seed = seed || !st.seeded;
        let mut reader = event_log::Reader::open().ok();

        if doing_seed {
            st.high_water.clear();
            let mut seeded_events: Vec<(u64, &'static str, &'static str, String, String)> =
                Vec::new();
            if let Some(ref mut rdr) = reader {
                for &(channel, source, seed_limit) in CHANNELS {
                    if let Ok(mut query) = event_log::Query::open(channel, "*") {
                        let mut max_record = 0u64;
                        for _ in 0..seed_limit {
                            match query.next(rdr) {
                                Ok(Some(rec)) => {
                                    if rec.key.record > max_record {
                                        max_record = rec.key.record;
                                    }
                                    seeded_events.push((
                                        rec.key.time_ms,
                                        event_level_str(rec.level),
                                        source,
                                        format!("#{}", rec.event_id),
                                        format_event_message(&rec),
                                    ));
                                }
                                _ => break,
                            }
                        }
                        if max_record > 0 {
                            st.high_water.insert(channel, max_record);
                        }
                    }
                }
            }
            seeded_events.sort_by_key(|e| e.0);
            for (time_ms, level, source, tag, message) in seeded_events {
                st.seq += 1;
                entries.push(LiveLogEntry {
                    seq: st.seq,
                    time_ms,
                    level,
                    source: source.into(),
                    tag,
                    message,
                    external: false,
                });
            }
            let mut sys = System::new();
            st.known_pids = snapshot_pids(&mut sys);
            st.sys = Some(sys);
            st.known_services = snapshot_service_states();
            st.known_mounts = snapshot_mounts();
            st.seeded = true;
            st.seq += 1;
            entries.push(LiveLogEntry {
                seq: st.seq,
                time_ms: now_ms(),
                level: "ok",
                source: "SYS".into(),
                tag: "Live".into(),
                message: format!(
                    "Live System Console active — watching {} Windows channels, {} processes & {} services.",
                    st.high_water.len(),
                    st.known_pids.len(),
                    st.known_services.len()
                ),
                external: false,
            });
            entries.extend(self.poll_external_locked(&mut st));
            return entries;
        }

        // Incremental poll: only events newer than high_water
        let mut fresh_events: Vec<(u64, &'static str, &'static str, String, String)> = Vec::new();
        if let Some(ref mut rdr) = reader {
            for &(channel, source, _) in CHANNELS {
                let last_id = st.high_water.get(channel).copied().unwrap_or(0);
                let filter = if last_id > 0 {
                    format!("*[System[EventRecordID>{last_id}]]")
                } else {
                    "*".to_owned()
                };
                if let Ok(mut query) = event_log::Query::open(channel, &filter) {
                    let mut max_record = last_id;
                    for _ in 0..10 {
                        match query.next(rdr) {
                            Ok(Some(rec)) => {
                                if rec.key.record > max_record {
                                    max_record = rec.key.record;
                                }
                                fresh_events.push((
                                    rec.key.time_ms,
                                    event_level_str(rec.level),
                                    source,
                                    format!("#{}", rec.event_id),
                                    format_event_message(&rec),
                                ));
                            }
                            _ => break,
                        }
                    }
                    if max_record > last_id {
                        st.high_water.insert(channel, max_record);
                    }
                }
            }
        }
        fresh_events.sort_by_key(|e| e.0);
        for (time_ms, level, source, tag, message) in fresh_events {
            st.seq += 1;
            entries.push(LiveLogEntry {
                seq: st.seq,
                time_ms,
                level,
                source: source.into(),
                tag,
                message,
                external: false,
            });
        }

        // Process launch / exit diff (capped to avoid burst spam)
        let t_now = now_ms();
        let current_pids = {
            let sys = st.sys.get_or_insert_with(System::new);
            snapshot_pids(sys)
        };
        let mut proc_events = 0usize;
        for (&pid, name) in &current_pids {
            if !st.known_pids.contains_key(&pid) && proc_events < 6 {
                st.seq += 1;
                entries.push(LiveLogEntry {
                    seq: st.seq,
                    time_ms: t_now,
                    level: "info",
                    source: "PROC".into(),
                    tag: format!("+{pid}"),
                    message: format!("Process started: {name} (PID {pid})"),
                    external: false,
                });
                proc_events += 1;
            }
        }
        let mut exited: Vec<(u32, String)> = Vec::new();
        for (&pid, name) in &st.known_pids {
            if !current_pids.contains_key(&pid) && proc_events + exited.len() < 8 {
                exited.push((pid, name.clone()));
            }
        }
        for (pid, name) in exited {
            st.seq += 1;
            entries.push(LiveLogEntry {
                seq: st.seq,
                time_ms: t_now,
                level: "info",
                source: "PROC".into(),
                tag: format!("-{pid}"),
                message: format!("Process exited: {name} (PID {pid})"),
                external: false,
            });
        }
        st.known_pids = current_pids;

        // Windows Service state transitions
        let current_services = snapshot_service_states();
        let mut svc_events = 0usize;
        for (name, &new_state) in &current_services {
            if let Some(&old_state) = st.known_services.get(name)
                && old_state != new_state
                && svc_events < 6
            {
                st.seq += 1;
                let level = match new_state {
                    4 => "ok",
                    1 => "warn",
                    _ => "info",
                };
                entries.push(LiveLogEntry {
                    seq: st.seq,
                    time_ms: t_now,
                    level,
                    source: "SVC".into(),
                    tag: service_state_name(new_state).into(),
                    message: format!(
                        "Service '{name}': {} -> {}",
                        service_state_name(old_state),
                        service_state_name(new_state)
                    ),
                    external: false,
                });
                svc_events += 1;
            }
        }
        st.known_services = current_services;

        // Storage / USB mount & unmount diff
        let current_mounts = snapshot_mounts();
        let added_mounts: Vec<String> = current_mounts
            .difference(&st.known_mounts)
            .cloned()
            .collect();
        let removed_mounts: Vec<String> = st
            .known_mounts
            .difference(&current_mounts)
            .cloned()
            .collect();
        for mount in added_mounts {
            st.seq += 1;
            entries.push(LiveLogEntry {
                seq: st.seq,
                time_ms: t_now,
                level: "ok",
                source: "HW".into(),
                tag: "Mount".into(),
                message: format!("Volume mounted: {mount}"),
                external: false,
            });
        }
        for mount in removed_mounts {
            st.seq += 1;
            entries.push(LiveLogEntry {
                seq: st.seq,
                time_ms: t_now,
                level: "warn",
                source: "HW".into(),
                tag: "Unmount".into(),
                message: format!("Volume removed: {mount}"),
                external: false,
            });
        }
        st.known_mounts = current_mounts;

        entries.extend(self.poll_external_locked(&mut st));
        entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_multiline_event_messages_compactly() {
        let raw = "  Line one\r\n\tLine   two\nLine three  ";
        assert_eq!(clean_single_line(raw, 80), "Line one Line two Line three");
        let truncated = clean_single_line("abcdefghijklmnopqrstuvwxyz", 10);
        assert_eq!(truncated, "abcdefghij…");
    }

    #[test]
    fn smoke_poll_emits_armed_entries_and_reset_clears_state() {
        let tailer = SystemLogTailer::default();
        let first = tailer.poll(true, true);
        assert!(first.len() >= 2);
        assert_eq!(first[0].source, "SYS");
        tailer.reset();
        let st = tailer.state.lock().unwrap();
        assert!(!st.seeded);
    }

    #[test]
    fn external_log_file_tails_new_lines_and_handles_rotation() {
        let dir = tempfile::tempdir().unwrap();
        let log_path = dir.path().join("app.log");
        fs::write(&log_path, "INFO Server ready\nWARN Cache warming\n").unwrap();
        let tailer = SystemLogTailer::with_sources_path(dir.path().join("sources.json"));
        tailer
            .add_source(
                "AppLog".into(),
                "file".into(),
                log_path.to_string_lossy().into_owned(),
            )
            .unwrap();
        let seeded = tailer.poll_external();
        assert_eq!(seeded.len(), 2);
        assert_eq!(seeded[0].source, "APPLOG");
        assert!(seeded[0].external);
        assert_eq!(seeded[1].level, "warn");

        // No new bytes yet
        assert!(tailer.poll_external().is_empty());

        // Append a new error line
        let mut f = fs::OpenOptions::new().append(true).open(&log_path).unwrap();
        use std::io::Write;
        writeln!(f, "ERROR Database connection failed").unwrap();
        drop(f);
        let delta = tailer.poll_external();
        assert_eq!(delta.len(), 1);
        assert_eq!(delta[0].level, "err");

        // Truncate/rotate file
        fs::write(&log_path, "INFO Rotated log\n").unwrap();
        let rotated = tailer.poll_external();
        assert_eq!(rotated.len(), 1);
        assert!(rotated[0].message.contains("Rotated log"));
    }
}
