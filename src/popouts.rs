use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::{Dashboard, preferences, rgb_studio, smart_alerts};

const PREFIX: &str = "popout-";

pub fn is_popout(label: &str) -> bool {
    label.starts_with(PREFIX)
}

fn tab_module(view: &str) -> Option<&str> {
    match view {
        "network" => Some("netmanager"),
        "tasks" => Some("tasksports"),
        id if preferences::INSTALLED_MODULES.contains(&id)
            && id != "netmanager"
            && id != "tasksports" =>
        {
            Some(id)
        }
        _ => None,
    }
}

pub fn tab_access_removed(label: &str, modules: &preferences::Modules) -> bool {
    label
        .strip_prefix("popout-tab-")
        .and_then(tab_module)
        .is_some_and(|module| !modules.available(module))
}

fn targets(app: &AppHandle, exclude: Option<&str>) -> Vec<String> {
    let mut targets: Vec<_> = app
        .webview_windows()
        .into_keys()
        .filter(|label| Some(label.as_str()) != exclude)
        .filter_map(|label| label.strip_prefix(PREFIX).map(str::to_owned))
        .collect();
    targets.sort();
    targets
}

#[tauri::command]
pub fn dashboard_popouts(app: AppHandle) -> Vec<String> {
    targets(&app, None)
}

pub fn publish(app: &AppHandle, exclude: Option<&str>) {
    let _ = app.emit("dashboard-popouts", targets(app, exclude));
}

pub fn presentation_changed(app: &AppHandle) {
    if app.webview_windows().keys().any(|label| is_popout(label)) {
        let _ = app.emit("dashboard-presentation-changed", ());
    }
}

pub fn visible(app: &AppHandle, exclude: Option<&str>) -> bool {
    app.webview_windows().iter().any(|(label, window)| {
        is_popout(label)
            && Some(label.as_str()) != exclude
            && window.is_visible().unwrap_or(false)
            && !window.is_minimized().unwrap_or(true)
    })
}

pub fn close_all(app: &AppHandle) {
    for (label, window) in app.webview_windows() {
        if is_popout(&label) {
            let _ = window.close();
        }
    }
}

pub fn refresh_schedule(app: &AppHandle, exclude: Option<&str>) {
    if let Some(dashboard) = app.try_state::<Arc<Dashboard>>() {
        let watchdog = !dashboard.smoke_test
            && (app
                .try_state::<Arc<smart_alerts::AlertsEngine>>()
                .is_some_and(|engine| engine.has_enabled_rules())
                || app
                    .try_state::<Arc<rgb_studio::RgbEngine>>()
                    .is_some_and(|engine| engine.needs_thermal_telemetry()));
        dashboard.observe_windows(app, watchdog, exclude);
    }
}

#[derive(Clone, Serialize)]
struct Navigation<'a> {
    view: &'a str,
    subview: Option<Value>,
    returning: bool,
}

#[tauri::command]
pub async fn open_dashboard_popout(
    app: AppHandle,
    target: String,
    title: String,
    subview: Option<Value>,
) -> Result<(), String> {
    let valid = if let Some(card) = target.strip_prefix("card-") {
        preferences::CARDS.contains(&card)
    } else if let Some(view) = target.strip_prefix("tab-") {
        tab_module(view).is_some_and(|module| {
            app.state::<Arc<preferences::Store>>()
                .module_available(module)
        })
    } else {
        false
    };
    if !valid {
        return Err("This card or tab is unavailable.".into());
    }
    let label = format!("{PREFIX}{target}");
    if let Some(window) = app.get_webview_window(&label) {
        if window.is_visible().unwrap_or(false) {
            window.unminimize().map_err(|error| error.to_string())?;
            window.set_focus().map_err(|error| error.to_string())?;
            if let Some(view) = target.strip_prefix("tab-")
                && subview.is_some()
            {
                let _ = app.emit_to(
                    &label,
                    "dashboard-popout-navigate",
                    Navigation {
                        view,
                        subview,
                        returning: false,
                    },
                );
            }
        }
        return Ok(());
    }

    let card = target.starts_with("card-");
    let title: String = title
        .chars()
        .filter(|ch| !ch.is_control())
        .take(80)
        .collect();
    let script = format!(
        "window.__corewatchPopoutSubview = {}; window.__corewatchPopoutTitle = {};",
        serde_json::to_string(&subview).map_err(|error| error.to_string())?,
        serde_json::to_string(&title).map_err(|error| error.to_string())?,
    );
    let window = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App("index.html".into()))
        .title(format!("RustCoreWatch · {title}"))
        .decorations(false)
        .resizable(true)
        .shadow(true)
        .background_color(tauri::window::Color(0x10, 0x13, 0x1b, 0xff))
        .inner_size(
            if card { 720.0 } else { 1100.0 },
            if card { 530.0 } else { 760.0 },
        )
        .min_inner_size(360.0, 300.0)
        .visible(false)
        .initialization_script(script)
        .build()
        .map_err(|error| error.to_string())?;
    crate::window_menu::install(&window).map_err(|error| error.to_string())?;
    if app
        .state::<std::sync::Arc<crate::Dashboard>>()
        .low_memory_active
    {
        crate::webview_mem::set_memory_usage_target(&window, true);
    }
    publish(&app, None);
    Ok(())
}

#[tauri::command]
pub fn close_dashboard_popout(app: AppHandle, target: String) -> Result<(), String> {
    let label = format!("{PREFIX}{target}");
    if let Some(window) = app.get_webview_window(&label) {
        window.close().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn dashboard_popout_ready(window: WebviewWindow) -> Result<(), String> {
    if !is_popout(window.label()) {
        return Err("This window is not a pop-out.".into());
    }
    window.show().map_err(|error| error.to_string())?;
    let _ = window.set_focus();
    refresh_schedule(window.app_handle(), None);
    let _ = window.emit_to("main", "dashboard-popout-ready", window.label());
    Ok(())
}

#[tauri::command]
pub fn navigate_main_dashboard(
    window: WebviewWindow,
    view: String,
    subview: Option<Value>,
    returning: Option<bool>,
) -> Result<(), String> {
    if !is_popout(window.label()) || (view != "dashboard" && tab_module(&view).is_none()) {
        return Err("This dashboard navigation request is unavailable.".into());
    }
    let app = window.app_handle();
    let main = app
        .get_webview_window("main")
        .ok_or("The dashboard is closed.")?;
    crate::webview_mem::resume(&main);
    main.show()
        .and_then(|()| main.unminimize())
        .and_then(|()| main.set_focus())
        .map_err(|error| error.to_string())?;
    refresh_schedule(app, None);
    let returning = returning.unwrap_or(false);
    if returning {
        window.close().map_err(|error| error.to_string())?;
    }
    app.emit_to(
        "main",
        "dashboard-popout-navigate",
        Navigation {
            view: &view,
            subview,
            returning,
        },
    )
    .map_err(|error| error.to_string())
}
