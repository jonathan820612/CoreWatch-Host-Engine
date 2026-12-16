//! Per-App Network Traffic & Connection Monitor (Anti-Cheat-Safe, Zero Drivers, Zero Idle)
//!
//! - Administrator mode: runs a passive `Microsoft-Windows-Kernel-Network` ETW session
//!   (`{7dd42a49-5329-4832-8dfd-43d979153a88}`) recording per-PID incoming/outgoing bytes
//!   and connection lifecycle events with zero DLL injection and zero packet payload reads.
//! - Standard User fallback: enumerates active per-PID TCP/UDP endpoints via `tasks::sockets()`.
//! - Optional reversible per-app Windows Firewall block/unblock via native `INetFwPolicy2`.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    mem,
    net::{Ipv4Addr, Ipv6Addr},
    path::Path,
    ptr,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use windows::{
    Win32::{
        Foundation::{VARIANT_BOOL, VARIANT_TRUE},
        NetworkManagement::WindowsFirewall::{
            INetFwPolicy2, INetFwRule, NET_FW_ACTION_BLOCK, NET_FW_IP_PROTOCOL_ANY,
            NET_FW_PROFILE2_ALL, NET_FW_RULE_DIR_IN, NET_FW_RULE_DIR_OUT, NetFwPolicy2, NetFwRule,
        },
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
    },
    core::BSTR,
};
use windows_sys::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::Diagnostics::Etw::{
            CONTROLTRACE_HANDLE, CloseTrace, ControlTraceW, EVENT_CONTROL_CODE_ENABLE_PROVIDER,
            EVENT_RECORD, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW, EVENT_TRACE_PROPERTIES,
            EVENT_TRACE_REAL_TIME_MODE, EnableTraceEx2, OpenTraceW,
            PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_REAL_TIME, ProcessTrace,
            StartTraceW, TRACE_LEVEL_INFORMATION, WNODE_FLAG_TRACED_GUID,
        },
    },
    core::GUID,
};

const SESSION_NAME: &str = "RustCoreWatchNetTraffic";
const INVALID_PROCESSTRACE_HANDLE: u64 = u64::MAX;
const HISTORY_CAP: usize = 45;
const WATCH_EVENTS_CAP: usize = 120;
const ENDPOINTS_PER_PID_CAP: usize = 64;

// Microsoft-Windows-Kernel-Network ETW provider: {7dd42a49-5329-4832-8dfd-43d979153a88}
const KERNEL_NETWORK_GUID: GUID = GUID::from_u128(0x7dd42a49_5329_4832_8dfd_43d979153a88);

// Windows Kernel-Network event IDs
const EVT_TCP4_SEND: u16 = 10;
const EVT_TCP4_RECV: u16 = 11;
const EVT_TCP4_CONNECT: u16 = 12;
const EVT_TCP4_DISCONNECT: u16 = 13;
const EVT_TCP4_ACCEPT: u16 = 15;

const EVT_TCP6_SEND: u16 = 26;
const EVT_TCP6_RECV: u16 = 27;
const EVT_TCP6_CONNECT: u16 = 28;
const EVT_TCP6_DISCONNECT: u16 = 29;
const EVT_TCP6_ACCEPT: u16 = 31;

const EVT_UDP4_SEND: u16 = 42;
const EVT_UDP4_RECV: u16 = 43;

const EVT_UDP6_SEND: u16 = 58;
const EVT_UDP6_RECV: u16 = 59;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedNetEvent {
    pub pid: u32,
    pub bytes: u64,
    pub outbound: bool,
    pub protocol: &'static str,
    pub kind: &'static str, // "data" | "connect" | "disconnect"
    pub remote_ip: String,
    pub remote_port: u16,
    pub local_port: u16,
}

/// Parses `Microsoft-Windows-Kernel-Network` TCP/UDP IPv4/IPv6 binary ETW payloads.
pub fn parse_kernel_network_event(event_id: u16, data: &[u8]) -> Option<ParsedNetEvent> {
    enum Family {
        V4,
        V6,
    }
    let (family, protocol, outbound, kind) = match event_id {
        EVT_TCP4_SEND => (Family::V4, "TCP", true, "data"),
        EVT_TCP4_RECV => (Family::V4, "TCP", false, "data"),
        EVT_TCP4_CONNECT => (Family::V4, "TCP", true, "connect"),
        EVT_TCP4_DISCONNECT => (Family::V4, "TCP", true, "disconnect"),
        EVT_TCP4_ACCEPT => (Family::V4, "TCP", false, "connect"),

        EVT_TCP6_SEND => (Family::V6, "TCP", true, "data"),
        EVT_TCP6_RECV => (Family::V6, "TCP", false, "data"),
        EVT_TCP6_CONNECT => (Family::V6, "TCP", true, "connect"),
        EVT_TCP6_DISCONNECT => (Family::V6, "TCP", true, "disconnect"),
        EVT_TCP6_ACCEPT => (Family::V6, "TCP", false, "connect"),

        EVT_UDP4_SEND => (Family::V4, "UDP", true, "data"),
        EVT_UDP4_RECV => (Family::V4, "UDP", false, "data"),

        EVT_UDP6_SEND => (Family::V6, "UDP", true, "data"),
        EVT_UDP6_RECV => (Family::V6, "UDP", false, "data"),
        _ => return None,
    };

    match family {
        Family::V4 => {
            if data.len() < 20 {
                return None;
            }
            let pid = u32::from_le_bytes(data[0..4].try_into().ok()?);
            let size = u64::from(u32::from_le_bytes(data[4..8].try_into().ok()?));
            let daddr = Ipv4Addr::new(data[8], data[9], data[10], data[11]);
            let saddr = Ipv4Addr::new(data[12], data[13], data[14], data[15]);
            let dport = u16::from_be_bytes([data[16], data[17]]);
            let sport = u16::from_be_bytes([data[18], data[19]]);
            let (remote_ip, remote_port, local_port) = if outbound {
                (daddr.to_string(), dport, sport)
            } else {
                (saddr.to_string(), sport, dport)
            };
            Some(ParsedNetEvent {
                pid,
                bytes: if kind == "data" { size } else { 0 },
                outbound,
                protocol,
                kind,
                remote_ip,
                remote_port,
                local_port,
            })
        }
        Family::V6 => {
            if data.len() < 44 {
                return None;
            }
            let pid = u32::from_le_bytes(data[0..4].try_into().ok()?);
            let size = u64::from(u32::from_le_bytes(data[4..8].try_into().ok()?));
            let daddr = Ipv6Addr::from(<[u8; 16]>::try_from(&data[8..24]).ok()?);
            let saddr = Ipv6Addr::from(<[u8; 16]>::try_from(&data[24..40]).ok()?);
            let dport = u16::from_be_bytes([data[40], data[41]]);
            let sport = u16::from_be_bytes([data[42], data[43]]);
            let (remote_ip, remote_port, local_port) = if outbound {
                (daddr.to_string(), dport, sport)
            } else {
                (saddr.to_string(), sport, dport)
            };
            Some(ParsedNetEvent {
                pid,
                bytes: if kind == "data" { size } else { 0 },
                outbound,
                protocol,
                kind,
                remote_ip,
                remote_port,
                local_port,
            })
        }
    }
}

