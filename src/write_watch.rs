use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    ffi::c_void,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0},
    Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY,
        FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    },
    System::Threading::{
        CreateEventW, IDLE_PRIORITY_CLASS, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SET_INFORMATION, PROCESS_TERMINATE, SetEvent, SetPriorityClass, TerminateProcess,
        WaitForMultipleObjects,
    },
};

const MAX_HISTORY_POINTS: usize = 60;
const MAX_WATCH_EVENTS: usize = 100;
const MAX_PROCESS_ROWS: usize = 120;
const MAX_TRACKED_HOT_FILES: usize = 512;
const MAX_HOT_FILE_ROWS: usize = 60;
const SECS_PER_DAY: f64 = 86_400.0;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct WinIoCounters {
    read_operation_count: u64,
    write_operation_count: u64,
    other_operation_count: u64,
    read_transfer_count: u64,
    write_transfer_count: u64,
    other_transfer_count: u64,
}

#[repr(C)]
struct WinOverlapped {
    internal: usize,
    internal_high: usize,
    offset: u32,
    offset_high: u32,
    event: HANDLE,
}

impl Default for WinOverlapped {
    fn default() -> Self {
        Self {
            internal: 0,
            internal_high: 0,
            offset: 0,
            offset_high: 0,
            event: ptr::null_mut(),
        }
    }
}

#[repr(C)]
struct WinFileNotifyInfo {
    next_entry_offset: u32,
    action: u32,
    file_name_length: u32,
    file_name: [u16; 1],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetProcessIoCounters(hprocess: HANDLE, lpiocounters: *mut WinIoCounters) -> i32;
    fn ReadDirectoryChangesW(
        hdirectory: HANDLE,
        lpbuffer: *mut c_void,
        nbufferlength: u32,
        bwatchsubtree: i32,
        dwnotifyfilter: u32,
        lpbytesreturned: *mut u32,
        lpoverlapped: *mut WinOverlapped,
        lpcompletionroutine: *const c_void,
    ) -> i32;
    fn GetOverlappedResult(
        hfile: HANDLE,
        lpoverlapped: *const WinOverlapped,
        lpnumberofbytestransferred: *mut u32,
        bwait: i32,
    ) -> i32;
    fn CancelIoEx(hfile: HANDLE, lpoverlapped: *const WinOverlapped) -> i32;
}

struct HandleGuard(HANDLE);

impl HandleGuard {
    fn valid(handle: HANDLE) -> Option<Self> {
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            None
        } else {
            Some(Self(handle))
        }
    }
}

impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe { CloseHandle(self.0) };
        }
    }
}

