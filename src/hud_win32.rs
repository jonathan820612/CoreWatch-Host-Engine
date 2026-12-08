//! Native Win32 GDI Modular & Customizable Micro-HUD (Zero WebView2, Zero DWM Deadlocks)
//!
//! Renders a crisp, lightweight (<1 MB RAM), double-buffered translucent overlay directly
//! from in-memory telemetry (`Arc<Dashboard>`) + HUD-only FPS engine (`hud_fps`) on its own
//! dedicated Win32 message thread.
//!
//! Supports:
//! - Modular user-selected metrics (`fps`, `cpu`, `gpu`, `vram`, `ram`, `net`, `uptime`, `clock`, `top_proc`)
//! - 3 layout modes: `horizontal`, `vertical`, `compact` (single-line gaming ticker bar)
//! - 3 scales: `small`, `normal`, `large`
//! - Screen snap presets (`top-left`, `top-right`, `bottom-left`, `bottom-right`, `custom` drag)
//! - Custom / theme-synced accent border, opacity (45-100%), optional header bar, click-through lock

use crate::{
    Dashboard, hud_fps,
    preferences::{HudConfig, TemperatureUnit},
};
use std::{
    ffi::c_void,
    ptr,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicIsize, Ordering},
    },
    thread,
};
use tauri::{Emitter, Manager};

const WM_DESTROY: u32 = 0x0002;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_NCLBUTTONDOWN: u32 = 0x00A1;
const WM_TIMER: u32 = 0x0113;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_EXITSIZEMOVE: u32 = 0x0232;
const WM_APP_SHOW: u32 = 0x8001;
const WM_APP_HIDE: u32 = 0x8002;
const WM_APP_APPLY_CONFIG: u32 = 0x8003;

const HTCAPTION: usize = 2;
const TIMER_ID: usize = 1;

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_LAYERED: u32 = 0x0008_0000;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

const CS_DBLCLKS: u32 = 0x0008;
const LWA_ALPHA: u32 = 0x0000_0002;
const GWL_EXSTYLE: i32 = -20;

const SW_HIDE: i32 = 0;
const SW_SHOWNOACTIVATE: i32 = 4;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOACTIVATE: u32 = 0x0010;
const HWND_TOPMOST: isize = -1;
const SPI_GETWORKAREA: u32 = 0x0030;

const TRANSPARENT_BK: i32 = 1;
const SRCCOPY: u32 = 0x00CC_0020;
const DT_LEFT: u32 = 0x0000_0000;
const DT_CENTER: u32 = 0x0000_0001;
const DT_VCENTER: u32 = 0x0000_0004;
const DT_SINGLELINE: u32 = 0x0000_0020;
const DT_END_ELLIPSIS: u32 = 0x0000_8000;
const CLEARTYPE_QUALITY: u32 = 5;
const FW_NORMAL: i32 = 400;
const FW_SEMIBOLD: i32 = 600;
const FW_BOLD: i32 = 700;
const PS_SOLID: i32 = 0;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Default)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default)]
struct Msg {
    hwnd: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: Point,
}

#[repr(C)]
struct PaintStruct {
    hdc: isize,
    f_erase: i32,
    rc_paint: Rect,
    f_restore: i32,
    f_inc_update: i32,
    rgb_reserved: [u8; 32],
}

#[repr(C)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: unsafe extern "system" fn(isize, u32, usize, isize) -> isize,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: isize,
    h_icon: isize,
    h_cursor: isize,
    hbr_background: isize,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: isize,
}

#[repr(C)]
#[derive(Default)]
struct SystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
    fn GetLocalTime(st: *mut SystemTime);
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(wc: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: isize,
        menu: isize,
        instance: isize,
        param: *const c_void,
    ) -> isize;
    fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn GetMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn PostQuitMessage(code: i32);
    fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn DestroyWindow(hwnd: isize) -> i32;
    fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
    fn SetWindowPos(
        hwnd: isize,
        insert_after: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn GetWindowLongW(hwnd: isize, index: i32) -> i32;
    fn SetWindowLongW(hwnd: isize, index: i32, new_long: i32) -> i32;
    fn SetLayeredWindowAttributes(hwnd: isize, cr_key: u32, alpha: u8, flags: u32) -> i32;
    fn SetTimer(hwnd: isize, id: usize, elapse_ms: u32, func: *const c_void) -> usize;
    fn KillTimer(hwnd: isize, id: usize) -> i32;
    fn InvalidateRect(hwnd: isize, rect: *const Rect, erase: i32) -> i32;
    fn GetClientRect(hwnd: isize, rect: *mut Rect) -> i32;
    fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
    fn SystemParametersInfoW(
        ui_action: u32,
        ui_param: u32,
        pv_param: *mut c_void,
        f_win_ini: u32,
    ) -> i32;
    fn BeginPaint(hwnd: isize, ps: *mut PaintStruct) -> isize;
    fn EndPaint(hwnd: isize, ps: *const PaintStruct) -> i32;
    fn FillRect(hdc: isize, rect: *const Rect, brush: isize) -> i32;
    fn DrawTextW(hdc: isize, text: *const u16, len: i32, rect: *mut Rect, format: u32) -> i32;
    fn ReleaseCapture() -> i32;
    fn LoadCursorW(instance: isize, name: usize) -> isize;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: isize) -> isize;
    fn DeleteDC(hdc: isize) -> i32;
    fn CreateCompatibleBitmap(hdc: isize, w: i32, h: i32) -> isize;
    fn SelectObject(hdc: isize, obj: isize) -> isize;
    fn DeleteObject(obj: *mut c_void) -> i32;
    fn BitBlt(
        dest: isize,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: isize,
        sx: i32,
        sy: i32,
        rop: u32,
    ) -> i32;
    fn CreateSolidBrush(color: u32) -> isize;
    fn CreatePen(style: i32, width: i32, color: u32) -> isize;
    fn RoundRect(hdc: isize, left: i32, top: i32, right: i32, bottom: i32, w: i32, h: i32) -> i32;
    fn SetBkMode(hdc: isize, mode: i32) -> i32;
    fn SetTextColor(hdc: isize, color: u32) -> u32;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strikeout: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> isize;
}

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

