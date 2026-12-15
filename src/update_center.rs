use crate::{app_installer, app_settings, dashboard_runtimes, installed_apps, secrets};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

const IGNORED_FILE: &str = "ignored-updates.json";
const SKIPPED_VERSIONS_FILE: &str = "skipped-update-versions.json";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WingetUpgrade {
    pub name: String,
    pub id: String,
    pub version: String,
    pub available: String,
    pub source: String,
    pub ignored: bool,
    pub skipped: bool,
    pub likely_false_positive: bool,
    pub false_positive_reason: Option<String>,
    pub release_date: Option<String>,
    pub installer_type: Option<String>,
    pub launch_target: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateScan {
    pub winget_available: bool,
    pub winget_error: Option<String>,
    pub upgrades: Vec<WingetUpgrade>,
    pub ignored_ids: Vec<String>,
    pub skipped_versions: BTreeMap<String, String>,
    pub powershell: Option<dashboard_runtimes::PowerShellUpdate>,
    pub corewatch: Option<app_settings::ReleaseStatus>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressEvent {
    pub kind: &'static str, // "log" | "package_start" | "package_done" | "batch_done"
    pub id: Option<String>,
    pub name: Option<String>,
    pub index: Option<usize>,
    pub total: Option<usize>,
    pub outcome: Option<String>,
    pub message: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UpdateAction {
    UpgradePackage {
        id: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        installed_version: Option<String>,
        #[serde(default)]
        target_version: Option<String>,
        #[serde(default)]
        batch_index: Option<usize>,
        #[serde(default)]
        batch_total: Option<usize>,
    },
    UpgradeInteractive {
        id: String,
    },
    UpgradeBatch {
        ids: Vec<String>,
    },
    ToggleIgnore {
        id: String,
        ignored: bool,
    },
    SkipVersion {
        id: String,
        version: String,
    },
    UnskipVersion {
        id: String,
    },
    Launch {
        target: String,
    },
    OpenWindowsUpdate,
}

fn load_ignored(dir: Option<&Path>) -> HashSet<String> {
    dir.map(|d| d.join(IGNORED_FILE))
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or_default()
        .into_iter()
        .collect()
}

fn save_ignored(dir: Option<&Path>, set: &HashSet<String>) -> Result<(), String> {
    let Some(base) = dir else {
        return Ok(());
    };
    let mut list: Vec<String> = set.iter().cloned().collect();
    list.sort();
    secrets::write_json_atomic(&base.join(IGNORED_FILE), &list);
    Ok(())
}

fn load_skipped_versions(dir: Option<&Path>) -> BTreeMap<String, String> {
    dir.map(|d| d.join(SKIPPED_VERSIONS_FILE))
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str::<BTreeMap<String, String>>(&raw).ok())
        .unwrap_or_default()
}

fn save_skipped_versions(dir: Option<&Path>, map: &BTreeMap<String, String>) -> Result<(), String> {
    let Some(base) = dir else {
        return Ok(());
    };
    secrets::write_json_atomic(&base.join(SKIPPED_VERSIONS_FILE), map);
    Ok(())
}

pub fn strip_ansi_and_progress(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for ch in chars.by_ref() {
                    if ch.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

pub fn parse_winget_table(stdout: &str, ignored: &HashSet<String>) -> Vec<WingetUpgrade> {
    let cleaned = strip_ansi_and_progress(stdout);
    // WinGet writes spinner frames separated by \r before the real header line; take the segment after the last \r on each line.
    let lines: Vec<&str> = cleaned
        .lines()
        .map(|l| l.rsplit('\r').next().unwrap_or(l))
        .collect();
    let Some(sep_idx) = lines
        .iter()
        .position(|l| l.trim().len() >= 10 && l.trim().chars().all(|c| c == '-'))
    else {
        return Vec::new();
    };
    let header_offsets = sep_idx
        .checked_sub(1)
        .and_then(|idx| lines.get(idx))
        .and_then(|hdr| detect_header_offsets(hdr));

    let mut upgrades = Vec::new();
    for line in lines.iter().skip(sep_idx + 1) {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || (trimmed.len() >= 10 && trimmed.chars().all(|c| c == '-'))
            || trimmed.ends_with("upgrades available.")
            || trimmed.ends_with("upgrade available.")
            || trimmed.contains("package(s) have version numbers")
            || trimmed.contains("package(s) have pins")
            || trimmed.starts_with("The following packages")
        {
            continue;
        }
        let cols: Vec<String> = split_columns(line, header_offsets.as_deref());
        if cols.len() >= 4 {
            if cols[0].eq_ignore_ascii_case("Name") && cols[1].eq_ignore_ascii_case("Id") {
                continue;
            }
            let id = cols[1].clone();
            if !valid_winget_id(&id) {
                continue;
            }
            // Filter out WinGet's classic false-positive "Unknown" installed-version entries
            if cols[2].eq_ignore_ascii_case("unknown") || cols[3].eq_ignore_ascii_case("unknown") {
                continue;
            }
            upgrades.push(WingetUpgrade {
                name: cols[0].clone(),
                ignored: ignored.contains(&id),
                id,
                version: cols[2].clone(),
                available: cols[3].clone(),
                source: cols.get(4).cloned().unwrap_or_else(|| "winget".to_owned()),
                skipped: false,
                likely_false_positive: false,
                false_positive_reason: None,
                release_date: None,
                installer_type: None,
                launch_target: None,
            });
        }
    }
    upgrades
}

fn detect_header_offsets(header: &str) -> Option<Vec<usize>> {
    let chars: Vec<char> = header.chars().collect();
    let mut starts = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && chars[i] == ' ' {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        starts.push(i);
        while i < chars.len() && chars[i] != ' ' {
            i += 1;
        }
    }
    (starts.len() >= 4).then_some(starts)
}

fn split_columns(line: &str, offsets: Option<&[usize]>) -> Vec<String> {
    let trimmed = line.trim();
    let mut out = Vec::new();
    let bytes = trimmed.as_bytes();
    let mut start = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b' ' {
            let mut j = i;
            while j < bytes.len() && bytes[j] == b' ' {
                j += 1;
            }
            if j - i >= 2 {
                let piece = trimmed[start..i].trim();
                if !piece.is_empty() {
                    out.push(piece.to_owned());
                }
                start = j;
            }
            i = j;
        } else {
            i += 1;
        }
    }
    let tail = trimmed[start..].trim();
    if !tail.is_empty() {
        out.push(tail.to_owned());
    }
    let expected_cols = offsets.map_or(4, |c| c.len().max(4));
    if out.len() >= expected_cols {
        return out;
    }
    // Fallback when a truncated `…` Name (or Id) leaves only 1 space before the next column.
    if let Some(cols) = offsets {
        let chars: Vec<char> = line.chars().collect();
        if chars.len() > cols[3] {
            let mut sliced = Vec::with_capacity(cols.len());
            for (idx, &begin) in cols.iter().enumerate() {
                let end = cols
                    .get(idx + 1)
                    .copied()
                    .unwrap_or(chars.len())
                    .min(chars.len());
                if begin < end {
                    let s: String = chars[begin..end].iter().collect();
                    let t = s.trim();
                    if !t.is_empty() {
                        sliced.push(t.to_owned());
                    }
                }
            }
            if sliced.len() >= 4 {
                return sliced;
            }
        }
    }
    out
}

fn find_installed_match<'a>(
    apps: &'a [installed_apps::InstalledApp],
    pkg_name: &str,
    pkg_id: &str,
) -> Option<&'a installed_apps::InstalledApp> {
    let clean_name = pkg_name.trim_end_matches('…').trim().to_ascii_lowercase();
    let id_tail = pkg_id
        .rsplit('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    apps.iter()
        .find(|a| {
            let low = a.name.to_ascii_lowercase();
            !clean_name.is_empty()
                && (low == clean_name
                    || low.starts_with(&clean_name)
                    || clean_name.starts_with(&low))
        })
        .or_else(|| {
            (id_tail.len() >= 4).then(|| {
                apps.iter().find(|a| {
                    a.name
                        .to_ascii_lowercase()
                        .replace(' ', "")
                        .contains(&id_tail)
                })
            })?
        })
}

#[derive(Debug, Default, Clone)]
struct WingetShowMeta {
    release_date: Option<String>,
    installer_type: Option<String>,
}

fn parse_ymd_to_days(ymd: &str) -> Option<i64> {
    let mut parts = ymd.trim().split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some()
        || !(1970..=2200).contains(&y)
        || !(1..=12).contains(&m)
        || !(1..=31).contains(&d)
    {
        return None;
    }
    let y = y - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

fn days_to_ymd(days: i64) -> String {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = y + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn exe_modified_days(path: &str) -> Option<i64> {
    let secs = fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some((secs / 86_400) as i64)
}

fn parse_winget_show_metadata(stdout: &str) -> WingetShowMeta {
    let cleaned = strip_ansi_and_progress(stdout);
    let mut meta = WingetShowMeta::default();
    for raw_line in cleaned.lines() {
        let line = raw_line.rsplit('\r').next().unwrap_or(raw_line).trim();
        if meta.release_date.is_none()
            && let Some(rest) = line.strip_prefix("Release Date:")
        {
            let val = rest.trim();
            if parse_ymd_to_days(val).is_some() {
                meta.release_date = Some(val.to_owned());
            }
        }
        if meta.installer_type.is_none()
            && let Some(rest) = line.strip_prefix("Installer Type:")
        {
            let val = rest.trim();
            if !val.is_empty() {
                meta.installer_type = Some(val.to_owned());
            }
        }
        if meta.release_date.is_some() && meta.installer_type.is_some() {
            break;
        }
    }
    meta
}

fn fetch_winget_show_meta(id: &str) -> WingetShowMeta {
    if !valid_winget_id(id) {
        return WingetShowMeta::default();
    }
    let Ok(out) = run_winget_with_timeout(
        &[
            "show",
            "--id",
            id,
            "--exact",
            "--source",
            "winget",
            "--accept-source-agreements",
            "--disable-interactivity",
        ],
        Duration::from_secs(12),
    ) else {
        return WingetShowMeta::default();
    };
    if out.timed_out {
        return WingetShowMeta::default();
    }
    parse_winget_show_metadata(&out.stdout)
}

fn leading_major(ver: &str) -> Option<u32> {
    let trimmed = ver.trim().trim_start_matches(['v', 'V']);
    let head = trimmed.split('.').next()?;
    let digits: String = head.chars().take_while(|c| c.is_ascii_digit()).collect();
    (!digits.is_empty()).then(|| digits.parse().ok()).flatten()
}

struct FalsePositiveContext<'a> {
    installed_version: &'a str,
    available_version: &'a str,
    installed_exe_days: Option<i64>,
    release_date: Option<&'a str>,
    installer_type: Option<&'a str>,
    app_scope: Option<&'a str>,
    install_location: Option<&'a str>,
    uninstall_string: Option<&'a str>,
}

fn evaluate_false_positive(ctx: &FalsePositiveContext<'_>) -> Option<String> {
    let mut reasons = Vec::new();
    if let (Some(exe_d), Some(rel_str)) = (ctx.installed_exe_days, ctx.release_date)
        && let Some(rel_d) = parse_ymd_to_days(rel_str)
    {
        let diff = exe_d - rel_d;
        if diff > 7 {
            reasons.push(format!(
                "Installed binary ({}) is {diff}d newer than WinGet release ({rel_str})",
                days_to_ymd(exe_d)
            ));
        }
    }
    if let Some(itype) = ctx.installer_type
        && (itype.eq_ignore_ascii_case("wix") || itype.eq_ignore_ascii_case("msi"))
    {
        let per_user = ctx
            .app_scope
            .is_some_and(|s| s.eq_ignore_ascii_case("Current User"))
            || ctx
                .install_location
                .is_some_and(|p| p.to_ascii_lowercase().contains(r"\appdata\local\"));
        let is_msi = ctx
            .uninstall_string
            .is_some_and(|u| u.to_ascii_lowercase().contains("msiexec"));
        if per_user && !is_msi {
            reasons.push(format!(
                "Per-user non-MSI install vs WinGet {itype} package"
            ));
        }
    }
    if leading_major(ctx.installed_version) == Some(0)
        && leading_major(ctx.available_version).is_some_and(|m| m >= 1)
    {
        reasons.push(format!(
            "Installed {} appears to be a 0.x preview/rewrite track vs WinGet {}",
            ctx.installed_version, ctx.available_version
        ));
    }
    (!reasons.is_empty()).then(|| reasons.join(" · "))
}

struct TimedOutput {
    code: Option<i32>,
    success: bool,
    stdout: String,
    stderr: String,
    timed_out: bool,
}

pub fn clean_winget_stream_line(raw: &str) -> Option<String> {
    let cleaned = strip_ansi_and_progress(raw);
    let no_eol = cleaned.trim_end_matches(['\r', '\n']);
    let tail = no_eol.rsplit('\r').next().unwrap_or(no_eol);
    let mut normalized = String::with_capacity(tail.len());
    let mut prev_space = false;
    for ch in tail.chars() {
        if matches!(
            ch,
            '█' | '▓'
                | '▒'
                | '░'
                | '▀'
                | '▄'
                | '■'
                | '▉'
                | '▊'
                | '▋'
                | '▌'
                | '▍'
                | '▎'
                | '▏'
        ) {
            if !prev_space && !normalized.is_empty() {
                normalized.push(' ');
                prev_space = true;
            }
            continue;
        }
        if ch.is_whitespace() {
            if !prev_space && !normalized.is_empty() {
                normalized.push(' ');
                prev_space = true;
            }
        } else {
            normalized.push(ch);
            prev_space = false;
        }
    }
    let trimmed = normalized.trim();
    if trimmed.len() <= 2 || !trimmed.chars().any(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(trimmed.to_owned())
}

fn is_winget_progress_meter_line(line: &str) -> bool {
    line.contains(" KB / ")
        || line.contains(" MB / ")
        || line.contains(" GB / ")
        || line.contains(" B / ")
        || (line.ends_with('%') && line.len() <= 8)
}

struct StreamState {
    last_emit: Instant,
    last_line: String,
    last_meter_at: Option<Instant>,
}

fn read_stream_chunks<R: Read>(mut reader: R, on_line: &(dyn Fn(&str) + Sync)) -> String {
    let mut raw = Vec::new();
    let mut pending = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        match reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let chunk = &buf[..n];
                raw.extend_from_slice(chunk);
                for &b in chunk {
                    if b == b'\n' || b == b'\r' {
                        if !pending.is_empty() {
                            let s = String::from_utf8_lossy(&pending);
                            on_line(&s);
                            pending.clear();
                        }
                    } else {
                        pending.push(b);
                    }
                }
            }
        }
    }
    if !pending.is_empty() {
        let s = String::from_utf8_lossy(&pending);
        on_line(&s);
    }
    String::from_utf8_lossy(&raw).into_owned()
}

fn run_winget_streaming(
    args: &[&str],
    timeout: Duration,
    heartbeat_label: &str,
    on_line: &(dyn Fn(&str) + Sync),
) -> Result<TimedOutput, String> {
    let mut cmd = Command::new("winget.exe");
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed launching WinGet CLI: {e}"))?;
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let state = Mutex::new(StreamState {
        last_emit: Instant::now(),
        last_line: String::new(),
        last_meter_at: None,
    });
    let emit_clean = |raw_line: &str| {
        let Some(cleaned) = clean_winget_stream_line(raw_line) else {
            return;
        };
        let should_emit = {
            let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
            let throttled = guard.last_line == cleaned
                || (is_winget_progress_meter_line(&cleaned)
                    && guard
                        .last_meter_at
                        .is_some_and(|t| t.elapsed() < Duration::from_millis(2500)));
            if throttled {
                false
            } else {
                guard.last_emit = Instant::now();
                if is_winget_progress_meter_line(&cleaned) {
                    guard.last_meter_at = Some(Instant::now());
                }
                guard.last_line = cleaned.clone();
                true
            }
        };
        if should_emit {
            on_line(&cleaned);
        }
    };

    let start = Instant::now();
    let mut timed_out = false;
    let mut status = None;
    let (stdout, stderr) = thread::scope(|s| {
        let h_out = s.spawn(|| match stdout_pipe {
            Some(r) => read_stream_chunks(r, &emit_clean),
            None => String::new(),
        });
        let h_err = s.spawn(|| match stderr_pipe {
            Some(r) => read_stream_chunks(r, &emit_clean),
            None => String::new(),
        });

        loop {
            match child.try_wait() {
                Ok(Some(st)) => {
                    status = Some(st);
                    break;
                }
                Ok(None) => {
                    if start.elapsed() >= timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        timed_out = true;
                        break;
                    }
                    let need_heartbeat = {
                        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                        if guard.last_emit.elapsed() >= Duration::from_secs(30) {
                            guard.last_emit = Instant::now();
                            true
                        } else {
                            false
                        }
                    };
                    if need_heartbeat {
                        on_line(&format!(
                            "Still running {heartbeat_label} ({}s elapsed)…",
                            start.elapsed().as_secs()
                        ));
                    }
                    thread::sleep(Duration::from_millis(120));
                }
                Err(e) => {
                    let _ = child.kill();
                    let _ = h_out.join();
                    let _ = h_err.join();
                    return Err(format!("WinGet wait error: {e}"));
                }
            }
        }
        Ok((
            h_out.join().unwrap_or_default(),
            h_err.join().unwrap_or_default(),
        ))
    })?;

    Ok(TimedOutput {
        code: status.and_then(|s| s.code()),
        success: status.is_some_and(|s| s.success()),
        stdout,
        stderr,
        timed_out,
    })
}

fn run_winget_with_timeout(args: &[&str], timeout: Duration) -> Result<TimedOutput, String> {
    let mut cmd = Command::new("winget.exe");
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed launching WinGet CLI: {e}"))?;
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let h_out = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut r) = stdout_pipe {
            let _ = r.read_to_end(&mut buf);
        }
        buf
    });
    let h_err = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut r) = stderr_pipe {
            let _ = r.read_to_end(&mut buf);
        }
        buf
    });

    let start = Instant::now();
    let mut status = None;
    let mut timed_out = false;
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                status = Some(st);
                break;
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    timed_out = true;
                    break;
                }
                thread::sleep(Duration::from_millis(120));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(format!("WinGet wait error: {e}"));
            }
        }
    }

    let stdout_bytes = h_out.join().unwrap_or_default();
    let stderr_bytes = h_err.join().unwrap_or_default();
    Ok(TimedOutput {
        code: status.and_then(|s| s.code()),
        success: status.is_some_and(|s| s.success()),
        stdout: String::from_utf8_lossy(&stdout_bytes).into_owned(),
        stderr: String::from_utf8_lossy(&stderr_bytes).into_owned(),
        timed_out,
    })
}

