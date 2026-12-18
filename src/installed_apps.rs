use crate::dashboard_actions;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ},
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApp {
    pub id: String,
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub install_date: String,
    pub estimated_size_kb: u64,
    pub install_location: String,
    pub uninstall_string: String,
    pub scope: String,
    pub source: String,
    pub is_system: bool,
    pub launch_target: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AppAction {
    OpenFolder { path: String },
    Uninstall { id: String },
    UninstallTerminal { id: String },
    Launch { target: String },
}

fn find_scoop_ps1() -> Option<PathBuf> {
    let user_ps1 = std::env::var("USERPROFILE")
        .ok()
        .map(|u| PathBuf::from(u).join(r"scoop\apps\scoop\current\bin\scoop.ps1"))
        .filter(|p| p.is_file());
    let global_ps1 = std::env::var("ProgramData")
        .ok()
        .map(|g| PathBuf::from(g).join(r"scoop\apps\scoop\current\bin\scoop.ps1"))
        .filter(|p| p.is_file());
    user_ps1.or(global_ps1)
}

fn win_powershell_exe() -> PathBuf {
    crate::network::system_directory()
        .ok()
        .map(|sys| sys.join(r"WindowsPowerShell\v1.0\powershell.exe"))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("powershell.exe"))
}

pub(crate) fn run_scoop_via_win_powershell(args: &[&str]) -> std::io::Result<std::process::Output> {
    // Run scoop.ps1 with built-in Windows PowerShell 5.1 so Scoop never self-locks pwsh.exe!
    if let Some(ps1) = find_scoop_ps1() {
        return Command::new(win_powershell_exe())
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&ps1)
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    let scoop = std::env::var("USERPROFILE")
        .map(|p| PathBuf::from(p).join(r"scoop\shims\scoop.cmd"))
        .ok()
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("scoop.cmd"));
    Command::new(scoop)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
}

fn ps_quote(raw: &str) -> String {
    format!("'{}'", raw.replace('\'', "''"))
}

fn is_launchable_exe_name(file_name: &str) -> bool {
    let low = file_name.to_ascii_lowercase();
    if !low.ends_with(".exe") {
        return false;
    }
    const BLOCKED_SUBSTRINGS: &[&str] = &[
        "unins",
        "uninstall",
        "setup",
        "msiexec",
        "rundll32",
        "maintenancetool",
        "crashpad",
        "updater",
        "elevate",
        "cmd.exe",
    ];
    !BLOCKED_SUBSTRINGS.iter().any(|b| low.contains(b))
}

fn parse_display_icon_exe(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let cleaned = trimmed.split(',').next().unwrap_or(trimmed).trim();
    let candidate = if let Some(rest) = cleaned.strip_prefix('"') {
        rest.split('"').next().unwrap_or("").trim()
    } else if let Some(idx) = cleaned.to_ascii_lowercase().find(".exe") {
        cleaned[..idx + 4].trim()
    } else {
        cleaned.split_whitespace().next().unwrap_or("").trim()
    };
    if candidate.is_empty() {
        return None;
    }
    let path = Path::new(candidate);
    let fname = path.file_name().and_then(|n| n.to_str())?;
    (is_launchable_exe_name(fname) && path.is_file()).then(|| candidate.to_owned())
}

fn infer_launch_exe(display_icon: &str, install_location: &str, name: &str) -> Option<String> {
    if let Some(target) = crate::app_installer::resolve_launch_target(None, name, install_location)
    {
        return Some(target);
    }
    if let Some(icon_exe) = parse_display_icon_exe(display_icon) {
        return Some(icon_exe);
    }
    let loc = install_location.trim();
    if loc.is_empty() {
        return None;
    }
    let dir = Path::new(loc);
    if !dir.is_dir() {
        return None;
    }
    let candidates: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(is_launchable_exe_name)
        })
        .collect();
    if candidates.len() == 1 {
        return Some(candidates[0].to_string_lossy().into_owned());
    }
    let app_tokens: Vec<String> = name
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| t.len() >= 2)
        .map(str::to_owned)
        .collect();
    let mut best: Option<(usize, PathBuf)> = None;
    for cand in candidates {
        let stem = cand
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let score = app_tokens
            .iter()
            .filter(|t| stem.contains(t.as_str()))
            .count();
        if score > 0 && best.as_ref().is_none_or(|(b, _)| score > *b) {
            best = Some((score, cand));
        }
    }
    best.map(|(_, p)| p.to_string_lossy().into_owned())
}

