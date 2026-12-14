//! Unified Cross-Module Automation "Scenes" Engine (RustCoreWatch v2.0)
//!
//! Connects System Power Plans, Thermal Lab cooling presets, RGB Studio lighting presets,
//! Transparent Micro-HUD visibility, Smart Alerts mute mode, and automatic process triggers
//! (e.g. launch a game -> activate Gaming Overdrive Scene; exit game -> revert to Desktop Scene).

use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

const SCENES_FILE: &str = "scenes-v2.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationScene {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub description: String,
    #[serde(default)]
    pub builtin: bool,
    /// Optional system profile id ("normal" | "work" | "gaming" | "streaming" | "night")
    pub system_profile: Option<String>,
    /// Optional Thermal Lab preset ("auto" | "silent" | "balanced" | "performance" | "max")
    pub thermal_preset: Option<String>,
    /// Optional RGB Studio preset id ("theme-sync" | "corewatch-cyber" | "gaming-crimson" | "thermal-cpu" | "thermal-gpu" | "blackout" | custom)
    pub rgb_preset: Option<String>,
    /// Optional Transparent Micro-HUD visibility override
    pub hud_visible: Option<bool>,
    /// Optional Smart Alerts Do-Not-Disturb toggle
    pub mute_alerts: Option<bool>,
    /// Process image names (lowercase, e.g. "cyberpunk2077.exe", "blender.exe") that auto-activate this scene
    #[serde(default)]
    pub trigger_processes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ScenesStore {
    pub active_scene_id: String,
    pub default_scene_id: String,
    pub auto_trigger_enabled: bool,
    pub auto_triggered_by: Option<String>,
    pub custom_scenes: Vec<AutomationScene>,
    /// Tracks an in-progress manual override so auto-triggers don't immediately snatch control back.
    #[serde(skip)]
    pub manual_override_proc: Option<String>,
    #[serde(skip)]
    pub manual_override_at: Option<std::time::Instant>,
}