pub fn scan(dir: Option<&Path>) -> UpdateScan {
    let ignored = load_ignored(dir);
    let skipped_versions = load_skipped_versions(dir);
    // Run WinGet upgrade scan, installed-app inventory, PowerShell 7 check, and CoreWatch release check in parallel!
    let ((winget_available, winget_error, mut upgrades), installed, powershell, corewatch) =
        thread::scope(|s| {
            let h_wg = s.spawn(|| {
                // Query --source winget explicitly to avoid activating the msstore COM/WinRT broker
                // (which triggers DistributedCOM 10016 warnings and store errors, especially when elevated).
                match run_winget_with_timeout(
                    &[
                        "upgrade",
                        "--source",
                        "winget",
                        "--accept-source-agreements",
                        "--disable-interactivity",
                    ],
                    Duration::from_secs(45),
                ) {
                    Ok(out) if out.timed_out => (
                        true,
                        Some("WinGet upgrade scan timed out after 45s. Retry Scan Updates.".into()),
                        Vec::new(),
                    ),
                    Ok(out) => {
                        let list = parse_winget_table(&out.stdout, &ignored);
                        let err = if list.is_empty() && !out.success {
                            let stderr = out.stderr.trim().to_owned();
                            let fallback = if stderr.is_empty() {
                                out.stdout.trim().to_owned()
                            } else {
                                stderr
                            };
                            (!fallback.is_empty()).then_some(fallback)
                        } else {
                            None
                        };
                        (true, err, list)
                    }
                    Err(e) => (false, Some(e), Vec::new()),
                }
            });
            let h_apps = s.spawn(installed_apps::list);
            let h_ps = s.spawn(|| dashboard_runtimes::powershell_update().ok());
            let h_cw = s.spawn(|| app_settings::release_status().ok());
            (
                h_wg.join()
                    .unwrap_or((false, Some("WinGet worker failed".into()), Vec::new())),
                h_apps.join().unwrap_or_default(),
                h_ps.join().ok().flatten(),
                h_cw.join().ok().flatten(),
            )
        });

    let meta_count = upgrades.len().min(16);
    let metas: Vec<WingetShowMeta> = if meta_count > 0 {
        thread::scope(|s| {
            let handles: Vec<_> = upgrades[..meta_count]
                .iter()
                .map(|u| s.spawn(|| fetch_winget_show_meta(&u.id)))
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap_or_default())
                .collect()
        })
    } else {
        Vec::new()
    };

    for (idx, up) in upgrades.iter_mut().enumerate() {
        up.skipped = skipped_versions
            .get(&up.id)
            .is_some_and(|v| v == &up.available);
        let matched = find_installed_match(&installed, &up.name, &up.id);
        let install_loc = matched.map(|m| m.install_location.as_str()).unwrap_or("");
        up.launch_target =
            app_installer::resolve_launch_target(Some(&up.id), &up.name, install_loc)
                .or_else(|| matched.and_then(|m| m.launch_target.clone()));

        let meta = metas.get(idx).cloned().unwrap_or_default();
        let exe_days = up.launch_target.as_deref().and_then(exe_modified_days);
        let fp_reason = evaluate_false_positive(&FalsePositiveContext {
            installed_version: &up.version,
            available_version: &up.available,
            installed_exe_days: exe_days,
            release_date: meta.release_date.as_deref(),
            installer_type: meta.installer_type.as_deref(),
            app_scope: matched.map(|m| m.scope.as_str()),
            install_location: matched.map(|m| m.install_location.as_str()),
            uninstall_string: matched.map(|m| m.uninstall_string.as_str()),
        });
        up.release_date = meta.release_date;
        up.installer_type = meta.installer_type;
        up.likely_false_positive = fp_reason.is_some();
        up.false_positive_reason = fp_reason;
    }

    let mut ignored_ids: Vec<String> = ignored.into_iter().collect();
    ignored_ids.sort();

    UpdateScan {
        winget_available,
        winget_error,
        upgrades,
        ignored_ids,
        skipped_versions,
        powershell,
        corewatch,
    }
}

