//! Zero-.NET Pure-Rust Hardware Sensor & SuperIO Engine (RustCoreWatch v2.0)
//!
//! Directly reads:
//! - AMD Ryzen 1000–9000 (Family 17h/19h/1Ah) CPU Tctl/Tdie, CCD temps & RAPL Package Power via PawnIO `AMDFamily17.bin`
//! - Intel Core 2nd–15th Gen CPU Package Temp & RAPL Package Power via PawnIO `IntelMSR.bin`
//! - Motherboard SuperIO chips (ITE IT86xx/IT87xx & Nuvoton NCT677x/NCT679x) temps, fan RPMs, PWM %
//!   **and full software PWM fan control + BIOS Auto restore** via PawnIO `LpcIO.bin`
//! - Native Win32 NVMe & SATA drive temperatures + real firmware Warning/Critical thresholds via
//!   `IOCTL_STORAGE_QUERY_PROPERTY` (`StorageDeviceTemperatureProperty`) — zero WMI, zero .NET!

use crate::thermal_providers::{ProviderFrame, ProviderPower, ProviderTemp};
use std::{
    collections::HashMap,
    ffi::OsStr,
    os::windows::ffi::OsStrExt,
    path::PathBuf,
    ptr,
    sync::{Mutex, OnceLock},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FreeLibrary, HANDLE, HMODULE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    },
    System::LibraryLoader::{GetProcAddress, LoadLibraryW},
};

/// Loads a signed LGPL-2.1 PawnIO kernel module from disk (`pawnio/<name>` beside the executable
/// or `assets/pawnio/<name>` in development) instead of embedding binary ELF blobs inside the `.exe`.
pub fn load_pawnio_blob(filename: &str) -> Result<Vec<u8>, String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("pawnio").join(filename));
        candidates.push(dir.join("assets").join("pawnio").join(filename));
        if let Some(parent2) = dir.parent().and_then(|p| p.parent()) {
            candidates.push(parent2.join("assets").join("pawnio").join(filename));
        }
    }
    candidates.push(PathBuf::from("pawnio").join(filename));
    candidates.push(PathBuf::from("assets").join("pawnio").join(filename));

    for path in candidates {
        if path.is_file() {
            return std::fs::read(&path)
                .map_err(|e| format!("Failed reading PawnIO module {}: {e}", path.display()));
        }
    }
    Err(format!("PawnIO module '{filename}' not found in pawnio/ directory"))
}

type FnPawnioOpen = unsafe extern "system" fn(*mut HANDLE) -> i32;
type FnPawnioLoad = unsafe extern "system" fn(HANDLE, *const u8, usize) -> i32;
type FnPawnioExecute = unsafe extern "system" fn(
    HANDLE,
    *const i8,
    *const u64,
    usize,
    *mut u64,
    usize,
    *mut usize,
) -> i32;
type FnPawnioClose = unsafe extern "system" fn(HANDLE) -> i32;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateMutexW(
        attributes: *const core::ffi::c_void,
        initial_owner: i32,
        name: *const u16,
    ) -> HANDLE;
    fn WaitForSingleObject(handle: HANDLE, milliseconds: u32) -> u32;
    fn ReleaseMutex(handle: HANDLE) -> i32;
    fn DeviceIoControl(
        device: HANDLE,
        io_control_code: u32,
        in_buffer: *const core::ffi::c_void,
        in_buffer_size: u32,
        out_buffer: *mut core::ffi::c_void,
        out_buffer_size: u32,
        bytes_returned: *mut u32,
        overlapped: *mut core::ffi::c_void,
    ) -> i32;
}

// =========================================================================
// SHARED PAWNIO MODULE EXECUTOR & ISA BUS LOCK
// =========================================================================

struct IsaBusLock(HANDLE);

impl IsaBusLock {
    fn acquire() -> Option<Self> {
        let name = crate::native::wide(r"Global\Access_ISABus");
        unsafe {
            let h = CreateMutexW(ptr::null(), 0, name.as_ptr());
            if h.is_null() {
                return None;
            }
            let wait = WaitForSingleObject(h, 250);
            if wait == 0 || wait == 0x0000_0080 {
                Some(Self(h))
            } else {
                CloseHandle(h);
                None
            }
        }
    }
}

impl Drop for IsaBusLock {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                ReleaseMutex(self.0);
                CloseHandle(self.0);
            }
        }
    }
}

/// Official inter-process PCI config space mutex (`Global\Access_PCI`) shared with
/// HWiNFO64, LibreHardwareMonitor, CPU-Z, and FanControl to prevent Ring-0 0xCF8/0xCFC collisions.
struct PciBusLock(HANDLE);

impl PciBusLock {
    fn acquire() -> Option<Self> {
        let name = crate::native::wide(r"Global\Access_PCI");
        unsafe {
            let h = CreateMutexW(ptr::null(), 0, name.as_ptr());
            if h.is_null() {
                return None;
            }
            let wait = WaitForSingleObject(h, 150);
            if wait == 0 || wait == 0x0000_0080 {
                Some(Self(h))
            } else {
                CloseHandle(h);
                None
            }
        }
    }
}

impl Drop for PciBusLock {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                ReleaseMutex(self.0);
                CloseHandle(self.0);
            }
        }
    }
}

struct PawnIoApi {
    _module: HMODULE,
    open: FnPawnioOpen,
    load: FnPawnioLoad,
    execute: FnPawnioExecute,
    close: FnPawnioClose,
}

unsafe impl Send for PawnIoApi {}
unsafe impl Sync for PawnIoApi {}

static PAWNIO_API: OnceLock<Option<PawnIoApi>> = OnceLock::new();

fn pawnio_api() -> Option<&'static PawnIoApi> {
    PAWNIO_API
        .get_or_init(|| {
            let mut candidates = vec![PathBuf::from(r"C:\Program Files\PawnIO\PawnIOLib.dll")];
            if let Ok(pf) = std::env::var("ProgramFiles") {
                let p = PathBuf::from(pf).join(r"PawnIO\PawnIOLib.dll");
                if !candidates.contains(&p) {
                    candidates.push(p);
                }
            }
            let dll = candidates.into_iter().find(|p| p.is_file())?;
            let wide: Vec<u16> = OsStr::new(&dll).encode_wide().chain([0]).collect();
            unsafe {
                let module = LoadLibraryW(wide.as_ptr());
                if module.is_null() {
                    return None;
                }
                let get = |sym: &[u8]| GetProcAddress(module, sym.as_ptr());
                let (Some(p_open), Some(p_load), Some(p_exec), Some(p_close)) = (
                    get(b"pawnio_open\0"),
                    get(b"pawnio_load\0"),
                    get(b"pawnio_execute\0"),
                    get(b"pawnio_close\0"),
                ) else {
                    FreeLibrary(module);
                    return None;
                };
                type RawProc = unsafe extern "system" fn() -> isize;
                Some(PawnIoApi {
                    _module: module,
                    open: std::mem::transmute::<RawProc, FnPawnioOpen>(p_open),
                    load: std::mem::transmute::<RawProc, FnPawnioLoad>(p_load),
                    execute: std::mem::transmute::<RawProc, FnPawnioExecute>(p_exec),
                    close: std::mem::transmute::<RawProc, FnPawnioClose>(p_close),
                })
            }
        })
        .as_ref()
}

