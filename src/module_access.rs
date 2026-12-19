use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use tauri::{Manager, Runtime, ipc::Invoke};

use crate::{Dashboard, preferences, rgb_studio, thermal};

#[derive(Default)]
pub struct HardwareModules {
    rgb: AtomicBool,
    thermal: AtomicBool,
    quick_run: Mutex<Option<String>>,
}

impl HardwareModules {
    pub fn set_quick_run(&self, module: Option<String>) {
        let clean = module
            .map(|m| m.trim().to_ascii_lowercase())
            .filter(|m| !m.is_empty());
        *self.quick_run.lock().unwrap_or_else(|e| e.into_inner()) = clean;
    }

    pub fn is_quick_run(&self, id: &str) -> bool {
        self.quick_run
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_deref()
            == Some(id)
    }

    pub fn initialize(&self, modules: &preferences::Modules) {
        self.rgb
            .store(modules.available("rgbstudio"), Ordering::Release);
        self.thermal
            .store(modules.available("thermal"), Ordering::Release);
    }

    pub fn usable(&self, id: &str) -> bool {
        match id {
            "rgbstudio" => self.rgb.load(Ordering::Acquire),
            "thermal" => self.thermal.load(Ordering::Acquire),
            _ => true,
        }
    }

    pub fn stop_removed<R: Runtime>(
        &self,
        app: &tauri::AppHandle<R>,
        modules: &preferences::Modules,
    ) {
        if !modules.available("rgbstudio") && self.rgb.swap(false, Ordering::AcqRel) {
            app.state::<Arc<rgb_studio::RgbEngine>>().stop();
        }
        if !modules.available("thermal") && self.thermal.swap(false, Ordering::AcqRel) {
            app.state::<Arc<thermal::ThermalEngine>>().stop();
        }
        if !modules.available("gamepad") {
            crate::input_lab::stop_if_running();
            crate::vigem::stop_if_running();
        }
        if !modules.available("writewatch") {
            app.state::<Arc<Dashboard>>().write_watch.stop_watcher();
        }
        if !modules.available("netmanager") {
            let dash = app.state::<Arc<Dashboard>>();
            dash.dropout_recorder.stop();
            dash.net_traffic.stop();
        }
        if !modules.available("gameblackbox") {
            app.state::<Arc<crate::game_blackbox::BlackboxEngine>>()
                .stop();
        }
        if !modules.available("gameprofiles")
            && let Some((target, proc_receipts)) = app
                .state::<Arc<crate::game_profiles::GameProfilesEngine>>()
                .deactivate_and_revert()
        {
            let _ = proc_receipts;
            let _ = crate::game_profiles::GameProfilesEngine::restore_os_defaults(&target);
        }
        if !modules.available("homelab") {
            app.state::<Arc<crate::lan_mesh::LanMeshEngine>>().stop();
        }
    }
}

fn command_module(command: &str) -> Option<&'static str> {
    match command {
        "network_adapters"
        | "network_tables"
        | "run_network_diagnostic"
        | "configure_network_adapter"
        | "network_ordered_check" => return Some("netmanager"),
        _ => {}
    }
    let prefixes = [
        ("diagnostics_", "diagx"),
        ("tasks_", "tasksports"),
        ("network_dropout_", "netmanager"),
        ("network_traffic_", "netmanager"),
        ("disk_map_", "diskmap"),
        ("writewatch_", "writewatch"),
        ("dp_", "diskmap"),
        ("startup_", "startup"),
        ("profiles_", "profiles"),
        ("scenes_", "profiles"),
        ("plugins_", "plugins"),
        ("gamepad_", "gamepad"),
        ("input_lab_", "gamepad"),
        ("gaming_devices_", "gamingdevices"),
        ("rgb_", "rgbstudio"),
        ("blackbox_", "gameblackbox"),
        ("game_profiles_", "gameprofiles"),
        ("thermal_", "thermal"),
        ("board_map_", "boardmap"),
        ("open_board_manual_search", "boardmap"),
        ("alerts_", "alerts"),
        ("battery_", "battery"),
        ("snapshots_", "snapshots"),
        ("ssh_certs_", "sshcerts"),
        ("backup_", "backupsync"),
        ("security_", "security"),
        ("docker_", "docker"),
        ("installed_apps_", "apps"),
        ("update_center_", "apps"),
        ("homelab_", "homelab"),
        ("lan_mesh_", "homelab"),
        ("wsl_", "wsl"),
        ("sharing_", "sharing"),
        ("devices_", "devices"),
        ("organizer_", "organizer"),
        ("app_installer_", "apps"),
        ("github_", "github"),
        ("jira_", "jira"),
    ];
    prefixes
        .into_iter()
        .find_map(|(prefix, module)| command.starts_with(prefix).then_some(module))
}

pub fn guard<R: Runtime>(
    handler: impl Fn(Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        let cmd = invoke.message.command();
        if cmd == "gamepad_action" {
            let webview = invoke.message.webview();
            let store = webview.state::<Arc<preferences::Store>>();
            let dash = webview.state::<Arc<Dashboard>>();
            if !store.module_available("gamepad")
                && !store.module_available("gamingdevices")
                && !dash.hardware_modules.is_quick_run("gamepad")
                && !dash.hardware_modules.is_quick_run("gamingdevices")
            {
                invoke.resolver.reject(
                    "Install Gamepad Lab or Bluetooth Devices from Module Hub to use this.",
                );
                return true;
            }
            return handler(invoke);
        }
        if let Some(id) = command_module(cmd) {
            let webview = invoke.message.webview();
            let dash = webview.state::<Arc<Dashboard>>();
            let quick_ok = dash.hardware_modules.is_quick_run(id);
            if !webview
                .state::<Arc<preferences::Store>>()
                .module_available(id)
                && !quick_ok
            {
                invoke.resolver.reject(
                    "Install this module from Settings or Quick Run it from Module Hub to use it.",
                );
                return true;
            }
            if !dash.hardware_modules.usable(id) {
                invoke
                    .resolver
                    .reject("Restart RustCoreWatch to activate this hardware module.");
                return true;
            }
        }
        handler(invoke)
    }
}