fn valid_winget_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('-')
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

fn clean_winget_tail(raw: &str) -> String {
    let cleaned = strip_ansi_and_progress(raw);
    let lines: Vec<&str> = cleaned
        .lines()
        .map(|l| l.rsplit('\r').next().unwrap_or(l).trim())
        .filter(|l| !l.is_empty() && l.len() > 2)
        .collect();
    let tail_start = lines.len().saturating_sub(3);
    lines[tail_start..].join(" | ")
}

fn classify_winget_upgrade_result(
    clean_id: &str,
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
) -> Result<String, String> {
    const EXIT_REBOOT_3010: i32 = 3010;
    const EXIT_MSI_CANCELED_1602: i32 = 1602;
    const EXIT_MSI_FATAL_1603: i32 = 1603;
    const EXIT_MSI_BUSY_1618: i32 = 1618;
    const WINGET_REBOOT_REQUIRED: i32 = -1978334962; // 0x8A15010E
    const WINGET_UPDATE_NOT_APPLICABLE: i32 = -1978335189; // 0x8A15002B
    const WINGET_NO_APPLICABLE_INSTALLER: i32 = -1978335212; // 0x8A150014
    const WINGET_INSTALLER_HASH_MISMATCH: i32 = -1978335188; // 0x8A15002C
    const WINGET_ALREADY_INSTALLED: i32 = -1978335135; // 0x8A150061
    const WINGET_VERSION_NOT_NEWER: i32 = -1978334955; // 0x8A150115
    const WINGET_INSTALLER_FAIL: i32 = -1978335207; // 0x8A150019
    const WINGET_APP_IN_USE: i32 = -1978334963; // 0x8A15010D
    const WINGET_NEEDS_ADMIN: i32 = -1978335146; // 0x8A150056
    const WINGET_ELEVATION_REQUIRED: i32 = -1978334967; // 0x8A150109

    match code {
        Some(0) => Ok(format!("Upgraded {clean_id} via WinGet.")),
        Some(WINGET_ALREADY_INSTALLED | WINGET_VERSION_NOT_NEWER) => {
            Ok(format!("WinGet reports {clean_id} is already up to date."))
        }
        Some(EXIT_REBOOT_3010 | WINGET_REBOOT_REQUIRED) => Ok(format!(
            "Upgraded {clean_id} via WinGet (reboot required to finish)."
        )),
        Some(EXIT_MSI_CANCELED_1602) => Err(format!(
            "Upgrade for {clean_id} was canceled (exit code 1602)."
        )),
        Some(EXIT_MSI_FATAL_1603) => Err(format!(
            "{clean_id} installer exited with fatal error 1603 (app may still be running or a Windows reboot is pending) — close the app or use >_ Terminal."
        )),
        Some(EXIT_MSI_BUSY_1618) => Err(format!(
            "Another Windows Installer (MSI) setup was in progress while upgrading {clean_id} (code 1618) — retry after it finishes."
        )),
        Some(WINGET_UPDATE_NOT_APPLICABLE) => Err(format!(
            "WinGet reports no applicable silent upgrade for {clean_id} (this app likely self-updates — click ▶ Launch to update inside the app, or use >_ Terminal)."
        )),
        Some(WINGET_NO_APPLICABLE_INSTALLER) => Err(format!(
            "WinGet found no compatible silent installer for {clean_id} — try >_ Terminal or ▶ Launch."
        )),
        Some(WINGET_INSTALLER_HASH_MISMATCH) => Err(format!(
            "{clean_id} failed WinGet SHA-256 hash check (vendor updated installer ahead of WinGet manifest) — try ▶ Launch or retry later."
        )),
        Some(WINGET_INSTALLER_FAIL | WINGET_APP_IN_USE) => {
            let detail = clean_winget_tail(stdout);
            Err(format!(
                "{clean_id} could not upgrade silently (app may be running or needs interactive setup) — try >_ Terminal or ▶ Launch.{}",
                if detail.is_empty() {
                    String::new()
                } else {
                    format!(" [{detail}]")
                }
            ))
        }
        Some(WINGET_NEEDS_ADMIN | WINGET_ELEVATION_REQUIRED) => Err(format!(
            "{clean_id} requires Administrator elevation — try >_ Terminal or run RustCoreWatch as Admin."
        )),
        _ => {
            let detail = clean_winget_tail(if stdout.trim().is_empty() {
                stderr
            } else {
                stdout
            });
            let code_label =
                code.map_or_else(|| "unknown".into(), |c| format!("0x{:08X}", c as u32));
            Err(format!(
                "WinGet upgrade for {clean_id} failed ({code_label}): {detail}"
            ))
        }
    }
}

