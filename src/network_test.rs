use crate::native::{self, wide};
use serde::Serialize;
use std::{
    collections::VecDeque,
    ffi::c_void,
    net::{Ipv4Addr, ToSocketAddrs},
    ptr,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{Foundation::GetLastError, Networking::WinHttp::*};

const HOST: &str = "speed.cloudflare.com";
const DOWNLOAD_BYTES: u32 = 4 * 1024 * 1024;
const UPLOAD_BYTES: usize = 1024 * 1024;

#[derive(Serialize, Default)]
pub struct Results {
    pub dns_ok: bool,
    pub public_ipv4: Option<Ipv4Addr>,
    pub latency_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub packet_loss: Option<f64>,
    pub download_mbps: Option<f64>,
    pub upload_mbps: Option<f64>,
    pub errors: Vec<String>,
}

pub fn run() -> Results {
    let mut result = Results {
        dns_ok: (HOST, 443)
            .to_socket_addrs()
            .is_ok_and(|mut addresses| addresses.next().is_some()),
        ..Results::default()
    };
    match crate::network::ping(Ipv4Addr::new(1, 1, 1, 1), 6) {
        Ok(replies) => {
            let timings: Vec<_> = replies
                .iter()
                .filter(|reply| reply.status == 0)
                .filter_map(|reply| reply.ms.map(f64::from))
                .collect();
            result.packet_loss = Some(100.0 * (1.0 - timings.len() as f64 / replies.len() as f64));
            if !timings.is_empty() {
                result.latency_ms = Some(timings.iter().sum::<f64>() / timings.len() as f64);
            }
            if timings.len() > 1 {
                let jitter = timings
                    .windows(2)
                    .map(|pair| (pair[1] - pair[0]).abs())
                    .sum::<f64>();
                result.jitter_ms = Some(jitter / (timings.len() - 1) as f64);
            }
        }
        Err(error) => result.errors.push(format!("ICMP latency: {error}")),
    }
    let connection = match Connection::new() {
        Ok(connection) => connection,
        Err(error) => {
            result.errors.push(error);
            return result;
        }
    };
    match external_ipv4() {
        Ok(address) => result.public_ipv4 = address,
        Err(error) => result.errors.push(format!("Public IP lookup: {error}")),
    }

    match connection.request(
        "GET",
        &format!("/__down?bytes={DOWNLOAD_BYTES}"),
        &[],
        DOWNLOAD_BYTES,
        false,
    ) {
        Ok(response) if response.bytes == DOWNLOAD_BYTES => {
            result.download_mbps = mbps(response.bytes, response.seconds)
        }
        Ok(_) => result
            .errors
            .push("HTTPS download returned an incomplete response.".to_owned()),
        Err(error) => result.errors.push(format!("HTTPS download: {error}")),
    }
    match connection.request("POST", "/__up", &vec![0; UPLOAD_BYTES], 4096, false) {
        Ok(response) => result.upload_mbps = mbps(UPLOAD_BYTES as u32, response.seconds),
        Err(error) => result.errors.push(format!("HTTPS upload: {error}")),
    }
    result
}

pub fn external_ipv4() -> Result<Option<Ipv4Addr>, String> {
    // Force IPv4 (-4) via system curl so dual-stack IPv6 ISPs still return a true public IPv4.
    let endpoints = [
        ("https://api.ipify.org", false),
        ("https://ipv4.icanhazip.com", false),
        ("https://1.1.1.1/cdn-cgi/trace", true),
    ];
    let mut last_err = None;
    for (url, is_trace) in endpoints {
        let mut cmd = match crate::dashboard_runtimes::curl(url, "8192") {
            Ok(c) => c,
            Err(e) => {
                last_err = Some(e);
                continue;
            }
        };
        cmd.args(["-4", "--connect-timeout", "5", "--max-time", "7"]);
        match cmd.output() {
            Ok(out) if out.status.success() => {
                let body = String::from_utf8_lossy(&out.stdout);
                let parsed = if is_trace {
                    body.lines()
                        .find_map(|line| line.strip_prefix("ip="))
                        .and_then(|addr| addr.trim().parse::<Ipv4Addr>().ok())
                } else {
                    body.trim().parse::<Ipv4Addr>().ok()
                };
                if parsed.is_some() {
                    return Ok(parsed);
                }
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                if !err.is_empty() {
                    last_err = Some(err);
                }
            }
            Err(e) => last_err = Some(e.to_string()),
        }
    }
    // Fallback to WinHTTP trace if curl failed completely
    if let Ok(conn) = Connection::new()
        && let Ok(Some(ip)) = public_address(&conn)
    {
        return Ok(Some(ip));
    }
    if let Some(err) = last_err {
        Err(err)
    } else {
        Ok(None)
    }
}

fn public_address(connection: &Connection) -> Result<Option<Ipv4Addr>, String> {
    let trace = connection.request("GET", "/cdn-cgi/trace", &[], 4096, true)?;
    Ok(String::from_utf8_lossy(&trace.body)
        .lines()
        .find_map(|line| line.strip_prefix("ip="))
        .and_then(|address| address.parse().ok()))
}

fn mbps(bytes: u32, seconds: f64) -> Option<f64> {
    (seconds > 0.0).then(|| f64::from(bytes) * 8.0 / (1e6 * seconds))
}

struct Connection {
    handle: Handle,
    _session: Handle,
}

struct Response {
    body: Vec<u8>,
    bytes: u32,
    seconds: f64,
}

struct Handle(*mut c_void);

impl Handle {
    fn new(value: *mut c_void) -> Result<Self, String> {
        if value.is_null() {
            Err(error_code())
        } else {
            Ok(Self(value))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

impl Connection {
    fn new() -> Result<Self, String> {
        unsafe {
            let agent = wide("CoreWatch Rust");
            let session = Handle::new(WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            ))?;
            if WinHttpSetTimeouts(session.0, 3000, 4000, 5000, 5000) == 0 {
                return Err(error_code());
            }
            let host = wide(HOST);
            let handle = Handle::new(WinHttpConnect(session.0, host.as_ptr(), 443, 0))?;
            Ok(Self {
                handle,
                _session: session,
            })
        }
    }

    fn request(
        &self,
        method: &str,
        path: &str,
        data: &[u8],
        limit: u32,
        collect: bool,
    ) -> Result<Response, String> {
        let method = wide(method);
        let path = wide(path);
        let length = data.len() as u32;
        let payload = if length == 0 {
            ptr::null()
        } else {
            data.as_ptr().cast()
        };
        let headers = wide("Cache-Control: no-cache\r\n");
        let mut response = Response {
            body: Vec::new(),
            bytes: 0,
            seconds: 0.0,
        };
        unsafe {
            let request = Handle::new(WinHttpOpenRequest(
                self.handle.0,
                method.as_ptr(),
                path.as_ptr(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            let disable_redirects = WINHTTP_DISABLE_REDIRECTS;
            if WinHttpSetOption(
                request.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&disable_redirects as *const u32).cast(),
                4,
            ) == 0
            {
                return Err(error_code());
            }
            let start = Instant::now();
            if WinHttpSendRequest(
                request.0,
                headers.as_ptr(),
                u32::MAX,
                payload,
                length,
                length,
                0,
            ) == 0
                || WinHttpReceiveResponse(request.0, ptr::null_mut()) == 0
            {
                return Err(error_code());
            }
            let (mut status, mut size) = (0u32, 4);
            if WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                ptr::null(),
                (&mut status as *mut u32).cast(),
                &mut size,
                ptr::null_mut(),
            ) == 0
            {
                return Err(error_code());
            }
            if !(200..300).contains(&status) {
                return Err(format!("HTTP {status}"));
            }
            let mut scratch = [0u8; 32 * 1024];
            while response.bytes < limit {
                if start.elapsed().as_secs() >= 15 {
                    return Err("HTTPS request timed out".to_owned());
                }
                let mut read = 0;
                let batch = (limit - response.bytes).min(scratch.len() as u32);
                if WinHttpReadData(request.0, scratch.as_mut_ptr().cast(), batch, &mut read) == 0 {
                    return Err(error_code());
                }
                if read == 0 {
                    break;
                }
                response.bytes += read;
                if collect {
                    response.body.extend_from_slice(&scratch[..read as usize]);
                }
            }
            response.seconds = start.elapsed().as_secs_f64();
        }
        Ok(response)
    }
}

fn error_code() -> String {
    format!("WinHTTP error {}", unsafe { GetLastError() })
}

// =========================================================================
// ORDERED 4-STAGE CONNECTION CHECK (Adapter -> Gateway -> DNS -> Internet)
// =========================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageResult {
    pub id: &'static str,
    pub name: &'static str,
    pub status: &'static str,
    pub headline: String,
    pub detail: String,
    pub latency_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub loss_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderedCheckResult {
    pub checked_at: String,
    pub verdict: &'static str,
    pub verdict_title: String,
    pub verdict_detail: String,
    pub recommendation: String,
    pub adapter_name: Option<String>,
    pub gateway_ip: Option<String>,
    pub dns_servers: Vec<String>,
    pub stages: Vec<StageResult>,
}

fn summarize_icmp(replies: &[crate::network::EchoReply]) -> (Option<f64>, Option<f64>, f64) {
    if replies.is_empty() {
        return (None, None, 100.0);
    }
    let timings: Vec<f64> = replies
        .iter()
        .filter(|r| r.status == 0)
        .filter_map(|r| r.ms.map(f64::from))
        .collect();
    let loss = 100.0 * (1.0 - timings.len() as f64 / replies.len() as f64);
    let avg = (!timings.is_empty()).then(|| timings.iter().sum::<f64>() / timings.len() as f64);
    let jitter = if timings.len() > 1 {
        let sum: f64 = timings.windows(2).map(|p| (p[1] - p[0]).abs()).sum();
        Some(sum / (timings.len() - 1) as f64)
    } else {
        None
    };
    (avg, jitter, loss)
}

pub fn classify_ordered_verdict(stages: &[StageResult]) -> (&'static str, String, String, String) {
    let find = |id| stages.iter().find(|s| s.id == id);
    if find("adapter").is_some_and(|s| s.status == "fail") {
        return (
            "adapter_down",
            "No Active Network Adapter".into(),
            "Stage 1 (Adapter) found no connected physical adapter or default IPv4 route.".into(),
            "Check Ethernet cable, Wi-Fi connection, or enable your physical adapter above.".into(),
        );
    }
    if find("gateway").is_some_and(|s| s.status == "fail") {
        return (
            "local_lan_issue",
            "Router / Gateway Unreachable".into(),
            "Stage 2 (Gateway) lost all packets to your local default gateway.".into(),
            "Issue is inside your LAN or router (not your ISP). Restart your router/AP or check Wi-Fi signal.".into(),
        );
    }
    if find("dns").is_some_and(|s| s.status == "fail") {
        return (
            "dns_failure",
            "DNS Resolution Failing".into(),
            "Adapter and Gateway respond, but Stage 3 (DNS) could not resolve hostnames.".into(),
            "Flush DNS cache or switch active adapter DNS servers to Cloudflare (1.1.1.1) or Google (8.8.8.8).".into(),
        );
    }
    if find("internet").is_some_and(|s| s.status == "fail") {
        return (
            "isp_upstream_issue",
            "Local Network OK — Upstream ISP Down".into(),
            "Adapter, Gateway, and DNS succeeded (or Gateway is responsive), but Stage 4 (Internet) could not reach external targets.".into(),
            "Your PC-to-router link looks healthy; check modem/ONT status or contact your ISP.".into(),
        );
    }
    if let Some(warn_stage) = stages.iter().find(|s| s.status == "warn") {
        return (
            "degraded",
            format!("Degraded at Stage: {}", warn_stage.name),
            warn_stage.detail.clone(),
            "Arm the Intermittent Dropout Recorder below for 5-15 minutes to catch transient spikes or packet drops.".into(),
        );
    }
    (
        "healthy",
        "All 4 Stages Healthy".into(),
        "Adapter link, local gateway, DNS resolver, and Internet transit all passed cleanly."
            .into(),
        "If problems occur intermittently, arm the Dropout Recorder below to log brief drops."
            .into(),
    )
}

fn unix_secs_iso_ish() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("unix:{secs}")
}

pub fn run_ordered_check(smoke_test: bool) -> OrderedCheckResult {
    let checked_at = unix_secs_iso_ish();
    if smoke_test {
        let loop_replies = crate::network::ping(Ipv4Addr::LOCALHOST, 2).unwrap_or_default();
        let (avg, jitter, loss) = summarize_icmp(&loop_replies);
        let stages = vec![
            StageResult {
                id: "adapter",
                name: "1. Adapter",
                status: "pass",
                headline: "Loopback Smoke Adapter Up".into(),
                detail: "IPv4 link active (smoke mode)".into(),
                latency_ms: None,
                jitter_ms: None,
                loss_pct: None,
            },
            StageResult {
                id: "gateway",
                name: "2. Gateway",
                status: if loss < 100.0 { "pass" } else { "fail" },
                headline: format!("127.0.0.1 ({:.1} ms)", avg.unwrap_or(0.0)),
                detail: format!("Loss {loss:.0}% · Jitter {:.1} ms", jitter.unwrap_or(0.0)),
                latency_ms: avg,
                jitter_ms: jitter,
                loss_pct: Some(loss),
            },
            StageResult {
                id: "dns",
                name: "3. DNS",
                status: "pass",
                headline: "Resolver ready".into(),
                detail: "Local socket resolution verified (smoke mode)".into(),
                latency_ms: Some(1.0),
                jitter_ms: None,
                loss_pct: None,
            },
            StageResult {
                id: "internet",
                name: "4. Internet",
                status: if loss < 100.0 { "pass" } else { "fail" },
                headline: "Loopback transit verified".into(),
                detail: "Offline-safe smoke check passed.".into(),
                latency_ms: avg,
                jitter_ms: jitter,
                loss_pct: Some(loss),
            },
        ];
        let (verdict, verdict_title, verdict_detail, recommendation) =
            classify_ordered_verdict(&stages);
        return OrderedCheckResult {
            checked_at,
            verdict,
            verdict_title,
            verdict_detail,
            recommendation,
            adapter_name: Some("Loopback Smoke Adapter".into()),
            gateway_ip: Some("127.0.0.1".into()),
            dns_servers: vec!["127.0.0.1".into()],
            stages,
        };
    }

    let adapters = native::adapters().unwrap_or_default();
    let route = native::default_ipv4_route(&adapters);
    let Some((if_idx, maybe_gw)) = route else {
        let stages = vec![
            StageResult {
                id: "adapter",
                name: "1. Adapter",
                status: "fail",
                headline: "No active IPv4 default route".into(),
                detail: "No physical interface has an active default gateway route.".into(),
                latency_ms: None,
                jitter_ms: None,
                loss_pct: None,
            },
            StageResult {
                id: "gateway",
                name: "2. Gateway",
                status: "fail",
                headline: "Skipped".into(),
                detail: "Requires an active adapter route.".into(),
                latency_ms: None,
                jitter_ms: None,
                loss_pct: None,
            },
            StageResult {
                id: "dns",
                name: "3. DNS",
                status: "fail",
                headline: "Skipped".into(),
                detail: "Requires an active adapter route.".into(),
                latency_ms: None,
                jitter_ms: None,
                loss_pct: None,
            },
            StageResult {
                id: "internet",
                name: "4. Internet",
                status: "fail",
                headline: "Skipped".into(),
                detail: "Requires an active adapter route.".into(),
                latency_ms: None,
                jitter_ms: None,
                loss_pct: None,
            },
        ];
        let (verdict, verdict_title, verdict_detail, recommendation) =
            classify_ordered_verdict(&stages);
        return OrderedCheckResult {
            checked_at,
            verdict,
            verdict_title,
            verdict_detail,
            recommendation,
            adapter_name: None,
            gateway_ip: None,
            dns_servers: Vec::new(),
            stages,
        };
    };

    let active_adapter = adapters.iter().find(|a| a.index == if_idx);
    let configs = native::all_network_configs();
    let active_cfg = configs.get(&if_idx);
    let adapter_name = active_adapter.map(|a| a.name.clone());
    let dns_servers: Vec<String> = active_cfg
        .map(|c| c.dns.iter().map(ToString::to_string).collect())
        .unwrap_or_default();
    let link_mbps = active_adapter.map(|a| a.link_bps / 1_000_000).unwrap_or(0);
    let adapter_stage = StageResult {
        id: "adapter",
        name: "1. Adapter",
        status: if active_adapter.is_some_and(|a| a.online) {
            "pass"
        } else {
            "warn"
        },
        headline: format!(
            "{}{}",
            adapter_name.as_deref().unwrap_or("Active Adapter"),
            if link_mbps > 0 {
                format!(" · {link_mbps} Mbps")
            } else {
                String::new()
            }
        ),
        detail: format!(
            "IPv4: {}{}",
            active_cfg
                .and_then(|c| c.ipv4)
                .map(|ip| ip.to_string())
                .unwrap_or_else(|| "None".into()),
            active_cfg
                .map(|c| if c.dhcp { " (DHCP)" } else { " (Static)" })
                .unwrap_or("")
        ),
        latency_ms: None,
        jitter_ms: None,
        loss_pct: None,
    };

    // Stage 2: Gateway
    let gateway_ip = maybe_gw.map(|ip| ip.to_string());
    let gateway_stage = if let Some(gw) = maybe_gw {
        let neighbor = native::gateway_neighbor(gw, if_idx, false).ok();
        match crate::network::ping(gw, 6) {
            Ok(replies) => {
                let (avg, jitter, loss) = summarize_icmp(&replies);
                let status = if loss >= 100.0 {
                    "fail"
                } else if loss > 0.0
                    || jitter.is_some_and(|j| j >= 15.0)
                    || avg.is_some_and(|a| a >= 25.0)
                {
                    "warn"
                } else {
                    "pass"
                };
                StageResult {
                    id: "gateway",
                    name: "2. Gateway",
                    status,
                    headline: format!(
                        "{gw} · {}",
                        avg.map(|a| format!("{a:.1} ms"))
                            .unwrap_or_else(|| "Unreachable".into())
                    ),
                    detail: format!(
                        "Loss {loss:.0}% · Jitter {:.1} ms · ARP: {}",
                        jitter.unwrap_or(0.0),
                        neighbor.map(|n| n.state).unwrap_or("Unknown")
                    ),
                    latency_ms: avg,
                    jitter_ms: jitter,
                    loss_pct: Some(loss),
                }
            }
            Err(err) => StageResult {
                id: "gateway",
                name: "2. Gateway",
                status: "fail",
                headline: format!("{gw} failed"),
                detail: err,
                latency_ms: None,
                jitter_ms: None,
                loss_pct: Some(100.0),
            },
        }
    } else {
        StageResult {
            id: "gateway",
            name: "2. Gateway",
            status: "warn",
            headline: "No IPv4 gateway reported".into(),
            detail: "Default route did not expose a direct IPv4 gateway address.".into(),
            latency_ms: None,
            jitter_ms: None,
            loss_pct: None,
        }
    };

    // Stage 3: DNS
    let dns_hosts = ["cloudflare.com", "www.msftconnecttest.com"];
    let mut resolved_ok = 0usize;
    let mut dns_times = Vec::new();
    for host in dns_hosts {
        let t0 = Instant::now();
        if (host, 443)
            .to_socket_addrs()
            .is_ok_and(|mut it| it.next().is_some())
        {
            resolved_ok += 1;
            dns_times.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
    }
    let dns_avg =
        (!dns_times.is_empty()).then(|| dns_times.iter().sum::<f64>() / dns_times.len() as f64);
    let dns_status = if resolved_ok == 0 {
        "fail"
    } else if resolved_ok < dns_hosts.len() || dns_avg.is_some_and(|a| a >= 250.0) {
        "warn"
    } else {
        "pass"
    };
    let dns_stage = StageResult {
        id: "dns",
        name: "3. DNS",
        status: dns_status,
        headline: if resolved_ok == 0 {
            "DNS lookup failed".into()
        } else {
            format!(
                "{resolved_ok}/{} hosts resolved · {:.0} ms",
                dns_hosts.len(),
                dns_avg.unwrap_or(0.0)
            )
        },
        detail: if dns_servers.is_empty() {
            "No explicit DNS servers configured".into()
        } else {
            format!("Servers: {}", dns_servers.join(", "))
        },
        latency_ms: dns_avg,
        jitter_ms: None,
        loss_pct: Some(100.0 * (1.0 - resolved_ok as f64 / dns_hosts.len() as f64)),
    };

    // Stage 4: Internet
    let icmp_res = match crate::network::ping(Ipv4Addr::new(1, 1, 1, 1), 6) {
        Ok(replies) => {
            let (avg, jitter, loss) = summarize_icmp(&replies);
            if loss >= 100.0 {
                crate::network::ping(Ipv4Addr::new(8, 8, 8, 8), 4)
                    .map(|fallback| summarize_icmp(&fallback))
                    .unwrap_or((avg, jitter, loss))
            } else {
                (avg, jitter, loss)
            }
        }
        Err(_) => (None, None, 100.0),
    };
    let https_ok = Connection::new()
        .and_then(|c| c.request("GET", "/cdn-cgi/trace", &[], 4096, false))
        .is_ok();
    let (inet_avg, inet_jitter, inet_loss) = icmp_res;
    let inet_status = if inet_loss >= 100.0 && !https_ok {
        "fail"
    } else if inet_loss > 0.0
        || !https_ok
        || inet_jitter.is_some_and(|j| j >= 25.0)
        || inet_avg.is_some_and(|a| a >= 100.0)
    {
        "warn"
    } else {
        "pass"
    };
    let internet_stage = StageResult {
        id: "internet",
        name: "4. Internet",
        status: inet_status,
        headline: if let Some(a) = inet_avg {
            format!(
                "Transit {a:.1} ms · HTTPS {}",
                if https_ok { "OK" } else { "Failed" }
            )
        } else {
            format!(
                "ICMP Blocked · HTTPS {}",
                if https_ok { "OK" } else { "Failed" }
            )
        },
        detail: format!(
            "Loss {inet_loss:.0}% · Jitter {:.1} ms (1.1.1.1 / cloudflare.com:443)",
            inet_jitter.unwrap_or(0.0)
        ),
        latency_ms: inet_avg,
        jitter_ms: inet_jitter,
        loss_pct: Some(inet_loss),
    };

    let stages = vec![adapter_stage, gateway_stage, dns_stage, internet_stage];
    let (verdict, verdict_title, verdict_detail, recommendation) =
        classify_ordered_verdict(&stages);
    OrderedCheckResult {
        checked_at,
        verdict,
        verdict_title,
        verdict_detail,
        recommendation,
        adapter_name,
        gateway_ip,
        dns_servers,
        stages,
    }
}

// =========================================================================
// OPT-IN INTERMITTENT DROPOUT RECORDER + REDACTED ISP SUPPORT EXPORT
// =========================================================================

const MAX_DROPOUT_SAMPLES: usize = 1800;
const MAX_DROPOUT_CHART: usize = 90;
const MAX_DROPOUT_EVENTS: usize = 100;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DropoutSample {
    pub seq: u64,
    pub t_offset_ms: u64,
    pub gateway_ms: Option<u32>,
    pub target_ms: Option<u32>,
    pub dns_ok: bool,
    pub ok: bool,
    pub status: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DropoutEvent {
    pub started_offset_s: u64,
    pub duration_s: u64,
    pub layer: String,
    pub detail: String,
    pub peak_latency_ms: Option<u32>,
    pub dropped_probes: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DropoutSnapshot {
    pub armed: bool,
    pub target: String,
    pub gateway_ip: Option<String>,
    pub adapter_name: Option<String>,
    pub window_mins: u32,
    pub interval_ms: u32,
    pub elapsed_secs: u64,
    pub remaining_secs: u64,
    pub total_samples: u64,
    pub dropped_samples: u64,
    pub uptime_pct: f64,
    pub avg_latency_ms: Option<f64>,
    pub p95_latency_ms: Option<f64>,
    pub avg_jitter_ms: Option<f64>,
    pub recent_samples: Vec<DropoutSample>,
    pub events: Vec<DropoutEvent>,
}

struct RecorderData {
    armed: bool,
    target: String,
    gateway_ip: Option<Ipv4Addr>,
    adapter_name: Option<String>,
    window_mins: u32,
    interval_ms: u32,
    started_at: Option<Instant>,
    total_samples: u64,
    dropped_samples: u64,
    samples: VecDeque<DropoutSample>,
    events: Vec<DropoutEvent>,
    open_incident: Option<(usize, Instant)>,
}

impl Default for RecorderData {
    fn default() -> Self {
        Self {
            armed: false,
            target: "1.1.1.1".into(),
            gateway_ip: None,
            adapter_name: None,
            window_mins: 15,
            interval_ms: 2000,
            started_at: None,
            total_samples: 0,
            dropped_samples: 0,
            samples: VecDeque::with_capacity(MAX_DROPOUT_SAMPLES),
            events: Vec::new(),
            open_incident: None,
        }
    }
}

struct RecorderHandle {
    stop: Arc<AtomicBool>,
    signal: Arc<(Mutex<bool>, Condvar)>,
    join: Option<JoinHandle<()>>,
}

impl Drop for RecorderHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        {
            let (lock, cv) = &*self.signal;
            if let Ok(mut g) = lock.lock() {
                *g = true;
                cv.notify_all();
            }
        }
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

#[derive(Default)]
pub struct DropoutRecorder {
    data: Arc<Mutex<RecorderData>>,
    worker: Mutex<Option<RecorderHandle>>,
}

impl Drop for DropoutRecorder {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn compute_sample_stats(
    samples: &VecDeque<DropoutSample>,
    total: u64,
    dropped: u64,
) -> (f64, Option<f64>, Option<f64>, Option<f64>) {
    let uptime = if total == 0 {
        100.0
    } else {
        100.0 * (total.saturating_sub(dropped)) as f64 / total as f64
    };
    let mut rtts: Vec<f64> = samples
        .iter()
        .filter_map(|s| s.target_ms.map(f64::from))
        .collect();
    let avg = (!rtts.is_empty()).then(|| rtts.iter().sum::<f64>() / rtts.len() as f64);
    let jitter = if rtts.len() > 1 {
        let sum: f64 = rtts.windows(2).map(|p| (p[1] - p[0]).abs()).sum();
        Some(sum / (rtts.len() - 1) as f64)
    } else {
        None
    };
    let p95 = if !rtts.is_empty() {
        rtts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let idx = ((rtts.len() as f64 * 0.95).ceil() as usize)
            .saturating_sub(1)
            .min(rtts.len() - 1);
        Some(rtts[idx])
    } else {
        None
    };
    (uptime, avg, p95, jitter)
}

impl RecorderData {
    fn snapshot(&self) -> DropoutSnapshot {
        let elapsed_secs = self.started_at.map(|s| s.elapsed().as_secs()).unwrap_or(0);
        let limit_secs = u64::from(self.window_mins) * 60;
        let remaining_secs = if self.armed {
            limit_secs.saturating_sub(elapsed_secs)
        } else {
            0
        };
        let (uptime_pct, avg_latency_ms, p95_latency_ms, avg_jitter_ms) =
            compute_sample_stats(&self.samples, self.total_samples, self.dropped_samples);
        let recent_start = self.samples.len().saturating_sub(MAX_DROPOUT_CHART);
        let recent_samples = self.samples.iter().skip(recent_start).cloned().collect();
        DropoutSnapshot {
            armed: self.armed,
            target: self.target.clone(),
            gateway_ip: self.gateway_ip.map(|ip| ip.to_string()),
            adapter_name: self.adapter_name.clone(),
            window_mins: self.window_mins,
            interval_ms: self.interval_ms,
            elapsed_secs,
            remaining_secs,
            total_samples: self.total_samples,
            dropped_samples: self.dropped_samples,
            uptime_pct,
            avg_latency_ms,
            p95_latency_ms,
            avg_jitter_ms,
            recent_samples,
            events: self.events.clone(),
        }
    }
}

fn push_dropout_sample(
    data: &mut RecorderData,
    t_offset_ms: u64,
    gateway_ms: Option<u32>,
    target_ms: Option<u32>,
    dns_ok: bool,
) {
    data.total_samples = data.total_samples.saturating_add(1);
    let dropped = target_ms.is_none();
    let severe_spike = target_ms.is_some_and(|ms| ms >= 250);
    let status = if dropped {
        data.dropped_samples = data.dropped_samples.saturating_add(1);
        "drop"
    } else if severe_spike || !dns_ok {
        "warn"
    } else {
        "ok"
    };
    if data.samples.len() >= MAX_DROPOUT_SAMPLES {
        data.samples.pop_front();
    }
    data.samples.push_back(DropoutSample {
        seq: data.total_samples,
        t_offset_ms,
        gateway_ms,
        target_ms,
        dns_ok,
        ok: !dropped && dns_ok && !severe_spike,
        status,
    });

    if dropped || severe_spike || !dns_ok {
        let layer = if data.gateway_ip.is_some() && gateway_ms.is_none() {
            "Gateway"
        } else if !dns_ok {
            "DNS"
        } else {
            "Internet"
        };
        let detail = if dropped {
            format!("Packet timeout on {layer} probe")
        } else if !dns_ok {
            "DNS lookup stalled during tick".into()
        } else {
            format!("High latency spike ({} ms)", target_ms.unwrap_or(0))
        };
        if let Some((idx, start_inst)) = data.open_incident
            && let Some(ev) = data.events.get_mut(idx)
        {
            ev.duration_s = start_inst.elapsed().as_secs().max(1);
            if dropped {
                ev.dropped_probes = ev.dropped_probes.saturating_add(1);
            }
            if let Some(ms) = target_ms {
                ev.peak_latency_ms = Some(ev.peak_latency_ms.map_or(ms, |p| p.max(ms)));
            }
            return;
        }
        if data.events.len() < MAX_DROPOUT_EVENTS {
            let idx = data.events.len();
            data.events.push(DropoutEvent {
                started_offset_s: t_offset_ms / 1000,
                duration_s: (data.interval_ms / 1000).max(1).into(),
                layer: layer.into(),
                detail,
                peak_latency_ms: target_ms,
                dropped_probes: u32::from(dropped),
            });
            data.open_incident = Some((idx, Instant::now()));
        }
    } else {
        data.open_incident = None;
    }
}

pub fn scrub_sensitive_net_text(input: &str, gateway_ip: Option<&str>) -> String {
    let mut out = input.to_owned();
    if let Some(gw) = gateway_ip
        && !gw.is_empty()
    {
        out = out.replace(gw, "<GATEWAY-IP>");
    }
    if let Ok(comp) = std::env::var("COMPUTERNAME")
        && !comp.is_empty()
    {
        out = out.replace(&comp, "<HOST>");
    }
    if let Ok(user) = std::env::var("USERNAME")
        && !user.is_empty()
    {
        out = out.replace(&user, "<USER>");
    }
    // Redact arbitrary IPv4 addresses except known public resolvers/probe targets
    let safe_public = ["1.1.1.1", "8.8.8.8", "8.8.4.4", "9.9.9.9"];
    let bytes = out.as_bytes();
    let mut cleaned = String::with_capacity(out.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let token = &out[start..i];
            if token.parse::<Ipv4Addr>().is_ok() && !safe_public.contains(&token) {
                cleaned.push_str("<IPv4-REDACTED>");
            } else {
                cleaned.push_str(token);
            }
        } else {
            let ch = out[i..].chars().next().unwrap();
            cleaned.push(ch);
            i += ch.len_utf8();
        }
    }
    cleaned
}

pub fn format_dropout_report(snap: &DropoutSnapshot, redacted: bool) -> String {
    let mut lines = vec![
        "# RustCoreWatch Intermittent Dropout Report".to_owned(),
        format!(
            "Target: {} · Adapter: {} · Gateway: {}",
            snap.target,
            snap.adapter_name.as_deref().unwrap_or("Unknown"),
            snap.gateway_ip.as_deref().unwrap_or("None"),
        ),
        format!(
            "Window: {} min ({}s recorded, {}s/probe) · Status: {}",
            snap.window_mins,
            snap.elapsed_secs,
            snap.interval_ms / 1000,
            if snap.armed { "Recording" } else { "Stopped" }
        ),
        format!(
            "Uptime: {:.2}% ({} dropped / {} total probes) · Avg RTT: {} · P95 RTT: {} · Jitter: {}",
            snap.uptime_pct,
            snap.dropped_samples,
            snap.total_samples,
            snap.avg_latency_ms
                .map(|v| format!("{v:.1} ms"))
                .unwrap_or_else(|| "—".into()),
            snap.p95_latency_ms
                .map(|v| format!("{v:.1} ms"))
                .unwrap_or_else(|| "—".into()),
            snap.avg_jitter_ms
                .map(|v| format!("{v:.1} ms"))
                .unwrap_or_else(|| "—".into()),
        ),
        String::new(),
        format!("## Recorded Incidents ({})", snap.events.len()),
    ];
    if snap.events.is_empty() {
        lines.push("- No packet loss or severe latency spikes observed during this window.".into());
    } else {
        for ev in &snap.events {
            lines.push(format!(
                "- +{}s ({}s) [{}] {} · dropped: {} · peak RTT: {}",
                ev.started_offset_s,
                ev.duration_s,
                ev.layer,
                ev.detail,
                ev.dropped_probes,
                ev.peak_latency_ms
                    .map(|m| format!("{m} ms"))
                    .unwrap_or_else(|| "Timeout".into()),
            ));
        }
    }
    let text = lines.join("\n");
    if redacted {
        scrub_sensitive_net_text(&text, snap.gateway_ip.as_deref())
    } else {
        text
    }
}

impl DropoutRecorder {
    pub fn start(
        &self,
        window_mins: u32,
        interval_ms: u32,
        target: Option<String>,
        smoke_test: bool,
    ) -> Result<DropoutSnapshot, String> {
        self.stop();

        let window_mins = window_mins.clamp(1, 60);
        let interval_ms = interval_ms.clamp(1000, 5000);
        let target_str = target
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(if smoke_test { "127.0.0.1" } else { "1.1.1.1" })
            .to_owned();

        let target_ip = if smoke_test {
            target_str
                .parse::<Ipv4Addr>()
                .unwrap_or(Ipv4Addr::LOCALHOST)
        } else {
            crate::network::resolve_ipv4(&target_str)?
        };

        let (adapter_name, gateway_ip) = if smoke_test {
            (Some("Loopback Smoke".into()), Some(Ipv4Addr::LOCALHOST))
        } else {
            let adapters = native::adapters().unwrap_or_default();
            if let Some((idx, gw)) = native::default_ipv4_route(&adapters) {
                let name = adapters
                    .into_iter()
                    .find(|a| a.index == idx)
                    .map(|a| a.name);
                (name, gw)
            } else {
                (None, None)
            }
        };

        let started_at = Instant::now();
        {
            let mut g = self.data.lock().unwrap_or_else(|e| e.into_inner());
            *g = RecorderData {
                armed: true,
                target: target_str,
                gateway_ip,
                adapter_name,
                window_mins,
                interval_ms,
                started_at: Some(started_at),
                total_samples: 0,
                dropped_samples: 0,
                samples: VecDeque::with_capacity(MAX_DROPOUT_SAMPLES),
                events: Vec::new(),
                open_incident: None,
            };
        }

        let stop = Arc::new(AtomicBool::new(false));
        let signal = Arc::new((Mutex::new(false), Condvar::new()));
        let data_ref = self.data.clone();
        let stop_ref = stop.clone();
        let sig_ref = signal.clone();
        let deadline = Duration::from_secs(u64::from(window_mins) * 60);

        let join = thread::Builder::new()
            .name("corewatch-dropout-rec".into())
            .spawn(move || {
                let mut tick = 0u64;
                while !stop_ref.load(Ordering::Acquire) {
                    if started_at.elapsed() >= deadline {
                        break;
                    }
                    let gw_ms = gateway_ip.and_then(|gw| {
                        crate::network::ping(gw, 1).ok().and_then(|r| {
                            r.first()
                                .and_then(|x| (x.status == 0).then_some(x.ms).flatten())
                        })
                    });
                    let tgt_ms = crate::network::ping(target_ip, 1).ok().and_then(|r| {
                        r.first()
                            .and_then(|x| (x.status == 0).then_some(x.ms).flatten())
                    });
                    let dns_ok = if smoke_test {
                        true
                    } else if tick.is_multiple_of(5) || tgt_ms.is_none() {
                        ("cloudflare.com", 443)
                            .to_socket_addrs()
                            .is_ok_and(|mut it| it.next().is_some())
                    } else {
                        true
                    };
                    {
                        let mut g = data_ref.lock().unwrap_or_else(|e| e.into_inner());
                        let offset = started_at.elapsed().as_millis() as u64;
                        push_dropout_sample(&mut g, offset, gw_ms, tgt_ms, dns_ok);
                    }
                    tick += 1;

                    let (lock, cv) = &*sig_ref;
                    let mut flag = lock.lock().unwrap_or_else(|e| e.into_inner());
                    if !*flag && !stop_ref.load(Ordering::Acquire) {
                        let res = cv
                            .wait_timeout(flag, Duration::from_millis(u64::from(interval_ms)))
                            .unwrap_or_else(|e| e.into_inner());
                        flag = res.0;
                    }
                    if *flag {
                        break;
                    }
                }
                if let Ok(mut g) = data_ref.lock() {
                    g.armed = false;
                }
            })
            .map_err(|e| format!("Could not start dropout recorder thread: {e}"))?;

        let snap = self
            .data
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .snapshot();
        *self.worker.lock().unwrap_or_else(|e| e.into_inner()) = Some(RecorderHandle {
            stop,
            signal,
            join: Some(join),
        });
        Ok(snap)
    }

    pub fn stop(&self) -> DropoutSnapshot {
        let old = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take();
        drop(old);
        let mut g = self.data.lock().unwrap_or_else(|e| e.into_inner());
        g.armed = false;
        g.snapshot()
    }

    pub fn status(&self) -> DropoutSnapshot {
        self.data
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .snapshot()
    }

    pub fn export_report(&self, redacted: bool) -> String {
        let snap = self.status();
        format_dropout_report(&snap, redacted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_stage(id: &'static str, name: &'static str, status: &'static str) -> StageResult {
        StageResult {
            id,
            name,
            status,
            headline: String::new(),
            detail: String::new(),
            latency_ms: None,
            jitter_ms: None,
            loss_pct: None,
        }
    }

    #[test]
    fn ordered_check_verdict_pinpoints_each_layer() {
        let v_adapt = classify_ordered_verdict(&[
            mk_stage("adapter", "1. Adapter", "fail"),
            mk_stage("gateway", "2. Gateway", "fail"),
            mk_stage("dns", "3. DNS", "fail"),
            mk_stage("internet", "4. Internet", "fail"),
        ]);
        assert_eq!(v_adapt.0, "adapter_down");

        let v_gw = classify_ordered_verdict(&[
            mk_stage("adapter", "1. Adapter", "pass"),
            mk_stage("gateway", "2. Gateway", "fail"),
            mk_stage("dns", "3. DNS", "fail"),
            mk_stage("internet", "4. Internet", "fail"),
        ]);
        assert_eq!(v_gw.0, "local_lan_issue");

        let v_dns = classify_ordered_verdict(&[
            mk_stage("adapter", "1. Adapter", "pass"),
            mk_stage("gateway", "2. Gateway", "pass"),
            mk_stage("dns", "3. DNS", "fail"),
            mk_stage("internet", "4. Internet", "pass"),
        ]);
        assert_eq!(v_dns.0, "dns_failure");

        let v_isp = classify_ordered_verdict(&[
            mk_stage("adapter", "1. Adapter", "pass"),
            mk_stage("gateway", "2. Gateway", "pass"),
            mk_stage("dns", "3. DNS", "pass"),
            mk_stage("internet", "4. Internet", "fail"),
        ]);
        assert_eq!(v_isp.0, "isp_upstream_issue");

        let v_ok = classify_ordered_verdict(&[
            mk_stage("adapter", "1. Adapter", "pass"),
            mk_stage("gateway", "2. Gateway", "pass"),
            mk_stage("dns", "3. DNS", "pass"),
            mk_stage("internet", "4. Internet", "pass"),
        ]);
        assert_eq!(v_ok.0, "healthy");
    }

    #[test]
    fn dropout_stats_and_redacted_export_scrubs_sensitive_data() {
        let mut data = RecorderData {
            armed: false,
            target: "1.1.1.1".into(),
            gateway_ip: Some(Ipv4Addr::new(192, 168, 50, 1)),
            adapter_name: Some("Ethernet 192.168.50.42".into()),
            window_mins: 15,
            interval_ms: 2000,
            started_at: Some(Instant::now()),
            ..RecorderData::default()
        };
        push_dropout_sample(&mut data, 0, Some(2), Some(12), true);
        push_dropout_sample(&mut data, 2000, Some(2), Some(20), true);
        push_dropout_sample(&mut data, 4000, None, None, false);
        let snap = data.snapshot();
        assert_eq!(snap.total_samples, 3);
        assert_eq!(snap.dropped_samples, 1);
        assert_eq!(snap.events.len(), 1);
        assert_eq!(snap.events[0].layer, "Gateway");
        assert!(snap.uptime_pct > 66.0 && snap.uptime_pct < 67.0);

        let report = format_dropout_report(&snap, true);
        assert!(report.contains("<GATEWAY-IP>"));
        assert!(!report.contains("192.168.50.1"));
        assert!(!report.contains("192.168.50.42"));
        assert!(report.contains("1.1.1.1"));
    }
}
