//! RustCoreWatch Plugin / Extension SDK (v2.0)
//!
//! Discovers declarative community plugins from `%LOCALAPPDATA%\CoreWatch\plugins\<id>\plugin.json`
//! (and `<exe-dir>\plugins\<id>\plugin.json`), executes them safely with a strict 10-second timeout,
//! passes live telemetry context JSON over stdin, and renders structured metric cards safely.

use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    io::{ErrorKind, Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const STATE_FILE: &str = "plugins-state.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginActionDef {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default = "default_author")]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_icon")]
    pub icon: String,
    pub entry_command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "default_timeout")]
    pub timeout_sec: u64,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub actions: Vec<PluginActionDef>,
}

fn default_version() -> String {
    "1.0.0".into()
}
fn default_author() -> String {
    "Community".into()
}
fn default_icon() -> String {
    "🧩".into()
}
fn default_timeout() -> u64 {
    10
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct PluginMetric {
    pub label: String,
    pub value: String,
    pub tone: Option<String>, // "ok" | "warn" | "crit" | "info"
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct PluginRunOutput {
    pub title: Option<String>,
    pub status: Option<String>,
    pub summary: Option<String>,
    pub metrics: Vec<PluginMetric>,
    pub log: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginInfo {
    pub manifest: PluginManifest,
    pub dir: String,
    pub enabled: bool,
    pub last_output: Option<PluginRunOutput>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfficialFeaturePack {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub description: String,
    pub built_in_module_id: String,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginsSnapshot {
    pub plugins_dir: String,
    pub plugins: Vec<PluginInfo>,
    pub official_packs: Vec<OfficialFeaturePack>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PluginAction {
    Refresh,
    SetEnabled {
        id: String,
        enabled: bool,
    },
    Run {
        id: String,
        action_id: Option<String>,
    },
    CreateStarter,
    CreateRustStarter,
    InstallOfficialPack {
        pack_id: String,
    },
    UninstallPlugin {
        id: String,
    },
    OpenFolder,
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
struct PluginsState {
    disabled: Vec<String>,
}

type PluginRunCache = HashMap<String, (Option<PluginRunOutput>, Option<String>)>;

pub struct PluginsEngine {
    plugins_dir: PathBuf,
    state_file: Option<PathBuf>,
    state: Mutex<PluginsState>,
    outputs: Mutex<PluginRunCache>,
}

fn sanitize_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn create_starter_files(dir: &Path, files: &[(&str, &[u8])]) -> Result<bool, String> {
    let parent = dir.parent().ok_or("Starter folder has no parent")?;
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    match fs::create_dir(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::AlreadyExists && dir.is_dir() => return Ok(false),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    }

    for &(name, contents) in files {
        let path = dir.join(name);
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut file| file.write_all(contents))
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(true)
}

impl PluginsEngine {
    pub fn open(data_dir: Option<&Path>) -> Self {
        let plugins_dir = data_dir
            .map(|d| d.join("plugins"))
            .unwrap_or_else(|| std::env::temp_dir().join("RustCoreWatch-Smoke-Plugins"));
        let state_file = data_dir.map(|d| d.join(STATE_FILE));
        let state = state_file
            .as_ref()
            .and_then(|p| fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<PluginsState>(&b).ok())
            .unwrap_or_default();
        Self {
            plugins_dir,
            state_file,
            state: Mutex::new(state),
            outputs: Mutex::new(HashMap::new()),
        }
    }

    fn save_state(&self, st: &PluginsState) {
        if let Some(ref path) = self.state_file {
            crate::secrets::write_json_atomic(path, st);
        }
    }

    fn scan_roots(&self) -> Vec<PathBuf> {
        let mut roots = vec![self.plugins_dir.clone()];
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            let bundled = dir.join("plugins");
            if bundled != self.plugins_dir {
                roots.push(bundled);
            }
        }
        roots
    }

    fn discover(&self) -> Vec<(PluginManifest, PathBuf)> {
        let mut found = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for root in self.scan_roots() {
            let Ok(entries) = fs::read_dir(&root) else {
                continue;
            };
            for entry in entries.flatten() {
                let dir = entry.path();
                if !dir.is_dir() {
                    continue;
                }
                let manifest_path = dir.join("plugin.json");
                let Ok(raw) = fs::read_to_string(&manifest_path) else {
                    continue;
                };
                if let Ok(manifest) = serde_json::from_str::<PluginManifest>(&raw)
                    && sanitize_id(&manifest.id)
                    && seen.insert(manifest.id.clone())
                {
                    found.push((manifest, dir));
                }
            }
        }
        found.sort_by(|a, b| a.0.name.cmp(&b.0.name));
        found
    }

    pub fn snapshot(&self) -> PluginsSnapshot {
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let outs = self.outputs.lock().unwrap_or_else(|e| e.into_inner());
        let discovered = self.discover();
        let installed_ids: std::collections::HashSet<&str> =
            discovered.iter().map(|(m, _)| m.id.as_str()).collect();
        let official_packs = official_feature_packs()
            .iter()
            .map(|p| OfficialFeaturePack {
                id: p.id.into(),
                name: p.name.into(),
                icon: p.icon.into(),
                description: p.description.into(),
                built_in_module_id: p.built_in_module_id.into(),
                installed: installed_ids.contains(p.id),
            })
            .collect();
        let plugins = discovered
            .into_iter()
            .map(|(manifest, dir)| {
                let enabled = !st.disabled.iter().any(|d| d == &manifest.id);
                let (last_output, last_error) =
                    outs.get(&manifest.id).cloned().unwrap_or((None, None));
                PluginInfo {
                    manifest,
                    dir: dir.to_string_lossy().into_owned(),
                    enabled,
                    last_output,
                    last_error,
                }
            })
            .collect();
        PluginsSnapshot {
            plugins_dir: self.plugins_dir.to_string_lossy().into_owned(),
            plugins,
            official_packs,
        }
    }

    pub fn execute(
        &self,
        action: PluginAction,
        context_json: &str,
        smoke_test: bool,
    ) -> Result<(PluginsSnapshot, String), String> {
        match action {
            PluginAction::Refresh => Ok((self.snapshot(), "Plugin catalog rescanned.".into())),
            PluginAction::SetEnabled { id, enabled } => {
                let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
                let before_len = st.disabled.len();
                if enabled {
                    st.disabled.retain(|d| d != &id);
                } else if !st.disabled.iter().any(|d| d == &id) {
                    st.disabled.push(id.clone());
                }
                if st.disabled.len() != before_len {
                    self.save_state(&st);
                }
                drop(st);
                Ok((
                    self.snapshot(),
                    format!(
                        "Plugin '{id}' {}.",
                        if enabled { "enabled" } else { "disabled" }
                    ),
                ))
            }
            PluginAction::OpenFolder => {
                let _ = fs::create_dir_all(&self.plugins_dir);
                if !smoke_test {
                    let _ = Command::new("explorer.exe")
                        .arg(&self.plugins_dir)
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn();
                }
                Ok((
                    self.snapshot(),
                    format!("Opened {}", self.plugins_dir.display()),
                ))
            }
            PluginAction::CreateStarter => {
                let starter_dir = self.plugins_dir.join("hello-corewatch");
                let manifest = PluginManifest {
                    id: "hello-corewatch".into(),
                    name: "Starter Telemetry Plugin".into(),
                    version: "1.0.0".into(),
                    author: "RustCoreWatch SDK".into(),
                    description: "Example community plugin that reads live CoreWatch stdin context and outputs structured metric cards.".into(),
                    icon: "🚀".into(),
                    entry_command: "powershell.exe".into(),
                    args: vec![
                        "-NoProfile".into(),
                        "-File".into(),
                        "run.ps1".into(),
                    ],
                    timeout_sec: 10,
                    permissions: vec!["telemetry_read".into()],
                    actions: vec![PluginActionDef {
                        id: "ping".into(),
                        label: "Run Sample Check".into(),
                        args: vec!["-Mode".into(), "ping".into()],
                    }],
                };
                let manifest_bytes =
                    serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
                let script = r#"param([string]$Mode = "default")
$ctxRaw = [Console]::In.ReadToEnd()
$ctx = if ($ctxRaw) { $ctxRaw | ConvertFrom-Json -ErrorAction SilentlyContinue } else { $null }
$cpu = if ($ctx -and $null -ne $ctx.cpuPct) { "$([math]::Round($ctx.cpuPct,1))%" } else { "N/A" }
$ram = if ($ctx -and $null -ne $ctx.ramPct) { "$([math]::Round($ctx.ramPct,1))%" } else { "N/A" }
$out = [ordered]@{
  title   = "Starter Telemetry Plugin ($Mode)"
  status  = "OK"
  summary = "Successfully received live telemetry JSON from RustCoreWatch v2.0 SDK."
  metrics = @(
    @{ label = "Host"; value = $env:COMPUTERNAME; tone = "info" },
    @{ label = "CPU Load"; value = $cpu; tone = "ok" },
    @{ label = "RAM Load"; value = $ram; tone = "ok" },
    @{ label = "Timestamp"; value = (Get-Date -Format "HH:mm:ss"); tone = "info" }
  )
  log     = "Plugin executed cleanly in $($PSScriptRoot)"
}
$out | ConvertTo-Json -Depth 4 -Compress
"#;
                self.finish_starter(&starter_dir, "run.ps1", script, &manifest_bytes)
            }
            PluginAction::CreateRustStarter => {
                let starter_dir = self.plugins_dir.join("hello-rust-plugin");
                let manifest = PluginManifest {
                    id: "hello-rust-plugin".into(),
                    name: "Starter Rust (.rs) Plugin".into(),
                    version: "1.0.0".into(),
                    author: "RustCoreWatch SDK".into(),
                    description: "Native single-file Rust (.rs) plugin — auto-compiled & cached by RustCoreWatch on first run.".into(),
                    icon: "🦀".into(),
                    entry_command: "main.rs".into(),
                    args: Vec::new(),
                    timeout_sec: 15,
                    permissions: vec!["telemetry_read".into()],
                    actions: vec![PluginActionDef {
                        id: "bench".into(),
                        label: "Run Native Check".into(),
                        args: vec!["--mode".into(), "native".into()],
                    }],
                };
                let manifest_bytes =
                    serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
                let rust_src = r#"use std::io::{self, Read};

fn extract_num(json: &str, key: &str) -> String {
    let needle = format!("\"{}\":", key);
    if let Some(pos) = json.find(&needle) {
        let rest = json[pos + needle.len()..].trim_start();
        let end = rest
            .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-')
            .unwrap_or(rest.len());
        let val = &rest[..end];
        if !val.is_empty() {
            return format!("{val}%");
        }
    }
    "N/A".to_string()
}

fn main() {
    let mut stdin_buf = String::new();
    let _ = io::stdin().read_to_string(&mut stdin_buf);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.windows(2).find(|w| w[0] == "--mode").map(|w| w[1].as_str()).unwrap_or("default");
    let host = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows".into());
    let cpu = extract_num(&stdin_buf, "cpuPct");
    let ram = extract_num(&stdin_buf, "ramPct");

    println!(
        "{{\"title\":\"Rust Native Plugin ({mode})\",\"status\":\"OK\",\"summary\":\"Compiled & executed natively from main.rs via RustCoreWatch SDK.\",\"metrics\":[{{\"label\":\"Runtime\",\"value\":\"Native Rust\",\"tone\":\"ok\"}},{{\"label\":\"Host\",\"value\":\"{host}\",\"tone\":\"info\"}},{{\"label\":\"CPU Load\",\"value\":\"{cpu}\",\"tone\":\"ok\"}},{{\"label\":\"RAM Load\",\"value\":\"{ram}\",\"tone\":\"ok\"}}],\"log\":\"Zero-dependency .rs plugin ran cleanly.\"}}"
    );
}
"#;
                self.finish_starter(&starter_dir, "main.rs", rust_src, &manifest_bytes)
            }
            PluginAction::InstallOfficialPack { pack_id } => {
                let pack = official_feature_packs()
                    .iter()
                    .find(|p| p.id == pack_id)
                    .ok_or_else(|| format!("Unknown official feature pack '{pack_id}'."))?;
                let pack_dir = self.plugins_dir.join(pack.id);
                let manifest = PluginManifest {
                    id: pack.id.into(),
                    name: pack.name.into(),
                    version: "1.0.0".into(),
                    author: "RustCoreWatch Official".into(),
                    description: pack.description.into(),
                    icon: pack.icon.into(),
                    entry_command: "main.rs".into(),
                    args: Vec::new(),
                    timeout_sec: 20,
                    permissions: vec!["telemetry_read".into()],
                    actions: Vec::new(),
                };
                let manifest_bytes =
                    serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
                self.finish_starter(&pack_dir, "main.rs", pack.rust_source, &manifest_bytes)
            }
            PluginAction::UninstallPlugin { id } => {
                if !sanitize_id(&id) {
                    return Err("Invalid plugin identifier.".into());
                }
                let target_dir = self.plugins_dir.join(&id);
                if target_dir.parent() != Some(self.plugins_dir.as_path()) || !target_dir.is_dir() {
                    return Err(format!(
                        "Plugin '{id}' is not installed in the user plugins folder."
                    ));
                }
                fs::remove_dir_all(&target_dir)
                    .map_err(|e| format!("Failed removing plugin '{id}': {e}"))?;
                {
                    let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
                    let before = st.disabled.len();
                    st.disabled.retain(|d| d != &id);
                    if st.disabled.len() != before {
                        self.save_state(&st);
                    }
                }
                self.outputs
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&id);
                Ok((
                    self.snapshot(),
                    format!("Removed plugin '{id}' from {}.", self.plugins_dir.display()),
                ))
            }
            PluginAction::Run { id, action_id } => {
                if smoke_test {
                    return Ok((
                        self.snapshot(),
                        "Plugin execution skipped in smoke test.".into(),
                    ));
                }
                {
                    let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
                    if st.disabled.iter().any(|d| d == &id) {
                        return Err(format!(
                            "Plugin '{id}' is currently disabled. Enable it before running."
                        ));
                    }
                }
                let (manifest, dir) = self
                    .discover()
                    .into_iter()
                    .find(|(m, _)| m.id == id)
                    .ok_or_else(|| format!("Plugin '{id}' not found."))?;
                let mut args = manifest.args.clone();
                if let Some(aid) = action_id
                    && let Some(act) = manifest.actions.iter().find(|a| a.id == aid)
                {
                    args.extend(act.args.clone());
                }
                let timeout = Duration::from_secs(manifest.timeout_sec.clamp(2, 20));
                match run_plugin_process(
                    &manifest.entry_command,
                    &args,
                    &dir,
                    context_json,
                    timeout,
                ) {
                    Ok(out) => {
                        let summary = out
                            .summary
                            .clone()
                            .unwrap_or_else(|| format!("Plugin '{}' completed.", manifest.name));
                        self.outputs
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(id, (Some(out), None));
                        Ok((self.snapshot(), summary))
                    }
                    Err(err) => {
                        self.outputs
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(id, (None, Some(err.clone())));
                        Ok((self.snapshot(), format!("Plugin error: {err}")))
                    }
                }
            }
        }
    }

    fn finish_starter(
        &self,
        dir: &Path,
        source_name: &str,
        source: &str,
        manifest: &[u8],
    ) -> Result<(PluginsSnapshot, String), String> {
        let created = create_starter_files(
            dir,
            &[(source_name, source.as_bytes()), ("plugin.json", manifest)],
        )?;
        let message = if created {
            format!("Created starter plugin at {}", dir.display())
        } else {
            format!(
                "Starter folder already exists at {}. No files were changed.",
                dir.display()
            )
        };
        Ok((self.snapshot(), message))
    }
}

fn is_allowed_system_runtime(cmd: &str) -> bool {
    matches!(
        cmd.to_ascii_lowercase().as_str(),
        "powershell"
            | "powershell.exe"
            | "pwsh"
            | "pwsh.exe"
            | "python"
            | "python.exe"
            | "python3"
            | "python3.exe"
            | "node"
            | "node.exe"
            | "cmd"
            | "cmd.exe"
    )
}

fn spawn_and_wait_with_timeout(
    mut child: std::process::Child,
    stdin_json: Option<&str>,
    timeout: Duration,
    label: &str,
) -> Result<(std::process::ExitStatus, String, String), String> {
    // Attach Kill-On-Close Job Object so timeouts immediately terminate grandchild processes
    // and stdout/stderr pipe readers cannot hang.
    let job = crate::sensors::KillOnCloseJob::attach(&child);
    if let Some(payload) = stdin_json
        && let Some(mut stdin) = child.stdin.take()
    {
        let _ = stdin.write_all(payload.as_bytes());
    }
    let out_pipe = child.stdout.take();
    let err_pipe = child.stderr.take();
    let out_t = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut r) = out_pipe {
            let _ = r.read_to_end(&mut buf);
        }
        buf
    });
    let err_t = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut r) = err_pipe {
            let _ = r.read_to_end(&mut buf);
        }
        buf
    });
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            drop(job);
            let stdout = String::from_utf8_lossy(&out_t.join().unwrap_or_default())
                .trim()
                .to_owned();
            let stderr = String::from_utf8_lossy(&err_t.join().unwrap_or_default())
                .trim()
                .to_owned();
            return Ok((status, stdout, stderr));
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            drop(job);
            let _ = child.wait();
            let _ = out_t.join();
            let _ = err_t.join();
            return Err(format!("{label} timed out after {}s.", timeout.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// Resolves a plugin's `entryCommand` strictly inside `<plugin>` or via an allowlisted runtime:
/// - Rejects `..`, drive/UNC prefixes, and arbitrary absolute paths outside `<plugin>`.
/// - Single-file `.rs` sources are automatically compiled with `rustc -O` (60s timeout) into
///   `<plugin>/.cache/<stem>.exe`.
/// - Local executables inside `<plugin>` resolve via canonical boundary check.
/// - Allowlisted bare script runtimes (`powershell.exe`, `python.exe`, `node.exe`, etc.) pass through.
fn resolve_and_prepare_entry(cmd: &str, cwd: &Path) -> Result<PathBuf, String> {
    let trimmed = cmd.trim();
    if trimmed.is_empty()
        || trimmed.contains("..")
        || Path::new(trimmed).is_absolute()
        || trimmed.starts_with(['\\', '/'])
        || trimmed.contains(':')
    {
        return Err("Refused plugin entryCommand: must stay relative to the plugin folder or name an allowed system runtime.".into());
    }
    if trimmed.to_ascii_lowercase().ends_with(".rs") {
        let src_path = cwd.join(trimmed);
        if !src_path.is_file() {
            return Err(format!(
                "Rust plugin source not found: {}",
                src_path.display()
            ));
        }
        let stem = src_path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| sanitize_id(s))
            .unwrap_or("plugin");
        let cache_dir = cwd.join(".cache");
        fs::create_dir_all(&cache_dir).map_err(|e| e.to_string())?;
        let exe_path = cache_dir.join(format!("{stem}.exe"));

        let needs_build = match (fs::metadata(&src_path), fs::metadata(&exe_path)) {
            (Ok(sm), Ok(em)) => match (sm.modified(), em.modified()) {
                (Ok(st), Ok(et)) => st > et,
                _ => true,
            },
            _ => true,
        };

        if needs_build {
            let child = Command::new("rustc")
                .args(["-O", "--edition=2021"])
                .arg(&src_path)
                .arg("-o")
                .arg(&exe_path)
                .current_dir(cwd)
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| {
                    format!(
                        "Could not run rustc to compile '{trimmed}' ({e}). Install Rust via 'winget install Rustlang.Rustup' or ship a precompiled .exe."
                    )
                })?;
            let (status, _, stderr) =
                spawn_and_wait_with_timeout(child, None, Duration::from_secs(60), "rustc compile")?;
            if !status.success() {
                return Err(format!("rustc failed compiling '{trimmed}':\n{stderr}"));
            }
        }
        return Ok(exe_path);
    }

    let local = cwd.join(trimmed);
    if local.is_file() {
        let base_canon = cwd.canonicalize().map_err(|e| e.to_string())?;
        let local_canon = local.canonicalize().map_err(|e| e.to_string())?;
        if !local_canon.starts_with(&base_canon) {
            return Err(
                "Refused plugin entryCommand pointing outside the plugin directory.".into(),
            );
        }
        return Ok(local_canon);
    }
    if !trimmed.contains(['\\', '/']) && is_allowed_system_runtime(trimmed) {
        return Ok(PathBuf::from(trimmed));
    }
    Err(format!(
        "Refused plugin entryCommand '{trimmed}': executable not found in plugin folder and not an allowed system runtime."
    ))
}