pub fn pawnio_dll_installed() -> bool {
    pawnio_api().is_some()
}

struct PawnModule {
    handle: HANDLE,
    api: &'static PawnIoApi,
}

unsafe impl Send for PawnModule {}

impl PawnModule {
    fn open(blob: &[u8]) -> Result<Self, String> {
        let api = pawnio_api().ok_or("PawnIOLib.dll not installed")?;
        let mut handle: HANDLE = ptr::null_mut();
        let hr = unsafe { (api.open)(&mut handle) };
        if hr < 0 || handle.is_null() {
            return Err(format!("pawnio_open failed (0x{:08X})", hr as u32));
        }
        let hr_load = unsafe { (api.load)(handle, blob.as_ptr(), blob.len()) };
        if hr_load < 0 {
            unsafe { (api.close)(handle) };
            return Err(format!("pawnio_load failed (0x{:08X})", hr_load as u32));
        }
        Ok(Self { handle, api })
    }

    fn exec(&self, name: &[u8], input: &[u64], output: &mut [u64]) -> Result<usize, String> {
        let mut written = 0usize;
        let mut dummy_in = [0u64; 1];
        let mut dummy_out = [0u64; 1];
        let hr = unsafe {
            (self.api.execute)(
                self.handle,
                name.as_ptr().cast(),
                if input.is_empty() {
                    dummy_in.as_mut_ptr()
                } else {
                    input.as_ptr()
                },
                input.len(),
                if output.is_empty() {
                    dummy_out.as_mut_ptr()
                } else {
                    output.as_mut_ptr()
                },
                output.len(),
                &mut written,
            )
        };
        if hr < 0 {
            return Err(format!("PawnIO call failed (0x{:08X})", hr as u32));
        }
        Ok(written)
    }
}

impl Drop for PawnModule {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { (self.api.close)(self.handle) };
        }
    }
}

// =========================================================================
// 1. PURE-RUST CPU TELEMETRY (AMD RYZEN SMN/RAPL & INTEL MSR/RAPL)
// =========================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CpuVendor {
    Amd,
    Intel,
    Other,
}

#[derive(Debug, Clone)]
struct CpuIdentity {
    vendor: CpuVendor,
    family: u32,
    model: u32,
    brand: String,
}

fn detect_cpu_identity() -> CpuIdentity {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        #[cfg(target_arch = "x86_64")]
        use std::arch::x86_64::__cpuid;
        #[cfg(target_arch = "x86")]
        use std::arch::x86::__cpuid;

        let leaf0 = __cpuid(0);
        let mut vbytes = [0u8; 12];
        vbytes[0..4].copy_from_slice(&leaf0.ebx.to_le_bytes());
        vbytes[4..8].copy_from_slice(&leaf0.edx.to_le_bytes());
        vbytes[8..12].copy_from_slice(&leaf0.ecx.to_le_bytes());
        let vendor = match &vbytes {
            b"AuthenticAMD" => CpuVendor::Amd,
            b"GenuineIntel" => CpuVendor::Intel,
            _ => CpuVendor::Other,
        };

        let leaf1 = __cpuid(1);
        let base_family = (leaf1.eax >> 8) & 0xF;
        let ext_family = (leaf1.eax >> 20) & 0xFF;
        let family = if base_family == 0xF {
            base_family + ext_family
        } else {
            base_family
        };
        let base_model = (leaf1.eax >> 4) & 0xF;
        let ext_model = (leaf1.eax >> 16) & 0xF;
        let model = if base_family == 0x6 || base_family == 0xF {
            (ext_model << 4) | base_model
        } else {
            base_model
        };

        let max_ext = __cpuid(0x8000_0000).eax;
        let mut brand_bytes = [0u8; 48];
        if max_ext >= 0x8000_0004 {
            for (i, leaf) in [0x8000_0002u32, 0x8000_0003, 0x8000_0004].iter().enumerate() {
                let r = __cpuid(*leaf);
                let off = i * 16;
                brand_bytes[off..off + 4].copy_from_slice(&r.eax.to_le_bytes());
                brand_bytes[off + 4..off + 8].copy_from_slice(&r.ebx.to_le_bytes());
                brand_bytes[off + 8..off + 12].copy_from_slice(&r.ecx.to_le_bytes());
                brand_bytes[off + 12..off + 16].copy_from_slice(&r.edx.to_le_bytes());
            }
        }
        let end = brand_bytes.iter().position(|&b| b == 0).unwrap_or(48);
        let brand = String::from_utf8_lossy(&brand_bytes[..end])
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        CpuIdentity {
            vendor,
            family,
            model,
            brand: if brand.is_empty() { "CPU".into() } else { brand },
        }
    }
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    CpuIdentity {
        vendor: CpuVendor::Other,
        family: 0,
        model: 0,
        brand: "CPU".into(),
    }
}

/// AMD Ryzen Tctl offset table (only first-gen Zen/Zen+ X/TR SKUs had a fixed Tctl offset).
pub fn amd_tctl_offset(brand: &str) -> f64 {
    let b = brand.to_ascii_uppercase();
    if b.contains("1600X") || b.contains("1700X") || b.contains("1800X") {
        20.0
    } else if b.contains("2700X") {
        10.0
    } else if b.contains("1900X")
        || b.contains("1920X")
        || b.contains("1950X")
        || b.contains("2920X")
        || b.contains("2950X")
        || b.contains("2970WX")
        || b.contains("2990WX")
    {
        27.0
    } else {
        0.0
    }
}