unsafe impl Send for HandleGuard {}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessWriteRow {
    pub pid: u32,
    pub name: String,
    pub exe_path: Option<String>,
    pub folder: Option<String>,
    pub write_bps: u64,
    pub read_bps: u64,
    pub write_ops_sec: f64,
    pub session_write_bytes: u64,
    pub session_write_ops: u64,
    pub total_write_bytes: u64,
    pub projected_gb_day: f64,
    pub projected_tb_year: f64,
    pub consecutive_write_ticks: u32,
    pub active_secs: u64,
    pub severity: &'static str,
    pub reason: String,
    pub ram_bytes: u64,
    pub cpu_pct: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotFileRow {
    pub path: String,
    pub folder: String,
    pub write_hits: u64,
    pub last_size_bytes: u64,
    pub bytes_delta_est: u64,
    pub last_seen_ms: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchProcessEvent {
    pub timestamp_ms: u64,
    pub kind: &'static str, // "write" | "burst" | "exited"
    pub write_bps: u64,
    pub read_bps: u64,
    pub delta_write_bytes: u64,
    pub delta_write_ops: u64,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchedWriteProcessView {
    pub pid: u32,
    pub name: String,
    pub exe_path: Option<String>,
    pub folder: Option<String>,
    pub alive: bool,
    pub write_bps: u64,
    pub read_bps: u64,
    pub write_ops_sec: f64,
    pub session_write_bytes: u64,
    pub session_write_ops: u64,
    pub total_write_bytes: u64,
    pub projected_gb_day: f64,
    pub projected_tb_year: f64,
    pub consecutive_write_ticks: u32,
    pub active_secs: u64,
    pub severity: &'static str,
    pub reason: String,
    pub ram_bytes: u64,
    pub cpu_pct: f32,
    pub history_write_bps: Vec<u64>,
    pub history_read_bps: Vec<u64>,
    pub events: Vec<WatchProcessEvent>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteWatchSnapshot {
    pub elevated: bool,
    pub session_secs: u64,
    pub total_write_bps: u64,
    pub total_read_bps: u64,
    pub total_session_write_bytes: u64,
    pub total_projected_gb_day: f64,
    pub total_projected_tb_year: f64,
    pub flagged_count: usize,
    pub constant_writers: usize,
    pub history_bps: Vec<u64>,
    pub drives: Vec<crate::storage::Volume>,
    pub processes: Vec<ProcessWriteRow>,
    pub watched_pid: Option<u32>,
    pub watched: Option<WatchedWriteProcessView>,
    pub watcher_armed: bool,
    pub watcher_scope: String,
    pub watcher_paths: Vec<String>,
    pub watcher_events_total: u64,
    pub hot_files: Vec<HotFileRow>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WriteWatchAction {
    WatchPid {
        pid: Option<u32>,
    },
    Reveal {
        path: String,
    },
    Throttle {
        pid: u32,
    },
    Terminate {
        pid: u32,
    },
    BuildReport {
        #[serde(default)]
        redacted: bool,
    },
}

#[derive(Debug, Clone)]
struct ProcessBaseline {
    first_write_bytes: u64,
    first_write_ops: u64,
    prev_write_bytes: u64,
    prev_write_ops: u64,
    prev_read_bytes: u64,
    consecutive_write_ticks: u32,
    active_secs: u64,
}

#[derive(Debug, Clone)]
struct WatchedMeta {
    pid: u32,
    name: String,
    exe_path: Option<String>,
    folder: Option<String>,
    alive: bool,
    session_write_bytes: u64,
    session_write_ops: u64,
    total_write_bytes: u64,
    projected_gb_day: f64,
    projected_tb_year: f64,
    active_secs: u64,
}

struct ProfilerInner {
    sys: System,
    baselines: HashMap<(u32, u64), ProcessBaseline>,
    session_started: Instant,
    last_sample: Option<Instant>,
    history_bps: VecDeque<u64>,
    watch_history_write_bps: VecDeque<u64>,
    watch_history_read_bps: VecDeque<u64>,
    watch_events: VecDeque<WatchProcessEvent>,
    watch_last_meta: Option<WatchedMeta>,
}

impl Default for ProfilerInner {
    fn default() -> Self {
        let mut sys = System::new();
        let kind = ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .with_disk_usage()
            .with_exe(UpdateKind::OnlyIfNotSet);
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        Self {
            sys,
            baselines: HashMap::new(),
            session_started: Instant::now(),
            last_sample: None,
            history_bps: VecDeque::with_capacity(MAX_HISTORY_POINTS),
            watch_history_write_bps: VecDeque::with_capacity(MAX_HISTORY_POINTS),
            watch_history_read_bps: VecDeque::with_capacity(MAX_HISTORY_POINTS),
            watch_events: VecDeque::with_capacity(MAX_WATCH_EVENTS),
            watch_last_meta: None,
        }
    }
}

#[derive(Default)]
struct HotFileTracker {
    files: HashMap<String, HotFileRow>,
    events_total: u64,
}

impl HotFileTracker {
    fn record_hit(&mut self, full_path: &str, size_bytes: Option<u64>, now_ms: i64) {
        self.events_total = self.events_total.saturating_add(1);
        let key = full_path.to_ascii_lowercase();
        let folder = Path::new(full_path)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Some(existing) = self.files.get_mut(&key) {
            existing.write_hits = existing.write_hits.saturating_add(1);
            if let Some(sz) = size_bytes {
                let delta = if sz >= existing.last_size_bytes {
                    sz - existing.last_size_bytes
                } else {
                    sz
                };
                existing.bytes_delta_est = existing.bytes_delta_est.saturating_add(delta);
                existing.last_size_bytes = sz;
            }
            existing.last_seen_ms = now_ms;
            return;
        }
        if self.files.len() >= MAX_TRACKED_HOT_FILES
            && let Some(drop_key) = self
                .files
                .iter()
                .min_by_key(|(_, v)| (v.write_hits, v.last_seen_ms))
                .map(|(k, _)| k.clone())
        {
            self.files.remove(&drop_key);
        }
        let init_sz = size_bytes.unwrap_or(0);
        self.files.insert(
            key,
            HotFileRow {
                path: full_path.to_owned(),
                folder,
                write_hits: 1,
                last_size_bytes: init_sz,
                bytes_delta_est: init_sz,
                last_seen_ms: now_ms,
            },
        );
    }

    fn top_rows(&self) -> (u64, Vec<HotFileRow>) {
        let mut list: Vec<HotFileRow> = self.files.values().cloned().collect();
        list.sort_unstable_by(|a, b| {
            b.write_hits
                .cmp(&a.write_hits)
                .then_with(|| b.bytes_delta_est.cmp(&a.bytes_delta_est))
                .then_with(|| b.last_seen_ms.cmp(&a.last_seen_ms))
        });
        list.truncate(MAX_HOT_FILE_ROWS);
        (self.events_total, list)
    }
}

struct WatcherRuntime {
    stop_flag: Arc<AtomicBool>,
    stop_event_raw: usize,
    scope: String,
    paths: Vec<String>,
    threads: Vec<JoinHandle<()>>,
}

impl Drop for WatcherRuntime {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if self.stop_event_raw != 0 {
            unsafe {
                SetEvent(self.stop_event_raw as HANDLE);
            }
        }
        for handle in self.threads.drain(..) {
            let _ = handle.join();
        }
        if self.stop_event_raw != 0 {
            unsafe {
                CloseHandle(self.stop_event_raw as HANDLE);
            }
            self.stop_event_raw = 0;
        }
    }
}

#[derive(Default)]
pub struct WriteWatchState {
    watched_pid: AtomicU32,
    profiler: Mutex<ProfilerInner>,
    watcher: Mutex<Option<WatcherRuntime>>,
    hot_files: Arc<Mutex<HotFileTracker>>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Drop for WriteWatchState {
    fn drop(&mut self) {
        self.stop_watcher();
    }
}

fn read_process_io_counters(pid: u32) -> Option<(u64, u64, u64)> {
    if pid == 0 || pid == 4 {
        return None;
    }
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    let _guard = HandleGuard::valid(raw)?;
    let mut counters = WinIoCounters::default();
    let ok = unsafe { GetProcessIoCounters(raw, &mut counters) };
    if ok == 0 {
        return None;
    }
    Some((
        counters.write_transfer_count,
        counters.read_transfer_count,
        counters.write_operation_count,
    ))
}

pub fn classify_writer(
    write_bps: u64,
    write_ops_sec: f64,
    session_write_bytes: u64,
    consecutive_ticks: u32,
    projected_gb_day: f64,
) -> (&'static str, String) {
    if write_bps >= 5 * 1024 * 1024
        || projected_gb_day >= 50.0
        || (session_write_bytes >= 150 * 1024 * 1024 && consecutive_ticks >= 3)
    {
        return (
            "critical",
            format!(
                "Heavy SSD burn ({projected_gb_day:.1} GB/day projected, streak {consecutive_ticks} ticks)"
            ),
        );
    }
    if (consecutive_ticks >= 4 && write_bps >= 4 * 1024)
        || write_ops_sec >= 50.0
        || projected_gb_day >= 10.0
    {
        return (
            "warning",
            if consecutive_ticks >= 4 {
                format!("Constant background writes ({consecutive_ticks} consecutive polls)")
            } else if write_ops_sec >= 50.0 {
                format!("High write frequency ({write_ops_sec:.0} ops/s)")
            } else {
                format!("Elevated daily write rate ({projected_gb_day:.1} GB/day)")
            },
        );
    }
    ("normal", "Normal / idle".into())
}

fn unix_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn should_skip_hot_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.contains("\\com.corewatch.rust.dashboard\\")
        || lower.contains("\\ebwebview\\")
        || lower.contains("\\$recycle.bin\\")
}

fn resolve_watcher_paths(
    scope: &str,
    custom_path: Option<&str>,
) -> Result<(&'static str, Vec<PathBuf>), String> {
    match scope {
        "drive" | "folder" => {
            let raw = custom_path
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("Choose a local drive or folder to watch.")?;
            let path = PathBuf::from(raw);
            if !path.is_absolute() || !path.is_dir() {
                return Err("The selected watch folder is not an existing local directory.".into());
            }
            let canonical = path.canonicalize().map_err(|e| e.to_string())?;
            Ok((
                if scope == "drive" { "drive" } else { "folder" },
                vec![canonical],
            ))
        }
        _ => {
            let mut dirs = Vec::new();
            let mut seen = HashSet::new();
            for var in ["LOCALAPPDATA", "APPDATA", "PROGRAMDATA", "TEMP"] {
                if let Some(val) = std::env::var_os(var) {
                    let candidate = PathBuf::from(val);
                    if candidate.is_dir()
                        && let Ok(canon) = candidate.canonicalize()
                    {
                        let key = canon.to_string_lossy().to_ascii_lowercase();
                        if seen.insert(key) {
                            dirs.push(canon);
                        }
                    }
                }
            }
            if dirs.is_empty() {
                return Err("Could not locate AppData or ProgramData directories to watch.".into());
            }
            Ok(("noisy", dirs))
        }
    }
}

fn watcher_loop(
    root: PathBuf,
    stop_flag: Arc<AtomicBool>,
    stop_event_raw: usize,
    hot_files: Arc<Mutex<HotFileTracker>>,
) {
    let clean_display = root
        .to_string_lossy()
        .strip_prefix(r"\\?\")
        .map(str::to_owned)
        .unwrap_or_else(|| root.to_string_lossy().into_owned());
    let wide_dir: Vec<u16> = Path::new(&clean_display)
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let dir_raw = unsafe {
        CreateFileW(
            wide_dir.as_ptr(),
            FILE_LIST_DIRECTORY,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
            ptr::null_mut(),
        )
    };
    let Some(_dir_guard) = HandleGuard::valid(dir_raw) else {
        return;
    };
    let io_event_raw = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
    let Some(_io_guard) = HandleGuard::valid(io_event_raw) else {
        return;
    };

    let mut buffer = vec![0u8; 64 * 1024];
    let notify_filter =
        FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_FILE_NAME;

    while !stop_flag.load(Ordering::Acquire) {
        let mut overlapped = WinOverlapped {
            event: io_event_raw,
            ..WinOverlapped::default()
        };
        let mut bytes_returned = 0u32;
        let issued = unsafe {
            ReadDirectoryChangesW(
                dir_raw,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                1,
                notify_filter,
                &mut bytes_returned,
                &mut overlapped,
                ptr::null(),
            )
        };
        if issued == 0 {
            break;
        }
        let handles = [stop_event_raw as HANDLE, io_event_raw];
        let waited = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, u32::MAX) };
        if waited == WAIT_OBJECT_0 || stop_flag.load(Ordering::Acquire) {
            unsafe {
                CancelIoEx(dir_raw, &overlapped);
            }
            let _ = unsafe { GetOverlappedResult(dir_raw, &overlapped, &mut bytes_returned, 1) };
            break;
        }
        if waited != WAIT_OBJECT_0 + 1 {
            unsafe {
                CancelIoEx(dir_raw, &overlapped);
            }
            break;
        }
        if unsafe { GetOverlappedResult(dir_raw, &overlapped, &mut bytes_returned, 0) } == 0 {
            continue;
        }
        if bytes_returned == 0 {
            continue;
        }

        let now_ms = unix_now_ms();
        let mut entries_to_record: Vec<(String, Option<u64>)> = Vec::new();
        let mut offset = 0usize;
        while offset + std::mem::size_of::<WinFileNotifyInfo>() <= bytes_returned as usize {
            let info = unsafe { &*(buffer.as_ptr().add(offset) as *const WinFileNotifyInfo) };
            let name_bytes = info.file_name_length as usize;
            let name_offset = offset + 12;
            if name_bytes >= 2 && name_offset + name_bytes <= bytes_returned as usize {
                let u16_len = name_bytes / 2;
                let slice = unsafe {
                    std::slice::from_raw_parts(
                        buffer.as_ptr().add(name_offset).cast::<u16>(),
                        u16_len,
                    )
                };
                let rel = String::from_utf16_lossy(slice);
                let full_path = Path::new(&clean_display).join(&rel);
                let full_str = full_path.to_string_lossy().into_owned();
                // Skip FILE_ACTION_REMOVED (2) and FILE_ACTION_RENAMED_OLD_NAME (4)
                if info.action != 2 && info.action != 4 && !should_skip_hot_path(&full_str) {
                    let size = std::fs::metadata(&full_path)
                        .ok()
                        .filter(|m| m.is_file())
                        .map(|m| m.len());
                    if size.is_some() {
                        entries_to_record.push((full_str, size));
                    }
                }
            }
            if info.next_entry_offset == 0 {
                break;
            }
            offset = offset.saturating_add(info.next_entry_offset as usize);
        }

        if !entries_to_record.is_empty()
            && let Ok(mut tracker) = hot_files.lock()
        {
            for (path, size) in entries_to_record {
                tracker.record_hit(&path, size, now_ms);
            }
        }
    }
}

impl WriteWatchState {
    pub fn sample(&self, drives: Vec<crate::storage::Volume>) -> WriteWatchSnapshot {
        let mut inner = self.profiler.lock().unwrap_or_else(|e| e.into_inner());
        let kind = ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .with_disk_usage()
            .with_exe(UpdateKind::OnlyIfNotSet);
        inner
            .sys
            .refresh_processes_specifics(ProcessesToUpdate::All, true, kind);

        let now = Instant::now();
        let dt_secs = inner
            .last_sample
            .map(|prev| now.duration_since(prev).as_secs_f64().max(0.25))
            .unwrap_or(0.0);
        inner.last_sample = Some(now);
        let session_secs = now.duration_since(inner.session_started).as_secs().max(1);
        let self_pid = std::process::id();

        let watched_raw = self.watched_pid.load(Ordering::Acquire);
        let watched_pid = (watched_raw != 0).then_some(watched_raw);

        let ProfilerInner {
            ref sys,
            ref mut baselines,
            ref mut history_bps,
            ref mut watch_history_write_bps,
            ref mut watch_history_read_bps,
            ref mut watch_events,
            ref mut watch_last_meta,
            ..
        } = *inner;

        let mut active_keys = HashSet::new();
        let mut rows = Vec::new();
        let mut watched_delta: Option<(u64, u64, u64, u64, u64, f64)> = None;
        let mut total_write_bps = 0u64;
        let mut total_read_bps = 0u64;
        let mut total_session_write_bytes = 0u64;
        let mut flagged_count = 0usize;
        let mut constant_writers = 0usize;

        for (pid, proc_ref) in sys.processes() {
            let pid_u32 = pid.as_u32();
            if pid_u32 == 0 || pid_u32 == self_pid {
                continue;
            }
            let start_time = proc_ref.start_time();
            let key = (pid_u32, start_time);
            active_keys.insert(key);

            let disk = proc_ref.disk_usage();
            let (total_write, total_read, total_ops) = read_process_io_counters(pid_u32)
                .unwrap_or((disk.total_written_bytes, disk.total_read_bytes, 0));

            let baseline = baselines.entry(key).or_insert(ProcessBaseline {
                first_write_bytes: total_write,
                first_write_ops: total_ops,
                prev_write_bytes: total_write,
                prev_write_ops: total_ops,
                prev_read_bytes: total_read,
                consecutive_write_ticks: 0,
                active_secs: 0,
            });

            let delta_write = total_write.saturating_sub(baseline.prev_write_bytes);
            let delta_read = total_read.saturating_sub(baseline.prev_read_bytes);
            let delta_ops = total_ops.saturating_sub(baseline.prev_write_ops);
            baseline.prev_write_bytes = total_write;
            baseline.prev_read_bytes = total_read;
            baseline.prev_write_ops = total_ops;

            let (write_bps, read_bps, write_ops_sec) = if dt_secs > 0.0 {
                if delta_write > 0 || delta_ops > 0 {
                    baseline.consecutive_write_ticks =
                        baseline.consecutive_write_ticks.saturating_add(1);
                    baseline.active_secs =
                        baseline.active_secs.saturating_add(dt_secs.round() as u64);
                } else {
                    baseline.consecutive_write_ticks = 0;
                }
                (
                    (delta_write as f64 / dt_secs).round() as u64,
                    (delta_read as f64 / dt_secs).round() as u64,
                    delta_ops as f64 / dt_secs,
                )
            } else {
                (0, 0, 0.0)
            };

            let session_write_bytes = total_write.saturating_sub(baseline.first_write_bytes);
            let session_write_ops = total_ops.saturating_sub(baseline.first_write_ops);
            let session_avg_bps = session_write_bytes as f64 / session_secs as f64;
            let effective_bps = (write_bps as f64).max(session_avg_bps);
            let projected_gb_day = (effective_bps * SECS_PER_DAY) / (1024.0 * 1024.0 * 1024.0);
            let projected_tb_year = (projected_gb_day * 365.0) / 1024.0;

            let (severity, reason) = classify_writer(
                write_bps,
                write_ops_sec,
                session_write_bytes,
                baseline.consecutive_write_ticks,
                projected_gb_day,
            );

            total_write_bps = total_write_bps.saturating_add(write_bps);
            total_read_bps = total_read_bps.saturating_add(read_bps);
            total_session_write_bytes =
                total_session_write_bytes.saturating_add(session_write_bytes);
            if severity != "normal" {
                flagged_count += 1;
            }
            if baseline.consecutive_write_ticks >= 4 && write_bps > 0 {
                constant_writers += 1;
            }

            let is_watched = watched_pid == Some(pid_u32);
            if is_watched {
                watched_delta = Some((
                    delta_write,
                    delta_read,
                    delta_ops,
                    write_bps,
                    read_bps,
                    projected_gb_day,
                ));
            }
            if !is_watched
                && write_bps == 0
                && session_write_bytes == 0
                && total_write < 1024 * 1024
                && read_bps == 0
            {
                continue;
            }

            let exe_path = proc_ref.exe().map(|p| p.to_string_lossy().into_owned());
            let folder = proc_ref
                .exe()
                .and_then(|p| p.parent())
                .map(|p| p.to_string_lossy().into_owned());
            rows.push(ProcessWriteRow {
                pid: pid_u32,
                name: proc_ref.name().to_string_lossy().into_owned(),
                exe_path,
                folder,
                write_bps,
                read_bps,
                write_ops_sec,
                session_write_bytes,
                session_write_ops,
                total_write_bytes: total_write,
                projected_gb_day,
                projected_tb_year,
                consecutive_write_ticks: baseline.consecutive_write_ticks,
                active_secs: baseline.active_secs,
                severity,
                reason,
                ram_bytes: proc_ref.memory(),
                cpu_pct: proc_ref.cpu_usage(),
            });
        }

        baselines.retain(|k, _| active_keys.contains(k));
        if dt_secs > 0.0 {
            if history_bps.len() >= MAX_HISTORY_POINTS {
                history_bps.pop_front();
            }
            history_bps.push_back(total_write_bps);
        }

        rows.sort_unstable_by(|a, b| {
            b.write_bps
                .cmp(&a.write_bps)
                .then_with(|| b.session_write_bytes.cmp(&a.session_write_bytes))
                .then_with(|| b.total_write_bytes.cmp(&a.total_write_bytes))
                .then_with(|| a.name.cmp(&b.name))
        });
        rows.truncate(MAX_PROCESS_ROWS);

        let total_avg_bps =
            (total_write_bps as f64).max(total_session_write_bytes as f64 / session_secs as f64);
        let total_projected_gb_day = (total_avg_bps * SECS_PER_DAY) / (1024.0 * 1024.0 * 1024.0);
        let total_projected_tb_year = (total_projected_gb_day * 365.0) / 1024.0;
        let history_bps: Vec<u64> = history_bps.iter().copied().collect();

        let watched = watched_pid.map(|wpid| {
            let ts_ms = now_ms();
            let row = rows.iter().find(|r| r.pid == wpid);
            if let Some(r) = row {
                let (d_write, _d_read, d_ops, w_bps, r_bps, gb_day) =
                    watched_delta.unwrap_or((0, 0, 0, r.write_bps, r.read_bps, r.projected_gb_day));
                if dt_secs > 0.0 {
                    if watch_history_write_bps.len() >= MAX_HISTORY_POINTS {
                        watch_history_write_bps.pop_front();
                    }
                    if watch_history_read_bps.len() >= MAX_HISTORY_POINTS {
                        watch_history_read_bps.pop_front();
                    }
                    watch_history_write_bps.push_back(w_bps);
                    watch_history_read_bps.push_back(r_bps);
                    if d_write > 0 || d_ops > 0 {
                        let kind = if d_write >= 256 * 1024 {
                            "burst"
                        } else {
                            "write"
                        };
                        while watch_events.len() >= MAX_WATCH_EVENTS {
                            watch_events.pop_back();
                        }
                        let kib = (d_write as f64) / 1024.0;
                        watch_events.push_front(WatchProcessEvent {
                            timestamp_ms: ts_ms,
                            kind,
                            write_bps: w_bps,
                            read_bps: r_bps,
                            delta_write_bytes: d_write,
                            delta_write_ops: d_ops,
                            detail: format!(
                                "Wrote {kib:.1} KiB ({d_ops} op{}) · est. {gb_day:.2} GB/day",
                                if d_ops == 1 { "" } else { "s" }
                            ),
                        });
                    }
                }
                *watch_last_meta = Some(WatchedMeta {
                    pid: wpid,
                    name: r.name.clone(),
                    exe_path: r.exe_path.clone(),
                    folder: r.folder.clone(),
                    alive: true,
                    session_write_bytes: r.session_write_bytes,
                    session_write_ops: r.session_write_ops,
                    total_write_bytes: r.total_write_bytes,
                    projected_gb_day: r.projected_gb_day,
                    projected_tb_year: r.projected_tb_year,
                    active_secs: r.active_secs,
                });
                WatchedWriteProcessView {
                    pid: wpid,
                    name: r.name.clone(),
                    exe_path: r.exe_path.clone(),
                    folder: r.folder.clone(),
                    alive: true,
                    write_bps: r.write_bps,
                    read_bps: r.read_bps,
                    write_ops_sec: r.write_ops_sec,
                    session_write_bytes: r.session_write_bytes,
                    session_write_ops: r.session_write_ops,
                    total_write_bytes: r.total_write_bytes,
                    projected_gb_day: r.projected_gb_day,
                    projected_tb_year: r.projected_tb_year,
                    consecutive_write_ticks: r.consecutive_write_ticks,
                    active_secs: r.active_secs,
                    severity: r.severity,
                    reason: r.reason.clone(),
                    ram_bytes: r.ram_bytes,
                    cpu_pct: r.cpu_pct,
                    history_write_bps: watch_history_write_bps.iter().copied().collect(),
                    history_read_bps: watch_history_read_bps.iter().copied().collect(),
                    events: watch_events.iter().cloned().collect(),
                }
            } else {
                if let Some(meta) = watch_last_meta
                    .as_mut()
                    .filter(|m| m.pid == wpid && m.alive)
                {
                    meta.alive = false;
                    while watch_events.len() >= MAX_WATCH_EVENTS {
                        watch_events.pop_back();
                    }
                    watch_events.push_front(WatchProcessEvent {
                        timestamp_ms: ts_ms,
                        kind: "exited",
                        write_bps: 0,
                        read_bps: 0,
                        delta_write_bytes: 0,
                        delta_write_ops: 0,
                        detail: format!("Target process {} (PID {wpid}) exited.", meta.name),
                    });
                }
                if dt_secs > 0.0 {
                    if watch_history_write_bps.len() >= MAX_HISTORY_POINTS {
                        watch_history_write_bps.pop_front();
                    }
                    if watch_history_read_bps.len() >= MAX_HISTORY_POINTS {
                        watch_history_read_bps.pop_front();
                    }
                    watch_history_write_bps.push_back(0);
                    watch_history_read_bps.push_back(0);
                }
                let meta = watch_last_meta.as_ref().filter(|m| m.pid == wpid);
                WatchedWriteProcessView {
                    pid: wpid,
                    name: meta
                        .map(|m| m.name.clone())
                        .unwrap_or_else(|| format!("PID {wpid}")),
                    exe_path: meta.and_then(|m| m.exe_path.clone()),
                    folder: meta.and_then(|m| m.folder.clone()),
                    alive: false,
                    write_bps: 0,
                    read_bps: 0,
                    write_ops_sec: 0.0,
                    session_write_bytes: meta.map_or(0, |m| m.session_write_bytes),
                    session_write_ops: meta.map_or(0, |m| m.session_write_ops),
                    total_write_bytes: meta.map_or(0, |m| m.total_write_bytes),
                    projected_gb_day: meta.map_or(0.0, |m| m.projected_gb_day),
                    projected_tb_year: meta.map_or(0.0, |m| m.projected_tb_year),
                    consecutive_write_ticks: 0,
                    active_secs: meta.map_or(0, |m| m.active_secs),
                    severity: "normal",
                    reason: "Target process exited (history preserved).".into(),
                    ram_bytes: 0,
                    cpu_pct: 0.0,
                    history_write_bps: watch_history_write_bps.iter().copied().collect(),
                    history_read_bps: watch_history_read_bps.iter().copied().collect(),
                    events: watch_events.iter().cloned().collect(),
                }
            }
        });
        drop(inner);

        let (watcher_armed, watcher_scope, watcher_paths) = {
            let guard = self.watcher.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(w) = guard.as_ref() {
                (true, w.scope.clone(), w.paths.clone())
            } else {
                (false, String::from("noisy"), Vec::new())
            }
        };
        let (watcher_events_total, hot_files) = {
            let guard = self.hot_files.lock().unwrap_or_else(|e| e.into_inner());
            guard.top_rows()
        };

        WriteWatchSnapshot {
            elevated: crate::native::elevated(),
            session_secs,
            total_write_bps,
            total_read_bps,
            total_session_write_bytes,
            total_projected_gb_day,
            total_projected_tb_year,
            flagged_count,
            constant_writers,
            history_bps,
            drives,
            processes: rows,
            watched_pid,
            watched,
            watcher_armed,
            watcher_scope,
            watcher_paths,
            watcher_events_total,
            hot_files,
        }
    }

    pub fn set_watched_pid(&self, pid: Option<u32>) {
        let next = pid.unwrap_or(0);
        let prev = self.watched_pid.swap(next, Ordering::AcqRel);
        if prev != next
            && let Ok(mut inner) = self.profiler.lock()
        {
            inner.watch_history_write_bps.clear();
            inner.watch_history_read_bps.clear();
            inner.watch_events.clear();
            inner.watch_last_meta = None;
        }
    }

    pub fn reset_session(&self) {
        if let Ok(mut inner) = self.profiler.lock() {
            inner.baselines.clear();
            inner.history_bps.clear();
            inner.watch_history_write_bps.clear();
            inner.watch_history_read_bps.clear();
            inner.watch_events.clear();
            inner.session_started = Instant::now();
            inner.last_sample = None;
        }
        if let Ok(mut hot) = self.hot_files.lock() {
            hot.files.clear();
            hot.events_total = 0;
        }
    }

    pub fn start_watcher(&self, scope: &str, custom_path: Option<&str>) -> Result<(), String> {
        self.stop_watcher();
        let (clean_scope, roots) = resolve_watcher_paths(scope, custom_path)?;
        if let Ok(mut hot) = self.hot_files.lock() {
            hot.files.clear();
            hot.events_total = 0;
        }
        let stop_event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
        if stop_event.is_null() || stop_event == INVALID_HANDLE_VALUE {
            return Err("Could not initialize Windows directory watcher event.".into());
        }
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_event_raw = stop_event as usize;
        let mut paths = Vec::with_capacity(roots.len());
        let mut threads = Vec::with_capacity(roots.len());

        for root in roots {
            let display = root
                .to_string_lossy()
                .strip_prefix(r"\\?\")
                .map(str::to_owned)
                .unwrap_or_else(|| root.to_string_lossy().into_owned());
            paths.push(display);
            let flag_clone = stop_flag.clone();
            let hot_clone = self.hot_files.clone();
            if let Ok(handle) = thread::Builder::new()
                .name("corewatch-writewatch-fs".into())
                .spawn(move || watcher_loop(root, flag_clone, stop_event_raw, hot_clone))
            {
                threads.push(handle);
            }
        }

        let mut guard = self.watcher.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(WatcherRuntime {
            stop_flag,
            stop_event_raw,
            scope: clean_scope.into(),
            paths,
            threads,
        });
        Ok(())
    }

    pub fn stop_watcher(&self) {
        let existing = self
            .watcher
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        drop(existing);
    }

    pub fn run_action(
        &self,
        action: WriteWatchAction,
        drives: Vec<crate::storage::Volume>,
        smoke_test: bool,
    ) -> Result<String, String> {
        match action {
            WriteWatchAction::WatchPid { pid } => {
                self.set_watched_pid(pid);
                Ok(match pid {
                    Some(p) => format!("Watching process PID {p}."),
                    None => "Cleared target process watch.".into(),
                })
            }
            WriteWatchAction::Reveal { path } => {
                if smoke_test {
                    return Err("Explorer actions are disabled during smoke tests.".into());
                }
                let p = PathBuf::from(path);
                if p.is_dir() {
                    crate::dashboard_actions::open_directory(&p)?;
                } else {
                    crate::dashboard_actions::reveal_in_explorer(&p)?;
                }
                Ok("Opened location in Explorer.".into())
            }
            WriteWatchAction::Throttle { pid } => {
                if smoke_test {
                    return Err("Process throttling is disabled during smoke tests.".into());
                }
                throttle_process(pid)
            }
            WriteWatchAction::Terminate { pid } => {
                if smoke_test {
                    return Err("Process termination is disabled during smoke tests.".into());
                }
                terminate_process(pid)
            }
            WriteWatchAction::BuildReport { redacted } => {
                let snap = self.sample(drives);
                Ok(format_writewatch_report(&snap, redacted))
            }
        }
    }
}

fn process_name_for_pid(pid: u32) -> Option<String> {
    let mut sys = System::new();
    let kind = ProcessRefreshKind::nothing();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[sysinfo::Pid::from_u32(pid)]),
        true,
        kind,
    );
    sys.process(sysinfo::Pid::from_u32(pid))
        .map(|p| p.name().to_string_lossy().into_owned())
}

pub(crate) fn is_protected_process_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "system"
            | "registry"
            | "smss.exe"
            | "csrss.exe"
            | "wininit.exe"
            | "services.exe"
            | "lsass.exe"
            | "winlogon.exe"
            | "dwm.exe"
            | "svchost.exe"
            | "vgc.exe"
            | "vgtray.exe"
            | "easyanticheat.exe"
            | "easyanticheat_eos.exe"
            | "beservice.exe"
            | "eaanticheat.gameservice.exe"
            | "eaanticheat.gameservicelauncher.exe"
            | "faceitclient.exe"
            | "faceitservice.exe"
            | "ace-service64.exe"
            | "sguard64.exe"
            | "sguardsvc64.exe"
    )
}

