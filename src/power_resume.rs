use std::{
    ffi::c_void,
    ptr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicIsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA,
        GetMessageW, GetWindowLongPtrW, MSG, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND,
        PostMessageW, PostQuitMessage, RegisterClassW, SetWindowLongPtrW, TranslateMessage,
        WM_CLOSE, WM_DESTROY, WM_POWERBROADCAST, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_OVERLAPPED,
    },
};

struct WatcherInner {
    on_resume: Arc<dyn Fn() + Send + Sync>,
    last_resume: Mutex<Option<Instant>>,
    stop: AtomicBool,
}

impl WatcherInner {
    fn maybe_trigger(self: &Arc<Self>) {
        if self.stop.load(Ordering::Acquire) {
            return;
        }
        {
            let mut guard = self.last_resume.lock().unwrap_or_else(|e| e.into_inner());
            if guard.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
                return;
            }
            *guard = Some(Instant::now());
        }
        let cb = self.on_resume.clone();
        let flag = self.clone();
        let _ = thread::Builder::new()
            .name("corewatch-wake-recover".into())
            .spawn(move || {
                if !flag.stop.load(Ordering::Acquire) {
                    cb();
                }
            });
    }
}

pub struct PowerResumeWatcher {
    inner: Arc<WatcherInner>,
    hwnd: Arc<AtomicIsize>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl PowerResumeWatcher {
    pub fn start(on_resume: Arc<dyn Fn() + Send + Sync>) -> Self {
        let inner = Arc::new(WatcherInner {
            on_resume,
            last_resume: Mutex::new(None),
            stop: AtomicBool::new(false),
        });
        let hwnd_slot = Arc::new(AtomicIsize::new(0));
        let inner_bg = inner.clone();
        let hwnd_bg = hwnd_slot.clone();

        let handle = thread::Builder::new()
            .name("corewatch-power-resume".into())
            .spawn(move || unsafe {
                run_message_loop(inner_bg, hwnd_bg);
            })
            .ok();

        Self {
            inner,
            hwnd: hwnd_slot,
            thread: Mutex::new(handle),
        }
    }

    pub fn stop(&self) {
        self.inner.stop.store(true, Ordering::Release);
        let raw_hwnd = self.hwnd.swap(0, Ordering::AcqRel);
        if raw_hwnd != 0 {
            unsafe {
                let _ = PostMessageW(raw_hwnd as HWND, WM_CLOSE, 0, 0);
            }
        }
        if let Some(handle) = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = handle.join();
        }
    }
}

impl Drop for PowerResumeWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_POWERBROADCAST => {
            if wparam == PBT_APMRESUMEAUTOMATIC as usize || wparam == PBT_APMRESUMESUSPEND as usize
            {
                let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const WatcherInner;
                if !ptr.is_null() {
                    let inner = unsafe {
                        Arc::increment_strong_count(ptr);
                        Arc::from_raw(ptr)
                    };
                    inner.maybe_trigger();
                }
            }
            1
        }
        WM_CLOSE => {
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_DESTROY => {
            let ptr = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) } as *const WatcherInner;
            if !ptr.is_null() {
                unsafe { drop(Arc::from_raw(ptr)) };
            }
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe fn run_message_loop(inner: Arc<WatcherInner>, hwnd_slot: Arc<AtomicIsize>) {
    let class_name: Vec<u16> = "CoreWatchPowerResumeHidden\0".encode_utf16().collect();
    let hinstance = unsafe { GetModuleHandleW(ptr::null()) };

    let wc = WNDCLASSW {
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinstance,
        lpszClassName: class_name.as_ptr(),
        ..Default::default()
    };
    let _ = unsafe { RegisterClassW(&wc) };

    // Must be a hidden top-level WS_OVERLAPPED window (NOT HWND_MESSAGE) so Windows delivers WM_POWERBROADCAST.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class_name.as_ptr(),
            class_name.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            hinstance,
            ptr::null_mut::<c_void>(),
        )
    };
    if hwnd.is_null() {
        return;
    }

    let raw = Arc::into_raw(inner);
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize) };
    hwnd_slot.store(hwnd as isize, Ordering::Release);

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