/// Decodes AMD Family 17h/19h/1Ah SMN `THM_TCON_CUR_TMP` (0x0005_9800) register into °C.
pub fn decode_amd_smn_tctl(raw: u32, tctl_offset: f64) -> Option<f64> {
    if raw == 0 || raw == u32::MAX {
        return None;
    }
    let mut temp = f64::from((raw >> 21) & 0x7FF) * 0.125;
    if (raw & (1 << 19)) != 0 {
        temp -= 49.0;
    }
    temp -= tctl_offset;
    if (5.0..=135.0).contains(&temp) {
        Some((temp * 10.0).round() / 10.0)
    } else {
        None
    }
}

/// Decodes Intel `IA32_TEMPERATURE_TARGET` (0x1A2) + `IA32_PACKAGE_THERM_STATUS` (0x1B1) into °C.
pub fn decode_intel_pkg_temp(target_msr: u64, status_msr: u64) -> Option<f64> {
    let tj_raw = ((target_msr >> 16) & 0xFF) as u32;
    let tjmax = if (65..=125).contains(&tj_raw) {
        f64::from(tj_raw)
    } else {
        100.0
    };
    let valid = (status_msr & (1 << 31)) != 0;
    if !valid {
        return None;
    }
    let delta = ((status_msr >> 16) & 0x7F) as u32;
    let temp = tjmax - f64::from(delta);
    (5.0..=135.0).contains(&temp).then_some(temp)
}

#[derive(Debug, Clone, Default)]
pub struct CpuReading {
    pub hardware: String,
    pub package_temp_c: Option<f64>,
    pub ccd_temps_c: Vec<(String, f64)>,
    pub package_power_w: Option<f64>,
    pub sensor_label: String,
}

struct CpuSession {
    ident: CpuIdentity,
    module: PawnModule,
    energy_unit_j: f64,
    last_energy: Option<(Instant, u32)>,
    last_reading: Option<(Instant, CpuReading)>,
}

static CPU_SESSION: OnceLock<Mutex<Option<CpuSession>>> = OnceLock::new();

fn read_msr_u64(module: &PawnModule, msr: u32) -> Option<u64> {
    let mut out = [0u64; 1];
    module
        .exec(b"ioctl_read_msr\0", &[u64::from(msr)], &mut out)
        .ok()?;
    Some(out[0])
}

fn read_smn_u32(module: &PawnModule, addr: u32) -> Option<u32> {
    let mut out = [0u64; 1];
    module
        .exec(b"ioctl_read_smn\0", &[u64::from(addr)], &mut out)
        .ok()?;
    Some(out[0] as u32)
}

pub fn read_native_cpu() -> Result<Option<CpuReading>, String> {
    if !crate::native::elevated() {
        return Ok(None);
    }
    let lock = CPU_SESSION.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        let ident = detect_cpu_identity();
        let (module, energy_unit_j) = match ident.vendor {
            CpuVendor::Amd if ident.family >= 0x17 => {
                let blob = load_pawnio_blob("AMDFamily17.bin")?;
                let m = PawnModule::open(&blob)?;
                let unit_bits = read_msr_u64(&m, 0xC001_0299)
                    .map(|v| ((v >> 8) & 0x1F) as i32)
                    .unwrap_or(16);
                (m, 0.5_f64.powi(unit_bits))
            }
            CpuVendor::Intel => {
                let blob = load_pawnio_blob("IntelMSR.bin")?;
                let m = PawnModule::open(&blob)?;
                let unit_bits = read_msr_u64(&m, 0x606)
                    .map(|v| ((v >> 8) & 0x1F) as i32)
                    .unwrap_or(14);
                (m, 0.5_f64.powi(unit_bits))
            }
            _ => return Ok(None),
        };
        *guard = Some(CpuSession {
            ident,
            module,
            energy_unit_j,
            last_energy: None,
            last_reading: None,
        });
    }
    let sess = guard.as_mut().ok_or("CPU session unavailable")?;
    // Rate-limit Ring-0 SMN/MSR polling to 1.5s so Dashboard + Thermal Lab + Micro-HUD share one safe read
    if let Some((at, ref cached)) = sess.last_reading
        && at.elapsed() < std::time::Duration::from_millis(1500)
    {
        return Ok(Some(cached.clone()));
    }
    let mut reading = CpuReading {
        hardware: sess.ident.brand.clone(),
        ..Default::default()
    };

    match sess.ident.vendor {
        CpuVendor::Amd => {
            // MANDATORY Global\Access_PCI mutex around AMD SMN PCI config-space reads (0xCF8/0xCFC)
            let Some(_pci_lock) = PciBusLock::acquire() else {
                return Ok(sess.last_reading.as_ref().map(|(_, r)| r.clone()));
            };
            let offset = amd_tctl_offset(&sess.ident.brand);
            if let Some(raw) = read_smn_u32(&sess.module, 0x0005_9800) {
                reading.package_temp_c = decode_amd_smn_tctl(raw, offset);
                reading.sensor_label = "Core (Tctl/Tdie)".into();
            }
            // Read Zen2/Zen3/Zen4/Zen5 CCD die temperatures (SMN 0x0005_9954 + idx*4)
            let ccd_base: u32 = if sess.ident.family == 0x17 && sess.ident.model < 0x30 {
                0
            } else {
                0x0005_9954
            };
            if ccd_base != 0 {
                for idx in 0..8u32 {
                    if let Some(raw) = read_smn_u32(&sess.module, ccd_base + idx * 4)
                        && (raw & 0x800) != 0
                    {
                        let c = f64::from(raw & 0x7FF) * 0.125 - 49.0;
                        if (10.0..=130.0).contains(&c) {
                            reading
                                .ccd_temps_c
                                .push((format!("CCD{} (Tdie)", idx + 1), (c * 10.0).round() / 10.0));
                        }
                    }
                }
            }
            if let Some(raw_e) = read_msr_u64(&sess.module, 0xC001_029B) {
                let cur = raw_e as u32;
                let now = Instant::now();
                if let Some((prev_t, prev_e)) = sess.last_energy {
                    let dt = now.saturating_duration_since(prev_t).as_secs_f64();
                    if dt >= 0.2 {
                        let delta = cur.wrapping_sub(prev_e);
                        let watts = (f64::from(delta) * sess.energy_unit_j) / dt;
                        if (0.5..=650.0).contains(&watts) {
                            reading.package_power_w = Some((watts * 10.0).round() / 10.0);
                        }
                    }
                }
                sess.last_energy = Some((now, cur));
            }
        }
        CpuVendor::Intel => {
            let target = read_msr_u64(&sess.module, 0x1A2).unwrap_or(0);
            let status = read_msr_u64(&sess.module, 0x1B1)
                .or_else(|| read_msr_u64(&sess.module, 0x19C))
                .unwrap_or(0);
            reading.package_temp_c = decode_intel_pkg_temp(target, status);
            reading.sensor_label = "CPU Package".into();
            if let Some(raw_e) = read_msr_u64(&sess.module, 0x611) {
                let cur = raw_e as u32;
                let now = Instant::now();
                if let Some((prev_t, prev_e)) = sess.last_energy {
                    let dt = now.saturating_duration_since(prev_t).as_secs_f64();
                    if dt >= 0.2 {
                        let delta = cur.wrapping_sub(prev_e);
                        let watts = (f64::from(delta) * sess.energy_unit_j) / dt;
                        if (0.5..=650.0).contains(&watts) {
                            reading.package_power_w = Some((watts * 10.0).round() / 10.0);
                        }
                    }
                }
                sess.last_energy = Some((now, cur));
            }
        }
        CpuVendor::Other => return Ok(None),
    }
    sess.last_reading = Some((Instant::now(), reading.clone()));
    Ok(Some(reading))
}