fn parse_hex_color(hex: &str, fallback: u32) -> u32 {
    let raw = hex.trim().trim_start_matches('#');
    if raw.len() != 6 {
        return fallback;
    }
    let Ok(r) = u8::from_str_radix(&raw[0..2], 16) else {
        return fallback;
    };
    let Ok(g) = u8::from_str_radix(&raw[2..4], 16) else {
        return fallback;
    };
    let Ok(b) = u8::from_str_radix(&raw[4..6], 16) else {
        return fallback;
    };
    rgb(r, g, b)
}

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct HudStatus {
    pub open: bool,
    pub click_through: bool,
    pub config: HudConfig,
    pub elevated: bool,
}

struct HudRuntime {
    dashboard: Arc<Dashboard>,
    app: Mutex<Option<tauri::AppHandle>>,
    hwnd: AtomicIsize,
    visible: AtomicBool,
    click_through: AtomicBool,
    config: Mutex<HudConfig>,
    theme_accent: Mutex<String>,
    temp_unit: Mutex<TemperatureUnit>,
}

static HUD_RT: OnceLock<Arc<HudRuntime>> = OnceLock::new();
static PERSIST_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static PENDING_PERSIST: OnceLock<Mutex<Option<(tauri::AppHandle, HudConfig)>>> = OnceLock::new();

pub fn init(dashboard: Arc<Dashboard>) {
    let _ = HUD_RT.get_or_init(|| {
        Arc::new(HudRuntime {
            dashboard,
            app: Mutex::new(None),
            hwnd: AtomicIsize::new(0),
            visible: AtomicBool::new(false),
            click_through: AtomicBool::new(false),
            config: Mutex::new(HudConfig::default()),
            theme_accent: Mutex::new("#388bc6".into()),
            temp_unit: Mutex::new(TemperatureUnit::C),
        })
    });
}

pub fn attach_app(
    app: tauri::AppHandle,
    config: HudConfig,
    theme_accent: String,
    unit: TemperatureUnit,
) {
    if let Some(rt) = HUD_RT.get() {
        *rt.app.lock().unwrap_or_else(|e| e.into_inner()) = Some(app);
        *rt.config.lock().unwrap_or_else(|e| e.into_inner()) = config;
        *rt.theme_accent.lock().unwrap_or_else(|e| e.into_inner()) = theme_accent;
        *rt.temp_unit.lock().unwrap_or_else(|e| e.into_inner()) = unit;
    }
}

pub fn sync_theme_and_unit(theme_accent: &str, unit: TemperatureUnit) {
    let Some(rt) = HUD_RT.get() else { return };
    *rt.theme_accent.lock().unwrap_or_else(|e| e.into_inner()) = theme_accent.to_owned();
    *rt.temp_unit.lock().unwrap_or_else(|e| e.into_inner()) = unit;
    let hwnd = rt.hwnd.load(Ordering::Acquire);
    if hwnd != 0 && rt.visible.load(Ordering::Acquire) {
        unsafe { PostMessageW(hwnd, WM_APP_APPLY_CONFIG, 0, 0) };
    }
}

pub fn is_visible() -> bool {
    HUD_RT
        .get()
        .is_some_and(|rt| rt.visible.load(Ordering::Acquire))
}

fn sync_fps_engine(rt: &HudRuntime) {
    let open = rt.visible.load(Ordering::Acquire);
    let wants_fps = rt
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .has_metric("fps");
    hud_fps::set_active(open && wants_fps);
}

fn notify_frontend_and_observe(rt: &HudRuntime) {
    let app = rt.app.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(app) = app {
        let _ = app.emit_to("main", "hud-state-changed", status());
        let bg_active = !rt.dashboard.smoke_test
            && (app
                .state::<Arc<crate::smart_alerts::AlertsEngine>>()
                .has_enabled_rules()
                || app
                    .state::<Arc<crate::rgb_studio::RgbEngine>>()
                    .needs_thermal_telemetry());
        rt.dashboard.observe_windows(&app, bg_active, None);
    }
}

fn flush_pending_hud_config() {
    let payload = PENDING_PERSIST
        .get()
        .and_then(|m| m.lock().unwrap_or_else(|e| e.into_inner()).take());
    if let Some((app, cfg)) = payload {
        let store = app.state::<Arc<crate::preferences::Store>>();
        let mut changes = crate::preferences::Changes::default();
        changes.hud = Some(cfg);
        let _ = store.update(changes, |_| ());
    }
}

fn persist_config_async(rt: &HudRuntime, cfg: HudConfig) {
    let app = rt.app.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(app) = app
        && !rt.dashboard.smoke_test
    {
        let gen_id = PERSIST_GEN.fetch_add(1, Ordering::AcqRel) + 1;
        let lock = PENDING_PERSIST.get_or_init(|| Mutex::new(None));
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = Some((app, cfg));
        thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(450));
            if PERSIST_GEN.load(Ordering::Acquire) == gen_id {
                flush_pending_hud_config();
            }
        });
    }
}

fn scale_factor(scale: &str) -> f32 {
    match scale {
        "small" => 0.85,
        "large" => 1.18,
        _ => 1.0,
    }
}

fn scaled(px: i32, factor: f32) -> i32 {
    ((px as f32) * factor).round() as i32
}