fn normalize_ver_segments(v: &str) -> Vec<&str> {
    let trimmed = v.trim().trim_start_matches(['v', 'V']);
    let mut parts: Vec<&str> = trimmed.split(['.', '-', '+']).collect();
    while parts.len() > 1 && matches!(parts.last(), Some(&"0")) {
        parts.pop();
    }
    parts
}

fn versions_match(a: &str, b: &str) -> bool {
    let sa = normalize_ver_segments(a);
    let sb = normalize_ver_segments(b);
    !sa.is_empty()
        && sa
            .iter()
            .zip(sb.iter())
            .all(|(x, y)| x.eq_ignore_ascii_case(y))
        && sa.len() == sb.len()
}

pub fn parse_winget_list_version(stdout: &str, clean_id: &str) -> Option<String> {
    let stripped = strip_ansi_and_progress(stdout);
    let clean_low = clean_id.trim().to_ascii_lowercase();
    let mut offsets: Option<Vec<usize>> = None;
    let mut in_table = false;
    for raw in stripped.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !in_table && trimmed.contains("Id") && trimmed.contains("Version") {
            offsets = detect_header_offsets(raw);
            continue;
        }
        if !in_table && trimmed.len() >= 10 && trimmed.chars().all(|c| c == '-') {
            in_table = true;
            continue;
        }
        if !in_table {
            continue;
        }
        let cols = split_columns(raw, offsets.as_deref());
        if cols.len() >= 3 && cols[1].eq_ignore_ascii_case(&clean_low) {
            let ver = cols[2].trim();
            if !ver.is_empty() && ver != "Unknown" {
                return Some(ver.to_owned());
            }
        }
    }
    None
}