// =========================================================================
// 2. PURE-RUST SUPERIO ENGINE (ITE IT86xx/IT87xx & NUVOTON NCT677x/NCT679x)
//    Full Telemetry + Software PWM Fan Control + Safe BIOS Auto Restore!
// =========================================================================

#[derive(Debug, Clone)]
pub struct NativeFanReading {
    pub id: String,
    pub control_id: Option<String>,
    pub name: String,
    pub hardware: String,
    pub category: String,
    pub rpm: u32,
    pub pwm_pct: Option<f64>,
    pub controllable: bool,
    pub min_pct: u8,
    pub max_pct: u8,
}

#[derive(Debug, Clone, Default)]
pub struct NativeSuperIoSnapshot {
    pub chips: Vec<String>,
    pub temperatures: Vec<ProviderTemp>,
    pub fans: Vec<NativeFanReading>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SuperIoKind {
    Ite(u16),
    Nuvoton(u16),
}

#[derive(Debug, Clone)]
struct DetectedChip {
    slot: u64,
    kind: SuperIoKind,
    name: &'static str,
    base: u16,
}

#[derive(Debug, Clone)]
struct SavedPwmRegs {
    chip_idx: usize,
    fan_idx: usize,
    orig_mode: u8,
    orig_duty: u8,
}

struct SuperIoManager {
    lpc: PawnModule,
    chips: Vec<DetectedChip>,
    saved_pwm: HashMap<String, SavedPwmRegs>,
}

static SUPERIO_MGR: OnceLock<Mutex<Option<SuperIoManager>>> = OnceLock::new();

fn ite_chip_name(id: u16) -> Option<&'static str> {
    Some(match id {
        0x8688 => "ITE IT8688E",
        0x8686 => "ITE IT8686E",
        0x8689 => "ITE IT8689E",
        0x8695 => "ITE IT87952E",
        0x8696 => "ITE IT8696E",
        0x8655 => "ITE IT8655E",
        0x8665 => "ITE IT8665E",
        0x8628 => "ITE IT8628E",
        0x8625 => "ITE IT8625E",
        0x8620 => "ITE IT8620E",
        0x8792 => "ITE IT8792E",
        0x8795 => "ITE IT8795E",
        0x8733 => "ITE IT8733E",
        0x8772 => "ITE IT8772E",
        0x8771 => "ITE IT8771E",
        0x8728 => "ITE IT8728F",
        0x8721 => "ITE IT8721F",
        0x8720 => "ITE IT8720F",
        0x8613 => "ITE IT8613E",
        _ => return None,
    })
}

fn nuvoton_chip_name(id: u16) -> Option<&'static str> {
    Some(match id & 0xFFF0 {
        0xC560 => "Nuvoton NCT6779D",
        0xC800 => "Nuvoton NCT6791D",
        0xC910 => "Nuvoton NCT6792D",
        0xD120 => "Nuvoton NCT6793D",
        0xD350 => "Nuvoton NCT6795D",
        0xD420 => "Nuvoton NCT6796D",
        0xD450 => "Nuvoton NCT6797D",
        0xD428 | 0xD42A => "Nuvoton NCT6798D",
        0xD800 => "Nuvoton NCT6799D",
        _ => return None,
    })
}

impl SuperIoManager {
    fn select_slot(&self, slot: u64) -> Result<(), String> {
        self.lpc.exec(b"ioctl_select_slot\0", &[slot], &mut []).map(|_| ())
    }

    fn find_bars(&self) {
        let _ = self.lpc.exec(b"ioctl_find_bars\0", &[], &mut []);
    }

    fn superio_inb(&self, reg: u8) -> Result<u8, String> {
        let mut out = [0u64; 1];
        self.lpc.exec(b"ioctl_superio_inb\0", &[u64::from(reg)], &mut out)?;
        Ok((out[0] & 0xFF) as u8)
    }

    fn superio_inw(&self, reg: u8) -> Result<u16, String> {
        let mut out = [0u64; 1];
        self.lpc.exec(b"ioctl_superio_inw\0", &[u64::from(reg)], &mut out)?;
        Ok((out[0] & 0xFFFF) as u16)
    }

    fn superio_outb(&self, reg: u8, val: u8) -> Result<(), String> {
        self.lpc
            .exec(b"ioctl_superio_outb\0", &[u64::from(reg), u64::from(val)], &mut [])
            .map(|_| ())
    }

    fn pio_inb(&self, port: u16) -> Result<u8, String> {
        let mut out = [0u64; 1];
        self.lpc.exec(b"ioctl_pio_inb\0", &[u64::from(port)], &mut out)?;
        Ok((out[0] & 0xFF) as u8)
    }

    fn pio_outb(&self, port: u16, val: u8) -> Result<(), String> {
        self.lpc
            .exec(b"ioctl_pio_outb\0", &[u64::from(port), u64::from(val)], &mut [])
            .map(|_| ())
    }

    fn read_ec(&self, base: u16, reg: u8) -> Result<u8, String> {
        self.pio_outb(base + 5, reg)?;
        self.pio_inb(base + 6)
    }

    fn write_ec(&self, base: u16, reg: u8, val: u8) -> Result<(), String> {
        self.pio_outb(base + 5, reg)?;
        self.pio_outb(base + 6, val)
    }

    fn read_nuvoton_bank(&self, base: u16, bank: u8, reg: u8) -> Result<u8, String> {
        self.write_ec(base, 0x4E, bank)?;
        self.read_ec(base, reg)
    }

    fn write_nuvoton_bank(&self, base: u16, bank: u8, reg: u8, val: u8) -> Result<(), String> {
        self.write_ec(base, 0x4E, bank)?;
        self.write_ec(base, reg, val)
    }

