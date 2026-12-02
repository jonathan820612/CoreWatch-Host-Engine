use crate::{
    devices, native,
    network::{self, Tool},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::PathBuf,
    ptr,
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_DOES_NOT_EXIST, ERROR_SERVICE_NOT_ACTIVE,
        GetLastError,
    },
    System::Services::*,
};
use wmi::{Variant, WMIConnection};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Setting {
    Telemetry,
    Firewall,
    Realtime,
    Behavior,
    Cloud,
    Ioav,
    Pua,
    NetProtection,
    ControlledFolder,
    SmartScreen,
    Uac,
    MemoryIntegrity,
    LsaProtection,
    Rdp,
}

pub fn require_admin() -> Result<(), String> {
    native::elevated()
        .then_some(())
        .ok_or_else(|| "Restart CoreWatch as administrator to change this setting.".into())
}

pub fn set(setting: Setting, enabled: bool) -> Result<(), String> {
    require_admin()?;
    match setting {
        Setting::Telemetry => set_telemetry(enabled),
        Setting::Firewall => devices::set_firewall(enabled),
        Setting::SmartScreen
        | Setting::Uac
        | Setting::MemoryIntegrity
        | Setting::LsaProtection
        | Setting::Rdp => set_registry_security(setting, enabled),
        _ => set_defender(setting, enabled),
    }
}

pub(crate) struct Service(SC_HANDLE);

impl Drop for Service {
    fn drop(&mut self) {
        unsafe { CloseServiceHandle(self.0) };
    }
}

impl Service {
    pub(crate) fn manager() -> Result<Self, String> {
        Self::checked(unsafe { OpenSCManagerW(ptr::null(), ptr::null(), SC_MANAGER_CONNECT) })
    }

    fn checked(handle: SC_HANDLE) -> Result<Self, String> {
        if handle.is_null() {
            Err(std::io::Error::last_os_error().to_string())
        } else {
            Ok(Self(handle))
        }
    }

    pub(crate) fn open(&self, name: &str, rights: u32) -> Result<Self, String> {
        Self::checked(unsafe { OpenServiceW(self.0, native::wide(name).as_ptr(), rights) })
    }

    pub(crate) fn set_startup(&self, startup: u32) -> Result<(), String> {
        let result = unsafe {
            ChangeServiceConfigW(
                self.0,
                SERVICE_NO_CHANGE,
                startup,
                SERVICE_NO_CHANGE,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
            )
        };
        if result == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    }