fn infer_folder_from_cmd(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Strip icon resource suffix (",0", ",-101")
    let cleaned = trimmed.split(',').next().unwrap_or(trimmed).trim();
    let candidate = if let Some(rest) = cleaned.strip_prefix('"') {
        rest.split('"').next().unwrap_or("")
    } else if let Some(idx) = cleaned.to_ascii_lowercase().find(".exe") {
        &cleaned[..idx + 4]
    } else {
        cleaned.split_whitespace().next().unwrap_or("")
    };
    let lower = candidate.to_ascii_lowercase();
    if lower.is_empty() || lower.contains("msiexec") || lower.contains("rundll32") {
        return None;
    }
    let p = Path::new(candidate);
    let dir = if p.is_dir() {
        p.to_path_buf()
    } else {
        p.parent().map(Path::to_path_buf)?
    };
    let dir_lower = dir.to_string_lossy().to_ascii_lowercase();
    if dir_lower.ends_with(r"\system32")
        || dir_lower.ends_with(r"\syswow64")
        || dir_lower.ends_with(r"\windows")
    {
        return None;
    }
    dir.is_dir().then(|| dir.to_string_lossy().into_owned())
}

fn classify_system(name: &str, publisher: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let p = publisher.to_ascii_lowercase();
    n.contains("redistributable")
        || n.contains("runtime")
        || n.contains("sdk")
        || n.contains("targeting pack")
        || n.contains("windows desktop")
        || n.contains("update for ")
        || n.contains("driver")
        || n.contains("kb5")
        || (p.contains("microsoft")
            && (n.contains("visual c++") || n.contains(".net") || n.contains("webview2")))
}

pub fn list() -> Vec<InstalledApp> {
    let sources = [
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            "Machine (64-bit)",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
            "Machine (32-bit)",
        ),
        (
            HKEY_CURRENT_USER,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            "Current User",
        ),
    ];

    let mut apps = Vec::new();
    let mut seen = HashSet::new();

    for (hive, path, scope) in sources {
        let Ok(root) = RegKey::predef(hive).open_subkey_with_flags(path, KEY_READ) else {
            continue;
        };
        for key_name in root.enum_keys().flatten() {
            let Ok(sub) = root.open_subkey_with_flags(&key_name, KEY_READ) else {
                continue;
            };
            if sub.get_value::<u32, _>("SystemComponent").ok() == Some(1) {
                continue;
            }
            let Ok(name) = sub.get_value::<String, _>("DisplayName") else {
                continue;
            };
            let name = name.trim().to_owned();
            if name.is_empty() {
                continue;
            }
            let version = sub
                .get_value::<String, _>("DisplayVersion")
                .unwrap_or_default()
                .trim()
                .to_owned();
            let dedup_key = format!("{}|{}", name.to_ascii_lowercase(), version);
            if !seen.insert(dedup_key) {
                continue;
            }
            let publisher = sub
                .get_value::<String, _>("Publisher")
                .unwrap_or_default()
                .trim()
                .to_owned();
            let install_date = sub
                .get_value::<String, _>("InstallDate")
                .unwrap_or_default()
                .trim()
                .to_owned();
            let estimated_size_kb = sub
                .get_value::<u32, _>("EstimatedSize")
                .map(u64::from)
                .unwrap_or(0);
            let raw_loc = sub
                .get_value::<String, _>("InstallLocation")
                .unwrap_or_default()
                .trim()
                .trim_matches('"')
                .to_owned();
            let uninstall_string = sub
                .get_value::<String, _>("UninstallString")
                .unwrap_or_default()
                .trim()
                .to_owned();
            let display_icon = sub
                .get_value::<String, _>("DisplayIcon")
                .unwrap_or_default();
            let install_location = if !raw_loc.is_empty() && Path::new(&raw_loc).is_dir() {
                raw_loc
            } else {
                infer_folder_from_cmd(&display_icon)
                    .or_else(|| infer_folder_from_cmd(&uninstall_string))
                    .unwrap_or(raw_loc)
            };
            let is_system = classify_system(&name, &publisher);
            let launch_target = if is_system {
                None
            } else {
                infer_launch_exe(&display_icon, &install_location, &name)
            };

            apps.push(InstalledApp {
                id: format!("{scope}|{key_name}"),
                name,
                version,
                publisher,
                install_date,
                estimated_size_kb,
                install_location,
                uninstall_string,
                scope: scope.into(),
                source: "Windows".into(),
                is_system,
                launch_target,
            });
        }
    }

    append_scoop_apps(&mut apps, &mut seen);
    append_choco_apps(&mut apps, &mut seen);

    apps.sort_by_key(|a| a.name.to_ascii_lowercase());
    apps
}

