//! Per-Game Performance & Telemetry Profiles (`v2.4.0`)
//!
//! Vendor-agnostic, zero-hook, anti-cheat-safe per-executable orchestration with
//! CPU topology awareness (Hybrid P/E-Cores + Dual-CCD L3 / 3D V-Cache),
//! Windows 11 EcoQoS background throttling, reversible OS/Thermal/RGB/HUD switching,
//! and Closed-Loop Proof Mode paired with `Game Performance Capture`.

use crate::{dashboard_actions, night_light, rgb_studio, thermal};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Write,
    mem,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use sysinfo::{ProcessesToUpdate, System};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    System::{
        SystemInformation::{
            GetLogicalProcessorInformationEx, RelationCache, RelationProcessorCore,
            SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
        },
        Threading::{
            ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetPriorityClass,
            GetProcessAffinityMask, HIGH_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, OpenProcess,
            PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_SET_INFORMATION, ProcessPowerThrottling, SetPriorityClass,
            SetProcessAffinityMask, SetProcessInformation,
        },
    },
};

const STORE_FILE: &str = "game-profiles.json";

const NOISE_EXECUTABLES: &[&str] = &[
    "discord.exe",
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "steamwebhelper.exe",
    "obs64.exe",
    "epicgameslauncher.exe",
];

const ANTICHEAT_PROCESSES: &[(&str, &str)] = &[
    ("vgc.exe", "Riot Vanguard"),
    ("vgtray.exe", "Riot Vanguard"),
    ("easyanticheat.exe", "Easy Anti-Cheat"),
    ("easyanticheat_eos.exe", "Easy Anti-Cheat (EOS)"),
    ("beservice.exe", "BattlEye"),
    ("eaanticheat.gameservice.exe", "EA Javelin Anti-Cheat"),
    (
        "eaanticheat.gameservicelauncher.exe",
        "EA Javelin Anti-Cheat",
    ),
    ("faceitservice.exe", "FACEIT Anti-Cheat"),
    ("faceitclient.exe", "FACEIT Anti-Cheat"),
    ("ace-service64.exe", "Anti-Cheat Expert (ACE)"),
    ("sguard64.exe", "Anti-Cheat Expert (ACE)"),
];

fn detect_active_anticheat(sys: &System) -> Option<&'static str> {
    for proc in sys.processes().values() {
        let name = proc.name().to_string_lossy().to_ascii_lowercase();
        if let Some((_, label)) = ANTICHEAT_PROCESSES.iter().find(|(exe, _)| *exe == name) {
            return Some(*label);
        }
    }
    None
}