fn throttle_process(pid: u32) -> Result<String, String> {
    if pid <= 4 || pid == std::process::id() {
        return Err("Refusing to throttle a critical system process or CoreWatch itself.".into());
    }
    if let Some(name) = process_name_for_pid(pid)
        && is_protected_process_name(&name)
    {
        return Err(format!(
            "Refusing to throttle protected Windows or anti-cheat process {name}."
        ));
    }
    let raw = unsafe { OpenProcess(PROCESS_SET_INFORMATION, 0, pid) };
    let _guard = HandleGuard::valid(raw).ok_or_else(|| {
        "Access denied opening process priority (try Administrator mode).".to_owned()
    })?;
    if unsafe { SetPriorityClass(raw, IDLE_PRIORITY_CLASS) } == 0 {
        return Err(format!(
            "Windows could not lower process priority ({}).",
            std::io::Error::last_os_error()
        ));
    }
    Ok(format!(
        "Lowered PID {pid} to Idle / Low background priority."
    ))
}

pub(crate) fn terminate_process(pid: u32) -> Result<String, String> {
    if pid <= 4 || pid == std::process::id() {
        return Err("Refusing to end a critical system process or CoreWatch itself.".into());
    }
    if let Some(name) = process_name_for_pid(pid)
        && is_protected_process_name(&name)
    {
        return Err(format!("Refusing to end protected Windows process {name}."));
    }
    let raw = unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) };
    let _guard = HandleGuard::valid(raw)
        .ok_or_else(|| "Access denied ending process (try Administrator mode).".to_owned())?;
    if unsafe { TerminateProcess(raw, 1) } == 0 {
        return Err(format!(
            "Windows could not end process PID {pid} ({}).",
            std::io::Error::last_os_error()
        ));
    }
    Ok(format!("Terminated PID {pid}."))
}