fn read_installed_version_for_package(clean_id: &str, name_hint: Option<&str>) -> Option<String> {
    if let Ok(out) = run_winget_with_timeout(
        &[
            "list",
            "--id",
            clean_id,
            "--exact",
            "--source",
            "winget",
            "--accept-source-agreements",
            "--disable-interactivity",
        ],
        Duration::from_secs(15),
    ) && !out.timed_out
        && let Some(ver) = parse_winget_list_version(&out.stdout, clean_id)
    {
        return Some(ver);
    }
    let apps = installed_apps::list();
    let matched = find_installed_match(&apps, name_hint.unwrap_or(""), clean_id)?;
    let v = matched.version.trim();
    (!v.is_empty()).then(|| v.to_owned())
}

pub fn classify_post_upgrade_outcome(
    clean_id: &str,
    prev_ver: Option<&str>,
    after_ver: Option<&str>,
    target_ver: Option<&str>,
    reboot_required: bool,
) -> (&'static str, String) {
    if reboot_required {
        let ver_note = after_ver
            .map(|a| format!(" (installed: {a})"))
            .unwrap_or_default();
        return (
            "Restart required",
            format!(
                "[Restart required] Upgraded {clean_id} via WinGet — reboot Windows to finish applying{ver_note}."
            ),
        );
    }
    let Some(after) = after_ver.map(str::trim).filter(|s| !s.is_empty()) else {
        return (
            "Version unavailable",
            format!(
                "[Version unavailable] {clean_id} installer exited 0, but installed version could not be re-read — click Scan Updates to confirm."
            ),
        );
    };
    if let Some(target) = target_ver.map(str::trim).filter(|s| !s.is_empty())
        && versions_match(after, target)
    {
        return (
            "Verified",
            format!("[Verified] Upgraded {clean_id} → v{after} (confirmed installed)."),
        );
    }
    if let Some(prev) = prev_ver.map(str::trim).filter(|s| !s.is_empty()) {
        if versions_match(after, prev) {
            return (
                "Version unchanged",
                format!(
                    "[Version unchanged] {clean_id} installer finished, but installed version is still {after} — try >_ Terminal or ▶ Launch."
                ),
            );
        }
        return (
            "Verified",
            format!("[Verified] Upgraded {clean_id} ({prev} → {after})."),
        );
    }
    (
        "Verified",
        format!("[Verified] Upgraded {clean_id} (installed version: v{after})."),
    )
}