fn is_anticheat_process(lower_name: &str) -> bool {
    ANTICHEAT_PROCESSES
        .iter()
        .any(|(exe, _)| *exe == lower_name)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AntiCheatStatus {
    pub active: bool,
    pub detected: Option<String>,
    pub paused_input_lab: bool,
    pub paused_vigem: bool,
    pub summary: String,
}

static AC_CACHE: OnceLock<Mutex<(Instant, Option<&'static str>)>> = OnceLock::new();

pub fn detect_active_anticheat_now() -> Option<&'static str> {
    let cache = AC_CACHE.get_or_init(|| {
        Mutex::new((
            Instant::now()
                .checked_sub(Duration::from_secs(10))
                .unwrap_or_else(Instant::now),
            None,
        ))
    });
    if let Ok(guard) = cache.lock()
        && guard.0.elapsed() < Duration::from_secs(2)
    {
        return guard.1;
    }
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let found = detect_active_anticheat(&sys);
    if let Ok(mut guard) = cache.lock() {
        *guard = (Instant::now(), found);
    }
    found
}

pub fn enforce_anticheat_guardrails() -> AntiCheatStatus {
    if let Some(ac) = detect_active_anticheat_now() {
        let paused_input_lab = crate::input_lab::is_running();
        if paused_input_lab {
            crate::input_lab::stop_if_running();
        }
        let paused_vigem = crate::vigem::is_running();
        if paused_vigem {
            crate::vigem::stop_if_running();
        }
        AntiCheatStatus {
            active: true,
            detected: Some(ac.to_owned()),
            paused_input_lab,
            paused_vigem,
            summary: format!(
                "Anti-Cheat Safe Mode ({ac} active): global Raw Input, ViGEmBus bridge, and game handle priority/affinity tuning are paused."
            ),
        }
    } else {
        AntiCheatStatus {
            active: false,
            detected: None,
            paused_input_lab: false,
            paused_vigem: false,
            summary: "No anti-cheat detected.".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuTopology {
    pub logical_cpus: usize,
    pub physical_cores: usize,
    pub is_hybrid: bool,
    pub is_multi_ccd: bool,
    pub game_affinity_mask: usize,
    pub background_affinity_mask: usize,
    pub game_mask_hex: String,
    pub background_mask_hex: String,
    pub summary_label: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoreRouting {
    #[default]
    OptimalGame,
    None,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GamePriority {
    Normal,
    #[default]
    AboveNormal,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GameProfile {
    pub id: String,
    pub name: String,
    pub exe_name: String,
    pub enabled: bool,
    pub core_routing: CoreRouting,
    pub priority: GamePriority,
    pub throttle_background_noise: bool,
    pub power_plan: Option<String>,
    pub thermal_preset: Option<String>,
    pub rgb_preset: Option<String>,
    pub pause_night_light: bool,
    pub hud_layout: Option<String>,
    pub auto_arm_blackbox: bool,
    pub proof_baseline_id: Option<String>,
    pub last_proof_verdict: Option<String>,
    pub last_proof_summary: Option<String>,
}

impl Default for GameProfile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            exe_name: String::new(),
            enabled: true,
            core_routing: CoreRouting::OptimalGame,
            priority: GamePriority::AboveNormal,
            throttle_background_noise: true,
            power_plan: Some("gaming".into()),
            thermal_preset: Some("performance".into()),
            rgb_preset: None,
            pause_night_light: true,
            hud_layout: None,
            auto_arm_blackbox: true,
            proof_baseline_id: None,
            last_proof_verdict: None,
            last_proof_summary: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingReceipt {
    pub setting: String,
    pub status: String, // Applied | Skipped | Restored | Failed
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveSessionInfo {
    pub profile_id: String,
    pub profile_name: String,
    pub exe_name: String,
    pub game_pid: Option<u32>,
    pub routed_procs: usize,
    pub applied_actions: Vec<String>,
    pub receipts: Vec<SettingReceipt>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameProfilesSnapshot {
    pub auto_watch_enabled: bool,
    pub topology: CpuTopology,
    pub active_session: Option<ActiveSessionInfo>,
    pub last_reverted_profile: Option<String>,
    pub last_revert_receipts: Vec<SettingReceipt>,
    pub profiles: Vec<GameProfile>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct PersistedProfiles {
    auto_watch_enabled: bool,
    profiles: Vec<GameProfile>,
}

#[derive(Debug, Clone)]
struct SavedProcState {
    pid: u32,
    prev_priority: u32,
    prev_affinity: usize,
    applied_eco: bool,
}

#[derive(Debug, Clone)]
pub struct ThermalRevertState {
    pub active_preset: String,
    pub modes: HashMap<String, thermal::ControlMode>,
}

#[derive(Debug, Clone)]
pub struct RgbRevertState {
    pub effect: rgb_studio::RgbEffect,
    pub primary_hex: String,
    pub secondary_hex: String,
    pub brightness: u8,
    pub speed: u8,
}

#[derive(Debug, Clone)]
pub struct RevertTarget {
    pub profile_name: String,
    pub prev_power_plan: Option<String>,
    pub prev_night_light: Option<bool>,
    pub prev_hud_layout: Option<String>,
    pub prev_thermal: Option<ThermalRevertState>,
    pub prev_rgb: Option<RgbRevertState>,
    pub blackbox_was_armed: bool,
    pub restore_blackbox: bool,
}

pub type ProcessEval = (
    Option<(GameProfile, Option<u32>)>,
    Option<(RevertTarget, Vec<SettingReceipt>)>,
);

struct LiveSession {
    info: ActiveSessionInfo,
    saved_procs: Vec<SavedProcState>,
    revert: RevertTarget,
}

pub struct GameProfilesEngine {
    inner: Mutex<Inner>,
}

struct Inner {
    data_dir: Option<PathBuf>,
    topology: CpuTopology,
    persisted: PersistedProfiles,
    active: Option<LiveSession>,
    last_reverted_profile: Option<String>,
    last_revert_receipts: Vec<SettingReceipt>,
}

pub fn default_game_profiles() -> Vec<GameProfile> {
    vec![
        GameProfile {
            id: "measurement-baseline".into(),
            name: "Measurement Baseline (Observe Only)".into(),
            exe_name: "benchmark-game.exe".into(),
            enabled: false,
            core_routing: CoreRouting::None,
            priority: GamePriority::Normal,
            throttle_background_noise: false,
            power_plan: None,
            thermal_preset: None,
            rgb_preset: None,
            pause_night_light: false,
            hud_layout: None,
            auto_arm_blackbox: true,
            ..Default::default()
        },
        GameProfile {
            id: "cs2".into(),
            name: "Counter-Strike 2".into(),
            exe_name: "cs2.exe".into(),
            enabled: true,
            core_routing: CoreRouting::OptimalGame,
            priority: GamePriority::High,
            throttle_background_noise: true,
            power_plan: Some("gaming".into()),
            thermal_preset: Some("performance".into()),
            rgb_preset: Some("gaming-crimson".into()),
            pause_night_light: true,
            hud_layout: Some("compact".into()),
            auto_arm_blackbox: true,
            ..Default::default()
        },
        GameProfile {
            id: "cyberpunk2077".into(),
            name: "Cyberpunk 2077".into(),
            exe_name: "cyberpunk2077.exe".into(),
            enabled: true,
            core_routing: CoreRouting::OptimalGame,
            priority: GamePriority::AboveNormal,
            throttle_background_noise: true,
            power_plan: Some("gaming".into()),
            thermal_preset: Some("performance".into()),
            rgb_preset: Some("corewatch-cyber".into()),
            pause_night_light: true,
            hud_layout: Some("horizontal".into()),
            auto_arm_blackbox: true,
            ..Default::default()
        },
        GameProfile {
            id: "eldenring".into(),
            name: "Elden Ring".into(),
            exe_name: "eldenring.exe".into(),
            enabled: true,
            core_routing: CoreRouting::OptimalGame,
            priority: GamePriority::AboveNormal,
            throttle_background_noise: true,
            power_plan: Some("gaming".into()),
            thermal_preset: Some("balanced".into()),
            rgb_preset: None,
            pause_night_light: true,
            hud_layout: None,
            auto_arm_blackbox: true,
            ..Default::default()
        },
    ]
}

#[derive(Debug, Clone, Copy)]
pub struct CoreClusterInput {
    pub mask: usize,
    pub efficiency_class: u8,
}

/// Computes optimal game vs background affinity masks from core & L3 cluster masks.
pub fn compute_topology_masks(
    cores: &[CoreClusterInput],
    l3_masks: &[usize],
    fallback_logical: usize,
) -> CpuTopology {
    let all_mask = cores.iter().fold(0usize, |acc, c| acc | c.mask);
    let logical_cpus = if all_mask != 0 {
        all_mask.count_ones() as usize
    } else {
        fallback_logical.max(1)
    };
    let physical_cores = if cores.is_empty() {
        logical_cpus
    } else {
        cores.len()
    };

    let max_eff = cores.iter().map(|c| c.efficiency_class).max().unwrap_or(0);
    let min_eff = cores.iter().map(|c| c.efficiency_class).min().unwrap_or(0);
    if max_eff > min_eff && !cores.is_empty() {
        let p_mask = cores
            .iter()
            .filter(|c| c.efficiency_class == max_eff)
            .fold(0usize, |acc, c| acc | c.mask);
        let e_mask = all_mask & !p_mask;
        if p_mask != 0 && e_mask != 0 {
            let p_count = cores
                .iter()
                .filter(|c| c.efficiency_class == max_eff)
                .count();
            let e_count = cores.len().saturating_sub(p_count);
            return CpuTopology {
                logical_cpus,
                physical_cores,
                is_hybrid: true,
                is_multi_ccd: false,
                game_affinity_mask: p_mask,
                background_affinity_mask: e_mask,
                game_mask_hex: format!("0x{p_mask:X}"),
                background_mask_hex: format!("0x{e_mask:X}"),
                summary_label: format!(
                    "Hybrid CPU: {p_count} P-Cores (game) / {e_count} E-Cores (background)"
                ),
            };
        }
    }

    // Deduplicate L3 cache group masks for dual-CCD processors (e.g., Ryzen 7950X3D/9950X3D).
    let mut unique_l3: Vec<usize> = Vec::new();
    for &m in l3_masks {
        if m != 0 && !unique_l3.contains(&m) {
            unique_l3.push(m);
        }
    }
    if unique_l3.len() >= 2 {
        let ccd0 = unique_l3[0];
        let rest = unique_l3[1..].iter().fold(0usize, |acc, &m| acc | m);
        if ccd0 != 0 && rest != 0 {
            return CpuTopology {
                logical_cpus,
                physical_cores,
                is_hybrid: false,
                is_multi_ccd: true,
                game_affinity_mask: ccd0,
                background_affinity_mask: rest,
                game_mask_hex: format!("0x{ccd0:X}"),
                background_mask_hex: format!("0x{rest:X}"),
                summary_label: format!(
                    "Dual-CCD L3 ({} clusters): CCD0 (game) / CCD1 (background)",
                    unique_l3.len()
                ),
            };
        }
    }

    let safe_all = if all_mask != 0 {
        all_mask
    } else if logical_cpus >= usize::BITS as usize {
        usize::MAX
    } else {
        (1usize << logical_cpus) - 1
    };
    CpuTopology {
        logical_cpus,
        physical_cores,
        is_hybrid: false,
        is_multi_ccd: false,
        game_affinity_mask: safe_all,
        background_affinity_mask: safe_all,
        game_mask_hex: format!("0x{safe_all:X}"),
        background_mask_hex: format!("0x{safe_all:X}"),
        summary_label: format!("Uniform SMP: {physical_cores} cores / {logical_cpus} threads"),
    }
}

pub fn detect_cpu_topology() -> CpuTopology {
    let fallback = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(4);
    let mut cores = Vec::new();
    let mut l3_masks = Vec::new();

    unsafe {
        let mut len = 0u32;
        let _ =
            GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut len);
        if len > 0 {
            let mut buf = vec![0u8; len as usize];
            if GetLogicalProcessorInformationEx(
                RelationProcessorCore,
                buf.as_mut_ptr().cast(),
                &mut len,
            ) != 0
            {
                let mut offset = 0usize;
                while offset + mem::size_of::<u32>() * 2 <= len as usize {
                    let info = &*buf
                        .as_ptr()
                        .add(offset)
                        .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
                    if info.Size == 0 {
                        break;
                    }
                    if info.Relationship == RelationProcessorCore {
                        let proc = info.Anonymous.Processor;
                        if proc.GroupCount > 0 {
                            cores.push(CoreClusterInput {
                                mask: proc.GroupMask[0].Mask,
                                efficiency_class: proc.EfficiencyClass,
                            });
                        }
                    }
                    offset += info.Size as usize;
                }
            }
        }

        let mut cache_len = 0u32;
        let _ =
            GetLogicalProcessorInformationEx(RelationCache, std::ptr::null_mut(), &mut cache_len);
        if cache_len > 0 {
            let mut buf = vec![0u8; cache_len as usize];
            if GetLogicalProcessorInformationEx(
                RelationCache,
                buf.as_mut_ptr().cast(),
                &mut cache_len,
            ) != 0
            {
                let mut offset = 0usize;
                while offset + mem::size_of::<u32>() * 2 <= cache_len as usize {
                    let info = &*buf
                        .as_ptr()
                        .add(offset)
                        .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
                    if info.Size == 0 {
                        break;
                    }
                    if info.Relationship == RelationCache {
                        let cache = info.Anonymous.Cache;
                        if cache.Level == 3 {
                            l3_masks.push(cache.Anonymous.GroupMask.Mask);
                        }
                    }
                    offset += info.Size as usize;
                }
            }
        }
    }

    compute_topology_masks(&cores, &l3_masks, fallback)
}

fn load_store(dir: Option<&Path>) -> PersistedProfiles {
    let Some(dir) = dir else {
        return PersistedProfiles {
            auto_watch_enabled: true,
            profiles: default_game_profiles(),
        };
    };
    let path = dir.join(STORE_FILE);
    let Ok(bytes) = fs::read(path) else {
        return PersistedProfiles {
            auto_watch_enabled: true,
            profiles: default_game_profiles(),
        };
    };
    let mut parsed: PersistedProfiles = serde_json::from_slice(&bytes).unwrap_or_default();
    if parsed.profiles.is_empty() {
        parsed.profiles = default_game_profiles();
        parsed.auto_watch_enabled = true;
    }
    parsed
}

fn save_store(dir: Option<&Path>, store: &PersistedProfiles) -> Result<(), String> {
    let Some(dir) = dir else {
        return Ok(());
    };
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let target = dir.join(STORE_FILE);
    let tmp = dir.join(format!("{STORE_FILE}.tmp"));
    let json = serde_json::to_vec_pretty(store).map_err(|e| e.to_string())?;
    let mut file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
    file.write_all(&json).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
    Ok(())
}

fn set_process_eco_qos(handle: windows_sys::Win32::Foundation::HANDLE, enable: bool) -> bool {
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if enable {
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED
        } else {
            0
        },
    };
    unsafe {
        SetProcessInformation(
            handle,
            ProcessPowerThrottling,
            (&raw const state).cast(),
            mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        ) != 0
    }
}

fn apply_process_tuning(
    pid: u32,
    new_priority: Option<u32>,
    new_affinity: Option<usize>,
    enable_eco: bool,
) -> Option<SavedProcState> {
    unsafe {
        let handle = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION,
            0,
            pid,
        );
        if handle.is_null() {
            return None;
        }
        let prev_priority = GetPriorityClass(handle);
        let mut prev_affinity = 0usize;
        let mut sys_mask = 0usize;
        let has_aff = GetProcessAffinityMask(handle, &mut prev_affinity, &mut sys_mask) != 0;

        if let Some(prio) = new_priority
            && prio != 0
        {
            let _ = SetPriorityClass(handle, prio);
        }
        if let Some(mask) = new_affinity
            && has_aff
        {
            let target_mask = mask & sys_mask;
            if target_mask != 0 {
                let _ = SetProcessAffinityMask(handle, target_mask);
            }
        }
        let applied_eco = if enable_eco {
            set_process_eco_qos(handle, true)
        } else {
            false
        };
        CloseHandle(handle);
        Some(SavedProcState {
            pid,
            prev_priority,
            prev_affinity,
            applied_eco,
        })
    }
}

fn restore_process_tuning(saved: &SavedProcState) {
    unsafe {
        let handle = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION,
            0,
            saved.pid,
        );
        if handle.is_null() {
            return;
        }
        if saved.prev_priority != 0 {
            let _ = SetPriorityClass(handle, saved.prev_priority);
        }
        if saved.prev_affinity != 0 {
            let _ = SetProcessAffinityMask(handle, saved.prev_affinity);
        }
        if saved.applied_eco {
            let _ = set_process_eco_qos(handle, false);
        }
        CloseHandle(handle);
    }
}

fn normalize_exe(raw: &str) -> String {
    let leaf = raw.trim().rsplit(['\\', '/']).next().unwrap_or("");
    let lower = leaf.to_ascii_lowercase();
    if lower.is_empty() || lower.ends_with(".exe") {
        lower
    } else {
        format!("{lower}.exe")
    }
}

impl GameProfilesEngine {
    pub fn open(data_dir: Option<&Path>) -> Self {
        let persisted = load_store(data_dir);
        let topology = detect_cpu_topology();
        Self {
            inner: Mutex::new(Inner {
                data_dir: data_dir.map(Path::to_path_buf),
                topology,
                persisted,
                active: None,
                last_reverted_profile: None,
                last_revert_receipts: Vec::new(),
            }),
        }
    }

    pub fn snapshot(&self) -> GameProfilesSnapshot {
        let st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        GameProfilesSnapshot {
            auto_watch_enabled: st.persisted.auto_watch_enabled,
            topology: st.topology.clone(),
            active_session: st.active.as_ref().map(|a| a.info.clone()),
            last_reverted_profile: st.last_reverted_profile.clone(),
            last_revert_receipts: st.last_revert_receipts.clone(),
            profiles: st.persisted.profiles.clone(),
        }
    }

    pub fn set_auto_watch(&self, enabled: bool) -> Result<GameProfilesSnapshot, String> {
        {
            let mut st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            st.persisted.auto_watch_enabled = enabled;
            save_store(st.data_dir.as_deref(), &st.persisted)?;
        }
        Ok(self.snapshot())
    }

    pub fn save_profile(&self, mut profile: GameProfile) -> Result<GameProfilesSnapshot, String> {
        profile.name = profile.name.trim().chars().take(48).collect();
        profile.exe_name = normalize_exe(&profile.exe_name);
        if profile.name.is_empty() || profile.exe_name.is_empty() {
            return Err("Game Profile requires both a Name and Executable (e.g. game.exe).".into());
        }
        if profile.id.trim().is_empty() {
            profile.id = profile
                .exe_name
                .trim_end_matches(".exe")
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect();
        }
        {
            let mut st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(slot) = st
                .persisted
                .profiles
                .iter_mut()
                .find(|p| p.id == profile.id)
            {
                *slot = profile;
            } else {
                st.persisted.profiles.push(profile);
            }
            save_store(st.data_dir.as_deref(), &st.persisted)?;
        }
        Ok(self.snapshot())
    }

    pub fn delete_profile(&self, id: &str) -> Result<GameProfilesSnapshot, String> {
        {
            let mut st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let before = st.persisted.profiles.len();
            st.persisted.profiles.retain(|p| p.id != id);
            if st.persisted.profiles.len() == before {
                return Err("Game Profile not found.".into());
            }
            save_store(st.data_dir.as_deref(), &st.persisted)?;
        }
        Ok(self.snapshot())
    }

    pub fn toggle_enabled(&self, id: &str, enabled: bool) -> Result<GameProfilesSnapshot, String> {
        {
            let mut st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let prof = st
                .persisted
                .profiles
                .iter_mut()
                .find(|p| p.id == id)
                .ok_or_else(|| "Game Profile not found.".to_owned())?;
            prof.enabled = enabled;
            save_store(st.data_dir.as_deref(), &st.persisted)?;
        }
        Ok(self.snapshot())
    }

    pub fn record_proof_result(
        &self,
        profile_id: &str,
        baseline_id: &str,
        verdict: &str,
        summary: &str,
    ) -> Result<GameProfilesSnapshot, String> {
        {
            let mut st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let prof = st
                .persisted
                .profiles
                .iter_mut()
                .find(|p| p.id == profile_id)
                .ok_or_else(|| "Game Profile not found.".to_owned())?;
            prof.proof_baseline_id = Some(baseline_id.to_owned());
            prof.last_proof_verdict = Some(verdict.to_owned());
            prof.last_proof_summary = Some(summary.to_owned());
            save_store(st.data_dir.as_deref(), &st.persisted)?;
        }
        Ok(self.snapshot())
    }

    fn take_session_revert(session: LiveSession) -> (RevertTarget, Vec<SettingReceipt>) {
        let proc_count = session.saved_procs.len();
        for ps in &session.saved_procs {
            restore_process_tuning(ps);
        }
        let receipts = vec![SettingReceipt {
            setting: "Process Tuning".into(),
            status: if proc_count > 0 {
                "Restored"
            } else {
                "Skipped"
            }
            .into(),
            detail: if proc_count > 0 {
                format!("Restored priority/affinity on {proc_count} process(es)")
            } else {
                "No modified processes to restore".into()
            },
        }];
        (session.revert, receipts)
    }

    /// Evaluates currently running processes when `auto_watch_enabled` is true.
    /// Returns `(activate_profile_with_pid, revert_target)` actions for orchestration.
    pub fn evaluate_processes(&self, procs: &[(u32, String)]) -> ProcessEval {
        let mut st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !st.persisted.auto_watch_enabled {
            return (None, None);
        }
        let running: HashSet<(&str, u32)> = procs
            .iter()
            .map(|(pid, name)| (name.as_str(), *pid))
            .collect();

        if let Some(active) = st.active.take() {
            let still_running = running
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&active.info.exe_name));
            if still_running.is_some() {
                st.active = Some(active);
                return (None, None);
            }
            return (None, Some(Self::take_session_revert(active)));
        }

        for prof in &st.persisted.profiles {
            if !prof.enabled {
                continue;
            }
            if let Some((_, pid)) = running
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&prof.exe_name))
            {
                return (Some((prof.clone(), Some(*pid))), None);
            }
        }
        (None, None)
    }

    pub fn has_enabled_profiles(&self) -> bool {
        let st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        st.persisted.auto_watch_enabled
            && (st.active.is_some() || st.persisted.profiles.iter().any(|p| p.enabled))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn activate_profile(
        &self,
        profile_id: &str,
        explicit_pid: Option<u32>,
        prev_power_plan: Option<String>,
        prev_night_light: Option<bool>,
        prev_hud_layout: Option<String>,
        prev_thermal: Option<ThermalRevertState>,
        prev_rgb: Option<RgbRevertState>,
        blackbox_was_armed: bool,
    ) -> Result<(GameProfile, ActiveSessionInfo), String> {
        let (prof, topo) = {
            let st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let p = st
                .persisted
                .profiles
                .iter()
                .find(|p| p.id == profile_id)
                .cloned()
                .ok_or_else(|| "Game Profile not found.".to_owned())?;
            (p, st.topology.clone())
        };

        let mut sys = System::new();
        sys.refresh_processes(ProcessesToUpdate::All, true);
        let mut saved_procs = Vec::new();
        let mut applied_actions = Vec::new();
        let mut receipts = Vec::new();

        let game_pid = explicit_pid.or_else(|| {
            sys.processes()
                .values()
                .find(|p| {
                    p.name()
                        .to_string_lossy()
                        .eq_ignore_ascii_case(&prof.exe_name)
                })
                .map(|p| p.pid().as_u32())
        });

        let game_prio = match prof.priority {
            GamePriority::Normal => None,
            GamePriority::AboveNormal => Some(ABOVE_NORMAL_PRIORITY_CLASS),
            GamePriority::High => Some(HIGH_PRIORITY_CLASS),
        };
        let game_mask = (prof.core_routing == CoreRouting::OptimalGame
            && (topo.is_hybrid || topo.is_multi_ccd))
            .then_some(topo.game_affinity_mask);

        let active_ac = detect_active_anticheat(&sys);

        if let Some(pid) = game_pid {
            if game_prio.is_some() || game_mask.is_some() {
                if let Some(ac_name) = active_ac {
                    let desc = format!(
                        "Anti-Cheat Safe Mode ({ac_name}): skipped game handle priority/affinity tuning"
                    );
                    applied_actions.push(desc);
                    receipts.push(SettingReceipt {
                        setting: "CPU Routing & Priority".into(),
                        status: "Protected".into(),
                        detail: format!(
                            "Anti-Cheat Safe Mode ({ac_name} active): skipped OpenProcess(PROCESS_SET_INFORMATION) on game PID {pid}; OS power plan & cooling still applied"
                        ),
                    });
                } else if let Some(saved) = apply_process_tuning(pid, game_prio, game_mask, false) {
                    saved_procs.push(saved);
                    let desc = format!(
                        "Game PID {pid}: {:?} + {}",
                        prof.priority,
                        if game_mask.is_some() {
                            topo.game_mask_hex.as_str()
                        } else {
                            "All Cores"
                        }
                    );
                    applied_actions.push(desc.clone());
                    receipts.push(SettingReceipt {
                        setting: "CPU Routing & Priority".into(),
                        status: "Applied".into(),
                        detail: desc,
                    });
                } else {
                    receipts.push(SettingReceipt {
                        setting: "CPU Routing & Priority".into(),
                        status: "Failed".into(),
                        detail: format!("OpenProcess denied for PID {pid} (may require Admin)"),
                    });
                }
            } else {
                receipts.push(SettingReceipt {
                    setting: "CPU Routing & Priority".into(),
                    status: "Skipped".into(),
                    detail: "Measurement-only (Normal priority & All Cores)".into(),
                });
            }
        } else {
            applied_actions.push(format!(
                "Waiting for {} (manual preview armed)",
                prof.exe_name
            ));
            receipts.push(SettingReceipt {
                setting: "CPU Routing & Priority".into(),
                status: "Skipped".into(),
                detail: format!("Waiting for {} to start", prof.exe_name),
            });
        }

        if prof.throttle_background_noise {
            let bg_mask = (prof.core_routing == CoreRouting::OptimalGame
                && (topo.is_hybrid || topo.is_multi_ccd))
                .then_some(topo.background_affinity_mask);
            let mut bg_count = 0usize;
            for proc in sys.processes().values() {
                let name = proc.name().to_string_lossy().to_ascii_lowercase();
                if NOISE_EXECUTABLES.iter().any(|n| *n == name)
                    && !is_anticheat_process(&name)
                    && let Some(saved) = apply_process_tuning(
                        proc.pid().as_u32(),
                        Some(BELOW_NORMAL_PRIORITY_CLASS),
                        bg_mask,
                        true,
                    )
                {
                    saved_procs.push(saved);
                    bg_count += 1;
                }
            }
            if bg_count > 0 {
                let desc = format!("Nudged {bg_count} background app(s) to EcoQoS");
                applied_actions.push(desc.clone());
                receipts.push(SettingReceipt {
                    setting: "Background EcoQoS".into(),
                    status: "Applied".into(),
                    detail: desc,
                });
            } else {
                receipts.push(SettingReceipt {
                    setting: "Background EcoQoS".into(),
                    status: "Skipped".into(),
                    detail: "No noisy browsers/launchers running".into(),
                });
            }
        } else {
            receipts.push(SettingReceipt {
                setting: "Background EcoQoS".into(),
                status: "Skipped".into(),
                detail: "Unchanged by profile".into(),
            });
        }

        let mut power_restore = None;
        if let Some(plan) = prof.power_plan.as_deref() {
            let id = match plan {
                "gaming" => "high",
                _ => plan,
            };
            match dashboard_actions::set_power_plan(id) {
                Ok(()) => {
                    applied_actions.push(format!("Power Plan: {plan}"));
                    receipts.push(SettingReceipt {
                        setting: "Power Plan".into(),
                        status: "Applied".into(),
                        detail: format!("Switched to {plan}"),
                    });
                    power_restore = prev_power_plan;
                }
                Err(e) => {
                    receipts.push(SettingReceipt {
                        setting: "Power Plan".into(),
                        status: "Failed".into(),
                        detail: e,
                    });
                }
            }
        } else {
            receipts.push(SettingReceipt {
                setting: "Power Plan".into(),
                status: "Skipped".into(),
                detail: "Unchanged by profile".into(),
            });
        }

        let mut night_restore = None;
        if prof.pause_night_light {
            match night_light::set_enabled(false) {
                Ok(()) => {
                    applied_actions.push("Night Light Paused".into());
                    receipts.push(SettingReceipt {
                        setting: "Night Light".into(),
                        status: "Applied".into(),
                        detail: "Paused during session".into(),
                    });
                    night_restore = prev_night_light;
                }
                Err(e) => {
                    receipts.push(SettingReceipt {
                        setting: "Night Light".into(),
                        status: "Failed".into(),
                        detail: e,
                    });
                }
            }
        } else {
            receipts.push(SettingReceipt {
                setting: "Night Light".into(),
                status: "Skipped".into(),
                detail: "Unchanged by profile".into(),
            });
        }

        let routed_procs = saved_procs.len();
        let info = ActiveSessionInfo {
            profile_id: prof.id.clone(),
            profile_name: prof.name.clone(),
            exe_name: prof.exe_name.clone(),
            game_pid,
            routed_procs,
            applied_actions,
            receipts,
        };
        let revert = RevertTarget {
            profile_name: prof.name.clone(),
            prev_power_plan: power_restore,
            prev_night_light: night_restore,
            prev_hud_layout: prof.hud_layout.as_ref().and(prev_hud_layout),
            prev_thermal: prof.thermal_preset.as_ref().and(prev_thermal),
            prev_rgb: prof.rgb_preset.as_ref().and(prev_rgb),
            blackbox_was_armed,
            restore_blackbox: prof.auto_arm_blackbox,
        };
        let mut st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        st.last_reverted_profile = None;
        st.last_revert_receipts.clear();
        st.active = Some(LiveSession {
            info: info.clone(),
            saved_procs,
            revert,
        });
        Ok((prof, info))
    }

    pub fn append_active_receipts(&self, extra: Vec<SettingReceipt>, actions: Vec<String>) {
        let mut st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(sess) = &mut st.active {
            sess.info.receipts.extend(extra);
            sess.info.applied_actions.extend(actions);
        }
    }

    pub fn deactivate_and_revert(&self) -> Option<(RevertTarget, Vec<SettingReceipt>)> {
        let mut st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let session = st.active.take()?;
        Some(Self::take_session_revert(session))
    }

    pub fn record_revert_receipts(&self, profile_name: String, receipts: Vec<SettingReceipt>) {
        let mut st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        st.last_reverted_profile = Some(profile_name);
        st.last_revert_receipts = receipts;
    }

    pub fn restore_os_defaults(target: &RevertTarget) -> Vec<SettingReceipt> {
        let mut receipts = Vec::new();
        if let Some(plan) = &target.prev_power_plan {
            let status = if dashboard_actions::set_power_plan(plan).is_ok() {
                "Restored"
            } else {
                "Failed"
            };
            receipts.push(SettingReceipt {
                setting: "Power Plan".into(),
                status: status.into(),
                detail: format!("Prior plan {plan}"),
            });
        }
        if let Some(nl) = target.prev_night_light {
            let status = if night_light::set_enabled(nl).is_ok() {
                "Restored"
            } else {
                "Failed"
            };
            receipts.push(SettingReceipt {
                setting: "Night Light".into(),
                status: status.into(),
                detail: if nl { "Re-enabled" } else { "Kept off" }.into(),
            });
        }
        receipts
    }

    #[allow(dead_code)]
    pub fn active_profile_id(&self) -> Option<String> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .active
            .as_ref()
            .map(|a| a.info.profile_id.clone())
    }

    #[allow(dead_code)]
    pub fn ensure_normal_priority_constant() -> u32 {
        NORMAL_PRIORITY_CLASS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hybrid_topology_separates_p_cores_and_e_cores() {
        let cores = vec![
            CoreClusterInput {
                mask: 0b0000_0011,
                efficiency_class: 1,
            },
            CoreClusterInput {
                mask: 0b0000_1100,
                efficiency_class: 1,
            },
            CoreClusterInput {
                mask: 0b0001_0000,
                efficiency_class: 0,
            },
            CoreClusterInput {
                mask: 0b0010_0000,
                efficiency_class: 0,
            },
        ];
        let topo = compute_topology_masks(&cores, &[], 6);
        assert!(topo.is_hybrid);
        assert!(!topo.is_multi_ccd);
        assert_eq!(topo.game_affinity_mask, 0b0000_1111);
        assert_eq!(topo.background_affinity_mask, 0b0011_0000);
    }

    #[test]
    fn dual_ccd_l3_topology_separates_ccd0_and_ccd1() {
        let cores = vec![
            CoreClusterInput {
                mask: 0x03,
                efficiency_class: 0,
            },
            CoreClusterInput {
                mask: 0x0C,
                efficiency_class: 0,
            },
            CoreClusterInput {
                mask: 0x30,
                efficiency_class: 0,
            },
            CoreClusterInput {
                mask: 0xC0,
                efficiency_class: 0,
            },
        ];
        let l3 = vec![0x0F, 0x0F, 0xF0, 0xF0];
        let topo = compute_topology_masks(&cores, &l3, 8);
        assert!(!topo.is_hybrid);
        assert!(topo.is_multi_ccd);
        assert_eq!(topo.game_affinity_mask, 0x0F);
        assert_eq!(topo.background_affinity_mask, 0xF0);
    }

    #[test]
    fn saves_custom_profile_evaluates_trigger_and_reverts_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let engine = GameProfilesEngine::open(Some(dir.path()));
        let snap = engine
            .save_profile(GameProfile {
                name: "Test Game".into(),
                exe_name: "MyCoolGame".into(),
                ..Default::default()
            })
            .unwrap();
        assert!(snap.profiles.iter().any(|p| p.exe_name == "mycoolgame.exe"));

        let procs = vec![(99999u32, "mycoolgame.exe".to_owned())];
        let (matched, rev) = engine.evaluate_processes(&procs);
        assert!(matched.is_some());
        assert!(rev.is_none());

        // Simulate deactivation when game exits cleanly.
        assert!(engine.deactivate_and_revert().is_none());
    }

    #[test]
    fn activate_and_revert_produce_per_setting_receipts_and_measurement_baseline_is_first() {
        let defaults = default_game_profiles();
        assert_eq!(defaults[0].id, "measurement-baseline");
        assert!(!defaults[0].enabled);
        assert!(defaults[0].power_plan.is_none());
        assert!(defaults[0].thermal_preset.is_none());

        let engine = GameProfilesEngine::open(None);
        let (prof, info) = engine
            .activate_profile(
                "measurement-baseline",
                None,
                Some("balanced".into()),
                Some(true),
                Some("horizontal".into()),
                None,
                None,
                false,
            )
            .unwrap();
        assert_eq!(prof.id, "measurement-baseline");
        assert!(
            info.receipts
                .iter()
                .any(|r| r.setting == "Power Plan" && r.status == "Skipped")
        );
        assert!(
            info.receipts
                .iter()
                .any(|r| r.setting == "Background EcoQoS" && r.status == "Skipped")
        );

        let (rev, proc_receipts) = engine.deactivate_and_revert().unwrap();
        assert_eq!(rev.profile_name, "Measurement Baseline (Observe Only)");
        assert!(rev.prev_power_plan.is_none());
        assert_eq!(proc_receipts[0].setting, "Process Tuning");
    }
}