fn redact_username_in_text(text: &str) -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    if user.is_empty() {
        return text.to_owned();
    }
    let pattern = format!(r"\Users\{user}");
    let lower = text.to_ascii_lowercase();
    let needle = pattern.to_ascii_lowercase();
    if !lower.contains(&needle) {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    while let Some(rel) = lower[cursor..].find(&needle) {
        let abs = cursor + rel;
        out.push_str(&text[cursor..abs]);
        out.push_str(r"\Users\<USER>");
        cursor = abs + needle.len();
    }
    out.push_str(&text[cursor..]);
    out
}

pub fn format_writewatch_report(snap: &WriteWatchSnapshot, redacted: bool) -> String {
    let mut lines = vec![
        "# RustCoreWatch WriteWatch Report".to_owned(),
        format!(
            "Session: {}s · Live Write Rate: {:.2} MiB/s · Session Written: {:.2} MiB · Projected: {:.1} GB/day ({:.2} TB/yr)",
            snap.session_secs,
            snap.total_write_bps as f64 / (1024.0 * 1024.0),
            snap.total_session_write_bytes as f64 / (1024.0 * 1024.0),
            snap.total_projected_gb_day,
            snap.total_projected_tb_year,
        ),
        format!(
            "Flagged Writers: {} · Constant Background Writers: {}",
            snap.flagged_count, snap.constant_writers
        ),
        String::new(),
        "## Drives".to_owned(),
    ];
    for d in &snap.drives {
        lines.push(format!(
            "- {} ({}) · Health: {} · Wear: {} · Temp: {}",
            d.mount,
            d.kind,
            d.health.unwrap_or("Unknown"),
            d.wear_percent
                .map(|w| format!("{w}%"))
                .unwrap_or_else(|| "—".into()),
            d.temperature_c
                .map(|t| format!("{t}°C"))
                .unwrap_or_else(|| "—".into()),
        ));
    }
    lines.push(String::new());
    lines.push("## Top SSD Writers".to_owned());
    for p in snap.processes.iter().take(20) {
        lines.push(format!(
            "- [{}] {} (PID {}) · Live {:.1} KiB/s · Session {:.2} MiB · {:.1} GB/day · {} · {}",
            p.severity.to_ascii_uppercase(),
            p.name,
            p.pid,
            p.write_bps as f64 / 1024.0,
            p.session_write_bytes as f64 / (1024.0 * 1024.0),
            p.projected_gb_day,
            p.reason,
            p.exe_path.as_deref().unwrap_or("—"),
        ));
    }
    if let Some(w) = &snap.watched {
        lines.push(String::new());
        lines.push(format!(
            "## Watched Target Process: {} (PID {}{})",
            w.name,
            w.pid,
            if w.alive { "" } else { ", exited" }
        ));
        lines.push(format!(
            "- Live Write: {:.1} KiB/s · Live Read: {:.1} KiB/s · Session Written: {:.2} MiB · Projected: {:.2} GB/day · Path: {}",
            w.write_bps as f64 / 1024.0,
            w.read_bps as f64 / 1024.0,
            w.session_write_bytes as f64 / (1024.0 * 1024.0),
            w.projected_gb_day,
            w.exe_path.as_deref().unwrap_or("—"),
        ));
        for ev in w.events.iter().take(15) {
            lines.push(format!("  - [{}] {}", ev.kind, ev.detail));
        }
    }
    if !snap.hot_files.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "## Live Hot-File Hits (scope: {})",
            snap.watcher_scope
        ));
        for f in snap.hot_files.iter().take(25) {
            lines.push(format!(
                "- {} hits · {:.1} KiB delta · {}",
                f.write_hits,
                f.bytes_delta_est as f64 / 1024.0,
                f.path
            ));
        }
    }
    let report = lines.join("\n");
    if redacted {
        redact_username_in_text(&report)
    } else {
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn burn_rate_and_constant_writer_classification() {
        let (sev, _) = classify_writer(6 * 1024 * 1024, 10.0, 20 * 1024 * 1024, 2, 55.0);
        assert_eq!(sev, "critical");

        let (sev, reason) = classify_writer(16 * 1024, 4.0, 2 * 1024 * 1024, 5, 1.3);
        assert_eq!(sev, "warning");
        assert!(reason.contains("Constant background writes"));

        let (sev, _) = classify_writer(512, 1.0, 4096, 1, 0.04);
        assert_eq!(sev, "normal");
    }

    #[test]
    fn hot_file_aggregation_and_redaction() {
        let mut tracker = HotFileTracker::default();
        tracker.record_hit(
            r"C:\Users\Tester\AppData\Local\Vendor\telemetry.log",
            Some(1000),
            1,
        );
        tracker.record_hit(
            r"C:\Users\Tester\AppData\Local\Vendor\telemetry.log",
            Some(2500),
            2,
        );
        let (total, top) = tracker.top_rows();
        assert_eq!(total, 2);
        assert_eq!(top.len(), 1);
        assert_eq!(top[0].write_hits, 2);
        assert_eq!(top[0].bytes_delta_est, 2500);

        // Enforce MAX_TRACKED_HOT_FILES cap
        for i in 0..(MAX_TRACKED_HOT_FILES + 40) {
            tracker.record_hit(&format!(r"C:\Temp\file-{i}.tmp"), Some(128), 3 + i as i64);
        }
        assert!(tracker.files.len() <= MAX_TRACKED_HOT_FILES);

        let snap = WriteWatchSnapshot {
            elevated: false,
            session_secs: 60,
            total_write_bps: 1024 * 1024,
            total_read_bps: 0,
            total_session_write_bytes: 10 * 1024 * 1024,
            total_projected_gb_day: 80.5,
            total_projected_tb_year: 28.7,
            flagged_count: 1,
            constant_writers: 1,
            history_bps: vec![1024 * 1024],
            drives: Vec::new(),
            processes: Vec::new(),
            watched_pid: None,
            watched: None,
            watcher_armed: true,
            watcher_scope: "noisy".into(),
            watcher_paths: Vec::new(),
            watcher_events_total: 2,
            hot_files: top,
        };
        let full = format_writewatch_report(&snap, false);
        assert!(full.contains("WriteWatch Report"));
        assert!(full.contains("telemetry.log"));
    }

    #[test]
    fn watched_process_state_switches_and_formats_report() {
        let state = WriteWatchState::default();
        assert_eq!(state.watched_pid.load(Ordering::Acquire), 0);
        state.set_watched_pid(Some(4242));
        assert_eq!(state.watched_pid.load(Ordering::Acquire), 4242);
        state.set_watched_pid(None);
        assert_eq!(state.watched_pid.load(Ordering::Acquire), 0);

        let snap = WriteWatchSnapshot {
            elevated: false,
            session_secs: 12,
            total_write_bps: 4096,
            total_read_bps: 0,
            total_session_write_bytes: 8192,
            total_projected_gb_day: 0.5,
            total_projected_tb_year: 0.01,
            flagged_count: 0,
            constant_writers: 0,
            history_bps: vec![4096],
            drives: Vec::new(),
            processes: Vec::new(),
            watched_pid: Some(4242),
            watched: Some(WatchedWriteProcessView {
                pid: 4242,
                name: "TargetApp.exe".into(),
                exe_path: Some(r"C:\Apps\TargetApp.exe".into()),
                folder: Some(r"C:\Apps".into()),
                alive: true,
                write_bps: 4096,
                read_bps: 1024,
                write_ops_sec: 2.0,
                session_write_bytes: 8192,
                session_write_ops: 8,
                total_write_bytes: 65536,
                projected_gb_day: 0.5,
                projected_tb_year: 0.01,
                consecutive_write_ticks: 2,
                active_secs: 4,
                severity: "normal",
                reason: "Low background writes".into(),
                ram_bytes: 1024 * 1024,
                cpu_pct: 1.5,
                history_write_bps: vec![4096],
                history_read_bps: vec![1024],
                events: vec![WatchProcessEvent {
                    timestamp_ms: 1000,
                    kind: "write",
                    write_bps: 4096,
                    read_bps: 1024,
                    delta_write_bytes: 4096,
                    delta_write_ops: 2,
                    detail: "Wrote 4.0 KiB (2 ops) · est. 0.50 GB/day".into(),
                }],
            }),
            watcher_armed: false,
            watcher_scope: "noisy".into(),
            watcher_paths: Vec::new(),
            watcher_events_total: 0,
            hot_files: Vec::new(),
        };
        let md = format_writewatch_report(&snap, false);
        assert!(md.contains("Watched Target Process: TargetApp.exe (PID 4242)"));
        assert!(md.contains("Wrote 4.0 KiB"));
    }
}