impl Default for ScenesStore {
    fn default() -> Self {
        Self {
            active_scene_id: "focus-workstation".into(),
            default_scene_id: "focus-workstation".into(),
            auto_trigger_enabled: true,
            auto_triggered_by: None,
            custom_scenes: Vec::new(),
            manual_override_proc: None,
            manual_override_at: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenesSnapshot {
    pub active_scene_id: String,
    pub default_scene_id: String,
    pub auto_trigger_enabled: bool,
    pub auto_triggered_by: Option<String>,
    pub scenes: Vec<AutomationScene>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SceneAction {
    Activate { id: String },
    SetDefault { id: String },
    SetAutoTrigger { enabled: bool },
    SaveCustom { scene: AutomationScene },
    DeleteCustom { id: String },
}

pub fn builtin_scenes() -> Vec<AutomationScene> {
    vec![
        AutomationScene {
            id: "focus-workstation".into(),
            name: "Focus Workstation".into(),
            icon: "💼".into(),
            description: "Balanced power & cooling curves, Theme-Sync RGB, Micro-HUD hidden, full Smart Alerts.".into(),
            builtin: true,
            system_profile: Some("normal".into()),
            thermal_preset: Some("balanced".into()),
            rgb_preset: Some("theme-sync".into()),
            hud_visible: Some(false),
            mute_alerts: Some(false),
            trigger_processes: Vec::new(),
        },
        AutomationScene {
            id: "gaming-overdrive".into(),
            name: "Gaming Overdrive".into(),
            icon: "🎮".into(),
            description: "High-Performance power, Performance fan curves, Crimson RGB, Micro-HUD ON, Alerts muted.".into(),
            builtin: true,
            system_profile: Some("gaming".into()),
            thermal_preset: Some("performance".into()),
            rgb_preset: Some("gaming-crimson".into()),
            hud_visible: Some(true),
            mute_alerts: Some(true),
            trigger_processes: vec![
                "cyberpunk2077.exe".into(),
                "cs2.exe".into(),
                "valorant-win64-shipping.exe".into(),
                "eldenring.exe".into(),
                "helldivers2.exe".into(),
                "bf2042.exe".into(),
            ],
        },
        AutomationScene {
            id: "silent-night".into(),
            name: "Silent Night / Stealth".into(),
            icon: "🌙".into(),
            description: "Quiet power plan, Silent fan curves, full RGB Blackout, Micro-HUD OFF, Alerts muted.".into(),
            builtin: true,
            system_profile: Some("night".into()),
            thermal_preset: Some("silent".into()),
            rgb_preset: Some("blackout".into()),
            hud_visible: Some(false),
            mute_alerts: Some(true),
            trigger_processes: Vec::new(),
        },
        AutomationScene {
            id: "max-benchmark".into(),
            name: "Max Cooling & Benchmark".into(),
            icon: "🔥".into(),
            description: "Maximum performance power, 100% fan/pump cooling, CPU Thermal RGB gradient, Micro-HUD ON.".into(),
            builtin: true,
            system_profile: Some("gaming".into()),
            thermal_preset: Some("max".into()),
            rgb_preset: Some("thermal-cpu".into()),
            hud_visible: Some(true),
            mute_alerts: Some(false),
            trigger_processes: vec!["cinebench.exe".into(), "blender.exe".into(), "furmark.exe".into()],
        },
    ]
}

pub struct ScenesEngine {
    file: Option<PathBuf>,
    store: Mutex<ScenesStore>,
}

fn normalize_scene_ids(scene: &mut AutomationScene) {
    if scene.system_profile.as_deref() == Some("quiet") {
        scene.system_profile = Some("night".into());
    }
    if scene.rgb_preset.as_deref() == Some("stealth-blackout") {
        scene.rgb_preset = Some("blackout".into());
    }
}

impl ScenesEngine {
    pub fn open(data_dir: Option<&Path>) -> Self {
        let file = data_dir.map(|d| d.join(SCENES_FILE));
        let mut store = file
            .as_ref()
            .and_then(|p| fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<ScenesStore>(&b).ok())
            .unwrap_or_default();
        for scene in &mut store.custom_scenes {
            normalize_scene_ids(scene);
        }
        Self {
            file,
            store: Mutex::new(store),
        }
    }

    fn persist_locked(&self, st: &ScenesStore) {
        if let Some(ref p) = self.file {
            crate::secrets::write_json_atomic(p, st);
        }
    }

    pub fn has_active_triggers(&self) -> bool {
        let st = self.store.lock().unwrap_or_else(|e| e.into_inner());
        if !st.auto_trigger_enabled {
            return false;
        }
        st.auto_triggered_by.is_some()
            || Self::all_scenes_locked(&st)
                .iter()
                .any(|s| !s.trigger_processes.is_empty())
    }

    fn all_scenes_locked(st: &ScenesStore) -> Vec<AutomationScene> {
        let mut list = builtin_scenes();
        for custom in &st.custom_scenes {
            if let Some(slot) = list.iter_mut().find(|s| s.id == custom.id) {
                *slot = custom.clone();
            } else {
                list.push(custom.clone());
            }
        }
        list
    }

    pub fn snapshot(&self) -> ScenesSnapshot {
        let st = self.store.lock().unwrap_or_else(|e| e.into_inner());
        ScenesSnapshot {
            active_scene_id: st.active_scene_id.clone(),
            default_scene_id: st.default_scene_id.clone(),
            auto_trigger_enabled: st.auto_trigger_enabled,
            auto_triggered_by: st.auto_triggered_by.clone(),
            scenes: Self::all_scenes_locked(&st),
        }
    }

    pub fn find_scene(&self, id: &str) -> Option<AutomationScene> {
        let st = self.store.lock().unwrap_or_else(|e| e.into_inner());
        Self::all_scenes_locked(&st)
            .into_iter()
            .find(|s| s.id == id)
    }

    pub fn mark_active(&self, id: &str, triggered_by: Option<String>) -> ScenesSnapshot {
        let mut st = self.store.lock().unwrap_or_else(|e| e.into_inner());
        let prev_trigger = st.auto_triggered_by.clone();
        if triggered_by.is_none() {
            st.manual_override_at = Some(std::time::Instant::now());
            if let Some(prev) = prev_trigger {
                st.manual_override_proc = Some(prev);
            }
        } else {
            st.manual_override_proc = None;
            st.manual_override_at = None;
        }
        if st.active_scene_id != id || st.auto_triggered_by != triggered_by {
            st.active_scene_id = id.to_owned();
            st.auto_triggered_by = triggered_by;
            self.persist_locked(&st);
        }
        ScenesSnapshot {
            active_scene_id: st.active_scene_id.clone(),
            default_scene_id: st.default_scene_id.clone(),
            auto_trigger_enabled: st.auto_trigger_enabled,
            auto_triggered_by: st.auto_triggered_by.clone(),
            scenes: Self::all_scenes_locked(&st),
        }
    }

    pub fn set_default(&self, id: &str) -> Result<ScenesSnapshot, String> {
        let mut st = self.store.lock().unwrap_or_else(|e| e.into_inner());
        let exists = Self::all_scenes_locked(&st).iter().any(|s| s.id == id);
        if !exists {
            return Err("Scene not found.".into());
        }
        if st.default_scene_id != id {
            st.default_scene_id = id.to_owned();
            self.persist_locked(&st);
        }
        Ok(ScenesSnapshot {
            active_scene_id: st.active_scene_id.clone(),
            default_scene_id: st.default_scene_id.clone(),
            auto_trigger_enabled: st.auto_trigger_enabled,
            auto_triggered_by: st.auto_triggered_by.clone(),
            scenes: Self::all_scenes_locked(&st),
        })
    }

    pub fn set_auto_trigger(&self, enabled: bool) -> ScenesSnapshot {
        let mut st = self.store.lock().unwrap_or_else(|e| e.into_inner());
        let next_trigger = if enabled {
            st.auto_triggered_by.clone()
        } else {
            None
        };
        if st.auto_trigger_enabled != enabled || st.auto_triggered_by != next_trigger {
            st.auto_trigger_enabled = enabled;
            st.auto_triggered_by = next_trigger;
            self.persist_locked(&st);
        }
        ScenesSnapshot {
            active_scene_id: st.active_scene_id.clone(),
            default_scene_id: st.default_scene_id.clone(),
            auto_trigger_enabled: st.auto_trigger_enabled,
            auto_triggered_by: st.auto_triggered_by.clone(),
            scenes: Self::all_scenes_locked(&st),
        }
    }

    pub fn save_custom(&self, mut scene: AutomationScene) -> Result<ScenesSnapshot, String> {
        let name = scene.name.trim().to_owned();
        if name.is_empty() {
            return Err("Scene name cannot be empty.".into());
        }
        scene.name = name;
        scene.builtin = false;
        if scene.id.trim().is_empty() {
            let slug: String = scene
                .name
                .to_ascii_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect();
            scene.id = format!("scene-{}", slug.trim_matches('-'));
        }
        scene.trigger_processes = scene
            .trigger_processes
            .into_iter()
            .map(|p| p.trim().to_ascii_lowercase())
            .filter(|p| !p.is_empty())
            .collect();
        normalize_scene_ids(&mut scene);
        let mut st = self.store.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = st.custom_scenes.iter_mut().find(|s| s.id == scene.id) {
            *existing = scene;
        } else {
            st.custom_scenes.push(scene);
        }
        self.persist_locked(&st);
        Ok(ScenesSnapshot {
            active_scene_id: st.active_scene_id.clone(),
            default_scene_id: st.default_scene_id.clone(),
            auto_trigger_enabled: st.auto_trigger_enabled,
            auto_triggered_by: st.auto_triggered_by.clone(),
            scenes: Self::all_scenes_locked(&st),
        })
    }

    pub fn delete_custom(&self, id: &str) -> Result<ScenesSnapshot, String> {
        let mut st = self.store.lock().unwrap_or_else(|e| e.into_inner());
        let before = st.custom_scenes.len();
        st.custom_scenes.retain(|s| s.id != id);
        if st.custom_scenes.len() == before {
            return Err("Cannot delete a built-in scene.".into());
        }
        if st.active_scene_id == id {
            st.active_scene_id = st.default_scene_id.clone();
        }
        self.persist_locked(&st);
        Ok(ScenesSnapshot {
            active_scene_id: st.active_scene_id.clone(),
            default_scene_id: st.default_scene_id.clone(),
            auto_trigger_enabled: st.auto_trigger_enabled,
            auto_triggered_by: st.auto_triggered_by.clone(),
            scenes: Self::all_scenes_locked(&st),
        })
    }

    /// Evaluates running process names against Scene auto-trigger rules.
    /// Returns `Some((scene, matched_process_opt))` ONLY when a scene transition should occur.
    pub fn evaluate_process_triggers(
        &self,
        running_lower: &[String],
    ) -> Option<(AutomationScene, Option<String>)> {
        let mut st = self.store.lock().unwrap_or_else(|e| e.into_inner());
        if !st.auto_trigger_enabled {
            return None;
        }
        // Clear stale manual-override lock once its trigger process exits.
        if let Some(ref suppressed) = st.manual_override_proc
            && !running_lower.iter().any(|p| p == suppressed)
        {
            st.manual_override_proc = None;
        }
        if st
            .manual_override_at
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(20))
        {
            return None;
        }
        let all = Self::all_scenes_locked(&st);
        for scene in &all {
            if scene.trigger_processes.is_empty() {
                continue;
            }
            for trig in &scene.trigger_processes {
                if running_lower.iter().any(|p| p == trig) {
                    if st.manual_override_proc.as_deref() == Some(trig.as_str()) {
                        return None;
                    }
                    if st.active_scene_id != scene.id {
                        return Some((scene.clone(), Some(trig.clone())));
                    }
                    return None;
                }
            }
        }
        // If we were auto-triggered and the process exited, revert to default scene
        if st.auto_triggered_by.is_some()
            && st.active_scene_id != st.default_scene_id
            && let Some(def) = all.into_iter().find(|s| s.id == st.default_scene_id)
        {
            return Some((def, None));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_process_trigger_activates_and_reverts_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let eng = ScenesEngine::open(Some(dir.path()));
        let hit =
            eng.evaluate_process_triggers(&["explorer.exe".into(), "cyberpunk2077.exe".into()]);
        assert!(hit.is_some());
        let (scene, proc_name) = hit.unwrap();
        assert_eq!(scene.id, "gaming-overdrive");
        assert_eq!(proc_name.as_deref(), Some("cyberpunk2077.exe"));

        eng.mark_active(&scene.id, proc_name);
        // Still running -> no duplicate trigger
        assert!(
            eng.evaluate_process_triggers(&["cyberpunk2077.exe".into()])
                .is_none()
        );
        // Exited -> reverts to Focus Workstation
        let rev = eng
            .evaluate_process_triggers(&["explorer.exe".into()])
            .unwrap();
        assert_eq!(rev.0.id, "focus-workstation");
        assert!(rev.1.is_none());

        // Manual override while game runs stays respected
        eng.mark_active("gaming-overdrive", Some("cyberpunk2077.exe".into()));
        eng.mark_active("silent-night", None);
        assert!(
            eng.evaluate_process_triggers(&["cyberpunk2077.exe".into()])
                .is_none()
        );
    }

    #[test]
    fn all_builtin_scenes_reference_valid_profiles_thermal_and_rgb_presets() {
        let profiles = crate::profiles::default_profiles();
        let rgb_presets = crate::rgb_studio::builtin_presets();
        for sc in builtin_scenes() {
            if let Some(ref pid) = sc.system_profile {
                assert!(
                    profiles.iter().any(|p| &p.id == pid),
                    "Scene '{}' references unknown system profile '{}'",
                    sc.id,
                    pid
                );
            }
            if let Some(ref th) = sc.thermal_preset {
                assert!(
                    matches!(
                        th.as_str(),
                        "auto" | "silent" | "balanced" | "performance" | "max"
                    ),
                    "Scene '{}' references unknown thermal preset '{}'",
                    sc.id,
                    th
                );
            }
            if let Some(ref rid) = sc.rgb_preset {
                assert!(
                    rgb_presets.iter().any(|r| &r.id == rid),
                    "Scene '{}' references unknown RGB preset '{}'",
                    sc.id,
                    rid
                );
            }
        }
    }
}
