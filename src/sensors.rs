use serde::{Deserialize, Serialize};
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};

#[repr(C)]
#[derive(Default)]
struct IoCounters {
    read_operation_count: u64,
    write_operation_count: u64,
    other_operation_count: u64,
    read_transfer_count: u64,
    write_transfer_count: u64,
    other_transfer_count: u64,
}

#[repr(C)]
#[derive(Default)]
struct JobObjectBasicLimitInformation {
    per_process_user_time_limit: i64,
    per_job_user_time_limit: i64,
    limit_flags: u32,
    minimum_working_set_size: usize,
    maximum_working_set_size: usize,
    active_process_limit: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[repr(C)]
#[derive(Default)]
struct JobObjectExtendedLimitInformation {
    basic_limit_information: JobObjectBasicLimitInformation,
    io_info: IoCounters,
    process_memory_limit: usize,
    job_memory_limit: usize,
    peak_process_memory_used: usize,
    peak_job_memory_used: usize,
}

const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(attributes: *const core::ffi::c_void, name: *const u16) -> HANDLE;
    fn SetInformationJobObject(
        job: HANDLE,
        info_class: u32,
        info: *const core::ffi::c_void,
        info_len: u32,
    ) -> i32;
    fn AssignProcessToJobObject(job: HANDLE, process: HANDLE) -> i32;
}

pub(crate) struct KillOnCloseJob(HANDLE);
unsafe impl Send for KillOnCloseJob {}

impl KillOnCloseJob {
    pub(crate) fn attach(child: &Child) -> Option<Self> {
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info = JobObjectExtendedLimitInformation::default();
            info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok_info = SetInformationJobObject(
                job,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                (&raw const info).cast(),
                std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
            );
            if ok_info == 0 {
                CloseHandle(job);
                return None;
            }
            let ok_assign = AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE);
            if ok_assign == 0 {
                CloseHandle(job);
                return None;
            }
            Some(Self(job))
        }
    }
}

