//! Native Win32 GDI Always-On-Top Micro-HUD (Zero WebView2, Zero Explorer/DWM Deadlocks)
//!
//! Renders a crisp, lightweight (<1 MB RAM), double-buffered translucent overlay directly
//! from in-memory telemetry (`Arc<Dashboard>`) on its own dedicated Win32 message thread.
//! Eliminates all secondary-WebView2 DirectComposition / COM STA teardown hangs.

use crate::Dashboard;
use std::{
    ffi::c_void,
    ptr,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering},
    },
    thread,
};

const WM_DESTROY: u32 = 0x0002;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_NCLBUTTONDOWN: u32 = 0x00A1;
const WM_TIMER: u32 = 0x0113;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_APP_SHOW: u32 = 0x8001;
const WM_APP_HIDE: u32 = 0x8002;
const WM_APP_UPDATE_STYLE: u32 = 0x8003;
const WM_APP_UPDATE_SIZE: u32 = 0x8004;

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

const HORIZ_W: i32 = 412;
const HORIZ_H: i32 = 104;
const VERT_W: i32 = 236;
const VERT_H: i32 = 182;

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

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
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
    fn RoundRect(
        hdc: isize,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        w: i32,
        h: i32,
    ) -> i32;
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

#[derive(serde::Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct HudStatus {
    pub open: bool,
    pub click_through: bool,
}

struct HudRuntime {
    dashboard: Arc<Dashboard>,
    hwnd: AtomicIsize,
    visible: AtomicBool,
    click_through: AtomicBool,
    vertical: AtomicBool,
    opacity_pct: AtomicU8,
}

static HUD_RT: OnceLock<Arc<HudRuntime>> = OnceLock::new();

pub fn init(dashboard: Arc<Dashboard>) {
    let _ = HUD_RT.get_or_init(|| {
        Arc::new(HudRuntime {
            dashboard,
            hwnd: AtomicIsize::new(0),
            visible: AtomicBool::new(false),
            click_through: AtomicBool::new(false),
            vertical: AtomicBool::new(false),
            opacity_pct: AtomicU8::new(92),
        })
    });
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
        unsafe {
            SetTimer(hwnd, TIMER_ID, 1000, ptr::null());
            let mut msg = Msg::default();
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            KillTimer(hwnd, TIMER_ID);
        }
        rt_bg.hwnd.store(0, Ordering::Release);
        rt_bg.visible.store(false, Ordering::Release);
    });
    rx.recv_timeout(std::time::Duration::from_secs(2))
        .unwrap_or(0)
}