fn run_plugin_process(
    cmd: &str,
    args: &[String],
    cwd: &Path,
    stdin_json: &str,
    timeout: Duration,
) -> Result<PluginRunOutput, String> {
    let resolved = resolve_and_prepare_entry(cmd, cwd)?;
    let child = Command::new(&resolved)
        .args(args)
        .current_dir(cwd)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start '{}': {e}", resolved.display()))?;

    let (status, stdout, stderr) =
        spawn_and_wait_with_timeout(child, Some(stdin_json), timeout, "Plugin")?;
    if !status.success() && stdout.is_empty() {
        return Err(if stderr.is_empty() {
            format!("Exited with status {status}")
        } else {
            stderr
        });
    }
    if let Ok(parsed) = serde_json::from_str::<PluginRunOutput>(&stdout) {
        return Ok(parsed);
    }
    Ok(PluginRunOutput {
        title: None,
        status: Some(if status.success() {
            "OK".into()
        } else {
            "ERR".into()
        }),
        summary: Some(if stdout.is_empty() {
            "Completed with no output.".into()
        } else {
            stdout
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(160)
                .collect()
        }),
        metrics: Vec::new(),
        log: Some(if stderr.is_empty() {
            stdout
        } else {
            format!("{stdout}\n{stderr}")
        }),
    })
}