impl Drop for KillOnCloseJob {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[derive(Clone, Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Readings {
    pub cpu_temp: Option<f64>,
    pub gpu_temp: Option<f64>,
    pub gpu_power: Option<f64>,
    #[serde(default)]
    pub gpu_load: Option<f64>,
    #[serde(default)]
    pub vram_used: Option<u64>,
    #[serde(default)]
    pub vram_total: Option<u64>,
    pub sensor: Option<String>,
    error: Option<String>,
}

// =========================================================================
// NATIVE NVIDIA NVML SENSOR ENGINE (nvml.dll — Standard User, <1ms, Zero Helper)
// =========================================================================
mod nvml {
    use std::ffi::{c_uint, c_void};
    use std::sync::OnceLock;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    #[repr(C)]
    #[derive(Default)]
    struct NvmlUtilization {
        gpu: c_uint,
        memory: c_uint,
    }

    #[repr(C)]
    #[derive(Default)]
    struct NvmlMemory {
        total: u64,
        free: u64,
        used: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct NvmlBar1Memory {
        bar1_total: u64,
        bar1_free: u64,
        bar1_used: u64,
    }

    type FnInitV2 = unsafe extern "C" fn() -> c_uint;
    type FnGetHandleByIndexV2 = unsafe extern "C" fn(c_uint, *mut *mut c_void) -> c_uint;
    type FnGetTemperature = unsafe extern "C" fn(*mut c_void, c_uint, *mut c_uint) -> c_uint;
    type FnGetPowerUsage = unsafe extern "C" fn(*mut c_void, *mut c_uint) -> c_uint;
    type FnGetUtilization = unsafe extern "C" fn(*mut c_void, *mut NvmlUtilization) -> c_uint;
    type FnGetMemoryInfo = unsafe extern "C" fn(*mut c_void, *mut NvmlMemory) -> c_uint;
    type FnGetFanSpeed = unsafe extern "C" fn(*mut c_void, *mut c_uint) -> c_uint;
    type FnGetFanSpeedV2 = unsafe extern "C" fn(*mut c_void, c_uint, *mut c_uint) -> c_uint;
    type FnSetFanSpeedV2 = unsafe extern "C" fn(*mut c_void, c_uint, c_uint) -> c_uint;
    type FnSetDefaultFanSpeedV2 = unsafe extern "C" fn(*mut c_void, c_uint) -> c_uint;
    type FnGetNumFans = unsafe extern "C" fn(*mut c_void, *mut c_uint) -> c_uint;
    type FnGetThrottleReasons = unsafe extern "C" fn(*mut c_void, *mut u64) -> c_uint;
    type FnGetName = unsafe extern "C" fn(*mut c_void, *mut i8, c_uint) -> c_uint;
    type FnGetUint = unsafe extern "C" fn(*mut c_void, *mut c_uint) -> c_uint;
    type FnGetBar1Memory = unsafe extern "C" fn(*mut c_void, *mut NvmlBar1Memory) -> c_uint;

    struct NvmlApi {
        get_handle: FnGetHandleByIndexV2,
        get_temp: FnGetTemperature,
        get_power: Option<FnGetPowerUsage>,
        get_util: Option<FnGetUtilization>,
        get_memory: Option<FnGetMemoryInfo>,
        get_fan: Option<FnGetFanSpeed>,
        get_fan_v2: Option<FnGetFanSpeedV2>,
        set_fan_v2: Option<FnSetFanSpeedV2>,
        set_default_fan_v2: Option<FnSetDefaultFanSpeedV2>,
        get_num_fans: Option<FnGetNumFans>,
        get_throttle: Option<FnGetThrottleReasons>,
        get_name: Option<FnGetName>,
        get_curr_pcie_gen: Option<FnGetUint>,
        get_max_pcie_gen: Option<FnGetUint>,
        get_curr_pcie_width: Option<FnGetUint>,
        get_max_pcie_width: Option<FnGetUint>,
        get_bar1_memory: Option<FnGetBar1Memory>,
    }

    unsafe impl Send for NvmlApi {}
    unsafe impl Sync for NvmlApi {}

    static NVML: OnceLock<Option<NvmlApi>> = OnceLock::new();

    unsafe fn sym<T>(module: *mut c_void, name: &[u8]) -> Option<T> {
        let ptr = unsafe { GetProcAddress(module, name.as_ptr()) }?;
        Some(unsafe { std::mem::transmute_copy(&ptr) })
    }

    fn api() -> Option<&'static NvmlApi> {
        use windows_sys::Win32::Foundation::FreeLibrary;
        NVML.get_or_init(|| unsafe {
            let mut candidates: Vec<String> = Vec::with_capacity(3);
            if let Ok(sysdir) = crate::network::system_directory() {
                candidates.push(sysdir.join("nvml.dll").to_string_lossy().into_owned());
            }
            candidates.push(r"C:\Windows\System32\nvml.dll".to_owned());
            candidates.push("nvml.dll".to_owned());

            let mut module = std::ptr::null_mut();
            for name in &candidates {
                let wide = crate::native::wide(name);
                module = LoadLibraryW(wide.as_ptr());
                if !module.is_null() {
                    break;
                }
            }
            if module.is_null() {
                return None;
            }
            let init: Option<FnInitV2> =
                sym(module, b"nvmlInit_v2\0").or_else(|| sym(module, b"nvmlInit\0"));
            let Some(init) = init else {
                FreeLibrary(module);
                return None;
            };
            if init() != 0 {
                FreeLibrary(module);
                return None;
            }
            let get_handle: Option<FnGetHandleByIndexV2> =
                sym(module, b"nvmlDeviceGetHandleByIndex_v2\0")
                    .or_else(|| sym(module, b"nvmlDeviceGetHandleByIndex\0"));
            let get_temp: Option<FnGetTemperature> = sym(module, b"nvmlDeviceGetTemperature\0");
            let (Some(get_handle), Some(get_temp)) = (get_handle, get_temp) else {
                FreeLibrary(module);
                return None;
            };
            let get_power: Option<FnGetPowerUsage> = sym(module, b"nvmlDeviceGetPowerUsage\0");
            let get_util: Option<FnGetUtilization> =
                sym(module, b"nvmlDeviceGetUtilizationRates\0");
            let get_memory: Option<FnGetMemoryInfo> = sym(module, b"nvmlDeviceGetMemoryInfo\0");
            let get_fan: Option<FnGetFanSpeed> = sym(module, b"nvmlDeviceGetFanSpeed\0");
            let get_fan_v2: Option<FnGetFanSpeedV2> = sym(module, b"nvmlDeviceGetFanSpeed_v2\0");
            let set_fan_v2: Option<FnSetFanSpeedV2> = sym(module, b"nvmlDeviceSetFanSpeed_v2\0");
            let set_default_fan_v2: Option<FnSetDefaultFanSpeedV2> =
                sym(module, b"nvmlDeviceSetDefaultFanSpeed_v2\0");
            let get_num_fans: Option<FnGetNumFans> = sym(module, b"nvmlDeviceGetNumFans\0");
            let get_throttle: Option<FnGetThrottleReasons> =
                sym(module, b"nvmlDeviceGetCurrentClocksThrottleReasons\0");
            let get_name: Option<FnGetName> = sym(module, b"nvmlDeviceGetName\0");
            let get_curr_pcie_gen: Option<FnGetUint> =
                sym(module, b"nvmlDeviceGetCurrPcieLinkGeneration\0");
            let get_max_pcie_gen: Option<FnGetUint> =
                sym(module, b"nvmlDeviceGetMaxPcieLinkGeneration\0");
            let get_curr_pcie_width: Option<FnGetUint> =
                sym(module, b"nvmlDeviceGetCurrPcieLinkWidth\0");
            let get_max_pcie_width: Option<FnGetUint> =
                sym(module, b"nvmlDeviceGetMaxPcieLinkWidth\0");
            let get_bar1_memory: Option<FnGetBar1Memory> =
                sym(module, b"nvmlDeviceGetBAR1MemoryInfo\0");
            Some(NvmlApi {
                get_handle,
                get_temp,
                get_power,
                get_util,
                get_memory,
                get_fan,
                get_fan_v2,
                set_fan_v2,
                set_default_fan_v2,
                get_num_fans,
                get_throttle,
                get_name,
                get_curr_pcie_gen,
                get_max_pcie_gen,
                get_curr_pcie_width,
                get_max_pcie_width,
                get_bar1_memory,
            })
        })
        .as_ref()
    }

    #[derive(Clone, Copy, Default)]
    pub struct GpuSample {
        pub temp_c: Option<f64>,
        pub power_w: Option<f64>,
        pub load_pct: Option<f64>,
        pub vram_used: Option<u64>,
        pub vram_total: Option<u64>,
    }

    pub fn available() -> bool {
        sample_gpu0().is_some()
    }

    pub fn sample_gpu0() -> Option<GpuSample> {
        let api = api()?;
        unsafe {
            let mut dev: *mut c_void = std::ptr::null_mut();
            if (api.get_handle)(0, &mut dev) != 0 || dev.is_null() {
                return None;
            }
            let mut temp_raw: c_uint = 0;
            let temp_c = ((api.get_temp)(dev, 0, &mut temp_raw) == 0
                && (10..=125).contains(&temp_raw))
            .then_some(f64::from(temp_raw));
            let power_w = api.get_power.and_then(|f| {
                let mut mw: c_uint = 0;
                (f(dev, &mut mw) == 0 && mw <= 1_000_000).then_some(f64::from(mw) / 1000.0)
            });
            let load_pct = api.get_util.and_then(|f| {
                let mut util = NvmlUtilization::default();
                (f(dev, &mut util) == 0 && util.gpu <= 100).then_some(f64::from(util.gpu))
            });
            let (vram_used, vram_total) = api
                .get_memory
                .and_then(|f| {
                    let mut mem = NvmlMemory::default();
                    (f(dev, &mut mem) == 0 && mem.total > 0)
                        .then_some((Some(mem.used), Some(mem.total)))
                })
                .unwrap_or((None, None));
            (temp_c.is_some() || power_w.is_some() || load_pct.is_some() || vram_used.is_some())
                .then_some(GpuSample {
                    temp_c,
                    power_w,
                    load_pct,
                    vram_used,
                    vram_total,
                })
        }
    }
    #[derive(Clone, Default)]
    pub struct GpuThermalDetails {
        pub name: String,
        pub temp_c: Option<f64>,
        pub power_w: Option<f64>,
        pub fan_percents: Vec<u32>,
        pub throttle_reason: Option<String>,
    }

    pub fn sample_gpu0_thermal() -> Option<GpuThermalDetails> {
        let api = api()?;
        unsafe {
            let mut dev: *mut c_void = std::ptr::null_mut();
            if (api.get_handle)(0, &mut dev) != 0 || dev.is_null() {
                return None;
            }
            let mut name_buf = [0i8; 96];
            let name = if let Some(get_name) = api.get_name
                && get_name(dev, name_buf.as_mut_ptr(), name_buf.len() as c_uint) == 0
            {
                let bytes: Vec<u8> = name_buf
                    .iter()
                    .take_while(|&&b| b != 0)
                    .map(|&b| b as u8)
                    .collect();
                String::from_utf8_lossy(&bytes).trim().to_owned()
            } else {
                "NVIDIA GPU".to_owned()
            };
            let mut temp_raw: c_uint = 0;
            let temp_c = ((api.get_temp)(dev, 0, &mut temp_raw) == 0
                && (10..=125).contains(&temp_raw))
            .then_some(f64::from(temp_raw));
            let power_w = api.get_power.and_then(|f| {
                let mut mw: c_uint = 0;
                (f(dev, &mut mw) == 0 && mw <= 1_000_000).then_some(f64::from(mw) / 1000.0)
            });
            let mut fan_percents = Vec::new();
            let fan_count = api
                .get_num_fans
                .and_then(|f| {
                    let mut n: c_uint = 0;
                    (f(dev, &mut n) == 0 && n > 0 && n <= 8).then_some(n)
                })
                .unwrap_or(0);
            if fan_count > 0
                && let Some(get_v2) = api.get_fan_v2
            {
                for idx in 0..fan_count {
                    let mut pct: c_uint = 0;
                    if get_v2(dev, idx, &mut pct) == 0 && pct <= 100 {
                        fan_percents.push(pct);
                    }
                }
            }
            if fan_percents.is_empty()
                && let Some(get_fan) = api.get_fan
            {
                let mut pct: c_uint = 0;
                if get_fan(dev, &mut pct) == 0 && pct <= 100 {
                    fan_percents.push(pct);
                }
            }
            let throttle_reason = api.get_throttle.and_then(|f| {
                let mut mask: u64 = 0;
                if f(dev, &mut mask) != 0 {
                    return None;
                }
                let mut reasons = Vec::new();
                if mask & 0x0000_0000_0000_0020 != 0 {
                    reasons.push("SW Thermal Slowdown");
                }
                if mask & 0x0000_0000_0000_0040 != 0 {
                    reasons.push("HW Thermal Slowdown");
                }
                if mask & 0x0000_0000_0000_0008 != 0 {
                    reasons.push("HW Power Brake");
                }
                (!reasons.is_empty()).then(|| reasons.join(" · "))
            });
            Some(GpuThermalDetails {
                name,
                temp_c,
                power_w,
                fan_percents,
                throttle_reason,
            })
        }
    }
    pub fn set_gpu0_fan(fan_idx: u32, percent: u32) -> Result<(), String> {
        let safe_pct = percent.clamp(30, 100);
        let api = api().ok_or("NVML not available")?;
        let set_fn = api
            .set_fan_v2
            .ok_or("NVML driver does not export nvmlDeviceSetFanSpeed_v2")?;
        unsafe {
            let mut dev: *mut c_void = std::ptr::null_mut();
            if (api.get_handle)(0, &mut dev) != 0 || dev.is_null() {
                return Err("Could not acquire NVIDIA GPU handle".into());
            }
            let rc = set_fn(dev, fan_idx, safe_pct);
            if rc == 0 {
                Ok(())
            } else {
                Err(format!("NVML rejected fan speed command (code {rc})"))
            }
        }
    }

    pub fn reset_gpu0_fan(fan_idx: u32) -> Result<(), String> {
        let api = api().ok_or("NVML not available")?;
        let reset_fn = api
            .set_default_fan_v2
            .ok_or("NVML driver does not export nvmlDeviceSetDefaultFanSpeed_v2")?;
        unsafe {
            let mut dev: *mut c_void = std::ptr::null_mut();
            if (api.get_handle)(0, &mut dev) != 0 || dev.is_null() {
                return Err("Could not acquire NVIDIA GPU handle".into());
            }
            let rc = reset_fn(dev, fan_idx);
            if rc == 0 {
                Ok(())
            } else {
                Err(format!(
                    "NVML could not restore Auto fan policy (code {rc})"
                ))
            }
        }
    }

    pub fn can_control_fans() -> bool {
        api().is_some_and(|a| a.set_fan_v2.is_some())
    }

    #[derive(Debug, Clone, Default, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GpuPcieInfo {
        pub gpu_name: Option<String>,
        pub curr_gen: Option<u32>,
        pub max_gen: Option<u32>,
        pub curr_width: Option<u32>,
        pub max_width: Option<u32>,
        pub vram_total_bytes: Option<u64>,
        pub bar1_total_bytes: Option<u64>,
    }

    pub fn sample_gpu0_pcie_info() -> Option<GpuPcieInfo> {
        let api = api()?;
        unsafe {
            let mut dev: *mut c_void = std::ptr::null_mut();
            if (api.get_handle)(0, &mut dev) != 0 || dev.is_null() {
                return None;
            }
            let gpu_name = api.get_name.and_then(|get_name| {
                let mut name_buf = [0i8; 96];
                if get_name(dev, name_buf.as_mut_ptr(), name_buf.len() as c_uint) == 0 {
                    let bytes: Vec<u8> = name_buf
                        .iter()
                        .take_while(|&&b| b != 0)
                        .map(|&b| b as u8)
                        .collect();
                    let s = String::from_utf8_lossy(&bytes).trim().to_owned();
                    (!s.is_empty()).then_some(s)
                } else {
                    None
                }
            });
            let read_u32 = |func: Option<FnGetUint>| -> Option<u32> {
                func.and_then(|f| {
                    let mut val: c_uint = 0;
                    (f(dev, &mut val) == 0 && val > 0).then_some(val)
                })
            };
            let curr_gen = read_u32(api.get_curr_pcie_gen);
            let max_gen = read_u32(api.get_max_pcie_gen);
            let curr_width = read_u32(api.get_curr_pcie_width);
            let max_width = read_u32(api.get_max_pcie_width);
            let vram_total_bytes = api.get_memory.and_then(|f| {
                let mut mem = NvmlMemory::default();
                (f(dev, &mut mem) == 0 && mem.total > 0).then_some(mem.total)
            });
            let bar1_total_bytes = api.get_bar1_memory.and_then(|f| {
                let mut bar1 = NvmlBar1Memory::default();
                (f(dev, &mut bar1) == 0 && bar1.bar1_total > 0).then_some(bar1.bar1_total)
            });
            Some(GpuPcieInfo {
                gpu_name,
                curr_gen,
                max_gen,
                curr_width,
                max_width,
                vram_total_bytes,
                bar1_total_bytes,
            })
        }
    }
}

pub use nvml::{GpuPcieInfo, GpuThermalDetails};

pub fn nvml_gpu_pcie_info() -> Option<GpuPcieInfo> {
    nvml::sample_gpu0_pcie_info()
}

pub fn nvml_gpu_thermal() -> Option<GpuThermalDetails> {
    nvml::sample_gpu0_thermal()
}

pub fn nvml_available() -> bool {
    nvml::available()
}

pub fn nvml_can_control_fans() -> bool {
    nvml::can_control_fans()
}

pub fn nvml_set_gpu_fan(fan_idx: u32, percent: u32) -> Result<(), String> {
    nvml::set_gpu0_fan(fan_idx, percent)
}

pub fn nvml_reset_gpu_fan(fan_idx: u32) -> Result<(), String> {
    nvml::reset_gpu0_fan(fan_idx)
}

pub fn nvml_reset_all_gpu_fans() {
    for idx in 0..4u32 {
        let _ = nvml::reset_gpu0_fan(idx);
    }
}

fn merge_native_sensors(mut readings: Option<Readings>) -> Option<Readings> {
    if let Ok(Some(cpu)) = crate::hw_sensors::read_native_cpu() {
        let target = readings.get_or_insert_with(Readings::default);
        if target.cpu_temp.is_none() {
            target.cpu_temp = cpu.package_temp_c;
        }
        if target.sensor.is_none() && !cpu.sensor_label.is_empty() {
            target.sensor = Some(cpu.sensor_label);
        }
    }
    if let Some(gpu) = nvml::sample_gpu0() {
        let target = readings.get_or_insert_with(Readings::default);
        if target.gpu_temp.is_none() {
            target.gpu_temp = gpu.temp_c;
        }
        if target.gpu_power.is_none() {
            target.gpu_power = gpu.power_w;
        }
        if target.gpu_load.is_none() {
            target.gpu_load = gpu.load_pct;
        }
        if target.vram_used.is_none() {
            target.vram_used = gpu.vram_used;
        }
        if target.vram_total.is_none() {
            target.vram_total = gpu.vram_total;
        }
    }
    readings
}

/// Fast one-shot sensor reading for CLI `--snapshot` (Pure-Rust PawnIO CPU + NVML first, optional helper fallback).
pub fn instant_readings() -> Option<Readings> {
    let native = merge_native_sensors(None);
    if native
        .as_ref()
        .is_some_and(|r| r.cpu_temp.is_some() || !crate::native::elevated())
        && (native.as_ref().is_some_and(|r| r.gpu_temp.is_some()) || !nvml_available())
    {
        return native;
    }
    let helper =
        helper_path().and_then(|path| Session::open(&path).and_then(|s| s.read(None)).ok());
    merge_native_sensors(helper)
}

#[derive(Default)]
struct SensorState {
    latest: Mutex<Option<(Instant, Readings)>>,
    error: Mutex<Option<String>>,
    worker: Mutex<Option<thread::JoinHandle<()>>>,
    wake_lock: Mutex<()>,
    wake: Condvar,
    paused: AtomicBool,
    stopping: AtomicBool,
}

#[derive(Clone, Default)]
pub struct SensorBridge(Arc<SensorState>);

impl SensorBridge {
    pub fn start(&self) {
        let mut slot = self.0.worker.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some() || self.0.stopping.load(Ordering::Acquire) || helper_path().is_none() {
            return;
        }
        let readings = self.clone();
        *slot = Some(thread::spawn(move || {
            // Probing a native driver can block, so keep it off the window thread.
            let pure_rust_cpu_ok = !crate::native::elevated()
                || crate::hw_sensors::read_native_cpu()
                    .ok()
                    .flatten()
                    .is_some();
            if pure_rust_cpu_ok && nvml_available() {
                return;
            }
            while !readings.0.stopping.load(Ordering::Acquire) {
                if readings.0.paused.load(Ordering::Acquire) {
                    readings.wait_while_paused();
                    continue;
                }
                if let Some(executable) = helper_path() {
                    if let Err(error) = readings.sample(&executable) {
                        if readings.0.stopping.load(Ordering::Acquire) {
                            break;
                        }
                        eprintln!("CoreWatch sensor bridge: {error}");
                        *readings.0.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(error);
                    }
                    if !readings.0.paused.load(Ordering::Acquire) {
                        *readings.0.latest.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    }
                }
                if readings.0.paused.load(Ordering::Acquire) {
                    readings.wait_while_paused();
                } else {
                    readings.wait(Duration::from_secs(10));
                }
            }
        }));
    }

    pub fn latest(&self) -> Option<Readings> {
        let from_helper = self
            .0
            .latest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .filter(|(time, _)| time.elapsed() <= Duration::from_secs(16))
            .map(|(_, readings)| readings.clone());
        merge_native_sensors(from_helper)
    }

    pub fn pause(&self, paused: bool) {
        let _guard = self.0.wake_lock.lock().unwrap_or_else(|e| e.into_inner());
        if self.0.paused.swap(paused, Ordering::AcqRel) != paused {
            self.0.wake.notify_all();
        }
    }

    pub fn stop(&self) {
        {
            let _guard = self.0.wake_lock.lock().unwrap_or_else(|e| e.into_inner());
            self.0.stopping.store(true, Ordering::Release);
            self.0.wake.notify_all();
        }
        let handle = self
            .0
            .worker
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }

    fn wait(&self, duration: Duration) {
        let until = Instant::now() + duration;
        let mut guard = self.0.wake_lock.lock().unwrap_or_else(|e| e.into_inner());
        while !self.0.stopping.load(Ordering::Acquire) && !self.0.paused.load(Ordering::Acquire) {
            let remaining = until.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            let (next, _) = self
                .0
                .wake
                .wait_timeout(guard, remaining)
                .unwrap_or_else(|e| e.into_inner());
            guard = next;
        }
    }

    fn wait_while_paused(&self) {
        let mut guard = self.0.wake_lock.lock().unwrap_or_else(|e| e.into_inner());
        while self.0.paused.load(Ordering::Acquire) && !self.0.stopping.load(Ordering::Acquire) {
            guard = self.0.wake.wait(guard).unwrap_or_else(|e| e.into_inner());
        }
    }

    fn sample(&self, executable: &Path) -> Result<(), String> {
        let mut session = Session::open(executable)?;
        while !self.0.stopping.load(Ordering::Acquire) && !self.0.paused.load(Ordering::Acquire) {
            let readings = session.read(Some(&self.0.stopping))?;
            *self.0.latest.lock().unwrap_or_else(|e| e.into_inner()) =
                Some((Instant::now(), readings));
            *self.0.error.lock().unwrap_or_else(|e| e.into_inner()) = None;
            self.wait(Duration::from_secs(5));
            if self.0.stopping.load(Ordering::Acquire) || self.0.paused.load(Ordering::Acquire) {
                break;
            }
            session.request()?;
        }
        // Dropping `session` here cleanly exits CoreWatchSensorHelper.exe when paused/minimized,
        // freeing ~45-50 MB RAM immediately until resumed.
        Ok(())
    }
}

struct Session {
    child: Child,
    input: ChildStdin,
    output: mpsc::Receiver<Result<String, String>>,
    _job: Option<KillOnCloseJob>,
}

impl Session {
    fn open(executable: &Path) -> Result<Self, String> {
        let mut child = Command::new(executable)
            .current_dir(executable.parent().ok_or("Sensor directory missing.")?)
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| error.to_string())?;
        let job = KillOnCloseJob::attach(&child);
        let input = child.stdin.take().ok_or("Missing sensor helper stdin.")?;
        let mut output =
            BufReader::new(child.stdout.take().ok_or("Missing sensor helper stdout.")?);
        let (send, receive) = mpsc::sync_channel(1);
        thread::spawn(move || {
            let mut buf = Vec::with_capacity(512);
            loop {
                buf.clear();
                match output.read_until(b'\n', &mut buf) {
                    Ok(0) => break,
                    Ok(_) => {
                        let line = String::from_utf8_lossy(&buf).into_owned();
                        if send.send(Ok(line)).is_err() {
                            break;
                        }
                    }
                    Err(error) => {
                        let _ = send.send(Err(error.to_string()));
                        break;
                    }
                }
            }
        });
        Ok(Self {
            child,
            input,
            output: receive,
            _job: job,
        })
    }

    fn request(&mut self) -> Result<(), String> {
        self.input
            .write_all(b"\n")
            .and_then(|()| self.input.flush())
            .map_err(|error| error.to_string())
    }

    fn read(&self, stopping: Option<&AtomicBool>) -> Result<Readings, String> {
        let deadline = Instant::now() + Duration::from_secs(15);
        let line = loop {
            if stopping.is_some_and(|flag| flag.load(Ordering::Acquire)) {
                return Err("Sensor helper stopping.".to_owned());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err("Sensor helper timed out.".to_owned());
            }
            match self
                .output
                .recv_timeout(remaining.min(Duration::from_millis(200)))
            {
                Ok(res) => break res?,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("Sensor helper exited.".to_owned());
                }
            }
        };
        let reading: Readings = serde_json::from_str(&line).map_err(|error| error.to_string())?;
        if let Some(error) = reading.error {
            return Err(error);
        }
        Ok(reading)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.input.write_all(b"EXIT\n");
        let _ = self.input.flush();
        for _ in 0..5 {
            if self.child.try_wait().ok().flatten().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(40));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Serialize)]