fn grid_dimensions(cfg: &HudConfig) -> (i32, i32, i32, i32) {
    let count = cfg.metrics.len().clamp(1, 9) as i32;
    let f = scale_factor(&cfg.scale);
    let header_h = if cfg.show_header { scaled(24, f) } else { 0 };
    let pad = scaled(8, f);
    let gap = scaled(6, f);

    if cfg.layout == "compact" {
        let chip_w = scaled(102, f);
        let row_h = scaled(28, f);
        let cols = count.min(6);
        let rows = (count + cols - 1) / cols;
        let min_w = if cfg.show_header {
            scaled(248, f)
        } else {
            scaled(120, f)
        };
        let w = (pad * 2 + cols * chip_w + (cols - 1) * gap).max(min_w);
        let h = header_h + pad * 2 + rows * row_h + (rows - 1) * gap;
        return (w, h, cols, rows);
    }

    let (cols, rows) = if cfg.layout == "vertical" {
        let c = if count <= 3 { 1 } else { 2 };
        let r = (count + c - 1) / c;
        (c, r)
    } else {
        let c = count.min(5);
        let r = (count + c - 1) / c;
        (c, r)
    };
    let tile_w = scaled(102, f);
    let tile_h = scaled(66, f);
    let min_w = if cfg.show_header {
        scaled(248, f)
    } else {
        scaled(120, f)
    };
    let w = (pad * 2 + cols * tile_w + (cols - 1) * gap).max(min_w);
    let h = header_h + pad * 2 + rows * tile_h + (rows - 1) * gap;
    (w, h, cols, rows)
}

fn compute_window_origin(cfg: &HudConfig, w: i32, h: i32) -> (i32, i32) {
    let mut work = Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast::<c_void>(), 0);
    }
    let margin = 18;
    match cfg.position.as_str() {
        "top-right" => ((work.right - w - margin).max(work.left), work.top + margin),
        "bottom-left" => (work.left + margin, (work.bottom - h - margin).max(work.top)),
        "bottom-right" => (
            (work.right - w - margin).max(work.left),
            (work.bottom - h - margin).max(work.top),
        ),
        "custom" => {
            let x = cfg.custom_x.unwrap_or(work.left + margin);
            let y = cfg.custom_y.unwrap_or(work.top + margin);
            (
                x.clamp(work.left - w + 60, work.right - 60),
                y.clamp(work.top, work.bottom - 40),
            )
        }
        _ => (work.left + margin, work.top + margin),
    }
}

fn ensure_thread(rt: &Arc<HudRuntime>) -> isize {
    let existing = rt.hwnd.load(Ordering::Acquire);
    if existing != 0 {
        return existing;
    }
    let (tx, rx) = std::sync::mpsc::sync_channel::<isize>(1);
    let rt_bg = Arc::clone(rt);
    thread::spawn(move || {
        let hwnd = create_hud_window(&rt_bg);
        rt_bg.hwnd.store(hwnd, Ordering::Release);
        let _ = tx.send(hwnd);
        if hwnd == 0 {
            return;
        }
        let refresh_ms = rt_bg
            .config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .refresh_ms
            .clamp(500, 1000);
        unsafe {
            if rt_bg.visible.load(Ordering::Acquire) {
                SetTimer(hwnd, TIMER_ID, refresh_ms, ptr::null());
            }
            let mut msg = Msg::default();
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            KillTimer(hwnd, TIMER_ID);
        }
        rt_bg.hwnd.store(0, Ordering::Release);
        rt_bg.visible.store(false, Ordering::Release);
        hud_fps::set_active(false);
    });
    rx.recv_timeout(std::time::Duration::from_secs(2))
        .unwrap_or(0)
}

fn create_hud_window(rt: &Arc<HudRuntime>) -> isize {
    let class_name = crate::native::wide("RustCoreWatchNativeHud");
    let title = crate::native::wide("RustCoreWatch Micro-HUD");
    let cfg = rt.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let (w, h, _, _) = grid_dimensions(&cfg);
    let (x, y) = compute_window_origin(&cfg, w, h);
    unsafe {
        let hinst = GetModuleHandleW(ptr::null());
        let wc = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: CS_DBLCLKS,
            lpfn_wnd_proc: hud_wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinst,
            h_icon: 0,
            h_cursor: LoadCursorW(0, 32512), // IDC_ARROW
            hbr_background: 0,
            lpsz_menu_name: ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
            h_icon_sm: 0,
        };
        RegisterClassExW(&wc);
        let ex_style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(
            ex_style,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            x,
            y,
            w,
            h,
            0,
            0,
            hinst,
            ptr::null(),
        );
        if hwnd != 0 {
            apply_opacity_on_thread(hwnd, cfg.opacity);
        }
        hwnd
    }
}

unsafe fn apply_opacity_on_thread(hwnd: isize, pct: u8) {
    let alpha = (u16::from(pct.clamp(45, 100)) * 255 / 100) as u8;
    unsafe {
        SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
    }
}

fn header_button_rects(client_w: i32, factor: f32) -> [(Rect, u8); 5] {
    // Right-to-left: Close (0), Lock/Click-Through (1), Layout (2), Opacity (3), Setup (4)
    let btn_w = scaled(20, factor);
    let btn_h = scaled(16, factor);
    let top = scaled(4, factor);
    let gap = scaled(4, factor);
    let mut right = client_w - scaled(6, factor);
    let mut out = [(Rect::default(), 0u8); 5];
    for (idx, slot) in out.iter_mut().enumerate() {
        let r = Rect {
            left: right - btn_w,
            top,
            right,
            bottom: top + btn_h,
        };
        *slot = (r, idx as u8);
        right = r.left - gap;
    }
    out
}

fn pt_in_rect(r: Rect, x: i32, y: i32) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