    fn it87_enter(&self, slot: u64) -> Result<(), String> {
        let port = if slot == 0 { 0x2Eu16 } else { 0x4Eu16 };
        self.pio_outb(port, 0x87)?;
        self.pio_outb(port, 0x01)?;
        self.pio_outb(port, 0x55)?;
        self.pio_outb(port, if slot == 0 { 0x55 } else { 0xAA })
    }

    fn it87_exit(&self, slot: u64) {
        let port = if slot == 0 { 0x2Eu16 } else { 0x4Eu16 };
        let _ = self.pio_outb(port, 0x02);
        let _ = self.pio_outb(port + 1, 0x02);
    }

    fn nuvoton_enter(&self, slot: u64) -> Result<(), String> {
        let port = if slot == 0 { 0x2Eu16 } else { 0x4Eu16 };
        self.pio_outb(port, 0x87)?;
        self.pio_outb(port, 0x87)
    }

    fn nuvoton_exit(&self, slot: u64) {
        let port = if slot == 0 { 0x2Eu16 } else { 0x4Eu16 };
        let _ = self.pio_outb(port, 0xAA);
    }

    fn open_and_detect() -> Result<Self, String> {
        let blob = load_pawnio_blob("LpcIO.bin")?;
        let lpc = PawnModule::open(&blob)?;
        let mut mgr = Self {
            lpc,
            chips: Vec::new(),
            saved_pwm: HashMap::new(),
        };
        let Some(_pci_lock) = PciBusLock::acquire() else {
            return Err("PCI bus mutex busy".into());
        };
        let Some(_isa_lock) = IsaBusLock::acquire() else {
            return Err("ISA bus mutex busy".into());
        };
        for slot in 0..2u64 {
            if mgr.select_slot(slot).is_err() {
                continue;
            }
            mgr.find_bars();

            // Try ITE IT86xx / IT87xx first
            if mgr.it87_enter(slot).is_ok() {
                let chip_id = mgr.superio_inw(0x20).unwrap_or(0xFFFF);
                let mut base = 0u16;
                if let Some(name) = ite_chip_name(chip_id) {
                    if mgr.superio_outb(0x07, 0x04).is_ok() {
                        let active = (mgr.superio_inb(0x30).unwrap_or(0) & 1) != 0;
                        let candidate = mgr.superio_inw(0x60).unwrap_or(0) & 0xFFF8;
                        // Secondary Gigabyte IT8792E/IT87952E chips sometimes leave reg 0x30 bit 0 clear even with a live EC BAR
                        if (active || matches!(chip_id, 0x8792 | 0x8795 | 0x8695))
                            && candidate >= 0x100
                            && candidate != 0xFFF8
                        {
                            base = candidate;
                        }
                    }
                    mgr.it87_exit(slot);
                    if base >= 0x100 && base != 0xFFF8 {
                        mgr.chips.push(DetectedChip {
                            slot,
                            kind: SuperIoKind::Ite(chip_id),
                            name,
                            base,
                        });
                        continue;
                    }
                } else {
                    mgr.it87_exit(slot);
                }
            }

            // Try Nuvoton NCT677x / NCT679x
            if mgr.nuvoton_enter(slot).is_ok() {
                let chip_id = mgr.superio_inw(0x20).unwrap_or(0xFFFF);
                let mut base = 0u16;
                if let Some(name) = nuvoton_chip_name(chip_id) {
                    if mgr.superio_outb(0x07, 0x0B).is_ok()
                        && (mgr.superio_inb(0x30).unwrap_or(0) & 1) != 0
                    {
                        base = mgr.superio_inw(0x60).unwrap_or(0) & 0xFFF8;
                    }
                    mgr.nuvoton_exit(slot);
                    if base >= 0x100 && base != 0xFFF8 {
                        mgr.chips.push(DetectedChip {
                            slot,
                            kind: SuperIoKind::Nuvoton(chip_id),
                            name,
                            base,
                        });
                    }
                } else {
                    mgr.nuvoton_exit(slot);
                }
            }
        }
        Ok(mgr)
    }