struct OfficialPackSpec {
    id: &'static str,
    name: &'static str,
    icon: &'static str,
    description: &'static str,
    built_in_module_id: &'static str,
    rust_source: &'static str,
}

fn official_feature_packs() -> &'static [OfficialPackSpec] {
    &[
        OfficialPackSpec {
            id: "github-manager",
            name: "GitHub Manager (SDK Pack)",
            icon: "🐙",
            description: "Graduated .rs plugin scanning local GitHub/Documents repos for branch & dirty status.",
            built_in_module_id: "github",
            rust_source: r##"use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    let profile = env::var("USERPROFILE").unwrap_or_default();
    let roots = [PathBuf::from(&profile).join("GitHub"), PathBuf::from(&profile).join("Documents").join("GitHub")];
    let mut repos = 0usize;
    let mut dirty = 0usize;
    for root in roots.iter().filter(|r| r.is_dir()) {
        if let Ok(entries) = fs::read_dir(root) {
            for ent in entries.flatten() {
                let p = ent.path();
                if p.join(".git").is_dir() {
                    repos += 1;
                    if let Ok(out) = Command::new("git").args(["-C", &p.to_string_lossy(), "status", "--porcelain"]).output() {
                        if !out.stdout.is_empty() { dirty += 1; }
                    }
                }
            }
        }
    }
    println!(r#"{{"title":"GitHub Manager (SDK)","status":"ok","summary":"Scanned {repos} local git repo(s); {dirty} with uncommitted changes.","metrics":[{{"label":"Local Repos","value":"{repos}","tone":"info"}},{{"label":"Dirty Repos","value":"{dirty}","tone":"warn"}}]}}"#);
}
"##,
        },
        OfficialPackSpec {
            id: "jira-manager",
            name: "Jira Manager (SDK Pack)",
            icon: "📋",
            description: "Graduated .rs plugin for lightweight Jira readiness & DPAPI config checks without keeping a heavy tab mounted.",
            built_in_module_id: "jira",
            rust_source: r##"use std::{env, path::PathBuf};

fn main() {
    let local = env::var("LOCALAPPDATA").unwrap_or_default();
    let cfg = PathBuf::from(&local).join("com.corewatch.rust.dashboard").join("jira-config.json");
    let configured = cfg.is_file();
    let status = if configured { "Configured" } else { "Not configured" };
    println!(r#"{{"title":"Jira Manager (SDK)","status":"ok","summary":"Jira SDK pack ready ({status}).","metrics":[{{"label":"Config State","value":"{status}","tone":"info"}}]}}"#);
}
"##,
        },
        OfficialPackSpec {
            id: "file-organizer",
            name: "File Organizer (SDK Pack)",
            icon: "🗂️",
            description: "Graduated .rs plugin auditing %USERPROFILE%\\Downloads file counts without background overhead.",
            built_in_module_id: "organizer",
            rust_source: r##"use std::{env, fs, path::PathBuf};

fn main() {
    let dl = PathBuf::from(env::var("USERPROFILE").unwrap_or_default()).join("Downloads");
    let mut files = 0usize;
    let mut dirs = 0usize;
    if let Ok(entries) = fs::read_dir(&dl) {
        for ent in entries.flatten() {
            if ent.path().is_dir() { dirs += 1; } else { files += 1; }
        }
    }
    println!(r#"{{"title":"File Organizer (SDK)","status":"ok","summary":"Downloads contains {files} file(s) across {dirs} folder(s).","metrics":[{{"label":"Downloads Files","value":"{files}","tone":"info"}},{{"label":"Subfolders","value":"{dirs}","tone":"ok"}}]}}"#);
}
"##,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creating_either_starter_again_preserves_custom_manifest_and_source() {
        let temp = tempfile::tempdir().unwrap();
        let engine = PluginsEngine::open(Some(temp.path()));
        for (kind, id, source_name) in [
            ("create_starter", "hello-corewatch", "run.ps1"),
            ("create_rust_starter", "hello-rust-plugin", "main.rs"),
        ] {
            let action = || serde_json::from_value(serde_json::json!({"kind": kind})).unwrap();
            engine.execute(action(), "{}", false).unwrap();
            let dir = temp.path().join("plugins").join(id);
            let manifest_path = dir.join("plugin.json");
            let source_path = dir.join(source_name);
            let mut manifest: serde_json::Value =
                serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
            manifest["name"] = "My customized plugin".into();
            let custom_manifest = serde_json::to_vec_pretty(&manifest).unwrap();
            let custom_source = b"custom starter source\r\n";
            fs::write(&manifest_path, &custom_manifest).unwrap();
            fs::write(&source_path, custom_source).unwrap();

            let (snapshot, message) = engine.execute(action(), "{}", false).unwrap();

            assert_eq!(fs::read(manifest_path).unwrap(), custom_manifest);
            assert_eq!(fs::read(source_path).unwrap(), custom_source.as_slice());
            assert!(message.contains("already exists"));
            assert!(message.contains(dir.to_str().unwrap()));
            assert!(
                snapshot
                    .plugins
                    .iter()
                    .any(|p| p.manifest.id == id && p.manifest.name == "My customized plugin")
            );
        }
    }

    #[test]
    fn starter_plugin_creates_valid_manifest_and_discovers() {
        let dir = tempfile::tempdir().unwrap();
        let eng = PluginsEngine::open(Some(dir.path()));
        let (snap, _) = eng
            .execute(PluginAction::CreateStarter, "{}", true)
            .unwrap();
        assert_eq!(snap.plugins.len(), 1);
        assert_eq!(snap.plugins[0].manifest.id, "hello-corewatch");
        assert!(snap.plugins[0].enabled);

        let (snap2, _) = eng
            .execute(
                PluginAction::SetEnabled {
                    id: "hello-corewatch".into(),
                    enabled: false,
                },
                "{}",
                true,
            )
            .unwrap();
        assert!(!snap2.plugins[0].enabled);

        let (snap3, _) = eng
            .execute(PluginAction::CreateRustStarter, "{}", true)
            .unwrap();
        assert_eq!(snap3.plugins.len(), 2);
        assert!(
            snap3
                .plugins
                .iter()
                .any(|p| p.manifest.id == "hello-rust-plugin"
                    && p.manifest.entry_command == "main.rs")
        );

        // Tier 2 safety: disabled plugins cannot run, and external/UNC/traversal entry commands are blocked
        assert!(
            eng.execute(
                PluginAction::Run {
                    id: "hello-corewatch".into(),
                    action_id: None
                },
                "{}",
                false
            )
            .is_err()
        );
        assert!(resolve_and_prepare_entry(r"C:\Windows\System32\calc.exe", dir.path()).is_err());
        assert!(resolve_and_prepare_entry(r"\\evil\share\tool.exe", dir.path()).is_err());
        assert!(resolve_and_prepare_entry(r"..\outside.exe", dir.path()).is_err());
        assert!(resolve_and_prepare_entry("powershell.exe", dir.path()).is_ok());
    }

    #[test]
    fn official_feature_packs_install_and_uninstall_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let eng = PluginsEngine::open(Some(dir.path()));
        let initial = eng.snapshot();
        assert_eq!(initial.official_packs.len(), 3);
        assert!(initial.official_packs.iter().all(|p| !p.installed));

        let (snap, _) = eng
            .execute(
                PluginAction::InstallOfficialPack {
                    pack_id: "github-manager".into(),
                },
                "{}",
                true,
            )
            .unwrap();
        assert!(
            snap.official_packs
                .iter()
                .any(|p| p.id == "github-manager" && p.installed)
        );
        assert!(
            dir.path()
                .join("plugins")
                .join("github-manager")
                .join("main.rs")
                .is_file()
        );

        let (snap_after, _) = eng
            .execute(
                PluginAction::UninstallPlugin {
                    id: "github-manager".into(),
                },
                "{}",
                true,
            )
            .unwrap();
        assert!(
            snap_after
                .official_packs
                .iter()
                .any(|p| p.id == "github-manager" && !p.installed)
        );
        assert!(
            eng.execute(
                PluginAction::InstallOfficialPack {
                    pack_id: "nonexistent".into(),
                },
                "{}",
                true,
            )
            .is_err()
        );
    }
}