fn open_setup_in_main(rt: &HudRuntime) {
    let app = rt.app.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(app) = app {
        if let Some(window) = app.get_webview_window("main") {
            crate::webview_mem::resume(&window);
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
        let _ = app.emit_to("main", "open-hud-setup", ());
    }
}

unsafe extern "system" fn hud_wnd_proc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let Some(rt) = HUD_RT.get() else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    match msg {
        WM_ERASEBKGND => 1,
        WM_TIMER => {
            if rt.visible.load(Ordering::Acquire) {
                unsafe { InvalidateRect(hwnd, ptr::null(), 0) };
            }
            0
        }
        WM_APP_SHOW => {
            rt.visible.store(true, Ordering::Release);
            sync_fps_engine(rt);
            let cfg = rt.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let (w, h, _, _) = grid_dimensions(&cfg);
            let (x, y) = compute_window_origin(&cfg, w, h);
            unsafe {
                apply_opacity_on_thread(hwnd, cfg.opacity);
                if rt.visible.load(Ordering::Acquire) {
                    SetTimer(hwnd, TIMER_ID, cfg.refresh_ms.clamp(500, 1000), ptr::null());
                }
                SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
                ShowWindow(hwnd as *mut c_void, SW_SHOWNOACTIVATE);
                InvalidateRect(hwnd, ptr::null(), 0);
            }
            notify_frontend_and_observe(rt);
            0
        }
        WM_APP_HIDE => {
            rt.visible.store(false, Ordering::Release);
            rt.click_through.store(false, Ordering::Release);
            sync_fps_engine(rt);
            unsafe {
                // Suspend periodic wakeups completely while Micro-HUD is hidden.
                KillTimer(hwnd, TIMER_ID);
                let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                SetWindowLongW(hwnd, GWL_EXSTYLE, (ex & !WS_EX_TRANSPARENT) as i32);
                ShowWindow(hwnd as *mut c_void, SW_HIDE);
            }
            notify_frontend_and_observe(rt);
            0
        }
        WM_APP_APPLY_CONFIG => {
            let ct = rt.click_through.load(Ordering::Acquire);
            let cfg = rt.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let (w, h, _, _) = grid_dimensions(&cfg);
            let (x, y) = compute_window_origin(&cfg, w, h);
            sync_fps_engine(rt);
            unsafe {
                let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                let next = if ct {
                    ex | WS_EX_TRANSPARENT
                } else {
                    ex & !WS_EX_TRANSPARENT
                };
                if next != ex {
                    SetWindowLongW(hwnd, GWL_EXSTYLE, next as i32);
                }
                apply_opacity_on_thread(hwnd, cfg.opacity);
                if rt.visible.load(Ordering::Acquire) {
                    SetTimer(hwnd, TIMER_ID, cfg.refresh_ms.clamp(500, 1000), ptr::null());
                }
                let flags = if cfg.position == "custom" && cfg.custom_x.is_none() {
                    SWP_NOMOVE | SWP_NOACTIVATE
                } else {
                    SWP_NOACTIVATE
                };
                SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, flags);
                InvalidateRect(hwnd, ptr::null(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = Rect::default();
            unsafe { GetClientRect(hwnd, &mut rc) };
            let cfg = rt.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let f = scale_factor(&cfg.scale);
            let on_btn = cfg.show_header
                && header_button_rects(rc.right, f)
                    .iter()
                    .any(|(r, _)| pt_in_rect(*r, x, y));
            if !on_btn {
                unsafe {
                    ReleaseCapture();
                    SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, 0);
                }
            }
            0
        }
        WM_EXITSIZEMOVE => {
            let mut wr = Rect::default();
            if unsafe { GetWindowRect(hwnd, &mut wr) } != 0 {
                let updated = {
                    let mut cfg = rt.config.lock().unwrap_or_else(|e| e.into_inner());
                    cfg.position = "custom".into();
                    cfg.custom_x = Some(wr.left);
                    cfg.custom_y = Some(wr.top);
                    cfg.clone()
                };
                persist_config_async(rt, updated);
                notify_frontend_and_observe(rt);
            }
            0
        }
        WM_LBUTTONUP => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = Rect::default();
            unsafe { GetClientRect(hwnd, &mut rc) };
            let cfg_snap = rt.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if !cfg_snap.show_header {
                return 0;
            }
            let f = scale_factor(&cfg_snap.scale);
            for (r, id) in header_button_rects(rc.right, f) {
                if pt_in_rect(r, x, y) {
                    match id {
                        0 => {
                            let _ = unsafe { PostMessageW(hwnd, WM_APP_HIDE, 0, 0) };
                        }
                        1 => {
                            rt.click_through.store(true, Ordering::Release);
                            let _ = unsafe { PostMessageW(hwnd, WM_APP_APPLY_CONFIG, 0, 0) };
                            notify_frontend_and_observe(rt);
                        }
                        2 => {
                            let updated = {
                                let mut cfg = rt.config.lock().unwrap_or_else(|e| e.into_inner());
                                cfg.layout = match cfg.layout.as_str() {
                                    "horizontal" => "vertical".into(),
                                    "vertical" => "compact".into(),
                                    _ => "horizontal".into(),
                                };
                                cfg.clone()
                            };
                            persist_config_async(rt, updated);
                            let _ = unsafe { PostMessageW(hwnd, WM_APP_APPLY_CONFIG, 0, 0) };
                            notify_frontend_and_observe(rt);
                        }
                        3 => {
                            let updated = {
                                let mut cfg = rt.config.lock().unwrap_or_else(|e| e.into_inner());
                                cfg.opacity = match cfg.opacity {
                                    90..=95 => 76,
                                    70..=89 => 58,
                                    45..=69 => 100,
                                    _ => 92,
                                };
                                cfg.clone()
                            };
                            persist_config_async(rt, updated);
                            let _ = unsafe { PostMessageW(hwnd, WM_APP_APPLY_CONFIG, 0, 0) };
                            notify_frontend_and_observe(rt);
                        }
                        4 => {
                            open_setup_in_main(rt);
                        }
                        _ => {}
                    }
                    break;
                }
            }
            0
        }
        WM_RBUTTONUP => {
            open_setup_in_main(rt);
            0
        }
        WM_LBUTTONDBLCLK => {
            let updated = {
                let mut cfg = rt.config.lock().unwrap_or_else(|e| e.into_inner());
                cfg.layout = match cfg.layout.as_str() {
                    "horizontal" => "vertical".into(),
                    "vertical" => "compact".into(),
                    _ => "horizontal".into(),
                };
                cfg.clone()
            };
            persist_config_async(rt, updated);
            let _ = unsafe { PostMessageW(hwnd, WM_APP_APPLY_CONFIG, 0, 0) };
            notify_frontend_and_observe(rt);
            0
        }
        WM_PAINT => {
            paint_hud(hwnd, rt);
            0
        }
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub fn format_rate(bps: f64) -> String {
    if !bps.is_finite() || bps < 1024.0 {
        format!("{} B/s", bps.max(0.0).round() as u64)
    } else if bps < 1_048_576.0 {
        format!("{:.0} KB/s", bps / 1024.0)
    } else {
        format!("{:.1} MB/s", bps / 1_048_576.0)
    }
}

fn format_temp(c: f64, unit: TemperatureUnit) -> String {
    match unit {
        TemperatureUnit::F => format!("{}°F", (c * 9.0 / 5.0 + 32.0).round() as i32),
        TemperatureUnit::C => format!("{}°C", c.round() as i32),
    }
}

fn format_uptime_short(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {mins:02}m")
    } else {
        format!("{mins}m")
    }
}

struct TileData {
    label: &'static str,
    value: String,
    sub: String,
    compact_text: String,
    val_col: u32,
}

fn read_hud_tiles(rt: &HudRuntime, metrics: &[String]) -> Vec<TileData> {
    let fast = rt
        .dashboard
        .fast
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let sensors = rt.dashboard.sensors.latest();
    let unit = *rt.temp_unit.lock().unwrap_or_else(|e| e.into_inner());
    let fps_snap = if metrics.iter().any(|m| m == "fps") {
        Some(hud_fps::latest())
    } else {
        None
    };

    let col_normal = rgb(248, 250, 252);
    let col_good = rgb(104, 211, 145);
    let col_warn = rgb(246, 224, 94);
    let col_hot = rgb(252, 129, 129);

    let mut out = Vec::with_capacity(metrics.len());
    for id in metrics {
        match id.as_str() {
            "fps" => {
                let snap = fps_snap.unwrap_or_default();
                let (val, sub, compact, col) = if let Some(fps) = snap.fps {
                    let f_i = fps.round() as u32;
                    let col = if f_i >= 60 {
                        col_good
                    } else if f_i >= 30 {
                        col_warn
                    } else {
                        col_hot
                    };
                    let sub = match (snap.frame_ms, snap.one_pct_low) {
                        (Some(ms), Some(low)) => {
                            format!("{ms:.1}ms · 1% {}", low.round() as u32)
                        }
                        (Some(ms), None) => format!("{ms:.1}ms · {}", snap.source),
                        _ => snap.source.to_owned(),
                    };
                    (format!("{f_i}"), sub, format!("FPS {f_i}"), col)
                } else {
                    ("—".into(), "Sampling…".into(), "FPS —".into(), col_normal)
                };
                out.push(TileData {
                    label: "FPS",
                    value: val,
                    sub,
                    compact_text: compact,
                    val_col: col,
                });
            }
            "cpu" => {
                let cpu_pct = fast
                    .as_ref()
                    .and_then(|f| f.cpu_percent)
                    .map_or_else(|| "—".to_owned(), |v| format!("{}%", v.round() as u32));
                let cpu_temp = sensors.as_ref().and_then(|s| s.cpu_temp);
                let cpu_ghz = fast
                    .as_ref()
                    .and_then(|f| f.cpu_mhz)
                    .map(|m| format!("{:.2}G", m as f64 / 1000.0));
                let cpu_sub = match (cpu_temp, cpu_ghz) {
                    (Some(t), Some(g)) => format!("{} · {g}", format_temp(t, unit)),
                    (Some(t), None) => format_temp(t, unit),
                    (None, Some(g)) => g,
                    (None, None) => "Live".to_owned(),
                };
                let compact = match cpu_temp {
                    Some(t) => format!("CPU {cpu_pct} {}", format_temp(t, unit)),
                    None => format!("CPU {cpu_pct}"),
                };
                let cpu_col = match cpu_temp {
                    Some(t) if t >= 85.0 => col_hot,
                    Some(t) if t >= 72.0 => col_warn,
                    _ => col_normal,
                };
                out.push(TileData {
                    label: "CPU",
                    value: cpu_pct,
                    sub: cpu_sub,
                    compact_text: compact,
                    val_col: cpu_col,
                });
            }
            "gpu" => {
                let gpu_load = sensors.as_ref().and_then(|s| s.gpu_load);
                let gpu_temp = sensors.as_ref().and_then(|s| s.gpu_temp);
                let gpu_pwr = sensors.as_ref().and_then(|s| s.gpu_power);
                let gpu_val = if let Some(l) = gpu_load {
                    format!("{}%", l.round() as u32)
                } else if let Some(t) = gpu_temp {
                    format_temp(t, unit)
                } else {
                    "—".to_owned()
                };
                let gpu_sub = match (gpu_temp, gpu_pwr) {
                    (Some(t), Some(w)) => {
                        format!("{} · {}W", format_temp(t, unit), w.round() as u32)
                    }
                    (Some(t), None) => format_temp(t, unit),
                    (None, Some(w)) => format!("{}W", w.round() as u32),
                    (None, None) => "GPU".to_owned(),
                };
                let compact = match (gpu_load, gpu_temp) {
                    (Some(l), Some(t)) => {
                        format!("GPU {}% {}", l.round() as u32, format_temp(t, unit))
                    }
                    _ => format!("GPU {gpu_val}"),
                };
                let gpu_col = match gpu_temp {
                    Some(t) if t >= 82.0 => col_hot,
                    Some(t) if t >= 70.0 => col_warn,
                    _ => col_normal,
                };
                out.push(TileData {
                    label: "GPU",
                    value: gpu_val,
                    sub: gpu_sub,
                    compact_text: compact,
                    val_col: gpu_col,
                });
            }
            "vram" => {
                let used = sensors.as_ref().and_then(|s| s.vram_used);
                let total = sensors.as_ref().and_then(|s| s.vram_total);
                let (val, sub, compact, col) = match (used, total) {
                    (Some(u), Some(t)) if t > 0 => {
                        let pct = ((u as f64 / t as f64) * 100.0).round() as u32;
                        let ug = u as f64 / 1024.0;
                        let tg = t as f64 / 1024.0;
                        let col = if pct >= 90 {
                            col_hot
                        } else if pct >= 80 {
                            col_warn
                        } else {
                            col_normal
                        };
                        (
                            format!("{pct}%"),
                            format!("{ug:.1}/{tg:.0}G"),
                            format!("VRAM {ug:.1}G"),
                            col,
                        )
                    }
                    _ => ("—".into(), "GPU Mem".into(), "VRAM —".into(), col_normal),
                };
                out.push(TileData {
                    label: "VRAM",
                    value: val,
                    sub,
                    compact_text: compact,
                    val_col: col,
                });
            }
            "ram" => {
                let (ram_val, ram_sub, compact, ram_col) = if let Some(ram) =
                    fast.as_ref().and_then(|f| f.ram.as_ref())
                    && ram.total > 0
                {
                    let pct = ((ram.used as f64 / ram.total as f64) * 100.0).round() as u32;
                    let used_g = ram.used as f64 / 1_073_741_824.0;
                    let tot_g = ram.total as f64 / 1_073_741_824.0;
                    let col = if pct >= 90 {
                        col_hot
                    } else if pct >= 80 {
                        col_warn
                    } else {
                        col_normal
                    };
                    (
                        format!("{pct}%"),
                        format!("{used_g:.1}/{tot_g:.0}G"),
                        format!("RAM {pct}%"),
                        col,
                    )
                } else {
                    ("—".into(), "RAM".into(), "RAM —".into(), col_normal)
                };
                out.push(TileData {
                    label: "RAM",
                    value: ram_val,
                    sub: ram_sub,
                    compact_text: compact,
                    val_col: ram_col,
                });
            }
            "net" => {
                let (rx, tx) = fast
                    .as_ref()
                    .and_then(|f| f.traffic.as_ref())
                    .map_or((0.0, 0.0), |t| t.rx_tx());
                let net_val = format!("↓ {}", format_rate(rx));
                let net_sub = format!("↑ {}", format_rate(tx));
                let compact = format!("↓{}", format_rate(rx));
                out.push(TileData {
                    label: "NET",
                    value: net_val,
                    sub: net_sub,
                    compact_text: compact,
                    val_col: col_normal,
                });
            }
            "uptime" => {
                let secs = fast.as_ref().map_or(0, |f| f.uptime_seconds);
                let val = format_uptime_short(secs);
                out.push(TileData {
                    label: "UPTIME",
                    value: val.clone(),
                    sub: "Session".into(),
                    compact_text: format!("UP {val}"),
                    val_col: col_normal,
                });
            }
            "clock" => {
                let mut st = SystemTime::default();
                unsafe { GetLocalTime(&mut st) };
                let (h12, ampm) = match st.hour {
                    0 => (12, "AM"),
                    1..=11 => (st.hour, "AM"),
                    12 => (12, "PM"),
                    _ => (st.hour - 12, "PM"),
                };
                let val = format!("{h12}:{:02} {ampm}", st.minute);
                let sub = format!("{:02}/{:02}/{:04}", st.month, st.day, st.year);
                out.push(TileData {
                    label: "CLOCK",
                    value: val.clone(),
                    sub,
                    compact_text: val,
                    val_col: col_normal,
                });
            }
            "top_proc" => {
                let (val, sub, compact) =
                    if let Some(tp) = fast.as_ref().and_then(|f| f.top_process.as_ref()) {
                        let (name, cpu, mem) = tp.hud_summary();
                        let short = name.trim_end_matches(".exe");
                        let mem_mb = mem / (1024 * 1024);
                        let sub = format!("{:.0}% · {}M", cpu, mem_mb);
                        (short.to_owned(), sub, format!("{short} {:.0}%", cpu))
                    } else {
                        ("—".into(), "Idle".into(), "TOP —".into())
                    };
                out.push(TileData {
                    label: "TOP APP",
                    value: val,
                    sub,
                    compact_text: compact,
                    val_col: col_normal,
                });
            }
            _ => {}
        }
    }
    out
}

unsafe fn draw_text(hdc: isize, text: &str, mut rect: Rect, color: u32, font: isize, flags: u32) {
    let wide = crate::native::wide(text);
    unsafe {
        let old_font = SelectObject(hdc, font);
        SetTextColor(hdc, color);
        DrawTextW(
            hdc,
            wide.as_ptr(),
            (wide.len() as i32) - 1,
            &mut rect,
            flags,
        );
        SelectObject(hdc, old_font);
    }
}

struct HudGdiCache {
    scale_bits: u32,
    accent_col: u32,
    bg_brush: isize,
    border_pen: isize,
    btn_brush: isize,
    btn_pen: isize,
    card_brush: isize,
    card_pen: isize,
    f_brand: isize,
    f_label: isize,
    f_val: isize,
    f_sub: isize,
    f_btn: isize,
}

impl HudGdiCache {
    unsafe fn new(f: f32, accent_col: u32) -> Self {
        let face_ui = crate::native::wide("Segoe UI");
        let face_mono = crate::native::wide("Consolas");
        Self {
            scale_bits: f.to_bits(),
            accent_col,
            bg_brush: unsafe { CreateSolidBrush(rgb(13, 18, 28)) },
            border_pen: unsafe { CreatePen(PS_SOLID, 1, accent_col) },
            btn_brush: unsafe { CreateSolidBrush(rgb(26, 36, 54)) },
            btn_pen: unsafe { CreatePen(PS_SOLID, 1, rgb(64, 84, 112)) },
            card_brush: unsafe { CreateSolidBrush(rgb(20, 28, 42)) },
            card_pen: unsafe { CreatePen(PS_SOLID, 1, rgb(45, 58, 82)) },
            f_brand: unsafe {
                CreateFontW(
                    -scaled(11, f),
                    0,
                    0,
                    0,
                    FW_BOLD,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    CLEARTYPE_QUALITY,
                    0,
                    face_ui.as_ptr(),
                )
            },
            f_label: unsafe {
                CreateFontW(
                    -scaled(10, f),
                    0,
                    0,
                    0,
                    FW_BOLD,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    CLEARTYPE_QUALITY,
                    0,
                    face_ui.as_ptr(),
                )
            },
            f_val: unsafe {
                CreateFontW(
                    -scaled(15, f),
                    0,
                    0,
                    0,
                    FW_BOLD,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    CLEARTYPE_QUALITY,
                    0,
                    face_mono.as_ptr(),
                )
            },
            f_sub: unsafe {
                CreateFontW(
                    -scaled(11, f),
                    0,
                    0,
                    0,
                    FW_NORMAL,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    CLEARTYPE_QUALITY,
                    0,
                    face_mono.as_ptr(),
                )
            },
            f_btn: unsafe {
                CreateFontW(
                    -scaled(11, f),
                    0,
                    0,
                    0,
                    FW_SEMIBOLD,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    CLEARTYPE_QUALITY,
                    0,
                    face_ui.as_ptr(),
                )
            },
        }
    }
}

impl Drop for HudGdiCache {
    fn drop(&mut self) {
        for obj in [
            self.bg_brush,
            self.border_pen,
            self.btn_brush,
            self.btn_pen,
            self.card_brush,
            self.card_pen,
            self.f_brand,
            self.f_label,
            self.f_val,
            self.f_sub,
            self.f_btn,
        ] {
            if obj != 0 {
                unsafe {
                    DeleteObject(obj as *mut c_void);
                }
            }
        }
    }
}

thread_local! {
    static HUD_GDI_CACHE: std::cell::RefCell<Option<HudGdiCache>> = const { std::cell::RefCell::new(None) };
}

fn paint_hud(hwnd: isize, rt: &HudRuntime) {
    let mut ps = PaintStruct {
        hdc: 0,
        f_erase: 0,
        rc_paint: Rect::default(),
        f_restore: 0,
        f_inc_update: 0,
        rgb_reserved: [0; 32],
    };
    let cfg = rt.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let f = scale_factor(&cfg.scale);
    let accent_hex = if cfg.sync_theme_accent {
        rt.theme_accent
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    } else {
        cfg.accent_hex.clone()
    };
    let accent_col = parse_hex_color(&accent_hex, rgb(56, 139, 198));

    unsafe {
        let hdc = BeginPaint(hwnd, &mut ps);
        if hdc == 0 {
            return;
        }
        let mut rc = Rect::default();
        GetClientRect(hwnd, &mut rc);
        let w = rc.right.max(1);
        let h = rc.bottom.max(1);

        let mem_dc = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, w, h);
        let old_bmp = SelectObject(mem_dc, bmp);
        SetBkMode(mem_dc, TRANSPARENT_BK);

        HUD_GDI_CACHE.with(|cell| {
            let mut slot = cell.borrow_mut();
            let needs_rebuild = slot
                .as_ref()
                .is_none_or(|c| c.scale_bits != f.to_bits() || c.accent_col != accent_col);
            if needs_rebuild {
                *slot = Some(HudGdiCache::new(f, accent_col));
            }
            let gdi = slot.as_ref().unwrap();

            // Background + outer accent border
            FillRect(mem_dc, &rc, gdi.bg_brush);
            let old_brush = SelectObject(mem_dc, gdi.bg_brush);
            let old_pen = SelectObject(mem_dc, gdi.border_pen);
            RoundRect(mem_dc, 0, 0, w, h, 8, 8);
            SelectObject(mem_dc, old_brush);
            SelectObject(mem_dc, old_pen);

            let pad = scaled(8, f);
            let gap = scaled(6, f);
            let top_y = if cfg.show_header {
                let brand = if rt.click_through.load(Ordering::Acquire) {
                    "COREWATCH HUD [LOCKED]"
                } else {
                    "COREWATCH HUD"
                };
                draw_text(
                    mem_dc,
                    brand,
                    Rect {
                        left: scaled(9, f),
                        top: scaled(4, f),
                        right: w - scaled(128, f),
                        bottom: scaled(22, f),
                    },
                    accent_col,
                    gdi.f_brand,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );

                let labels = ["×", "L", "⊞", "◐", "⚙"];
                for (br, id) in header_button_rects(w, f) {
                    let ob = SelectObject(mem_dc, gdi.btn_brush);
                    let op = SelectObject(mem_dc, gdi.btn_pen);
                    RoundRect(mem_dc, br.left, br.top, br.right, br.bottom, 4, 4);
                    SelectObject(mem_dc, ob);
                    SelectObject(mem_dc, op);
                    draw_text(
                        mem_dc,
                        labels[id as usize],
                        br,
                        rgb(203, 213, 225),
                        gdi.f_btn,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                }
                scaled(26, f)
            } else {
                pad
            };

            let tiles = read_hud_tiles(rt, &cfg.metrics);
            let (_, _, cols, rows) = grid_dimensions(&cfg);
            let cols = cols.max(1);
            let rows = rows.max(1);
            let tile_w = ((w - pad * 2 - gap * (cols - 1)) / cols).max(32);
            let tile_h = ((h - top_y - pad - gap * (rows - 1)) / rows).max(20);

            for (i, tile) in tiles.iter().enumerate() {
                let c = (i as i32) % cols;
                let r = (i as i32) / cols;
                let x = pad + c * (tile_w + gap);
                let y = top_y + r * (tile_h + gap);
                let ob = SelectObject(mem_dc, gdi.card_brush);
                let op = SelectObject(mem_dc, gdi.card_pen);
                RoundRect(mem_dc, x, y, x + tile_w, y + tile_h, 6, 6);
                SelectObject(mem_dc, ob);
                SelectObject(mem_dc, op);

                if cfg.layout == "compact" {
                    draw_text(
                        mem_dc,
                        &tile.compact_text,
                        Rect {
                            left: x + scaled(6, f),
                            top: y + 2,
                            right: x + tile_w - scaled(6, f),
                            bottom: y + tile_h - 2,
                        },
                        tile.val_col,
                        gdi.f_sub,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );
                } else {
                    draw_text(
                        mem_dc,
                        tile.label,
                        Rect {
                            left: x + scaled(6, f),
                            top: y + scaled(4, f),
                            right: x + tile_w - scaled(6, f),
                            bottom: y + scaled(18, f),
                        },
                        rgb(148, 163, 184),
                        gdi.f_label,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );
                    draw_text(
                        mem_dc,
                        &tile.value,
                        Rect {
                            left: x + scaled(6, f),
                            top: y + scaled(19, f),
                            right: x + tile_w - scaled(6, f),
                            bottom: y + scaled(42, f),
                        },
                        tile.val_col,
                        gdi.f_val,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );
                    draw_text(
                        mem_dc,
                        &tile.sub,
                        Rect {
                            left: x + scaled(6, f),
                            top: y + scaled(43, f),
                            right: x + tile_w - scaled(6, f),
                            bottom: y + tile_h - scaled(4, f),
                        },
                        rgb(125, 211, 252),
                        gdi.f_sub,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );
                }
            }
        });

        BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(bmp as *mut c_void);
        DeleteDC(mem_dc);
        EndPaint(hwnd, &ps);
    }
}

pub fn status() -> HudStatus {
    let Some(rt) = HUD_RT.get() else {
        return HudStatus {
            open: false,
            click_through: false,
            config: HudConfig::default(),
            elevated: crate::native::elevated(),
        };
    };
    HudStatus {
        open: rt.visible.load(Ordering::Acquire),
        click_through: rt.click_through.load(Ordering::Acquire),
        config: rt.config.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        elevated: crate::native::elevated(),
    }
}

pub fn set_visible(open: bool) -> Result<HudStatus, String> {
    let rt = HUD_RT.get().ok_or("HUD runtime not initialized")?;
    if open {
        let hwnd = ensure_thread(rt);
        if hwnd == 0 {
            return Err("Could not create native Win32 HUD window.".into());
        }
        rt.visible.store(true, Ordering::Release);
        sync_fps_engine(rt);
        unsafe { PostMessageW(hwnd, WM_APP_SHOW, 0, 0) };
    } else {
        rt.visible.store(false, Ordering::Release);
        rt.click_through.store(false, Ordering::Release);
        sync_fps_engine(rt);
        let hwnd = rt.hwnd.load(Ordering::Acquire);
        if hwnd != 0 {
            unsafe { PostMessageW(hwnd, WM_APP_HIDE, 0, 0) };
        }
    }
    Ok(status())
}

pub fn toggle() -> Result<HudStatus, String> {
    let open = !status().open;
    set_visible(open)
}

pub fn set_click_through(enabled: bool) -> Result<HudStatus, String> {
    let rt = HUD_RT.get().ok_or("HUD runtime not initialized")?;
    rt.click_through.store(enabled, Ordering::Release);
    let hwnd = rt.hwnd.load(Ordering::Acquire);
    if hwnd != 0 {
        unsafe { PostMessageW(hwnd, WM_APP_APPLY_CONFIG, 0, 0) };
    }
    Ok(status())
}

pub fn set_layout(vertical: bool) -> Result<HudStatus, String> {
    let rt = HUD_RT.get().ok_or("HUD runtime not initialized")?;
    let updated = {
        let mut cfg = rt.config.lock().unwrap_or_else(|e| e.into_inner());
        cfg.layout = if vertical { "vertical" } else { "horizontal" }.into();
        cfg.clone()
    };
    persist_config_async(rt, updated);
    let hwnd = rt.hwnd.load(Ordering::Acquire);
    if hwnd != 0 {
        unsafe { PostMessageW(hwnd, WM_APP_APPLY_CONFIG, 0, 0) };
    }
    Ok(status())
}

pub fn set_opacity(percent: u8) -> Result<HudStatus, String> {
    let rt = HUD_RT.get().ok_or("HUD runtime not initialized")?;
    let updated = {
        let mut cfg = rt.config.lock().unwrap_or_else(|e| e.into_inner());
        cfg.opacity = percent.clamp(45, 100);
        cfg.clone()
    };
    persist_config_async(rt, updated);
    let hwnd = rt.hwnd.load(Ordering::Acquire);
    if hwnd != 0 {
        unsafe { PostMessageW(hwnd, WM_APP_APPLY_CONFIG, 0, 0) };
    }
    Ok(status())
}

pub fn apply_config(mut config: HudConfig) -> Result<HudStatus, String> {
    let rt = HUD_RT.get().ok_or("HUD runtime not initialized")?;
    config.normalize();
    *rt.config.lock().unwrap_or_else(|e| e.into_inner()) = config.clone();
    persist_config_async(rt, config);
    sync_fps_engine(rt);
    let hwnd = rt.hwnd.load(Ordering::Acquire);
    if hwnd != 0 {
        unsafe { PostMessageW(hwnd, WM_APP_APPLY_CONFIG, 0, 0) };
    }
    Ok(status())
}

pub fn shutdown() {
    flush_pending_hud_config();
    hud_fps::stop();
    if let Some(rt) = HUD_RT.get() {
        let hwnd = rt.hwnd.load(Ordering::Acquire);
        if hwnd != 0 {
            unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_hud_network_rates_cleanly() {
        assert_eq!(format_rate(0.0), "0 B/s");
        assert_eq!(format_rate(512.0), "512 B/s");
        assert_eq!(format_rate(20_480.0), "20 KB/s");
        assert_eq!(format_rate(5_242_880.0), "5.0 MB/s");
    }

    #[test]
    fn hud_grid_dimensions_scale_with_metric_count_and_layout() {
        let mut cfg = HudConfig {
            metrics: vec!["fps".into(), "cpu".into(), "gpu".into(), "ram".into()],
            layout: "horizontal".into(),
            ..Default::default()
        };
        let (wh, hh, ch, rh) = grid_dimensions(&cfg);
        assert_eq!((ch, rh), (4, 1));
        assert!(wh > 350 && hh > 80);

        cfg.layout = "compact".into();
        let (_, hc, _, _) = grid_dimensions(&cfg);
        assert!(hc < hh);

        cfg.layout = "vertical".into();
        let (wv, hv, cv, rv) = grid_dimensions(&cfg);
        assert_eq!((cv, rv), (2, 2));
        assert!(hv > hh && wv < wh);
    }

    #[test]
    fn hex_color_parser_handles_valid_and_invalid_inputs() {
        assert_eq!(parse_hex_color("#ff8800", 0), rgb(255, 136, 0));
        assert_eq!(parse_hex_color("invalid", 42), 42);
    }
}