fn append_scoop_apps(apps: &mut Vec<InstalledApp>, seen: &mut HashSet<String>) {
    let Ok(profile) = std::env::var("USERPROFILE") else {
        return;
    };
    let scoop_root = PathBuf::from(profile).join("scoop").join("apps");
    let Ok(entries) = std::fs::read_dir(&scoop_root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.eq_ignore_ascii_case("scoop") {
            continue;
        }
        let current = path.join("current");
        let manifest_path = current.join("manifest.json");
        let version = std::fs::read_to_string(&manifest_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|v| v.get("version").and_then(|s| s.as_str()).map(str::to_owned))
            .unwrap_or_default();
        let dedup_key = format!("{}|{}", name.to_ascii_lowercase(), version);
        if !seen.insert(dedup_key) {
            continue;
        }
        let install_location = if current.is_dir() {
            current.to_string_lossy().into_owned()
        } else {
            path.to_string_lossy().into_owned()
        };
        let launch_target = infer_launch_exe("", &install_location, &name);
        apps.push(InstalledApp {
            id: format!("Scoop|{name}"),
            name: name.clone(),
            version,
            publisher: "Scoop".into(),
            install_date: String::new(),
            estimated_size_kb: 0,
            install_location,
            uninstall_string: format!("scoop uninstall {name}"),
            scope: "Scoop".into(),
            source: "Scoop".into(),
            is_system: false,
            launch_target,
        });
    }
}

fn append_choco_apps(apps: &mut Vec<InstalledApp>, seen: &mut HashSet<String>) {
    let choco_root = std::env::var("ChocolateyInstall")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into()))
                .join("chocolatey")
        })
        .join("lib");
    let Ok(entries) = std::fs::read_dir(&choco_root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name.eq_ignore_ascii_case("chocolatey") {
            continue;
        }
        let version = std::fs::read_dir(&path)
            .ok()
            .and_then(|mut rd| {
                rd.find_map(|f| {
                    let fname = f.ok()?.file_name().to_string_lossy().into_owned();
                    let lower = fname.to_ascii_lowercase();
                    let prefix = format!("{}.", name.to_ascii_lowercase());
                    if lower.starts_with(&prefix)
                        && lower.ends_with(".nupkg")
                        && let Some(ver) = fname.get(prefix.len()..fname.len().saturating_sub(6))
                    {
                        Some(ver.to_owned())
                    } else {
                        None
                    }
                })
            })
            .unwrap_or_default();
        let dedup_key = format!("{}|{}", name.to_ascii_lowercase(), version);
        if !seen.insert(dedup_key) {
            continue;
        }
        apps.push(InstalledApp {
            id: format!("Chocolatey|{name}"),
            name: name.clone(),
            version,
            publisher: "Chocolatey".into(),
            install_date: String::new(),
            estimated_size_kb: 0,
            install_location: path.to_string_lossy().into_owned(),
            uninstall_string: format!("choco uninstall {name} -y"),
            scope: "Chocolatey".into(),
            source: "Chocolatey".into(),
            is_system: false,
            launch_target: None,
        });
    }
}