    fn poll(&self) -> NativeSuperIoSnapshot {
        let mut snap = NativeSuperIoSnapshot::default();
        // MANDATORY ISA bus mutex — never touch LPC/EC ports without holding Global\Access_ISABus
        let Some(_lock) = IsaBusLock::acquire() else {
            return snap;
        };
        for (chip_idx, chip) in self.chips.iter().enumerate() {
            // Re-select slot only (NEVER call find_bars() inside a polling loop — find_bars scans PCI config space!)
            if self.chips.len() > 1 && self.select_slot(chip.slot).is_err() {
                continue;
            }
            snap.chips.push(format!("{} @ 0x{:04X}", chip.name, chip.base));
            match chip.kind {
                SuperIoKind::Ite(chip_id) => {
                    // (lsb, msb, pwm_duty_reg, pwm_mode_reg)
                    let fan_regs: &[(u8, u8, Option<u8>, Option<u8>)] = match chip_id {
                        0x8688 | 0x8689 => &[
                            (0x0D, 0x18, Some(0x63), Some(0x15)),
                            (0x0E, 0x19, Some(0x6B), Some(0x16)),
                            (0x0F, 0x1A, Some(0x73), Some(0x17)),
                            (0x80, 0x81, Some(0x7B), Some(0x7F)),
                            (0x82, 0x83, Some(0xA3), Some(0xA7)),
                            (0x4C, 0x4D, None, None),
                        ],
                        0x8792 | 0x8795 | 0x8695 => &[
                            (0x0D, 0x18, Some(0x63), Some(0x15)),
                            (0x0E, 0x19, Some(0x6B), Some(0x16)),
                            (0x0F, 0x1A, Some(0x73), Some(0x17)),
                        ],
                        _ => &[
                            (0x0D, 0x18, Some(0x63), Some(0x15)),
                            (0x0E, 0x19, Some(0x6B), Some(0x16)),
                            (0x0F, 0x1A, Some(0x73), Some(0x17)),
                            (0x80, 0x81, Some(0x7B), Some(0x7F)),
                            (0x82, 0x83, Some(0xA3), Some(0xA7)),
                        ],
                    };
                    for (idx, &(lsb_r, msb_r, pwm_r, mode_r)) in fan_regs.iter().enumerate() {
                        let lsb = self.read_ec(chip.base, lsb_r).unwrap_or(0xFF);
                        let msb = self.read_ec(chip.base, msb_r).unwrap_or(0xFF);
                        let raw = (u32::from(msb) << 8) | u32::from(lsb);
                        let rpm = if raw > 0 && raw < 0xFFFF {
                            1_350_000 / (raw * 2)
                        } else {
                            0
                        };
                        let pwm = pwm_r
                            .and_then(|pr| self.read_ec(chip.base, pr).ok())
                            .map(|v| ((f64::from(v) / 255.0) * 100.0).round());
                        let controllable = pwm_r.is_some() && mode_r.is_some() && pwm.is_some();
                        if rpm > 0 || controllable {
                            let id = format!("native/sio/{chip_idx}/fan/{}", idx + 1);
                            let control_id = controllable
                                .then(|| format!("native/sio/{chip_idx}/ctrl/{}", idx + 1));
                            snap.fans.push(NativeFanReading {
                                id,
                                control_id,
                                name: if self.chips.len() > 1 {
                                    format!("{} Fan #{}", chip.name.trim_start_matches("ITE "), idx + 1)
                                } else {
                                    format!("Fan #{}", idx + 1)
                                },
                                hardware: chip.name.into(),
                                category: "motherboard".into(),
                                rpm,
                                pwm_pct: pwm,
                                controllable,
                                min_pct: 0,
                                max_pct: 100,
                            });
                        }
                    }
                    let temp_count = if matches!(chip_id, 0x8792 | 0x8795 | 0x8695) { 3u8 } else { 6u8 };
                    for idx in 0..temp_count {
                        if let Ok(raw) = self.read_ec(chip.base, 0x29 + idx) {
                            let temp = raw as i8;
                            if (8..=118).contains(&temp) {
                                snap.temperatures.push(ProviderTemp {
                                    id: format!("native/sio/{chip_idx}/temp/{}", idx + 1),
                                    name: format!("Board Temp #{}", idx + 1),
                                    hardware: chip.name.into(),
                                    category: "motherboard".into(),
                                    value_c: f64::from(temp),
                                    min_c: None,
                                    max_c: None,
                                });
                            }
                        }
                    }
                }
                SuperIoKind::Nuvoton(_) => {
                    // Nuvoton NCT679x: Bank 4 Fan RPMs (0xC0..0xCC), Banks 1..6 PWM controls (0x01 duty, 0x02 mode)
                    let rpm_regs: [(u8, u8); 6] = [
                        (0xC0, 0xC1),
                        (0xC2, 0xC3),
                        (0xC4, 0xC5),
                        (0xC6, 0xC7),
                        (0xC8, 0xC9),
                        (0xCA, 0xCB),
                    ];
                    for (idx, &(hi_r, lo_r)) in rpm_regs.iter().enumerate() {
                        let hi = self.read_nuvoton_bank(chip.base, 4, hi_r).unwrap_or(0);
                        let lo = self.read_nuvoton_bank(chip.base, 4, lo_r).unwrap_or(0);
                        let rpm = ((u32::from(hi) << 8) | u32::from(lo)).min(20_000);
                        let bank = (idx as u8) + 1;
                        let pwm = self
                            .read_nuvoton_bank(chip.base, bank, 0x01)
                            .ok()
                            .map(|v| ((f64::from(v) / 255.0) * 100.0).round());
                        let id = format!("native/sio/{chip_idx}/fan/{}", idx + 1);
                        let control_id = Some(format!("native/sio/{chip_idx}/ctrl/{}", idx + 1));
                        snap.fans.push(NativeFanReading {
                            id,
                            control_id,
                            name: format!("Fan #{}", idx + 1),
                            hardware: chip.name.into(),
                            category: "motherboard".into(),
                            rpm,
                            pwm_pct: pwm,
                            controllable: true,
                            min_pct: 0,
                            max_pct: 100,
                        });
                    }
                    // Bank 4 temperature sensors (0x90..0x95)
                    for idx in 0..6u8 {
                        if let Ok(raw) = self.read_nuvoton_bank(chip.base, 4, 0x90 + idx) {
                            let temp = raw as i8;
                            if (8..=118).contains(&temp) {
                                snap.temperatures.push(ProviderTemp {
                                    id: format!("native/sio/{chip_idx}/temp/{}", idx + 1),
                                    name: format!("Temperature #{}", idx + 1),
                                    hardware: chip.name.into(),
                                    category: "motherboard".into(),
                                    value_c: f64::from(temp),
                                    min_c: None,
                                    max_c: None,
                                });
                            }
                        }
                    }
                }
            }
            let _ = chip.slot;
        }
        snap
    }

    fn parse_control_id(control_id: &str) -> Option<(usize, usize)> {
        let rest = control_id.strip_prefix("native/sio/")?;
        let (c_str, f_str) = rest.split_once("/ctrl/")?;
        let chip_idx: usize = c_str.parse().ok()?;
        let fan_1based: usize = f_str.parse().ok()?;
        (fan_1based >= 1).then_some((chip_idx, fan_1based - 1))
    }

    fn set_pwm(&mut self, control_id: &str, percent: u8) -> Result<(), String> {
        let (chip_idx, fan_idx) = Self::parse_control_id(control_id)
            .ok_or_else(|| format!("Unknown native fan control ID: {control_id}"))?;
        let chip = self
            .chips
            .get(chip_idx)
            .ok_or("SuperIO chip index out of range")?
            .clone();
        let duty = ((u16::from(percent.min(100)) * 255) / 100) as u8;
        let Some(_lock) = IsaBusLock::acquire() else {
            return Err("ISA bus busy — try again".into());
        };
        if self.chips.len() > 1 {
            self.select_slot(chip.slot)?;
        }
        match chip.kind {
            SuperIoKind::Ite(_) => {
                const PWM_DUTY: [u8; 5] = [0x63, 0x6B, 0x73, 0x7B, 0xA3];
                const PWM_MODE: [u8; 5] = [0x15, 0x16, 0x17, 0x7F, 0xA7];
                if fan_idx >= PWM_DUTY.len() {
                    return Err("Fan header does not support PWM write".into());
                }
                if !self.saved_pwm.contains_key(control_id) {
                    let orig_mode = self.read_ec(chip.base, PWM_MODE[fan_idx])?;
                    let orig_duty = self.read_ec(chip.base, PWM_DUTY[fan_idx])?;
                    self.saved_pwm.insert(
                        control_id.to_owned(),
                        SavedPwmRegs {
                            chip_idx,
                            fan_idx,
                            orig_mode,
                            orig_duty,
                        },
                    );
                }
                // Software PWM mode: clear bit 7 (SmartGuardian auto) on mode register, write 8-bit duty
                let cur_mode = self.read_ec(chip.base, PWM_MODE[fan_idx])?;
                self.write_ec(chip.base, PWM_MODE[fan_idx], cur_mode & 0x7F)?;
                self.write_ec(chip.base, PWM_DUTY[fan_idx], duty)?;
                Ok(())
            }
            SuperIoKind::Nuvoton(_) => {
                if fan_idx >= 6 {
                    return Err("Nuvoton fan channel out of range".into());
                }
                let bank = (fan_idx as u8) + 1;
                if !self.saved_pwm.contains_key(control_id) {
                    let orig_mode = self.read_nuvoton_bank(chip.base, bank, 0x02)?;
                    let orig_duty = self.read_nuvoton_bank(chip.base, bank, 0x09)?;
                    self.saved_pwm.insert(
                        control_id.to_owned(),
                        SavedPwmRegs {
                            chip_idx,
                            fan_idx,
                            orig_mode,
                            orig_duty,
                        },
                    );
                }
                // Nuvoton Manual mode (bits 7..4 = 0x0) + target duty at reg 0x09
                let cur_mode = self.read_nuvoton_bank(chip.base, bank, 0x02)?;
                self.write_nuvoton_bank(chip.base, bank, 0x02, cur_mode & 0x0F)?;
                self.write_nuvoton_bank(chip.base, bank, 0x09, duty)?;
                Ok(())
            }
        }
    }