pub struct SensorStatus {
    pub helper_available: bool,
    pub elevated: bool,
    pub pawn_io: &'static str,
    pub reading: Option<Readings>,
    pub error: Option<String>,
}

pub fn status(bridge: Option<&SensorBridge>) -> SensorStatus {
    let helper = helper_path();
    let (reading, error) = match (bridge, &helper) {
        (Some(bridge), _) => (
            bridge.latest(),
            bridge
                .0
                .error
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
        ),
        (None, Some(path)) => match Session::open(path).and_then(|session| session.read(None)) {
            Ok(reading) => (merge_native_sensors(Some(reading)), None),
            Err(error) => (merge_native_sensors(None), Some(error)),
        },
        _ => (merge_native_sensors(None), None),
    };
    SensorStatus {
        helper_available: helper.is_some() || crate::hw_sensors::pawnio_dll_installed(),
        elevated: crate::native::elevated(),
        pawn_io: pawn_io_status(),
        reading,
        error,
    }
}

fn pawn_io_status() -> &'static str {
    use std::ptr;
    use windows_sys::Win32::{
        Foundation::{ERROR_SERVICE_DOES_NOT_EXIST, GetLastError},
        System::Services::{
            CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
            SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_STATUS,
            SERVICE_STOPPED,
        },
    };
    let name = crate::native::wide("PawnIO");
    unsafe {
        let manager = OpenSCManagerW(ptr::null(), ptr::null(), SC_MANAGER_CONNECT);
        if manager.is_null() {
            return "Unknown";
        }
        let service = OpenServiceW(manager, name.as_ptr(), SERVICE_QUERY_STATUS);
        let missing = service.is_null() && GetLastError() == ERROR_SERVICE_DOES_NOT_EXIST;
        CloseServiceHandle(manager);
        if service.is_null() {
            return if missing { "Not installed" } else { "Unknown" };
        }
        let mut status = SERVICE_STATUS::default();
        let success = QueryServiceStatus(service, &mut status) != 0;
        CloseServiceHandle(service);
        match (success, status.dwCurrentState) {
            (true, SERVICE_RUNNING) => "Running",
            (true, SERVICE_STOPPED) => "Stopped",
            (true, _) => "Transitioning",
            _ => "Unknown",
        }
    }
}