pub fn execute(action: AppAction) -> Result<String, String> {
    match action {
        AppAction::OpenFolder { path } => {
            let p = PathBuf::from(path.trim());
            if !p.is_dir() {
                return Err("Install folder does not exist on disk.".into());
            }
            dashboard_actions::open_directory(&p)?;
            Ok(format!("Opened {}", p.display()))
        }
        AppAction::Uninstall { id } => {
            let apps = list();
            let app = apps
                .into_iter()
                .find(|a| a.id == id)
                .ok_or("Installed application entry was not found.")?;
            if app.uninstall_string.is_empty() {
                return Err("This application does not expose an uninstall command.".into());
            }
            if app.source == "Scoop" {
                let is_global = app
                    .install_location
                    .to_ascii_lowercase()
                    .contains("programdata\\scoop");
                let mut args = vec!["uninstall", app.name.as_str()];
                if is_global {
                    args.push("--global");
                }
                let out = run_scoop_via_win_powershell(&args)
                    .map_err(|e| format!("Failed running Scoop uninstall: {e}"))?;
                let stdout = crate::update_center::strip_ansi_and_progress(
                    &String::from_utf8_lossy(&out.stdout),
                );
                let stderr = crate::update_center::strip_ansi_and_progress(
                    &String::from_utf8_lossy(&out.stderr),
                );
                let combined = format!("{stdout}\n{stderr}").trim().to_owned();
                let still_exists = (!app.install_location.is_empty())
                    .then(|| PathBuf::from(&app.install_location))
                    .filter(|p| p.exists())
                    .or_else(|| {
                        std::env::var("USERPROFILE")
                            .ok()
                            .map(|u| PathBuf::from(u).join("scoop").join("apps").join(&app.name))
                            .filter(|p| p.exists())
                    })
                    .is_some();
                let has_scoop_error = combined.contains("ERROR")
                    || combined.contains("Couldn't")
                    || combined.to_ascii_lowercase().contains("not installed");
                if !out.status.success() || has_scoop_error || still_exists {
                    let detail = if combined.is_empty() {
                        "Scoop directory still exists after running scoop uninstall (try closing any running pwsh.exe processes first).".to_owned()
                    } else {
                        combined
                    };
                    return Err(format!(
                        "Scoop uninstall failed for '{}': {detail}",
                        app.name
                    ));
                }
                let summary = combined
                    .lines()
                    .map(str::trim)
                    .rfind(|l| !l.is_empty())
                    .unwrap_or("Done");
                return Ok(format!("Uninstalled '{}' via Scoop: {summary}", app.name));
            }
            if app.source == "Chocolatey" {
                let out = Command::new("choco.exe")
                    .args(["uninstall", &app.name, "-y", "-x", "--no-progress"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                    .map_err(|e| format!("Failed running Chocolatey uninstall: {e}"))?;
                if out.status.success() {
                    return Ok(format!("Uninstalled '{}' via Chocolatey.", app.name));
                }
                let combined = format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
                if combined.contains("1639")
                    && let Some(guid) = extract_msi_guid(&combined)
                {
                    let msi_exe = crate::network::system_directory()
                        .map(|sys| sys.join("msiexec.exe"))
                        .unwrap_or_else(|_| PathBuf::from("msiexec.exe"));
                    let msi_res = Command::new(&msi_exe)
                        .args(["/x", &guid, "/qn", "/norestart"])
                        .creation_flags(CREATE_NO_WINDOW)
                        .status();
                    if let Ok(st) = msi_res
                        && matches!(st.code(), Some(0) | Some(3010))
                    {
                        let _ = Command::new("choco.exe")
                            .args(["uninstall", &app.name, "-y", "-n", "--skip-autouninstaller"])
                            .creation_flags(CREATE_NO_WINDOW)
                            .output();
                        return Ok(format!(
                            "Uninstalled '{}' via direct MSI ({guid}) and cleaned Chocolatey package entry.",
                            app.name
                        ));
                    }
                }
                return Err(format!("Chocolatey uninstall failed:\n{}", combined.trim()));
            }
            // Convert MSI `/I{GUID}` repair/modify strings cleanly to `/X{GUID}` uninstall!
            let cmd = if app
                .uninstall_string
                .to_ascii_lowercase()
                .contains("msiexec")
            {
                app.uninstall_string
                    .replace("/I{", "/X{")
                    .replace("/i{", "/X{")
                    .replace("/I ", "/X ")
                    .replace("/i ", "/X ")
            } else {
                app.uninstall_string.clone()
            };
            let Some((exe, args)) = split_windows_command(&cmd) else {
                return Err("This application does not expose a valid uninstall command.".into());
            };
            let resolved_exe =
                if exe.eq_ignore_ascii_case("msiexec.exe") || exe.eq_ignore_ascii_case("msiexec") {
                    crate::network::system_directory()
                        .map(|sys| sys.join("msiexec.exe"))
                        .unwrap_or_else(|_| PathBuf::from("msiexec.exe"))
                } else {
                    PathBuf::from(&exe)
                };
            Command::new(&resolved_exe)
                .args(&args)
                .spawn()
                .map_err(|e| {
                    format!(
                        "Failed launching uninstaller '{}': {e}",
                        resolved_exe.display()
                    )
                })?;
            Ok(format!("Launched uninstaller for '{}'.", app.name))
        }
        AppAction::UninstallTerminal { id } => {
            let app = list()
                .into_iter()
                .find(|a| a.id == id)
                .ok_or("Installed application entry was not found.")?;
            let q_name = ps_quote(&app.name);
            let script = match app.source.as_str() {
                "Scoop" => {
                    let is_global = app
                        .install_location
                        .to_ascii_lowercase()
                        .contains("programdata\\scoop");
                    let global_flag = if is_global { " --global" } else { "" };
                    if let Some(ps1) = find_scoop_ps1() {
                        format!(
                            "Write-Host 'Running Scoop uninstall via Windows PowerShell 5.1 (avoids pwsh lock)...' -ForegroundColor Cyan; & {} uninstall {}{}",
                            ps_quote(&ps1.display().to_string()),
                            q_name,
                            global_flag
                        )
                    } else {
                        format!("scoop uninstall {}{}", q_name, global_flag)
                    }
                }
                "Chocolatey" => {
                    format!(
                        "Write-Host 'Running Chocolatey uninstall...' -ForegroundColor Cyan; choco uninstall {q_name} -y -x; if ($LASTEXITCODE -ne 0) {{ Write-Host \"`nIf Chocolatey failed with MSI error 1639, run: choco uninstall {q_name} -y -n --skip-autouninstaller\" -ForegroundColor Yellow }}"
                    )
                }
                _ => {
                    let cmd = if app
                        .uninstall_string
                        .to_ascii_lowercase()
                        .contains("msiexec")
                    {
                        app.uninstall_string
                            .replace("/I{", "/X{")
                            .replace("/i{", "/X{")
                            .replace("/I ", "/X ")
                            .replace("/i ", "/X ")
                    } else {
                        app.uninstall_string.clone()
                    };
                    if let Some((exe, args)) = split_windows_command(&cmd) {
                        let arg_list = args
                            .iter()
                            .map(|a| ps_quote(a))
                            .collect::<Vec<_>>()
                            .join(" ");
                        format!(
                            "Write-Host 'Running native Windows uninstaller...' -ForegroundColor Cyan; & {} {}",
                            ps_quote(&exe),
                            arg_list
                        )
                    } else {
                        format!(
                            "Write-Host 'Running WinGet interactive uninstall...' -ForegroundColor Cyan; winget uninstall --name {q_name} --interactive"
                        )
                    }
                }
            };
            Command::new(win_powershell_exe())
                .args(["-NoProfile", "-NoExit", "-Command", &script])
                .spawn()
                .map_err(|e| format!("Failed opening fallback uninstall terminal: {e}"))?;
            Ok(format!(
                "Opened interactive {} uninstall terminal for '{}'.",
                app.source, app.name
            ))
        }
        AppAction::Launch { target } => crate::app_installer::launch_app(&target),
    }
}

fn split_windows_command(raw: &str) -> Option<(String, Vec<String>)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in trimmed.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
            }
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() {
                    parts.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    let mut iter = parts.into_iter();
    let exe = iter.next()?;
    let args: Vec<String> = iter.collect();
    Some((exe, args))
}

fn extract_msi_guid(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b'{' && i + 38 <= bytes.len() && bytes[i + 37] == b'}' {
            let candidate = &text[i..i + 38];
            let inner = &candidate[1..37];
            let parts: Vec<&str> = inner.split('-').collect();
            if parts.len() == 5
                && [8, 4, 4, 4, 12]
                    .iter()
                    .zip(parts.iter())
                    .all(|(len, p)| p.len() == *len && p.chars().all(|c| c.is_ascii_hexdigit()))
            {
                return Some(candidate.to_owned());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_exe_filter_blocks_uninstallers_and_helpers() {
        assert!(is_launchable_exe_name("Docker Desktop.exe"));
        assert!(is_launchable_exe_name("EpicGamesLauncher.exe"));
        assert!(!is_launchable_exe_name("unins000.exe"));
        assert!(!is_launchable_exe_name("Uninstall.exe"));
        assert!(!is_launchable_exe_name("setup.exe"));
        assert!(!is_launchable_exe_name("crashpad_handler.exe"));
        assert!(!is_launchable_exe_name("updater.exe"));
        assert!(!is_launchable_exe_name("app.dll"));
    }

    #[test]
    fn splits_msiexec_and_quoted_uninstall_commands() {
        let (exe, args) =
            split_windows_command("MsiExec.exe /X{2E334F2C-291A-46DA-9D05-1697F697E04D}").unwrap();
        assert_eq!(exe, "MsiExec.exe");
        assert_eq!(args, vec!["/X{2E334F2C-291A-46DA-9D05-1697F697E04D}"]);

        let (exe2, args2) =
            split_windows_command(r#""C:\Program Files\My App\unins000.exe" /SILENT /NORESTART"#)
                .unwrap();
        assert_eq!(exe2, r"C:\Program Files\My App\unins000.exe");
        assert_eq!(args2, vec!["/SILENT", "/NORESTART"]);
    }

    #[test]
    fn extracts_msi_guid_from_choco_error() {
        let log = r#"ERROR: Running ["C:\WINDOWS\System32\msiexec.exe" /x {1954B9E4-C410-4545-8D2C-24D931CC6472} /qn /X ] was not successful. Exit code was '1639'."#;
        assert_eq!(
            extract_msi_guid(log).as_deref(),
            Some("{1954B9E4-C410-4545-8D2C-24D931CC6472}")
        );
    }
}