fn create_hud_window(rt: &Arc<HudRuntime>) -> isize {
    let class_name = crate::native::wide("RustCoreWatchNativeHud");
    let title = crate::native::wide("RustCoreWatch Micro-HUD");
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
        let (w, h) = if rt.vertical.load(Ordering::Acquire) {
            (VERT_W, VERT_H)
        } else {
            (HORIZ_W, HORIZ_H)
        };
        let ex_style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(
            ex_style,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            24,
            24,
            w,
            h,
            0,
            0,
            hinst,
            ptr::null(),
        );
        if hwnd != 0 {
            apply_opacity_on_thread(hwnd, rt.opacity_pct.load(Ordering::Acquire));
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

fn header_button_rects(client_w: i32) -> [(Rect, u8); 4] {
    // Right-to-left: Close (0), Lock/Click-Through (1), Layout (2), Opacity (3)
    let btn_w = 20;
    let btn_h = 16;
    let top = 4;
    let gap = 4;
    let mut right = client_w - 6;
    let mut out = [(Rect::default(), 0u8); 4];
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
            unsafe {
                ShowWindow(hwnd as *mut c_void, SW_SHOWNOACTIVATE);
                SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOACTIVATE | 0x0001);
                InvalidateRect(hwnd, ptr::null(), 0);
            }
            0
        }
        WM_APP_HIDE => {
            rt.visible.store(false, Ordering::Release);
            rt.click_through.store(false, Ordering::Release);
            unsafe {
                let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                SetWindowLongW(hwnd, GWL_EXSTYLE, (ex & !WS_EX_TRANSPARENT) as i32);
                ShowWindow(hwnd as *mut c_void, SW_HIDE);
            }
            0
        }
        WM_APP_UPDATE_STYLE => {
            let ct = rt.click_through.load(Ordering::Acquire);
            let pct = rt.opacity_pct.load(Ordering::Acquire);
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
                apply_opacity_on_thread(hwnd, pct);
                InvalidateRect(hwnd, ptr::null(), 0);
            }
            0
        }
        WM_APP_UPDATE_SIZE => {
            let (w, h) = if rt.vertical.load(Ordering::Acquire) {
                (VERT_W, VERT_H)
            } else {
                (HORIZ_W, HORIZ_H)
            };
            unsafe {
                SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, w, h, SWP_NOMOVE | SWP_NOACTIVATE);
                InvalidateRect(hwnd, ptr::null(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = Rect::default();
            unsafe { GetClientRect(hwnd, &mut rc) };
            let on_btn = header_button_rects(rc.right)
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
        WM_LBUTTONUP => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = Rect::default();
            unsafe { GetClientRect(hwnd, &mut rc) };
            for (r, id) in header_button_rects(rc.right) {
                if pt_in_rect(r, x, y) {
                    match id {
                        0 => {
                            // Close -> hide cleanly
                            let _ = unsafe { PostMessageW(hwnd, WM_APP_HIDE, 0, 0) };
                        }
                        1 => {
                            // Click-through lock
                            rt.click_through.store(true, Ordering::Release);
                            let _ = unsafe { PostMessageW(hwnd, WM_APP_UPDATE_STYLE, 0, 0) };
                        }
                        2 => {
                            // Toggle layout
                            let next = !rt.vertical.load(Ordering::Acquire);
                            rt.vertical.store(next, Ordering::Release);
                            let _ = unsafe { PostMessageW(hwnd, WM_APP_UPDATE_SIZE, 0, 0) };
                        }
                        3 => {
                            // Cycle opacity 92 -> 76 -> 58 -> 100
                            let cur = rt.opacity_pct.load(Ordering::Acquire);
                            let next = match cur {
                                90..=95 => 76,
                                70..=89 => 58,
                                45..=69 => 100,
                                _ => 92,
                            };
                            rt.opacity_pct.store(next, Ordering::Release);
                            let _ = unsafe { PostMessageW(hwnd, WM_APP_UPDATE_STYLE, 0, 0) };
                        }
                        _ => {}
                    }
                    break;
                }
            }
            0
        }
        WM_LBUTTONDBLCLK => {
            let next = !rt.vertical.load(Ordering::Acquire);
            rt.vertical.store(next, Ordering::Release);
            let _ = unsafe { PostMessageW(hwnd, WM_APP_UPDATE_SIZE, 0, 0) };
            0
        }
        WM_PAINT => {
            paint_hud(hwnd, rt);
            0
        }
        WM_CLOSE => {
            unsafe { PostQuitMessage(0) };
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

fn read_hud_metrics(dashboard: &Dashboard) -> [(String, String, String, u32); 4] {
    let fast = dashboard
        .fast
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let sensors = dashboard.sensors.latest();

    let col_normal = rgb(248, 250, 252);
    let col_warn = rgb(246, 224, 94);
    let col_hot = rgb(252, 129, 129);

    // CPU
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
        (Some(t), Some(g)) => format!("{}°C · {g}", t.round() as i32),
        (Some(t), None) => format!("{}°C", t.round() as i32),
        (None, Some(g)) => g,
        (None, None) => "Live".to_owned(),
    };
    let cpu_col = match cpu_temp {
        Some(t) if t >= 85.0 => col_hot,
        Some(t) if t >= 72.0 => col_warn,
        _ => col_normal,
    };

    // GPU
    let gpu_load = sensors.as_ref().and_then(|s| s.gpu_load);
    let gpu_temp = sensors.as_ref().and_then(|s| s.gpu_temp);
    let gpu_pwr = sensors.as_ref().and_then(|s| s.gpu_power);
    let gpu_val = if let Some(l) = gpu_load {
        format!("{}%", l.round() as u32)
    } else if let Some(t) = gpu_temp {
        format!("{}°C", t.round() as i32)
    } else {
        "—".to_owned()
    };
    let gpu_sub = match (gpu_temp, gpu_pwr) {
        (Some(t), Some(w)) => format!("{}°C · {}W", t.round() as i32, w.round() as u32),
        (Some(t), None) => format!("{}°C", t.round() as i32),
        (None, Some(w)) => format!("{}W", w.round() as u32),
        (None, None) => "GPU".to_owned(),
    };
    let gpu_col = match gpu_temp {
        Some(t) if t >= 82.0 => col_hot,
        Some(t) if t >= 70.0 => col_warn,
        _ => col_normal,
    };

    // RAM
    let (ram_val, ram_sub, ram_col) = if let Some(ram) = fast.as_ref().and_then(|f| f.ram.as_ref())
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
        (format!("{pct}%"), format!("{used_g:.1}/{tot_g:.0}G"), col)
    } else {
        ("—".to_owned(), "RAM".to_owned(), col_normal)
    };

    // NET
    let (rx, tx) = fast
        .as_ref()
        .and_then(|f| f.traffic.as_ref())
        .map_or((0.0, 0.0), |t| t.rx_tx());
    let net_val = format!("↓ {}", format_rate(rx));
    let net_sub = format!("↑ {}", format_rate(tx));

    [
        ("CPU".into(), cpu_pct, cpu_sub, cpu_col),
        ("GPU".into(), gpu_val, gpu_sub, gpu_col),
        ("RAM".into(), ram_val, ram_sub, ram_col),
        ("NET".into(), net_val, net_sub, col_normal),
    ]
}

unsafe fn draw_text(hdc: isize, text: &str, mut rect: Rect, color: u32, font: isize, flags: u32) {
    let wide = crate::native::wide(text);
    unsafe {
        let old_font = SelectObject(hdc, font);
        SetTextColor(hdc, color);
        DrawTextW(hdc, wide.as_ptr(), (wide.len() as i32) - 1, &mut rect, flags);
        SelectObject(hdc, old_font);
    }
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

        // Background + outer accent border
        let bg_brush = CreateSolidBrush(rgb(13, 18, 28));
        let border_pen = CreatePen(PS_SOLID, 1, rgb(56, 139, 198));
        FillRect(mem_dc, &rc, bg_brush);
        let old_brush = SelectObject(mem_dc, bg_brush);
        let old_pen = SelectObject(mem_dc, border_pen);
        RoundRect(mem_dc, 0, 0, w, h, 8, 8);
        SelectObject(mem_dc, old_brush);
        SelectObject(mem_dc, old_pen);
        DeleteObject(border_pen as *mut c_void);
        DeleteObject(bg_brush as *mut c_void);

        let face_ui = crate::native::wide("Segoe UI");
        let face_mono = crate::native::wide("Consolas");
        let f_brand = CreateFontW(
            -11, 0, 0, 0, FW_BOLD, 0, 0, 0, 1, 0, 0, CLEARTYPE_QUALITY, 0, face_ui.as_ptr(),
        );
        let f_label = CreateFontW(
            -10, 0, 0, 0, FW_BOLD, 0, 0, 0, 1, 0, 0, CLEARTYPE_QUALITY, 0, face_ui.as_ptr(),
        );
        let f_val = CreateFontW(
            -15, 0, 0, 0, FW_BOLD, 0, 0, 0, 1, 0, 0, CLEARTYPE_QUALITY, 0, face_mono.as_ptr(),
        );
        let f_sub = CreateFontW(
            -11, 0, 0, 0, FW_NORMAL, 0, 0, 0, 1, 0, 0, CLEARTYPE_QUALITY, 0, face_mono.as_ptr(),
        );
        let f_btn = CreateFontW(
            -11, 0, 0, 0, FW_SEMIBOLD, 0, 0, 0, 1, 0, 0, CLEARTYPE_QUALITY, 0, face_ui.as_ptr(),
        );

        // Header brand
        let brand = if rt.click_through.load(Ordering::Acquire) {
            "RUSTCOREWATCH HUD [LOCKED]"
        } else {
            "RUSTCOREWATCH HUD"
        };
        draw_text(
            mem_dc,
            brand,
            Rect { left: 9, top: 4, right: w - 102, bottom: 22 },
            rgb(99, 179, 237),
            f_brand,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        // Header buttons
        let btn_brush = CreateSolidBrush(rgb(26, 36, 54));
        let btn_pen = CreatePen(PS_SOLID, 1, rgb(64, 84, 112));
        let labels = ["×", "L", "⊞", "◐"];
        for (br, id) in header_button_rects(w) {
            let ob = SelectObject(mem_dc, btn_brush);
            let op = SelectObject(mem_dc, btn_pen);
            RoundRect(mem_dc, br.left, br.top, br.right, br.bottom, 4, 4);
            SelectObject(mem_dc, ob);
            SelectObject(mem_dc, op);
            draw_text(
                mem_dc,
                labels[id as usize],
                br,
                rgb(203, 213, 225),
                f_btn,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
        DeleteObject(btn_pen as *mut c_void);
        DeleteObject(btn_brush as *mut c_void);

        // Metric tiles
        let metrics = read_hud_metrics(&rt.dashboard);
        let vertical = rt.vertical.load(Ordering::Acquire);
        let (cols, rows) = if vertical { (2, 2) } else { (4, 1) };
        let pad = 8;
        let gap = 6;
        let top_y = 26;
        let tile_w = (w - pad * 2 - gap * (cols - 1)) / cols;
        let tile_h = (h - top_y - pad - gap * (rows - 1)) / rows;

        let card_brush = CreateSolidBrush(rgb(20, 28, 42));
        let card_pen = CreatePen(PS_SOLID, 1, rgb(45, 58, 82));

        for (i, (k, val, sub, val_col)) in metrics.iter().enumerate() {
            let c = (i as i32) % cols;
            let r = (i as i32) / cols;
            let x = pad + c * (tile_w + gap);
            let y = top_y + r * (tile_h + gap);
            let ob = SelectObject(mem_dc, card_brush);
            let op = SelectObject(mem_dc, card_pen);
            RoundRect(mem_dc, x, y, x + tile_w, y + tile_h, 6, 6);
            SelectObject(mem_dc, ob);
            SelectObject(mem_dc, op);

            draw_text(
                mem_dc,
                k,
                Rect { left: x + 6, top: y + 4, right: x + tile_w - 6, bottom: y + 18 },
                rgb(148, 163, 184),
                f_label,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            draw_text(
                mem_dc,
                val,
                Rect { left: x + 6, top: y + 19, right: x + tile_w - 6, bottom: y + 42 },
                *val_col,
                f_val,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
            draw_text(
                mem_dc,
                sub,
                Rect { left: x + 6, top: y + 43, right: x + tile_w - 6, bottom: y + tile_h - 4 },
                rgb(125, 211, 252),
                f_sub,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }

        DeleteObject(card_pen as *mut c_void);
        DeleteObject(card_brush as *mut c_void);
        DeleteObject(f_brand as *mut c_void);
        DeleteObject(f_label as *mut c_void);
        DeleteObject(f_val as *mut c_void);
        DeleteObject(f_sub as *mut c_void);
        DeleteObject(f_btn as *mut c_void);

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
        };
    };
    HudStatus {
        open: rt.visible.load(Ordering::Acquire),
        click_through: rt.click_through.load(Ordering::Acquire),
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
        unsafe { PostMessageW(hwnd, WM_APP_SHOW, 0, 0) };
    } else {
        rt.visible.store(false, Ordering::Release);
        rt.click_through.store(false, Ordering::Release);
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
        unsafe { PostMessageW(hwnd, WM_APP_UPDATE_STYLE, 0, 0) };
    }
    Ok(status())
}

pub fn set_layout(vertical: bool) -> Result<HudStatus, String> {
    let rt = HUD_RT.get().ok_or("HUD runtime not initialized")?;
    rt.vertical.store(vertical, Ordering::Release);
    let hwnd = rt.hwnd.load(Ordering::Acquire);
    if hwnd != 0 {
        unsafe { PostMessageW(hwnd, WM_APP_UPDATE_SIZE, 0, 0) };
    }
    Ok(status())
}

pub fn set_opacity(percent: u8) -> Result<HudStatus, String> {
    let rt = HUD_RT.get().ok_or("HUD runtime not initialized")?;
    rt.opacity_pct.store(percent.clamp(45, 100), Ordering::Release);
    let hwnd = rt.hwnd.load(Ordering::Acquire);
    if hwnd != 0 {
        unsafe { PostMessageW(hwnd, WM_APP_UPDATE_STYLE, 0, 0) };
    }
    Ok(status())
}

pub fn shutdown() {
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
}