#[allow(clippy::too_many_arguments)]
fn upgrade_one_streaming(
    clean: &str,
    name_hint: Option<&str>,
    prev_ver: Option<&str>,
    target_ver: Option<&str>,
    batch_index: Option<usize>,
    batch_total: Option<usize>,
    emit: &(dyn Fn(UpdateProgressEvent) + Sync),
) -> Result<String, String> {
    if !valid_winget_id(clean) {
        return Err(format!("Invalid WinGet package identifier: {clean}"));
    }
    let started = Instant::now();
    let display = name_hint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(clean);
    let prefix = match (batch_index, batch_total) {
        (Some(idx), Some(tot)) if tot > 0 => format!("[{idx}/{tot}] "),
        _ => String::new(),
    };
    let ver_span = match (prev_ver, target_ver) {
        (Some(a), Some(b)) => format!(" {a} → {b}"),
        _ => String::new(),
    };
    emit(UpdateProgressEvent {
        kind: "package_start",
        id: Some(clean.to_owned()),
        name: Some(display.to_owned()),
        index: batch_index,
        total: batch_total,
        outcome: None,
        message: format!("{prefix}Upgrading {display} ({clean}){ver_span}…"),
    });

    let baseline_ver = prev_ver
        .map(str::to_owned)
        .or_else(|| read_installed_version_for_package(clean, name_hint));

    let args = [
        "upgrade",
        "--id",
        clean,
        "--exact",
        "--source",
        "winget",
        "--silent",
        "--accept-package-agreements",
        "--accept-source-agreements",
        "--disable-interactivity",
    ];
    let emit_line = |line: &str| {
        emit(UpdateProgressEvent {
            kind: "log",
            id: Some(clean.to_owned()),
            name: Some(display.to_owned()),
            index: batch_index,
            total: batch_total,
            outcome: None,
            message: line.to_owned(),
        });
    };

    let mut out = run_winget_streaming(&args, Duration::from_secs(600), display, &emit_line)?;
    if out.code == Some(1618) {
        emit_line("Windows Installer busy (code 1618) — waiting 4s and retrying once…");
        thread::sleep(Duration::from_secs(4));
        out = run_winget_streaming(&args, Duration::from_secs(600), display, &emit_line)?;
    }

    let elapsed_s = started.elapsed().as_secs();
    if out.timed_out {
        let msg = format!(
            "Silent WinGet upgrade for {clean} timed out after 600s (installer may be waiting on a prompt or open app — close the app or use >_ Terminal)."
        );
        emit(UpdateProgressEvent {
            kind: "package_done",
            id: Some(clean.to_owned()),
            name: Some(display.to_owned()),
            index: batch_index,
            total: batch_total,
            outcome: Some("Failed".into()),
            message: format!("{prefix}Failed {display} ({elapsed_s}s): {msg}"),
        });
        return Err(msg);
    }

    if let Err(err) = classify_winget_upgrade_result(clean, out.code, &out.stdout, &out.stderr) {
        emit(UpdateProgressEvent {
            kind: "package_done",
            id: Some(clean.to_owned()),
            name: Some(display.to_owned()),
            index: batch_index,
            total: batch_total,
            outcome: Some("Failed".into()),
            message: format!("{prefix}Failed {display} ({elapsed_s}s): {err}"),
        });
        return Err(err);
    }

    emit_line(&format!("Verifying installed version for {clean}…"));
    let reboot_required = matches!(out.code, Some(3010 | -1978334962));
    let after_ver = read_installed_version_for_package(clean, name_hint);
    let (outcome, verified_msg) = classify_post_upgrade_outcome(
        clean,
        baseline_ver.as_deref(),
        after_ver.as_deref(),
        target_ver,
        reboot_required,
    );
    emit(UpdateProgressEvent {
        kind: "package_done",
        id: Some(clean.to_owned()),
        name: Some(display.to_owned()),
        index: batch_index,
        total: batch_total,
        outcome: Some(outcome.to_owned()),
        message: format!("{prefix}{verified_msg} ({elapsed_s}s)"),
    });
    Ok(verified_msg)
}