    fn restore_auto(&mut self, control_id: &str) -> Result<(), String> {
        let Some(saved) = self.saved_pwm.remove(control_id) else {
            return Ok(());
        };
        let Some(chip) = self.chips.get(saved.chip_idx).cloned() else {
            return Ok(());
        };
        let Some(_lock) = IsaBusLock::acquire() else {
            return Ok(());
        };
        if self.chips.len() > 1 {
            let _ = self.select_slot(chip.slot);
        }
        match chip.kind {
            SuperIoKind::Ite(_) => {
                const PWM_DUTY: [u8; 5] = [0x63, 0x6B, 0x73, 0x7B, 0xA3];
                const PWM_MODE: [u8; 5] = [0x15, 0x16, 0x17, 0x7F, 0xA7];
                if saved.fan_idx < PWM_DUTY.len() {
                    let _ = self.write_ec(chip.base, PWM_DUTY[saved.fan_idx], saved.orig_duty);
                    let _ = self.write_ec(chip.base, PWM_MODE[saved.fan_idx], saved.orig_mode);
                }
            }
            SuperIoKind::Nuvoton(_) => {
                if saved.fan_idx < 6 {
                    let bank = (saved.fan_idx as u8) + 1;
                    let _ = self.write_nuvoton_bank(chip.base, bank, 0x09, saved.orig_duty);
                    let _ = self.write_nuvoton_bank(chip.base, bank, 0x02, saved.orig_mode);
                }
            }
        }
        Ok(())
    }

    fn restore_all(&mut self) {
        let keys: Vec<String> = self.saved_pwm.keys().cloned().collect();
        for k in keys {
            let _ = self.restore_auto(&k);
        }
    }
}

impl Drop for SuperIoManager {
    fn drop(&mut self) {
        self.restore_all();
    }
}

pub fn read_native_superio() -> Result<Option<NativeSuperIoSnapshot>, String> {
    if !crate::native::elevated() {
        return Ok(None);
    }
    let lock = SUPERIO_MGR.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        let mgr = SuperIoManager::open_and_detect()?;
        if mgr.chips.is_empty() {
            return Ok(None);
        }
        *guard = Some(mgr);
    }
    Ok(guard.as_ref().map(SuperIoManager::poll))
}

pub fn set_native_fan_pwm(control_id: &str, percent: u8) -> Result<(), String> {
    if let Some(rest) = control_id.strip_prefix("nvml/gpu/0/control/") {
        let idx: u32 = rest.parse().map_err(|_| "Invalid GPU fan index")?;
        return crate::sensors::nvml_set_gpu_fan(idx, u32::from(percent));
    }
    let lock = SUPERIO_MGR.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    let mgr = guard
        .as_mut()
        .ok_or("Native SuperIO controller is not active (requires Admin + PawnIO).")?;
    mgr.set_pwm(control_id, percent)
}

pub fn reset_native_fan_auto(control_id: &str) -> Result<(), String> {
    if let Some(rest) = control_id.strip_prefix("nvml/gpu/0/control/") {
        let idx: u32 = rest.parse().map_err(|_| "Invalid GPU fan index")?;
        return crate::sensors::nvml_reset_gpu_fan(idx);
    }
    let lock = SUPERIO_MGR.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(mgr) = guard.as_mut() {
        mgr.restore_auto(control_id)?;
    }
    Ok(())
}

pub fn reset_all_native_fans() {
    crate::sensors::nvml_reset_all_gpu_fans();
    if let Some(lock) = SUPERIO_MGR.get() {
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mgr) = guard.as_mut() {
            mgr.restore_all();
        }
    }
}

// =========================================================================
// 3. PURE-RUST NATIVE WIN32 NVME / SATA DRIVE TEMPERATURE IOCTL
//    Uses official Windows 10/11 IOCTL_STORAGE_QUERY_PROPERTY (Property 14)
//    Zero WMI, zero .NET — reads live temps + real Warning/Critical limits!
// =========================================================================

const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
const STORAGE_DEVICE_PROPERTY: u32 = 0;
const STORAGE_DEVICE_TEMPERATURE_PROPERTY: u32 = 14;
const PROPERTY_STANDARD_QUERY: u32 = 0;

#[repr(C)]
struct StoragePropertyQuery {
    property_id: u32,
    query_type: u32,
    additional_parameters: [u8; 4],
}

#[derive(Debug, Clone)]
pub struct NativeDriveTemp {
    pub id: String,
    pub name: String,
    pub hardware: String,
    pub value_c: f64,
    pub warn_c: Option<f64>,
    pub crit_c: Option<f64>,
}