fn helper_present(path: &Path) -> bool {
    path.is_file() && path.with_file_name("LibreHardwareMonitorLib.dll").is_file()
}

fn helper_path_from_dir(root: &Path) -> Option<PathBuf> {
    let filename = "CoreWatchSensorHelper.exe";
    #[cfg_attr(not(any(debug_assertions, test)), allow(unused_mut))]
    let mut candidates = vec![root.join("sensors").join(filename), root.join(filename)];
    #[cfg(any(debug_assertions, test))]
    {
        candidates.push(root.join("bin").join("sensors").join(filename));
        if let Some(parent) = root.parent() {
            candidates.push(parent.join("bin").join("sensors").join(filename));
            if let Some(grand) = parent.parent() {
                candidates.push(grand.join("bin").join("sensors").join(filename));
                candidates.push(grand.join("legacy-powershell").join("bin").join(filename));
            }
        }
    }
    candidates.into_iter().find(|path| helper_present(path))
}

pub fn pawn_io_state() -> &'static str {
    pawn_io_status()
}

pub fn helper_executable() -> Option<PathBuf> {
    helper_path()
}

fn helper_path() -> Option<PathBuf> {
    if let Ok(executable) = std::env::current_exe()
        && let Some(root) = executable.parent()
        && let Some(found) = helper_path_from_dir(root)
    {
        return Some(found);
    }
    #[cfg(any(debug_assertions, test))]
    {
        let filename = "CoreWatchSensorHelper.exe";
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        for candidate in [
            manifest.join("bin").join("sensors").join(filename),
            manifest
                .join("legacy-powershell")
                .join("bin")
                .join(filename),
        ] {
            if helper_present(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_discovery_finds_staged_sensor_helper() {
        let dir = tempfile::tempdir().unwrap();
        assert!(helper_path_from_dir(dir.path()).is_none());
        let sensors = dir.path().join("sensors");
        std::fs::create_dir_all(&sensors).unwrap();
        std::fs::write(sensors.join("CoreWatchSensorHelper.exe"), b"stub").unwrap();
        assert!(helper_path_from_dir(dir.path()).is_none());
        std::fs::write(sensors.join("LibreHardwareMonitorLib.dll"), b"stub").unwrap();
        let found = helper_path_from_dir(dir.path()).expect("find staged helper");
        assert_eq!(found, sensors.join("CoreWatchSensorHelper.exe"));
    }
}