fn find_windows_terminal() -> Option<PathBuf> {
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let wt = dir.join("wt.exe");
            if wt.is_file() {
                return Some(wt);
            }
        }
    }
    std::env::var("LOCALAPPDATA")
        .ok()
        .map(|l| PathBuf::from(l).join(r"Microsoft\WindowsApps\wt.exe"))
        .filter(|p| p.is_file())
}

fn upgrade_interactive(clean: &str) -> Result<String, String> {
    if !valid_winget_id(clean) {
        return Err(format!("Invalid WinGet package identifier: {clean}"));
    }
    let winget_cmd = format!(
        "winget upgrade --id {clean} --exact --source winget --interactive --accept-package-agreements --accept-source-agreements"
    );
    if let Some(wt) = find_windows_terminal() {
        Command::new(wt)
            .args(["cmd", "/K", &winget_cmd])
            .spawn()
            .map_err(|e| format!("Failed launching Windows Terminal: {e}"))?;
    } else {
        Command::new("cmd.exe")
            .args(["/C", "start", "", "cmd.exe", "/K", &winget_cmd])
            .spawn()
            .map_err(|e| format!("Failed launching interactive terminal: {e}"))?;
    }
    Ok(format!(
        "Opened interactive WinGet terminal upgrade for {clean}."
    ))
}