fn read_drive_model(handle: HANDLE, index: u32) -> String {
    let query = StoragePropertyQuery {
        property_id: STORAGE_DEVICE_PROPERTY,
        query_type: PROPERTY_STANDARD_QUERY,
        additional_parameters: [0; 4],
    };
    let mut buf = [0u8; 1024];
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&raw const query).cast(),
            std::mem::size_of::<StoragePropertyQuery>() as u32,
            buf.as_mut_ptr().cast(),
            buf.len() as u32,
            &mut returned,
            ptr::null_mut(),
        )
    };
    if ok == 0 || (returned as usize) < 36 {
        return format!("PhysicalDrive{index}");
    }
    let read_cstr = |off: usize| -> String {
        if off == 0 || off >= buf.len() {
            return String::new();
        }
        let slice = &buf[off..];
        let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
        String::from_utf8_lossy(&slice[..end]).trim().to_owned()
    };
    let vendor_off = u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]) as usize;
    let prod_off = u32::from_le_bytes([buf[16], buf[17], buf[18], buf[19]]) as usize;
    let vendor = read_cstr(vendor_off);
    let prod = read_cstr(prod_off);
    let combined = if !vendor.is_empty() && !prod.to_ascii_lowercase().contains(&vendor.to_ascii_lowercase()) {
        format!("{vendor} {prod}")
    } else {
        prod
    };
    if combined.trim().is_empty() {
        format!("PhysicalDrive{index}")
    } else {
        combined.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

pub fn read_native_storage_temperatures() -> Vec<NativeDriveTemp> {
    const GENERIC_READ: u32 = 0x8000_0000;
    let mut out = Vec::new();
    for idx in 0..16u32 {
        let path = crate::native::wide(&format!(r"\\.\PhysicalDrive{idx}"));
        // StorageDeviceTemperatureProperty (14) requires GENERIC_READ on StorNVMe / StorAHCI; fall back to 0 if non-elevated.
        let mut handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null(),
                OPEN_EXISTING,
                0,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            handle = unsafe {
                CreateFileW(
                    path.as_ptr(),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    ptr::null(),
                    OPEN_EXISTING,
                    0,
                    ptr::null_mut(),
                )
            };
        }
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            continue;
        }
        let query = StoragePropertyQuery {
            property_id: STORAGE_DEVICE_TEMPERATURE_PROPERTY,
            query_type: PROPERTY_STANDARD_QUERY,
            additional_parameters: [0; 4],
        };
        let mut buf = [0u8; 512];
        let mut returned = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_STORAGE_QUERY_PROPERTY,
                (&raw const query).cast(),
                std::mem::size_of::<StoragePropertyQuery>() as u32,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok != 0 && (returned as usize) >= 40 {
            let model = read_drive_model(handle, idx);
            let crit_global = i16::from_le_bytes([buf[8], buf[9]]);
            let warn_global = i16::from_le_bytes([buf[10], buf[11]]);
            let info_count = u16::from_le_bytes([buf[12], buf[13]]).min(8) as usize;
            // STORAGE_TEMPERATURE_DATA_DESCRIPTOR header is 24 bytes; each STORAGE_TEMPERATURE_INFO is 16 bytes
            for s in 0..info_count {
                let off = 24 + s * 16;
                if off + 16 > (returned as usize) {
                    break;
                }
                let temp_i16 = i16::from_le_bytes([buf[off + 2], buf[off + 3]]);
                let over_thresh = i16::from_le_bytes([buf[off + 4], buf[off + 5]]);
                if (5..=125).contains(&temp_i16) {
                    let warn_c = if (45..=115).contains(&warn_global) {
                        Some(f64::from(warn_global))
                    } else if (45..=115).contains(&over_thresh) {
                        Some(f64::from(over_thresh))
                    } else {
                        None
                    };
                    let crit_c = (50..=125).contains(&crit_global).then_some(f64::from(crit_global));
                    let label = if info_count == 1 || s == 0 {
                        "Composite Temperature".to_owned()
                    } else {
                        format!("Temperature #{s}")
                    };
                    out.push(NativeDriveTemp {
                        id: format!("native/storage/{idx}/temp/{s}"),
                        name: label,
                        hardware: model.clone(),
                        value_c: f64::from(temp_i16),
                        warn_c,
                        crit_c,
                    });
                }
            }
        }
        unsafe { CloseHandle(handle) };
    }
    out
}

/// Convenience helper for Thermal Lab: builds a ProviderFrame from Pure-Rust CPU sensors.
pub fn cpu_provider_frame(reading: &CpuReading) -> ProviderFrame {
    let mut frame = ProviderFrame::default();
    if let Some(t) = reading.package_temp_c {
        frame.temperatures.push(ProviderTemp {
            id: "native/cpu/0/package".into(),
            name: if reading.sensor_label.is_empty() {
                "CPU Package".into()
            } else {
                reading.sensor_label.clone()
            },
            hardware: reading.hardware.clone(),
            category: "cpu".into(),
            value_c: t,
            min_c: None,
            max_c: None,
        });
    }
    for (idx, (label, val)) in reading.ccd_temps_c.iter().enumerate() {
        frame.temperatures.push(ProviderTemp {
            id: format!("native/cpu/0/ccd/{idx}"),
            name: label.clone(),
            hardware: reading.hardware.clone(),
            category: "cpu".into(),
            value_c: *val,
            min_c: None,
            max_c: None,
        });
    }
    if let Some(w) = reading.package_power_w {
        frame.powers.push(ProviderPower {
            id: "native/cpu/0/power".into(),
            name: "CPU Package".into(),
            hardware: reading.hardware.clone(),
            category: "cpu".into(),
            watts: w,
        });
    }
    frame.detail = format!(
        "Pure-Rust CPU ({}): {} temp(s)",
        reading.hardware,
        frame.temperatures.len()
    );
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_amd_ryzen_smn_temperature_and_offsets() {
        // 52.5°C -> raw = (52.5 / 0.125) << 21 = 420 << 21
        let raw_std = 420u32 << 21;
        assert_eq!(decode_amd_smn_tctl(raw_std, 0.0), Some(52.5));

        // With bit 19 range adjustment (-49°C): (420 + 392) = 812 -> 101.5 - 49.0 = 52.5°C
        let raw_adj = (812u32 << 21) | (1 << 19);
        assert_eq!(decode_amd_smn_tctl(raw_adj, 0.0), Some(52.5));

        assert_eq!(amd_tctl_offset("AMD Ryzen 7 5800X3D"), 0.0);
        assert_eq!(amd_tctl_offset("AMD Ryzen 7 2700X"), 10.0);
        assert_eq!(amd_tctl_offset("AMD Ryzen 7 1800X"), 20.0);
    }

    #[test]
    fn decodes_intel_msr_package_temperature() {
        // TjMax = 100°C in bits 23..16; digital readout = 38°C below TjMax + valid bit 31 => 62°C
        let target = 100u64 << 16;
        let status = (1u64 << 31) | (38u64 << 16);
        assert_eq!(decode_intel_pkg_temp(target, status), Some(62.0));
        assert_eq!(decode_intel_pkg_temp(target, 38u64 << 16), None);
    }
}