    pub(crate) fn status(&self) -> Result<u32, String> {
        let mut status = SERVICE_STATUS::default();
        if unsafe { QueryServiceStatus(self.0, &mut status) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(status.dwCurrentState)
    }

    pub(crate) fn start(&self) -> Result<(), String> {
        check_service_result(
            unsafe { StartServiceW(self.0, 0, ptr::null()) },
            ERROR_SERVICE_ALREADY_RUNNING,
        )
    }

    pub(crate) fn stop(&self) -> Result<(), String> {
        check_service_result(
            unsafe { ControlService(self.0, SERVICE_CONTROL_STOP, &mut SERVICE_STATUS::default()) },
            ERROR_SERVICE_NOT_ACTIVE,
        )
    }
}

fn check_service_result(result: i32, already: u32) -> Result<(), String> {
    if result == 0 {
        let code = unsafe { GetLastError() };
        if code != already {
            return Err(std::io::Error::from_raw_os_error(code as i32).to_string());
        }
    }
    Ok(())
}

fn set_telemetry(enabled: bool) -> Result<(), String> {
    let manager = unsafe { OpenSCManagerW(ptr::null(), ptr::null(), SC_MANAGER_CONNECT) };
    if manager.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let manager = Service(manager);
    for (name, startup, optional) in [
        ("DiagTrack", SERVICE_AUTO_START, false),
        ("dmwappushservice", SERVICE_DEMAND_START, true),
    ] {
        let service = unsafe {
            OpenServiceW(
                manager.0,
                native::wide(name).as_ptr(),
                SERVICE_CHANGE_CONFIG | SERVICE_START | SERVICE_STOP,
            )
        };
        if service.is_null() {
            let code = unsafe { GetLastError() };
            if optional && code == ERROR_SERVICE_DOES_NOT_EXIST {
                continue;
            }
            return Err(format!(
                "{name}: {}",
                std::io::Error::from_raw_os_error(code as i32)
            ));
        }
        let service = Service(service);
        let result = unsafe {
            ChangeServiceConfigW(
                service.0,
                SERVICE_NO_CHANGE,
                if enabled { startup } else { SERVICE_DISABLED },
                SERVICE_NO_CHANGE,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
            )
        };
        if result == 0 {
            return Err(format!("{name}: {}", std::io::Error::last_os_error()));
        }
        let result = if enabled {
            unsafe { StartServiceW(service.0, 0, ptr::null()) }
        } else {
            unsafe {
                ControlService(
                    service.0,
                    SERVICE_CONTROL_STOP,
                    &mut SERVICE_STATUS::default(),
                )
            }
        };
        if result == 0 {
            let code = unsafe { GetLastError() };
            if code
                != if enabled {
                    ERROR_SERVICE_ALREADY_RUNNING
                } else {
                    ERROR_SERVICE_NOT_ACTIVE
                }
            {
                return Err(format!(
                    "{name}: {}",
                    std::io::Error::from_raw_os_error(code as i32)
                ));
            }
        }
    }
    Ok(())
}

fn set_registry_security(setting: Setting, enabled: bool) -> Result<(), String> {
    use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    match setting {
        Setting::SmartScreen => {
            let (key, _) = hklm
                .create_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer")
                .map_err(|e| format!("Could not open SmartScreen registry key: {e}"))?;
            key.set_value("SmartScreenEnabled", &(if enabled { "Warn" } else { "Off" }))
                .map_err(|e| format!("Could not update SmartScreen: {e}"))?;
        }
        Setting::Uac => {
            let (key, _) = hklm
                .create_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System")
                .map_err(|e| format!("Could not open UAC registry key: {e}"))?;
            key.set_value("EnableLUA", &u32::from(enabled))
                .map_err(|e| format!("Could not update UAC: {e}"))?;
            record_pending_reboot(
                "uac",
                format!(
                    "UAC (User Account Control): {}",
                    if enabled { "Enabled" } else { "Disabled" }
                ),
            );
        }
        Setting::MemoryIntegrity => {
            let (key, _) = hklm
                .create_subkey(r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity")
                .map_err(|e| format!("Could not open Memory Integrity registry key: {e}"))?;
            key.set_value("Enabled", &u32::from(enabled))
                .map_err(|e| format!("Could not update Memory Integrity: {e}"))?;
            record_pending_reboot(
                "memory_integrity",
                format!(
                    "Core Isolation (Memory Integrity): {}",
                    if enabled { "Enabled" } else { "Disabled" }
                ),
            );
        }
        Setting::LsaProtection => {
            let (key, _) = hklm
                .create_subkey(r"SYSTEM\CurrentControlSet\Control\Lsa")
                .map_err(|e| format!("Could not open LSA registry key: {e}"))?;
            key.set_value("RunAsPPL", &u32::from(enabled))
                .map_err(|e| format!("Could not update LSA Protection: {e}"))?;
            record_pending_reboot(
                "lsa_protection",
                format!(
                    "LSA Protection (RunAsPPL): {}",
                    if enabled { "Enabled" } else { "Disabled" }
                ),
            );
        }
        Setting::Rdp => {
            let (key, _) = hklm
                .create_subkey(r"SYSTEM\CurrentControlSet\Control\Terminal Server")
                .map_err(|e| format!("Could not open Remote Desktop registry key: {e}"))?;
            key.set_value("fDenyTSConnections", &u32::from(!enabled))
                .map_err(|e| format!("Could not update Remote Desktop: {e}"))?;
        }
        _ => unreachable!(),
    }
    Ok(())
}

fn set_defender(setting: Setting, enabled: bool) -> Result<(), String> {
    let wmi = WMIConnection::with_namespace_path(r"ROOT\Microsoft\Windows\Defender")
        .map_err(|error| error.to_string())?;
    let tamper_locked_setting = matches!(
        setting,
        Setting::Realtime | Setting::Behavior | Setting::Ioav | Setting::Cloud
    );
    let apply = || -> wmi::WMIResult<()> {
        if tamper_locked_setting {
            let status = wmi
                .exec_query("SELECT * FROM MSFT_MpComputerStatus")?
                .next()
                .transpose()?;
            let tamper = status
                .as_ref()
                .and_then(|status| status.get_property("IsTamperProtected").ok());
            if tamper != Some(Variant::Bool(false)) {
                return Ok(());
            }
        }
        let class = wmi.get_object("MSFT_MpPreference")?;
        let input = class
            .get_method("Set")?
            .ok_or(wmi::WMIError::NullPointerResult)?
            .spawn_instance()?;
        let (property, value) = match setting {
            Setting::Realtime => ("DisableRealtimeMonitoring", Variant::Bool(!enabled)),
            Setting::Behavior => ("DisableBehaviorMonitoring", Variant::Bool(!enabled)),
            Setting::Ioav => ("DisableIOAVProtection", Variant::Bool(!enabled)),
            Setting::Cloud => ("MAPSReporting", Variant::UI1(if enabled { 2 } else { 0 })),
            Setting::Pua => ("PUAProtection", Variant::UI1(if enabled { 1 } else { 0 })),
            Setting::NetProtection => (
                "EnableNetworkProtection",
                Variant::UI1(if enabled { 1 } else { 0 }),
            ),
            Setting::ControlledFolder => (
                "EnableControlledFolderAccess",
                Variant::UI1(if enabled { 1 } else { 0 }),
            ),
            _ => unreachable!(),
        };
        input.put_property(property, value)?;
        if let Some(result) = wmi.exec_method("MSFT_MpPreference", "Set", Some(&input))? {
            let code = result.get_property("ReturnValue")?;
            if !matches!(code, Variant::I4(0) | Variant::UI4(0)) {
                return Err(wmi::WMIError::ConvertVariantError(format!(
                    "Defender returned {code:?}"
                )));
            }
        }
        Ok(())
    };
    apply().map_err(|error| format!("Windows Defender rejected the change. {error}"))?;
    let (class, field) = match setting {
        Setting::Realtime => ("MSFT_MpComputerStatus", "RealTimeProtectionEnabled"),
        Setting::Behavior => ("MSFT_MpComputerStatus", "BehaviorMonitorEnabled"),
        Setting::Ioav => ("MSFT_MpComputerStatus", "IoavProtectionEnabled"),
        Setting::Cloud => ("MSFT_MpPreference", "MAPSReporting"),
        Setting::Pua => ("MSFT_MpPreference", "PUAProtection"),
        Setting::NetProtection => ("MSFT_MpPreference", "EnableNetworkProtection"),
        Setting::ControlledFolder => ("MSFT_MpPreference", "EnableControlledFolderAccess"),
        _ => unreachable!(),
    };
    let query = format!("SELECT {field} FROM {class}");
    for _ in 0..4 {
        let current = wmi
            .exec_query(&query)
            .ok()
            .and_then(|mut rows| rows.next()?.ok())
            .and_then(|row| row.get_property(field).ok());
        let current = match current {
            Some(Variant::Bool(value)) => Some(value),
            Some(Variant::UI1(value)) => Some(value != 0),
            Some(Variant::UI4(value)) => Some(value != 0),
            Some(Variant::I4(value)) => Some(value != 0),
            _ => None,
        };
        if current == Some(enabled) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    Err("Windows Defender did not apply the requested state. Tamper Protection or a managed policy may control this setting.".into())
}

pub fn set_network_profile(index: u32, private: bool) -> Result<(), String> {
    require_admin()?;
    let adapters = native::adapters().ok_or("Windows network adapters are unavailable.")?;
    if native::default_ipv4_route(&adapters).map(|(current, _)| current) != Some(index) {
        return Err("The active network adapter changed. Refresh and try again.".into());
    }
    let wmi = WMIConnection::with_namespace_path(r"ROOT\StandardCimv2")
        .map_err(|error| error.to_string())?;
    let query = format!("SELECT * FROM MSFT_NetConnectionProfile WHERE InterfaceIndex = {index}");
    let profile = wmi
        .exec_query(query)
        .map_err(|error| error.to_string())?
        .next()
        .transpose()
        .map_err(|error| error.to_string())?
        .ok_or("The active network profile is unavailable.")?;
    match profile
        .get_property("NetworkCategory")
        .map_err(|error| error.to_string())?
    {
        Variant::UI4(0 | 1) | Variant::I4(0 | 1) => (),
        _ => return Err("The network category is managed by Windows or your organization.".into()),
    }
    profile
        .put_property("NetworkCategory", Variant::UI4(u32::from(private)))
        .and_then(|()| wmi.put_instance(&profile))
        .map_err(|error| format!("Windows rejected the network profile change. {error}"))
}

pub fn restart() -> Result<(), String> {
    network::system_tool(Tool::Shutdown, ["/r", "/t", "0"]).map(|_| ())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagefileDriveInfo {
    pub drive: String,
    pub label: String,
    pub free_mb: u64,
    pub total_mb: u64,
    pub mode: String,
    pub initial_mb: u32,
    pub max_mb: u32,
    pub allocated_mb: u32,
    pub current_usage_mb: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagefileConfig {
    pub automatic: bool,
    pub total_ram_mb: u64,
    pub recommended_mb: u64,
    pub elevated: bool,
    pub drives: Vec<PagefileDriveInfo>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PagefileDriveUpdate {
    pub drive: String,
    pub mode: String,
    pub initial_mb: u32,
    pub max_mb: u32,
}

pub fn parse_paging_files_entries(entries: &[String]) -> (bool, HashMap<String, (String, u32, u32)>) {
    let mut automatic = false;
    let mut map = HashMap::new();
    for raw in entries {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(path) = parts.next() else { continue };
        if path.starts_with("?:\\") {
            automatic = true;
            continue;
        }
        let drive = path
            .get(..2)
            .filter(|d| d.as_bytes()[0].is_ascii_alphabetic() && d.as_bytes()[1] == b':')
            .map(|d| d.to_ascii_uppercase());
        let Some(drive) = drive else { continue };
        let initial: u32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        let max: u32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        let mode = if initial == 0 && max == 0 {
            "system".to_owned()
        } else {
            "custom".to_owned()
        };
        map.insert(drive, (mode, initial, max));
    }
    (automatic, map)
}

pub fn read_pagefile_config() -> Result<PagefileConfig, String> {
    use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let entries: Vec<String> = hklm
        .open_subkey(r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management")
        .and_then(|k| k.get_value::<Vec<String>, _>("PagingFiles"))
        .unwrap_or_default();
    let (mut automatic, configured) = parse_paging_files_entries(&entries);

    let mut live_usage: HashMap<String, (u32, u32)> = HashMap::new();
    if let Ok(wmi) = WMIConnection::new() {
        if let Ok(rows) = wmi.exec_query("SELECT AutomaticManagedPagefile FROM Win32_ComputerSystem")
            && let Some(Ok(row)) = rows.into_iter().next()
            && let Ok(Variant::Bool(flag)) = row.get_property("AutomaticManagedPagefile")
        {
            automatic = flag;
        }
        if let Ok(rows) =
            wmi.exec_query("SELECT Name, AllocatedBaseSize, CurrentUsage FROM Win32_PageFileUsage")
        {
            for row in rows.flatten() {
                if let Ok(Variant::String(name)) = row.get_property("Name")
                    && let Some(drive) = name.get(..2)
                {
                    let alloc = match row.get_property("AllocatedBaseSize").ok() {
                        Some(Variant::UI4(v)) => v,
                        Some(Variant::I4(v)) => v.max(0) as u32,
                        _ => 0,
                    };
                    let used = match row.get_property("CurrentUsage").ok() {
                        Some(Variant::UI4(v)) => v,
                        Some(Variant::I4(v)) => v.max(0) as u32,
                        _ => 0,
                    };
                    live_usage.insert(drive.to_ascii_uppercase(), (alloc, used));
                }
            }
        }
    }

    let total_ram_mb = native::memory_usage()
        .map(|(_, total)| total / (1024 * 1024))
        .unwrap_or(16384);
    let recommended_mb = ((total_ram_mb as f64) * 1.125).round() as u64;
    let recommended_mb = recommended_mb.clamp(1024, 32768);

    let mut drives = Vec::new();
    let disks = sysinfo::Disks::new_with_refreshed_list();
    for disk in disks.list() {
        let mount = disk.mount_point().to_string_lossy();
        let bytes = mount.as_bytes();
        if bytes.len() < 2 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
            continue;
        }
        let drive = mount[..2].to_ascii_uppercase();
        if drives.iter().any(|d: &PagefileDriveInfo| d.drive == drive) {
            continue;
        }
        let (mode, initial_mb, max_mb) = configured
            .get(&drive)
            .cloned()
            .unwrap_or_else(|| ("none".to_owned(), 0, 0));
        let (allocated_mb, current_usage_mb) = live_usage.get(&drive).copied().unwrap_or((0, 0));
        drives.push(PagefileDriveInfo {
            drive,
            label: disk.name().to_string_lossy().into_owned(),
            free_mb: disk.available_space() / (1024 * 1024),
            total_mb: disk.total_space() / (1024 * 1024),
            mode,
            initial_mb,
            max_mb,
            allocated_mb,
            current_usage_mb,
        });
    }
    drives.sort_by(|a, b| a.drive.cmp(&b.drive));

    Ok(PagefileConfig {
        automatic,
        total_ram_mb,
        recommended_mb,
        elevated: native::elevated(),
        drives,
    })
}

pub fn set_pagefile_config(
    automatic: bool,
    drives: Vec<PagefileDriveUpdate>,
) -> Result<String, String> {
    require_admin()?;
    use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};

    let mut reg_entries: Vec<String> = Vec::new();
    if automatic {
        reg_entries.push(r"?:\pagefile.sys".to_owned());
    } else {
        let valid_drives: HashMap<String, u64> = sysinfo::Disks::new_with_refreshed_list()
            .list()
            .iter()
            .filter_map(|d| {
                let m = d.mount_point().to_string_lossy();
                let b = m.as_bytes();
                (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
                    .then(|| (m[..2].to_ascii_uppercase(), d.total_space() / (1024 * 1024)))
            })
            .collect();
        for item in &drives {
            let drv = item.drive.trim().to_ascii_uppercase();
            let Some(&total_mb) = valid_drives.get(&drv) else {
                return Err(format!("Drive '{drv}' is not a mounted local drive."));
            };
            match item.mode.as_str() {
                "system" => reg_entries.push(format!(r"{drv}\pagefile.sys 0 0")),
                "custom" => {
                    if item.initial_mb < 16 {
                        return Err(format!(
                            "{drv}: Initial pagefile size must be at least 16 MB."
                        ));
                    }
                    if item.max_mb < item.initial_mb {
                        return Err(format!(
                            "{drv}: Maximum size ({} MB) cannot be less than initial size ({} MB).",
                            item.max_mb, item.initial_mb
                        ));
                    }
                    if u64::from(item.max_mb) > total_mb {
                        return Err(format!(
                            "{drv}: Maximum size ({} MB) exceeds drive capacity ({total_mb} MB).",
                            item.max_mb
                        ));
                    }
                    reg_entries.push(format!(
                        r"{drv}\pagefile.sys {} {}",
                        item.initial_mb, item.max_mb
                    ));
                }
                "none" => {}
                other => return Err(format!("Unknown pagefile mode '{other}'.")),
            }
        }
    }

    // Update WMI AutomaticManagedPagefile flag first (keeps Windows System Properties UI in sync)
    if let Ok(wmi) = WMIConnection::new()
        && let Ok(rows) = wmi.exec_query("SELECT * FROM Win32_ComputerSystem")
        && let Some(Ok(cs)) = rows.into_iter().next()
    {
        let _ = cs
            .put_property("AutomaticManagedPagefile", Variant::Bool(automatic))
            .and_then(|()| wmi.put_instance(&cs));
    }

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let (key, _) = hklm
        .create_subkey(r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management")
        .map_err(|e| format!("Could not open Windows Memory Management registry key: {e}"))?;
    key.set_value("PagingFiles", &reg_entries)
        .map_err(|e| format!("Could not write PagingFiles registry configuration: {e}"))?;

    let summary = if automatic {
        "Pagefile Update: Automatic (all drives)".to_owned()
    } else if reg_entries.is_empty() {
        "Pagefile Update: Disabled on all drives".to_owned()
    } else {
        let parts: Vec<String> = drives
            .iter()
            .filter_map(|d| {
                let drv = d.drive.trim().to_ascii_uppercase();
                match d.mode.as_str() {
                    "system" => Some(format!("{drv} System Managed")),
                    "custom" => Some(format!("{drv} {}–{} MB", d.initial_mb, d.max_mb)),
                    _ => None,
                }
            })
            .collect();
        format!("Pagefile Update: {}", parts.join(", "))
    };
    record_pending_reboot("pagefile", summary);

    Ok(if automatic {
        "Pagefile set to Windows Automatic Management. Restart Windows to apply changes.".into()
    } else if reg_entries.is_empty() {
        "Paging files disabled across all drives. Restart Windows to apply changes.".into()
    } else {
        format!(
            "Saved pagefile configuration for {} drive(s). Restart Windows to apply changes.",
            reg_entries.len()
        )
    })
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedRebootState {
    boot_epoch_secs: u64,
    reasons: BTreeMap<String, String>,
}

fn current_boot_epoch_secs() -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let up = sysinfo::System::uptime();
    now.saturating_sub(up)
}

fn same_boot_session(saved: u64, current: u64) -> bool {
    saved > 0 && saved.abs_diff(current) <= 45
}

fn pending_reboot_store_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join("com.corewatch.rust.dashboard").join("pending-reboot.json"))
}

fn reboot_tracker() -> &'static Mutex<PersistedRebootState> {
    static TRACKER: OnceLock<Mutex<PersistedRebootState>> = OnceLock::new();
    TRACKER.get_or_init(|| {
        let boot = current_boot_epoch_secs();
        let loaded = pending_reboot_store_path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str::<PersistedRebootState>(&raw).ok())
            .filter(|st| same_boot_session(st.boot_epoch_secs, boot))
            .unwrap_or(PersistedRebootState {
                boot_epoch_secs: boot,
                reasons: BTreeMap::new(),
            });
        Mutex::new(loaded)
    })
}

pub fn record_pending_reboot(category: impl Into<String>, detail: impl Into<String>) {
    let boot = current_boot_epoch_secs();
    let mut guard = reboot_tracker().lock().unwrap_or_else(|e| e.into_inner());
    if !same_boot_session(guard.boot_epoch_secs, boot) {
        guard.boot_epoch_secs = boot;
        guard.reasons.clear();
    }
    guard.reasons.insert(category.into(), detail.into());
    if let Some(path) = pending_reboot_store_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&*guard) {
            let _ = fs::write(path, json);
        }
    }
}

pub fn app_pending_reboot_reasons() -> Vec<String> {
    let boot = current_boot_epoch_secs();
    let mut guard = reboot_tracker().lock().unwrap_or_else(|e| e.into_inner());
    if !same_boot_session(guard.boot_epoch_secs, boot) {
        guard.boot_epoch_secs = boot;
        guard.reasons.clear();
    }
    guard.reasons.values().cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_paging_files_multi_sz() {
        let auto = vec![r"?:\pagefile.sys".to_owned()];
        let (is_auto, map) = parse_paging_files_entries(&auto);
        assert!(is_auto);
        assert!(map.is_empty());

        let custom = vec![
            r"C:\pagefile.sys 4096 16384".to_owned(),
            r"D:\pagefile.sys 0 0".to_owned(),
        ];
        let (is_auto, map) = parse_paging_files_entries(&custom);
        assert!(!is_auto);
        assert_eq!(map.get("C:"), Some(&("custom".to_owned(), 4096, 16384)));
        assert_eq!(map.get("D:"), Some(&("system".to_owned(), 0, 0)));
    }
}