pub fn execute_with_progress(
    dir: Option<&Path>,
    action: UpdateAction,
    emit: &(dyn Fn(UpdateProgressEvent) + Sync),
) -> Result<String, String> {
    match action {
        UpdateAction::UpgradePackage {
            id,
            name,
            installed_version,
            target_version,
            batch_index,
            batch_total,
        } => upgrade_one_streaming(
            id.trim(),
            name.as_deref(),
            installed_version.as_deref(),
            target_version.as_deref(),
            batch_index,
            batch_total,
            emit,
        ),
        UpdateAction::UpgradeInteractive { id } => upgrade_interactive(id.trim()),
        UpdateAction::UpgradeBatch { ids } => {
            if ids.is_empty() {
                return Err("Select at least one package to upgrade.".into());
            }
            let total = ids.len().min(25);
            let mut ok = 0usize;
            let mut lines = Vec::new();
            for (idx, id) in ids.iter().take(25).enumerate() {
                let clean = id.trim();
                match upgrade_one_streaming(
                    clean,
                    None,
                    None,
                    None,
                    Some(idx + 1),
                    Some(total),
                    emit,
                ) {
                    Ok(msg) => {
                        if !msg.starts_with("[Version unchanged]") {
                            ok += 1;
                        }
                        lines.push(msg);
                    }
                    Err(e) => lines.push(format!("[FAIL] {clean}: {e}")),
                }
            }
            let summary = format!(
                "Batch upgrade complete: {ok}/{total} verified.\n{}",
                lines.join("\n")
            );
            emit(UpdateProgressEvent {
                kind: "batch_done",
                id: None,
                name: None,
                index: Some(total),
                total: Some(total),
                outcome: Some(if ok == total { "Verified" } else { "Partial" }.into()),
                message: format!("Batch upgrade complete: {ok}/{total} verified."),
            });
            Ok(summary)
        }
        UpdateAction::ToggleIgnore { id, ignored } => {
            let mut set = load_ignored(dir);
            if ignored {
                set.insert(id.clone());
            } else {
                set.remove(&id);
            }
            save_ignored(dir, &set)?;
            Ok(if ignored {
                format!("Pinned/ignored updates for '{id}'.")
            } else {
                format!("Unpinned '{id}'.")
            })
        }
        UpdateAction::SkipVersion { id, version } => {
            let mut map = load_skipped_versions(dir);
            map.insert(id.clone(), version.clone());
            save_skipped_versions(dir, &map)?;
            Ok(format!(
                "Skipped '{id}' v{version} (will alert again if a newer version is released)."
            ))
        }
        UpdateAction::UnskipVersion { id } => {
            let mut map = load_skipped_versions(dir);
            map.remove(&id);
            save_skipped_versions(dir, &map)?;
            Ok(format!("Cleared skipped version for '{id}'."))
        }
        UpdateAction::Launch { target } => app_installer::launch_app(&target),
        UpdateAction::OpenWindowsUpdate => {
            crate::dashboard_actions::shell_open("ms-settings:windowsupdate", None, false)?;
            Ok("Opened Windows Update Settings.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_winget_upgrade_table_with_ansi_spinners() {
        let sample = "\
   - \r   \\ \rName                 Id                  Version  Available  Source
-------------------------------------------------------------------
\x1b[0mGit                  Git.Git             2.45.0   2.47.1     winget
Visual Studio Code   Microsoft.VSCode    1.92.0   1.96.2     winget
2 upgrades available.

The following packages have an upgrade available, but require explicit targeting for upgrade:
Name                 Id                  Version  Available  Source
-------------------------------------------------------------------
Long Truncated Name… Foo.Bar.Pkg         1.0.0    1.1.0      winget
";
        let mut ignored = HashSet::new();
        ignored.insert("Git.Git".into());
        let rows = parse_winget_table(sample, &ignored);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].id, "Git.Git");
        assert!(rows[0].ignored);
        assert_eq!(rows[1].available, "1.96.2");
        assert!(!rows[1].ignored);
        assert_eq!(rows[2].id, "Foo.Bar.Pkg");
    }

    #[test]
    fn winget_exit_codes_classify_reboot_self_update_and_elevation() {
        assert!(classify_winget_upgrade_result("Pkg.A", Some(0), "", "").is_ok());
        let reboot = classify_winget_upgrade_result("Pkg.A", Some(3010), "", "").unwrap();
        assert!(reboot.contains("reboot required"));

        let not_app =
            classify_winget_upgrade_result("Docker.DockerDesktop", Some(-1978335189), "", "")
                .unwrap_err();
        assert!(not_app.contains("Launch"));

        let admin =
            classify_winget_upgrade_result("Microsoft.PowerShell", Some(-1978334967), "", "")
                .unwrap_err();
        assert!(admin.contains("Administrator"));

        let already = classify_winget_upgrade_result("Git.Git", Some(-1978335135), "", "").unwrap();
        assert!(already.contains("already up to date"));

        let hash_err =
            classify_winget_upgrade_result("Vendor.App", Some(-1978335188), "", "").unwrap_err();
        assert!(hash_err.contains("hash check"));

        let fatal = classify_winget_upgrade_result("App.X", Some(1603), "", "").unwrap_err();
        assert!(fatal.contains("1603"));

        let busy = classify_winget_upgrade_result("App.Y", Some(1618), "", "").unwrap_err();
        assert!(busy.contains("1618"));
    }

    #[test]
    fn cleans_winget_stream_lines_and_filters_spinner_noise() {
        assert_eq!(clean_winget_stream_line("   - \r   \\ \r  "), None);
        assert_eq!(clean_winget_stream_line("████████████████"), None);
        assert_eq!(
            clean_winget_stream_line("\x1b[0m  ██████░░░░░░  12.4 MB / 48.0 MB\r\n"),
            Some("12.4 MB / 48.0 MB".into())
        );
        assert_eq!(
            clean_winget_stream_line("Found GitHub Desktop [GitHub.GitHubDesktop] Version 4.0.0"),
            Some("Found GitHub Desktop [GitHub.GitHubDesktop] Version 4.0.0".into())
        );
        assert!(is_winget_progress_meter_line("12.4 MB / 48.0 MB"));
        assert!(!is_winget_progress_meter_line(
            "Successfully verified installer hash"
        ));
    }

    #[test]
    fn civil_date_roundtrip_and_winget_show_metadata_parsing() {
        for sample in ["2024-02-29", "2026-09-24", "2026-12-05"] {
            let days = parse_ymd_to_days(sample).expect("valid date");
            assert_eq!(days_to_ymd(days), sample);
        }
        assert!(parse_ymd_to_days("2026-13-01").is_none());

        let show_out = "\
   - \rFound Epic Games Launcher [EpicGames.EpicGamesLauncher]
Version: 1.3.210.0
Publisher: Epic Games, Inc.
  Installer Type: wix
  Release Date: 2026-09-24
";
        let meta = parse_winget_show_metadata(show_out);
        assert_eq!(meta.release_date.as_deref(), Some("2026-09-24"));
        assert_eq!(meta.installer_type.as_deref(), Some("wix"));
    }

    #[test]
    fn false_positive_detector_flags_epic_preview_and_clears_legit_updates() {
        let epic = evaluate_false_positive(&FalsePositiveContext {
            installed_version: "0.130.0",
            available_version: "1.3.210.0",
            installed_exe_days: parse_ymd_to_days("2026-12-05"),
            release_date: Some("2026-09-24"),
            installer_type: Some("wix"),
            app_scope: Some("Current User"),
            install_location: Some(r"C:\Users\Test\AppData\Local\Epic Games\Launcher"),
            uninstall_string: Some(
                r"C:\Users\Test\AppData\Local\Epic Games\Launcher\Uninstall.exe",
            ),
        })
        .expect("Epic preview rewrite must be flagged");
        assert!(epic.contains("newer than WinGet release"));
        assert!(epic.contains("Per-user non-MSI"));
        assert!(epic.contains("0.x preview/rewrite"));

        let pwsh = evaluate_false_positive(&FalsePositiveContext {
            installed_version: "7.5.10.0",
            available_version: "7.7.0.0",
            installed_exe_days: parse_ymd_to_days("2026-11-10"),
            release_date: Some("2026-11-10"),
            installer_type: Some("msix"),
            app_scope: Some("Machine (64-bit)"),
            install_location: Some(r"C:\Program Files\PowerShell\7"),
            uninstall_string: Some("msiexec /X{1234}"),
        });
        assert!(pwsh.is_none());

        let docker = evaluate_false_positive(&FalsePositiveContext {
            installed_version: "4.100.1",
            available_version: "4.102.0",
            installed_exe_days: parse_ymd_to_days("2026-12-01"),
            release_date: Some("2026-12-02"),
            installer_type: Some("exe"),
            app_scope: Some("Machine (64-bit)"),
            install_location: Some(r"C:\Program Files\Docker\Docker"),
            uninstall_string: Some(r"C:\Program Files\Docker\Docker\Docker Desktop Installer.exe"),
        });
        assert!(docker.is_none());
    }

    #[test]
    fn post_upgrade_verifier_classifies_verified_reboot_unchanged_and_unavailable() {
        let (k1, m1) = classify_post_upgrade_outcome(
            "Git.Git",
            Some("2.45.0"),
            Some("2.47.1"),
            Some("2.47.1"),
            false,
        );
        assert_eq!(k1, "Verified");
        assert!(m1.contains("[Verified]"));

        let (k2, m2) = classify_post_upgrade_outcome(
            "Pkg.Reboot",
            Some("1.0"),
            Some("1.0"),
            Some("2.0"),
            true,
        );
        assert_eq!(k2, "Restart required");
        assert!(m2.contains("[Restart required]"));

        let (k3, m3) = classify_post_upgrade_outcome(
            "Epic.Launcher",
            Some("0.130.0"),
            Some("0.130.0.0"),
            Some("1.3.210"),
            false,
        );
        assert_eq!(k3, "Version unchanged");
        assert!(m3.contains("[Version unchanged]"));

        let (k4, m4) =
            classify_post_upgrade_outcome("Unknown.App", Some("1.0"), None, Some("1.2"), false);
        assert_eq!(k4, "Version unavailable");
        assert!(m4.contains("[Version unavailable]"));

        let parsed = parse_winget_list_version(
            "Name   Id               Version   Source\n--------------------------------------\nGit    Git.Git          2.47.1    winget\n",
            "Git.Git",
        );
        assert_eq!(parsed.as_deref(), Some("2.47.1"));
    }
}