pub fn net_service_label(port: u16) -> &'static str {
    match port {
        3478..=3497 => "STUN/Voice",
        27015..=27050 => "Steam",
        3074 => "Xbox Live",
        _ => crate::network::port_service_hint(port),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EndpointRow {
    pub remote_ip: String,
    pub hostname: Option<String>,
    pub remote_port: u16,
    pub protocol: &'static str,
    pub service: &'static str,
    pub state: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub last_seen_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppTrafficRow {
    pub pid: u32,
    pub name: String,
    pub exe_path: Option<String>,
    pub signed: bool,
    pub publisher: Option<String>,
    pub is_os_file: bool,
    pub protected: bool,
    pub blocked: bool,
    pub is_new: bool,
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub active_conns: usize,
    pub top_remote: Option<String>,
    pub endpoints: Vec<EndpointRow>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchEvent {
    pub timestamp_ms: u64,
    pub direction: &'static str, // "in" | "out" | "conn" | "disc"
    pub protocol: &'static str,
    pub remote_ip: String,
    pub hostname: Option<String>,
    pub remote_port: u16,
    pub service: &'static str,
    pub bytes: u64,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchedProcessView {
    pub pid: u32,
    pub name: String,
    pub exe_path: Option<String>,
    pub signed: bool,
    pub publisher: Option<String>,
    pub is_os_file: bool,
    pub alive: bool,
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub history_rx_bps: Vec<f64>,
    pub history_tx_bps: Vec<f64>,
    pub endpoints: Vec<EndpointRow>,
    pub events: Vec<WatchEvent>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedAppRule {
    pub exe_path: String,
    pub app_name: String,
    pub rule_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetTrafficSnapshot {
    pub running: bool,
    pub elevated: bool,
    pub etw_active: bool,
    pub resolve_dns: bool,
    pub session_secs: u64,
    pub watched_pid: Option<u32>,
    pub total_rx_bps: f64,
    pub total_tx_bps: f64,
    pub total_rx_bytes: u64,
    pub total_tx_bytes: u64,
    pub history_rx_bps: Vec<f64>,
    pub history_tx_bps: Vec<f64>,
    pub apps: Vec<AppTrafficRow>,
    pub watched: Option<WatchedProcessView>,
    pub blocked_apps: Vec<BlockedAppRule>,
    pub note: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NetTrafficAction {
    Start,
    Stop,
    Reset,
    WatchPid { pid: Option<u32> },
    SetResolveDns { enabled: bool },
    BlockApp { exe_path: String, block: bool },
    RevealExe { path: String },
    EndProcess { pid: u32 },
    ExportReport { redacted: bool },
}

#[derive(Default)]
struct EndpointAccum {
    rx_bytes: u64,
    tx_bytes: u64,
    last_seen_ms: u64,
    state: String,
}

#[derive(Default)]
struct PidAccum {
    rx_bytes: u64,
    tx_bytes: u64,
    prev_rx: u64,
    prev_tx: u64,
    rx_bps: f64,
    tx_bps: f64,
    first_seen_at: Option<Instant>,
    endpoints: HashMap<(String, u16, &'static str), EndpointAccum>,
}

#[derive(Clone)]
struct ProcMeta {
    name: String,
    exe_path: Option<String>,
    signed: bool,
    publisher: Option<String>,
    is_os_file: bool,
}

#[derive(Default)]
struct TrafficInner {
    started_at: Option<Instant>,
    last_sample_at: Option<Instant>,
    per_pid: HashMap<u32, PidAccum>,
    history_rx_bps: VecDeque<f64>,
    history_tx_bps: VecDeque<f64>,
    watch_history_rx_bps: VecDeque<f64>,
    watch_history_tx_bps: VecDeque<f64>,
    watch_events: VecDeque<WatchEvent>,
    proc_cache: HashMap<u32, ProcMeta>,
    sig_cache: HashMap<String, (bool, Option<String>)>,
    dns_cache: HashMap<String, Option<String>>,
    dns_inflight: HashSet<String>,
    blocked_cache: Option<(Instant, Vec<BlockedAppRule>)>,
    etw_error: Option<String>,
}

// =========================================================================
// GLOBAL ETW HOOK TARGET (Single passive trace session "RustCoreWatchNetTraffic")
// =========================================================================

static ETW_ACTIVE: AtomicBool = AtomicBool::new(false);
static ETW_RUNNING: AtomicBool = AtomicBool::new(false);
static ETW_SELF_PID: AtomicU32 = AtomicU32::new(0);
static ETW_GENERATION: AtomicU64 = AtomicU64::new(0);
static ETW_SINK: OnceLock<Mutex<Option<Arc<Mutex<TrafficInner>>>>> = OnceLock::new();
static ETW_WATCH_PID: AtomicU32 = AtomicU32::new(0);
static ETW_SESSION_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn etw_sink_slot() -> &'static Mutex<Option<Arc<Mutex<TrafficInner>>>> {
    ETW_SINK.get_or_init(|| Mutex::new(None))
}

fn etw_session_lock() -> &'static Mutex<()> {
    ETW_SESSION_LOCK.get_or_init(|| Mutex::new(()))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn build_trace_properties() -> (Vec<u8>, Vec<u16>) {
    let wide_name = crate::native::wide(SESSION_NAME);
    let props_size = mem::size_of::<EVENT_TRACE_PROPERTIES>();
    let name_bytes = wide_name.len() * mem::size_of::<u16>();
    let total_size = props_size + name_bytes + 64;
    let mut buf = vec![0u8; total_size];
    unsafe {
        let props = buf.as_mut_ptr().cast::<EVENT_TRACE_PROPERTIES>();
        (*props).Wnode.BufferSize = total_size as u32;
        (*props).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        (*props).Wnode.ClientContext = 1;
        (*props).BufferSize = 64;
        (*props).MinimumBuffers = 2;
        (*props).MaximumBuffers = 8;
        (*props).LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        (*props).FlushTimer = 1;
        (*props).LoggerNameOffset = props_size as u32;
    }
    (buf, wide_name)
}

fn stop_etw_session_locked() {
    let (mut buf, wide_name) = build_trace_properties();
    unsafe {
        let _ = ControlTraceW(
            CONTROLTRACE_HANDLE { Value: 0 },
            wide_name.as_ptr(),
            buf.as_mut_ptr().cast::<EVENT_TRACE_PROPERTIES>(),
            EVENT_TRACE_CONTROL_STOP,
        );
    }
    ETW_ACTIVE.store(false, Ordering::Release);
}

fn guid_eq(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

unsafe extern "system" fn net_etw_callback(record: *mut EVENT_RECORD) {
    if record.is_null() || !ETW_RUNNING.load(Ordering::Relaxed) {
        return;
    }
    let rec = unsafe { &*record };
    if !guid_eq(&rec.EventHeader.ProviderId, &KERNEL_NETWORK_GUID)
        || rec.UserData.is_null()
        || rec.UserDataLength == 0
    {
        return;
    }
    let slice = unsafe {
        std::slice::from_raw_parts(rec.UserData.cast::<u8>(), usize::from(rec.UserDataLength))
    };
    let Some(mut ev) = parse_kernel_network_event(rec.EventHeader.EventDescriptor.Id, slice) else {
        return;
    };
    if ev.pid == 0 && rec.EventHeader.ProcessId != 0 && rec.EventHeader.ProcessId != u32::MAX {
        ev.pid = rec.EventHeader.ProcessId;
    }
    if ev.pid == 0 || ev.pid == ETW_SELF_PID.load(Ordering::Relaxed) {
        return;
    }
    let Ok(slot) = etw_sink_slot().try_lock() else {
        return;
    };
    let Some(inner_arc) = slot.as_ref().cloned() else {
        return;
    };
    drop(slot);

    let Ok(mut inner) = inner_arc.try_lock() else {
        return;
    };
    let ts_ms = now_ms();
    let acc = inner.per_pid.entry(ev.pid).or_default();
    if acc.first_seen_at.is_none() {
        acc.first_seen_at = Some(Instant::now());
    }
    if ev.outbound {
        acc.tx_bytes = acc.tx_bytes.saturating_add(ev.bytes);
    } else {
        acc.rx_bytes = acc.rx_bytes.saturating_add(ev.bytes);
    }

    if !ev.remote_ip.is_empty() && ev.remote_port > 0 {
        let ep_key = (ev.remote_ip.clone(), ev.remote_port, ev.protocol);
        if acc.endpoints.contains_key(&ep_key) || acc.endpoints.len() < ENDPOINTS_PER_PID_CAP {
            let ep = acc.endpoints.entry(ep_key).or_default();
            if ev.outbound {
                ep.tx_bytes = ep.tx_bytes.saturating_add(ev.bytes);
            } else {
                ep.rx_bytes = ep.rx_bytes.saturating_add(ev.bytes);
            }
            ep.last_seen_ms = ts_ms;
            ep.state = match ev.kind {
                "disconnect" => "Closed".into(),
                "connect" => "Established".into(),
                _ if ep.state.is_empty() => "Active".into(),
                _ => ep.state.clone(),
            };
        }
    }

    let watched = ETW_WATCH_PID.load(Ordering::Relaxed);
    if watched != 0 && watched == ev.pid {
        let record_event = ev.kind == "connect"
            || ev.kind == "disconnect"
            || ev.bytes >= 512
            || inner.watch_events.is_empty();
        if record_event {
            let direction = match ev.kind {
                "connect" => "conn",
                "disconnect" => "disc",
                _ if ev.outbound => "out",
                _ => "in",
            };
            let detail = match ev.kind {
                "connect" => format!("Connected {}:{}", ev.remote_ip, ev.remote_port),
                "disconnect" => format!("Disconnected {}:{}", ev.remote_ip, ev.remote_port),
                _ => format!(
                    "{} {} B {} {}:{}",
                    if ev.outbound { "Sent" } else { "Received" },
                    ev.bytes,
                    if ev.outbound { "to" } else { "from" },
                    ev.remote_ip,
                    ev.remote_port
                ),
            };
            while inner.watch_events.len() >= WATCH_EVENTS_CAP {
                inner.watch_events.pop_back();
            }
            inner.watch_events.push_front(WatchEvent {
                timestamp_ms: ts_ms,
                direction,
                protocol: ev.protocol,
                remote_ip: ev.remote_ip,
                hostname: None,
                remote_port: ev.remote_port,
                service: net_service_label(ev.remote_port),
                bytes: ev.bytes,
                detail,
            });
        }
    }
}

fn try_start_net_etw(sink: Arc<Mutex<TrafficInner>>) -> Result<(), String> {
    ETW_SELF_PID.store(std::process::id(), Ordering::Relaxed);
    {
        let mut slot = etw_sink_slot().lock().unwrap_or_else(|e| e.into_inner());
        *slot = Some(sink.clone());
    }

    let _guard = etw_session_lock().lock().unwrap_or_else(|e| e.into_inner());
    let generation = ETW_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    stop_etw_session_locked();

    let (mut buf, wide_name) = build_trace_properties();
    let mut session = CONTROLTRACE_HANDLE { Value: 0 };
    let start_rc = unsafe {
        StartTraceW(
            &mut session,
            wide_name.as_ptr(),
            buf.as_mut_ptr().cast::<EVENT_TRACE_PROPERTIES>(),
        )
    };
    if start_rc != ERROR_SUCCESS {
        return Err(if start_rc == 5 {
            "Live per-app byte tracking requires Administrator mode (showing open TCP/UDP endpoints)."
                .into()
        } else {
            format!("Could not start Kernel-Network ETW session (Win32 error {start_rc}).")
        });
    }

    // KERNEL_NETWORK_KEYWORD_IPV4 (0x10) | KERNEL_NETWORK_KEYWORD_IPV6 (0x20)
    let enable_rc = unsafe {
        EnableTraceEx2(
            session,
            &KERNEL_NETWORK_GUID,
            EVENT_CONTROL_CODE_ENABLE_PROVIDER,
            TRACE_LEVEL_INFORMATION as u8,
            0x30,
            0,
            0,
            ptr::null(),
        )
    };
    if enable_rc != ERROR_SUCCESS {
        stop_etw_session_locked();
        return Err(format!(
            "Could not enable Kernel-Network ETW provider (Win32 error {enable_rc})."
        ));
    }

    ETW_ACTIVE.store(true, Ordering::Release);
    let thread_sink = sink;
    let _ = thread::Builder::new()
        .name("corewatch-net-etw".into())
        .spawn(move || {
            let mut name_copy = crate::native::wide(SESSION_NAME);
            let mut logfile: EVENT_TRACE_LOGFILEW = unsafe { mem::zeroed() };
            logfile.LoggerName = name_copy.as_mut_ptr();
            logfile.Anonymous1.ProcessTraceMode =
                PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            logfile.Anonymous2.EventRecordCallback = Some(net_etw_callback);
            let handle = unsafe { OpenTraceW(&mut logfile) };
            if handle.Value != INVALID_PROCESSTRACE_HANDLE {
                let mut handles = [handle];
                unsafe {
                    let _ = ProcessTrace(handles.as_mut_ptr(), 1, ptr::null(), ptr::null());
                    let _ = CloseTrace(handle);
                }
            } else if ETW_GENERATION.load(Ordering::Acquire) == generation
                && let Ok(mut guard) = thread_sink.lock()
            {
                guard.etw_error =
                    Some("Could not open Kernel-Network ETW real-time trace handle.".into());
            }
            if ETW_GENERATION.load(Ordering::Acquire) == generation {
                ETW_ACTIVE.store(false, Ordering::Release);
            }
        });
    Ok(())
}

// =========================================================================
// REVERSIBLE PER-APP WINDOWS FIREWALL BLOCK / UNBLOCK (INetFwPolicy2)
// =========================================================================

pub fn is_protected_firewall_target(exe_path: &str) -> Result<(), String> {
    let trimmed = exe_path.trim();
    if trimmed.is_empty() {
        return Err("Executable path is empty.".into());
    }
    let file_name = Path::new(trimmed)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if file_name.is_empty() {
        return Err("Invalid executable filename.".into());
    }
    if crate::write_watch::is_protected_process_name(&file_name)
        || matches!(
            file_name.as_str(),
            "explorer.exe"
                | "spoolsv.exe"
                | "taskhostw.exe"
                | "sihost.exe"
                | "runtimebroker.exe"
                | "searchhost.exe"
                | "smartscreen.exe"
                | "msmpeng.exe"
                | "nissrv.exe"
                | "securityhealthservice.exe"
                | "dns.exe"
                | "rustcorewatch.exe"
                | "corewatch.sensors.exe"
        )
    {
        return Err(format!(
            "Refusing to firewall-block protected Windows, security, anti-cheat, or CoreWatch executable '{file_name}'."
        ));
    }
    Ok(())
}

pub fn firewall_rule_names_for_exe(exe_path: &str) -> (String, String, String) {
    let norm = exe_path.trim().replace('/', "\\").to_ascii_lowercase();
    let app_name = Path::new(&norm)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("app.exe")
        .to_owned();
    let mut hasher = Sha256::new();
    hasher.update(norm.as_bytes());
    let digest = hasher.finalize();
    let short_hash = format!("{:02x}{:02x}{:02x}", digest[0], digest[1], digest[2]);
    let out_name = format!("CoreWatch Block Outbound — {app_name} [{short_hash}]");
    let in_name = format!("CoreWatch Block Inbound — {app_name} [{short_hash}]");
    (app_name, out_name, in_name)
}

struct ComGuard(bool);

impl ComGuard {
    fn enter() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self(hr.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

static TRACKED_BLOCKED_EXES: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn tracked_blocked_slot() -> &'static Mutex<HashSet<String>> {
    TRACKED_BLOCKED_EXES.get_or_init(|| Mutex::new(HashSet::new()))
}

pub fn set_app_firewall_block(exe_path: &str, block: bool) -> Result<String, String> {
    crate::system_controls::require_admin()?;
    is_protected_firewall_target(exe_path)?;
    if block && !Path::new(exe_path.trim()).is_file() {
        return Err(format!(
            "Executable does not exist on disk: {}",
            exe_path.trim()
        ));
    }
    let _com = ComGuard::enter();
    let policy: INetFwPolicy2 = unsafe {
        CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("Could not open Windows Firewall policy: {e}"))?
    };
    let rules = unsafe {
        policy
            .Rules()
            .map_err(|e| format!("Could not enumerate Windows Firewall rules: {e}"))?
    };
    let (app_name, out_name, in_name) = firewall_rule_names_for_exe(exe_path);
    let b_out = BSTR::from(&out_name);
    let b_in = BSTR::from(&in_name);

    // Always clean existing rules with these names first so toggling is idempotent
    unsafe {
        let _ = rules.Remove(&b_out);
        let _ = rules.Remove(&b_in);
    }
    let clean_exe = exe_path.trim().replace('/', "\\");
    if !block {
        if let Ok(mut set) = tracked_blocked_slot().lock() {
            set.retain(|p| !p.eq_ignore_ascii_case(&clean_exe));
        }
        return Ok(format!(
            "Removed CoreWatch Windows Firewall block rules for {app_name}."
        ));
    }

    for (rule_name, dir) in [(&b_out, NET_FW_RULE_DIR_OUT), (&b_in, NET_FW_RULE_DIR_IN)] {
        let rule: INetFwRule = unsafe {
            CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("Could not create Windows Firewall rule object: {e}"))?
        };
        unsafe {
            rule.SetName(rule_name).map_err(|e| e.to_string())?;
            rule.SetDescription(&BSTR::from(
                "Created by RustCoreWatch App Traffic Monitor (safe to remove anytime).",
            ))
            .map_err(|e| e.to_string())?;
            rule.SetApplicationName(&BSTR::from(&clean_exe))
                .map_err(|e| e.to_string())?;
            rule.SetProtocol(NET_FW_IP_PROTOCOL_ANY.0)
                .map_err(|e| e.to_string())?;
            rule.SetDirection(dir).map_err(|e| e.to_string())?;
            rule.SetAction(NET_FW_ACTION_BLOCK)
                .map_err(|e| e.to_string())?;
            rule.SetProfiles(NET_FW_PROFILE2_ALL.0)
                .map_err(|e| e.to_string())?;
            let enabled: VARIANT_BOOL = VARIANT_TRUE;
            rule.SetEnabled(enabled).map_err(|e| e.to_string())?;
            rules
                .Add(&rule)
                .map_err(|e| format!("Firewall Add failed: {e}"))?;
        }
    }
    if let Ok(mut set) = tracked_blocked_slot().lock() {
        set.insert(clean_exe.clone());
    }

    Ok(format!(
        "Blocked Outbound & Inbound network access for {clean_exe} via Windows Firewall."
    ))
}

pub fn list_corewatch_firewall_blocks(candidates: &[String]) -> Vec<BlockedAppRule> {
    let mut paths: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for p in candidates {
        let clean = p.trim().replace('/', "\\");
        if clean.is_empty() {
            continue;
        }
        let key = clean.to_ascii_lowercase();
        if seen.insert(key) {
            paths.push(clean);
        }
    }
    if let Ok(tracked) = tracked_blocked_slot().lock() {
        for p in tracked.iter() {
            let clean = p.trim().replace('/', "\\");
            if clean.is_empty() {
                continue;
            }
            let key = clean.to_ascii_lowercase();
            if seen.insert(key) {
                paths.push(clean);
            }
        }
    }
    if paths.is_empty() {
        return Vec::new();
    }

    let _com = ComGuard::enter();
    let Ok(policy): windows::core::Result<INetFwPolicy2> =
        (unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER) })
    else {
        return Vec::new();
    };
    let Ok(rules) = (unsafe { policy.Rules() }) else {
        return Vec::new();
    };

    let mut out: Vec<BlockedAppRule> = Vec::new();
    for exe_path in paths {
        let (app_name, out_name, in_name) = firewall_rule_names_for_exe(&exe_path);
        let mut rule_names = Vec::new();
        if unsafe { rules.Item(&BSTR::from(&out_name)) }.is_ok() {
            rule_names.push(out_name);
        }
        if unsafe { rules.Item(&BSTR::from(&in_name)) }.is_ok() {
            rule_names.push(in_name);
        }
        if !rule_names.is_empty() {
            out.push(BlockedAppRule {
                exe_path,
                app_name,
                rule_names,
            });
        }
    }
    out.sort_by(|a, b| a.app_name.cmp(&b.app_name));
    out
}

// =========================================================================
// MONITOR STATE & PUBLIC API
// =========================================================================

pub struct NetTrafficMonitor {
    running: AtomicBool,
    resolve_dns: AtomicBool,
    watched_pid: AtomicU32,
    proc_sys: Mutex<System>,
    inner: Arc<Mutex<TrafficInner>>,
}

impl Default for NetTrafficMonitor {
    fn default() -> Self {
        Self {
            running: AtomicBool::new(false),
            resolve_dns: AtomicBool::new(false),
            watched_pid: AtomicU32::new(0),
            proc_sys: Mutex::new(System::new()),
            inner: Arc::new(Mutex::new(TrafficInner::default())),
        }
    }
}

impl NetTrafficMonitor {
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    pub fn start(&self) -> Result<(), String> {
        if self.running.load(Ordering::Acquire) {
            return Ok(());
        }
        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if guard.started_at.is_none() {
                guard.started_at = Some(Instant::now());
            }
            guard.etw_error = None;
        }
        ETW_RUNNING.store(true, Ordering::Release);
        self.running.store(true, Ordering::Release);

        if let Err(err) = try_start_net_etw(self.inner.clone()) {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.etw_error = Some(err);
        }
        Ok(())
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::Release);
        ETW_RUNNING.store(false, Ordering::Release);
        ETW_GENERATION.fetch_add(1, Ordering::AcqRel);
        let _guard = etw_session_lock().lock().unwrap_or_else(|e| e.into_inner());
        stop_etw_session_locked();
        if let Ok(mut slot) = etw_sink_slot().lock() {
            *slot = None;
        }
    }

    pub fn reset(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.per_pid.clear();
        guard.history_rx_bps.clear();
        guard.history_tx_bps.clear();
        guard.watch_history_rx_bps.clear();
        guard.watch_history_tx_bps.clear();
        guard.watch_events.clear();
        guard.started_at = self.running.load(Ordering::Acquire).then(Instant::now);
        guard.last_sample_at = None;
    }

    pub fn set_watched_pid(&self, pid: Option<u32>) {
        let next = pid.unwrap_or(0);
        let prev = self.watched_pid.swap(next, Ordering::AcqRel);
        ETW_WATCH_PID.store(next, Ordering::Release);
        if prev != next {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.watch_history_rx_bps.clear();
            guard.watch_history_tx_bps.clear();
            guard.watch_events.clear();
        }
    }

    pub fn set_resolve_dns(&self, enabled: bool) {
        self.resolve_dns.store(enabled, Ordering::Release);
    }

    pub fn invalidate_firewall_cache(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.blocked_cache = None;
    }

    fn enqueue_reverse_dns_if_needed(&self, ips: Vec<String>) {
        if !self.resolve_dns.load(Ordering::Acquire) || ips.is_empty() {
            return;
        }
        let mut to_lookup = Vec::new();
        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            for ip in ips {
                if guard.dns_cache.contains_key(&ip) || guard.dns_inflight.contains(&ip) {
                    continue;
                }
                if let Ok(v4) = ip.parse::<Ipv4Addr>() {
                    if v4.is_loopback() || v4.is_unspecified() || v4.is_multicast() {
                        continue;
                    }
                    guard.dns_inflight.insert(ip.clone());
                    to_lookup.push((ip, v4));
                    if to_lookup.len() >= 8 {
                        break;
                    }
                }
            }
        }
        if to_lookup.is_empty() {
            return;
        }
        let inner = self.inner.clone();
        let _ = thread::Builder::new()
            .name("corewatch-net-rdns".into())
            .spawn(move || {
                for (ip_str, v4) in to_lookup {
                    let host = crate::network::reverse_dns_ipv4(v4);
                    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                    guard.dns_inflight.remove(&ip_str);
                    if guard.dns_cache.len() >= 256 {
                        guard.dns_cache.clear();
                    }
                    guard.dns_cache.insert(ip_str, host);
                }
            });
    }

    pub fn sample(&self) -> NetTrafficSnapshot {
        let elevated = crate::native::elevated();
        let running = self.running.load(Ordering::Acquire);
        let etw_active = running && ETW_ACTIVE.load(Ordering::Acquire);
        let resolve_dns = self.resolve_dns.load(Ordering::Acquire);
        let watched_pid_raw = self.watched_pid.load(Ordering::Acquire);
        let watched_pid = (watched_pid_raw != 0).then_some(watched_pid_raw);

        // Snapshot process names/paths cleanly outside inner mutex using persistent System
        let live_procs: HashMap<u32, (String, Option<String>)> = {
            let mut sys = self.proc_sys.lock().unwrap_or_else(|e| e.into_inner());
            sys.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
            );
            let mut map = HashMap::new();
            for (pid, proc_info) in sys.processes() {
                let pid_u = pid.as_u32();
                if pid_u == 0 || pid_u == std::process::id() {
                    continue;
                }
                let name = proc_info.name().to_string_lossy().into_owned();
                let exe = proc_info
                    .exe()
                    .map(|p| p.to_string_lossy().into_owned())
                    .filter(|s| !s.is_empty());
                map.insert(pid_u, (name, exe));
            }
            map
        };

        // Snapshot live sockets via shared tasks::sockets() helper
        let (all_sockets, _sock_errs) = crate::tasks::sockets();
        let mut conns_by_pid: HashMap<u32, Vec<crate::tasks::Socket>> = HashMap::new();
        for sock in all_sockets {
            if sock.pid != 0 && sock.pid != std::process::id() {
                conns_by_pid.entry(sock.pid).or_default().push(sock);
            }
        }

        // Inspect Authenticode signatures cleanly only for uncached or updated entries
        let paths_to_verify: Vec<(u32, String, Option<String>)> = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            live_procs
                .iter()
                .filter(|(pid, (name, exe))| {
                    guard
                        .proc_cache
                        .get(pid)
                        .is_none_or(|m| m.name != *name || (m.exe_path.is_none() && exe.is_some()))
                })
                .map(|(pid, (name, exe))| (*pid, name.clone(), exe.clone()))
                .collect()
        };
        let mut new_meta: Vec<(u32, ProcMeta)> = Vec::with_capacity(paths_to_verify.len());
        let mut local_sig_cache: HashMap<String, (bool, Option<String>)> = HashMap::new();
        {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            local_sig_cache.clone_from(&guard.sig_cache);
        }
        for (pid, name, exe) in paths_to_verify {
            let is_os_file = exe
                .as_deref()
                .is_some_and(|p| p.to_ascii_lowercase().contains(r"\windows\"));
            let (signed, publisher) = if let Some(ref p) = exe {
                if let Some(cached) = local_sig_cache.get(p) {
                    cached.clone()
                } else {
                    let res = crate::publisher::inspect_exe_signature(Path::new(p));
                    local_sig_cache.insert(p.clone(), res.clone());
                    res
                }
            } else {
                (false, None)
            };
            new_meta.push((
                pid,
                ProcMeta {
                    name,
                    exe_path: exe,
                    signed,
                    publisher,
                    is_os_file,
                },
            ));
        }

        // Refresh blocked apps cache every 5s cleanly outside inner lock
        let (need_fw, mut candidate_exes) = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let need = guard
                .blocked_cache
                .as_ref()
                .is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(5));
            let mut exes: Vec<String> = Vec::new();
            if need {
                if let Some((_, prev)) = guard.blocked_cache.as_ref() {
                    exes.extend(prev.iter().map(|b| b.exe_path.clone()));
                }
                for (_, exe_opt) in live_procs.values() {
                    if let Some(p) = exe_opt {
                        exes.push(p.clone());
                    }
                }
            }
            (need, exes)
        };
        if !candidate_exes.is_empty() {
            candidate_exes.sort_unstable();
            candidate_exes.dedup();
        }
        let fresh_blocks = need_fw.then(|| list_corewatch_firewall_blocks(&candidate_exes));

        let ts_ms = now_ms();
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        for (k, v) in local_sig_cache {
            guard.sig_cache.insert(k, v);
        }
        for (pid, meta) in new_meta {
            guard.proc_cache.insert(pid, meta);
        }
        guard
            .proc_cache
            .retain(|pid, _| live_procs.contains_key(pid));
        if let Some(blocks) = fresh_blocks {
            guard.blocked_cache = Some((Instant::now(), blocks));
        }
        let blocked_apps = guard
            .blocked_cache
            .as_ref()
            .map(|(_, b)| b.clone())
            .unwrap_or_default();
        let blocked_set: HashSet<String> = blocked_apps
            .iter()
            .map(|b| b.exe_path.trim().replace('/', "\\").to_ascii_lowercase())
            .collect();

        // Merge open remote socket endpoints so Standard User mode & idle connections still appear
        for (pid, socks) in &conns_by_pid {
            let acc = guard.per_pid.entry(*pid).or_default();
            if acc.first_seen_at.is_none() {
                acc.first_seen_at = Some(Instant::now());
            }
            for s in socks {
                if let Some(ref remote_str) = s.remote
                    && let Some((rip, rport_str)) = remote_str.rsplit_once(':')
                    && let Ok(rport) = rport_str.parse::<u16>()
                {
                    let clean_ip = rip.trim_matches(|c| c == '[' || c == ']').to_owned();
                    let ep_key = (clean_ip, rport, s.protocol);
                    if acc.endpoints.contains_key(&ep_key)
                        || acc.endpoints.len() < ENDPOINTS_PER_PID_CAP
                    {
                        let ep = acc.endpoints.entry(ep_key).or_default();
                        ep.state = s.state.to_owned();
                        if ep.last_seen_ms == 0 {
                            ep.last_seen_ms = ts_ms;
                        }
                    }
                }
            }
        }

        let dt_secs = guard
            .last_sample_at
            .map(|t| t.elapsed().as_secs_f64().max(0.25))
            .unwrap_or(1.0);
        guard.last_sample_at = Some(Instant::now());

        let mut total_rx_bps = 0.0f64;
        let mut total_tx_bps = 0.0f64;
        let mut total_rx_bytes = 0u64;
        let mut total_tx_bytes = 0u64;
        let mut rdns_candidates = Vec::new();
        let mut apps = Vec::new();

        let TrafficInner {
            ref started_at,
            ref mut per_pid,
            ref mut history_rx_bps,
            ref mut history_tx_bps,
            ref mut watch_history_rx_bps,
            ref mut watch_history_tx_bps,
            ref watch_events,
            ref proc_cache,
            ref dns_cache,
            ref etw_error,
            ..
        } = *guard;

        for (&pid, acc) in per_pid.iter_mut() {
            let d_rx = acc.rx_bytes.saturating_sub(acc.prev_rx);
            let d_tx = acc.tx_bytes.saturating_sub(acc.prev_tx);
            acc.prev_rx = acc.rx_bytes;
            acc.prev_tx = acc.tx_bytes;
            acc.rx_bps = (d_rx as f64) / dt_secs;
            acc.tx_bps = (d_tx as f64) / dt_secs;

            total_rx_bps += acc.rx_bps;
            total_tx_bps += acc.tx_bps;
            total_rx_bytes = total_rx_bytes.saturating_add(acc.rx_bytes);
            total_tx_bytes = total_tx_bytes.saturating_add(acc.tx_bytes);

            let socks = conns_by_pid.get(&pid);
            let active_conns = socks
                .map(|list| list.iter().filter(|s| s.remote.is_some()).count())
                .unwrap_or(0);
            let is_live = live_procs.contains_key(&pid);
            let has_traffic = acc.rx_bytes > 0 || acc.tx_bytes > 0 || active_conns > 0;
            if !has_traffic || (!is_live && acc.rx_bytes == 0 && acc.tx_bytes == 0) {
                continue;
            }

            let meta = proc_cache.get(&pid).cloned().unwrap_or_else(|| ProcMeta {
                name: format!("PID {pid}"),
                exe_path: None,
                signed: false,
                publisher: None,
                is_os_file: false,
            });
            let protected = meta
                .exe_path
                .as_deref()
                .is_none_or(|p| is_protected_firewall_target(p).is_err())
                || crate::write_watch::is_protected_process_name(&meta.name);
            let blocked = meta.exe_path.as_deref().is_some_and(|p| {
                blocked_set.contains(&p.trim().replace('/', "\\").to_ascii_lowercase())
            });
            let is_new = acc
                .first_seen_at
                .is_some_and(|t| t.elapsed() <= Duration::from_secs(20));

            let mut endpoints: Vec<EndpointRow> = acc
                .endpoints
                .iter()
                .map(|((ip, port, proto), ep)| {
                    let hostname = if resolve_dns {
                        let cached = dns_cache.get(ip).cloned().flatten();
                        if cached.is_none() && !dns_cache.contains_key(ip) {
                            rdns_candidates.push(ip.clone());
                        }
                        cached
                    } else {
                        None
                    };
                    EndpointRow {
                        remote_ip: ip.clone(),
                        hostname,
                        remote_port: *port,
                        protocol: proto,
                        service: net_service_label(*port),
                        state: ep.state.clone(),
                        rx_bytes: ep.rx_bytes,
                        tx_bytes: ep.tx_bytes,
                        last_seen_ms: ep.last_seen_ms,
                    }
                })
                .collect();
            endpoints.sort_unstable_by(|a, b| {
                (b.rx_bytes + b.tx_bytes)
                    .cmp(&(a.rx_bytes + a.tx_bytes))
                    .then_with(|| a.remote_port.cmp(&b.remote_port))
            });
            let top_remote = endpoints.first().map(|e| {
                let host = e.hostname.as_deref().unwrap_or(&e.remote_ip);
                format!("{host}:{}", e.remote_port)
            });

            apps.push(AppTrafficRow {
                pid,
                name: meta.name,
                exe_path: meta.exe_path,
                signed: meta.signed,
                publisher: meta.publisher,
                is_os_file: meta.is_os_file,
                protected,
                blocked,
                is_new,
                rx_bps: acc.rx_bps,
                tx_bps: acc.tx_bps,
                rx_bytes: acc.rx_bytes,
                tx_bytes: acc.tx_bytes,
                active_conns,
                top_remote,
                endpoints,
            });
        }

        // Also surface blocked apps that aren't currently running when idle
        apps.sort_unstable_by(|a, b| {
            (b.rx_bps + b.tx_bps)
                .total_cmp(&(a.rx_bps + a.tx_bps))
                .then_with(|| (b.rx_bytes + b.tx_bytes).cmp(&(a.rx_bytes + a.tx_bytes)))
                .then_with(|| b.active_conns.cmp(&a.active_conns))
                .then_with(|| a.name.cmp(&b.name))
        });

        history_rx_bps.push_back(total_rx_bps);
        history_tx_bps.push_back(total_tx_bps);
        while history_rx_bps.len() > HISTORY_CAP {
            history_rx_bps.pop_front();
        }
        while history_tx_bps.len() > HISTORY_CAP {
            history_tx_bps.pop_front();
        }

        let watched = watched_pid.map(|wpid| {
            let row = apps.iter().find(|a| a.pid == wpid);
            let meta = proc_cache.get(&wpid);
            let rx_bps = row.map_or(0.0, |r| r.rx_bps);
            let tx_bps = row.map_or(0.0, |r| r.tx_bps);
            watch_history_rx_bps.push_back(rx_bps);
            watch_history_tx_bps.push_back(tx_bps);
            while watch_history_rx_bps.len() > HISTORY_CAP {
                watch_history_rx_bps.pop_front();
            }
            while watch_history_tx_bps.len() > HISTORY_CAP {
                watch_history_tx_bps.pop_front();
            }
            let events: Vec<WatchEvent> = watch_events
                .iter()
                .cloned()
                .map(|mut ev| {
                    if resolve_dns {
                        ev.hostname = dns_cache.get(&ev.remote_ip).cloned().flatten();
                    }
                    ev
                })
                .collect();
            WatchedProcessView {
                pid: wpid,
                name: row
                    .map(|r| r.name.clone())
                    .or_else(|| meta.map(|m| m.name.clone()))
                    .unwrap_or_else(|| format!("PID {wpid}")),
                exe_path: row
                    .and_then(|r| r.exe_path.clone())
                    .or_else(|| meta.and_then(|m| m.exe_path.clone())),
                signed: row.map_or(meta.is_some_and(|m| m.signed), |r| r.signed),
                publisher: row
                    .and_then(|r| r.publisher.clone())
                    .or_else(|| meta.and_then(|m| m.publisher.clone())),
                is_os_file: row.map_or(meta.is_some_and(|m| m.is_os_file), |r| r.is_os_file),
                alive: live_procs.contains_key(&wpid),
                rx_bps,
                tx_bps,
                rx_bytes: row.map_or(0, |r| r.rx_bytes),
                tx_bytes: row.map_or(0, |r| r.tx_bytes),
                history_rx_bps: watch_history_rx_bps.iter().copied().collect(),
                history_tx_bps: watch_history_tx_bps.iter().copied().collect(),
                endpoints: row.map(|r| r.endpoints.clone()).unwrap_or_default(),
                events,
            }
        });

        let note = if !running {
            if elevated {
                "Monitor stopped (zero idle overhead). Administrator mode active — click Start Monitor to capture live per-app RX/TX bytes & connection events.".into()
            } else {
                "Monitor stopped (zero idle overhead). Standard User mode — click Start Monitor for live endpoints, or relaunch as Administrator for per-app RX/TX bytes and Firewall blocking.".into()
            }
        } else if etw_active {
            "Live ETW Kernel-Network byte accounting active (passive, zero packet payload reads)."
                .into()
        } else if let Some(err) = etw_error.as_ref() {
            err.clone()
        } else if elevated {
            "Administrator mode active; Kernel-Network ETW session is idle or restarting (showing live TCP/UDP endpoints).".into()
        } else {
            "Standard User mode: live TCP/UDP endpoints shown; run as Administrator for per-app RX/TX byte counters and Firewall blocking.".into()
        };

        let snap = NetTrafficSnapshot {
            running,
            elevated,
            etw_active,
            resolve_dns,
            session_secs: started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0),
            watched_pid,
            total_rx_bps,
            total_tx_bps,
            total_rx_bytes,
            total_tx_bytes,
            history_rx_bps: history_rx_bps.iter().copied().collect(),
            history_tx_bps: history_tx_bps.iter().copied().collect(),
            apps,
            watched,
            blocked_apps,
            note,
        };
        drop(guard);

        self.enqueue_reverse_dns_if_needed(rdns_candidates);
        snap
    }

    pub fn export_markdown(&self, redacted: bool) -> String {
        let snap = self.sample();
        let mut out = format!(
            "# RustCoreWatch App Traffic & Connections Report\n\
             - Session: {}s · Mode: {} · Total In: {} B · Total Out: {} B\n\n\
             ## Top Communicating Apps\n",
            snap.session_secs,
            if snap.etw_active {
                "Admin ETW"
            } else {
                "Standard Endpoints"
            },
            snap.total_rx_bytes,
            snap.total_tx_bytes
        );
        for app in snap.apps.iter().take(20) {
            out.push_str(&format!(
                "- **{}** (PID {}) — In: {} B ({:.0} B/s) · Out: {} B ({:.0} B/s) · {} conns{}\n",
                app.name,
                app.pid,
                app.rx_bytes,
                app.rx_bps,
                app.tx_bytes,
                app.tx_bps,
                app.active_conns,
                app.top_remote
                    .as_deref()
                    .map(|r| format!(" · Top: {r}"))
                    .unwrap_or_default()
            ));
        }
        if let Some(w) = snap.watched {
            out.push_str(&format!(
                "\n## Watched Process: {} (PID {})\n- Session In: {} B · Session Out: {} B\n",
                w.name, w.pid, w.rx_bytes, w.tx_bytes
            ));
            for ep in w.endpoints.iter().take(15) {
                out.push_str(&format!(
                    "  - {} {}:{} ({}) — In: {} B · Out: {} B\n",
                    ep.protocol, ep.remote_ip, ep.remote_port, ep.service, ep.rx_bytes, ep.tx_bytes
                ));
            }
        }
        if redacted {
            let user_profile = std::env::var("USERPROFILE").ok();
            let hostname = std::env::var("COMPUTERNAME").ok();
            crate::redact_diagnostic_text(&out, user_profile.as_deref(), hostname.as_deref())
        } else {
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tcp_and_udp_ipv4_and_ipv6_etw_payloads() {
        // TCP IPv4 Send (event 10): PID=1234, size=4096, daddr=93.184.216.34, saddr=192.168.1.10, dport=443, sport=51200
        let mut tcp4 = Vec::new();
        tcp4.extend_from_slice(&1234u32.to_le_bytes());
        tcp4.extend_from_slice(&4096u32.to_le_bytes());
        tcp4.extend_from_slice(&[93, 184, 216, 34]);
        tcp4.extend_from_slice(&[192, 168, 1, 10]);
        tcp4.extend_from_slice(&443u16.to_be_bytes());
        tcp4.extend_from_slice(&51200u16.to_be_bytes());
        let ev = parse_kernel_network_event(EVT_TCP4_SEND, &tcp4).unwrap();
        assert_eq!(ev.pid, 1234);
        assert_eq!(ev.bytes, 4096);
        assert!(ev.outbound);
        assert_eq!(ev.protocol, "TCP");
        assert_eq!(ev.remote_ip, "93.184.216.34");
        assert_eq!(ev.remote_port, 443);
        assert_eq!(ev.local_port, 51200);

        // UDP IPv6 Recv (event 59): PID=5678, size=1400, daddr=::1, saddr=2606:4700:4700::1111, dport=5353, sport=53
        let mut udp6 = Vec::new();
        udp6.extend_from_slice(&5678u32.to_le_bytes());
        udp6.extend_from_slice(&1400u32.to_le_bytes());
        let d6: Ipv6Addr = "::1".parse().unwrap();
        let s6: Ipv6Addr = "2606:4700:4700::1111".parse().unwrap();
        udp6.extend_from_slice(&d6.octets());
        udp6.extend_from_slice(&s6.octets());
        udp6.extend_from_slice(&5353u16.to_be_bytes());
        udp6.extend_from_slice(&53u16.to_be_bytes());
        let ev6 = parse_kernel_network_event(EVT_UDP6_RECV, &udp6).unwrap();
        assert_eq!(ev6.pid, 5678);
        assert_eq!(ev6.bytes, 1400);
        assert!(!ev6.outbound);
        assert_eq!(ev6.protocol, "UDP");
        assert_eq!(ev6.remote_ip, "2606:4700:4700::1111");
        assert_eq!(ev6.remote_port, 53);
        assert_eq!(ev6.local_port, 5353);
    }

    #[test]
    fn protects_os_and_anticheat_executables_from_firewall_block() {
        assert!(is_protected_firewall_target(r"C:\Windows\System32\svchost.exe").is_err());
        assert!(is_protected_firewall_target(r"C:\Program Files\Riot Vanguard\vgc.exe").is_err());
        assert!(
            is_protected_firewall_target(r"C:\Program Files\EasyAntiCheat\EasyAntiCheat.exe")
                .is_err()
        );
        assert!(
            is_protected_firewall_target(r"C:\Program Files\RustCoreWatch\RustCoreWatch.exe")
                .is_err()
        );
        assert!(is_protected_firewall_target(r"C:\Program Files\SomeGame\updater.exe").is_ok());
    }

    #[test]
    fn service_port_labels_and_rule_names_are_deterministic() {
        assert_eq!(net_service_label(443), "HTTPS");
        assert_eq!(net_service_label(3478), "STUN/Voice");
        assert_eq!(net_service_label(27015), "Steam");

        let (app, out1, in1) = firewall_rule_names_for_exe(r"C:\Apps\Updater.exe");
        let (_, out2, in2) = firewall_rule_names_for_exe(r"c:/apps/updater.exe");
        assert_eq!(app, "updater.exe");
        assert_eq!(out1, out2);
        assert_eq!(in1, in2);
        assert!(out1.starts_with("CoreWatch Block Outbound — updater.exe ["));
        assert!(in1.starts_with("CoreWatch Block Inbound — updater.exe ["));
    }
}
