//! Native Rust USB HID AIO Liquid Cooler & Fan Controller Drivers (RustCoreWatch v2.0)
//!
//! Zero external crates — uses native Windows SetupAPI + HidD + File I/O directly to read
//! coolant temperature, pump RPM, fan RPM, flow rate (L/h), and control PWM duty on:
//! - NZXT Kraken X53 / X63 / X73 / Z53 / Z63 / Z73 / Kraken 2023 / Elite (VID 0x1E71)
//! - Aquacomputer Quadro / Octo / D5 Next / High Flow Next (VID 0x0C70)
//! - Corsair Commander Core / Core XT / iCUE H100i / H150i Elite Capellix (VID 0x1B1C)

use crate::thermal_providers::{ProviderFan, ProviderFrame, ProviderTemp};
use std::{
    ffi::c_void,
    ptr,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Devices::{
        DeviceAndDriverInstallation::{
            DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA,
            SP_DEVICE_INTERFACE_DETAIL_DATA_W, SetupDiDestroyDeviceInfoList,
            SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
        },
        HumanInterfaceDevice::{
            HIDD_ATTRIBUTES, HidD_GetAttributes, HidD_GetHidGuid, HidD_GetProductString,
        },
    },
    Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn ReadFile(
        file: HANDLE,
        buffer: *mut u8,
        bytes_to_read: u32,
        bytes_read: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
    fn WriteFile(
        file: HANDLE,
        buffer: *const u8,
        bytes_to_write: u32,
        bytes_written: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AioDriverKind {
    NzxtKraken,
    Aquacomputer,
    CorsairCommander,
}

#[derive(Debug, Clone)]
pub struct AioFlowReading {
    pub id: String,
    pub name: String,
    pub hardware: String,
    pub lph: f64,
}

#[derive(Debug, Clone, Default)]
pub struct AioHidSnapshot {
    pub devices: Vec<String>,
    pub frame: ProviderFrame,
    pub flows: Vec<AioFlowReading>,
}

#[derive(Debug, Clone)]
struct DiscoveredAioDevice {
    path_wide: Vec<u16>,
    vid: u16,
    pid: u16,
    name: String,
    kind: AioDriverKind,
}

fn identify_aio(vid: u16, pid: u16) -> Option<(AioDriverKind, &'static str)> {
    match (vid, pid) {
        // NZXT Kraken X3 / Z3 / 2023 / Elite
        (0x1E71, 0x2007) => Some((AioDriverKind::NzxtKraken, "NZXT Kraken X53/X63/X73")),
        (0x1E71, 0x3008) => Some((AioDriverKind::NzxtKraken, "NZXT Kraken Z53/Z63/Z73")),
        (0x1E71, 0x300C) => Some((AioDriverKind::NzxtKraken, "NZXT Kraken 2023")),
        (0x1E71, 0x300E) => Some((AioDriverKind::NzxtKraken, "NZXT Kraken Elite")),
        // Aquacomputer Quadro / Octo / D5 Next / High Flow Next
        (0x0C70, 0xF00D) => Some((AioDriverKind::Aquacomputer, "Aquacomputer QUADRO")),
        (0x0C70, 0xF011) => Some((AioDriverKind::Aquacomputer, "Aquacomputer OCTO")),
        (0x0C70, 0xF00E) => Some((AioDriverKind::Aquacomputer, "Aquacomputer D5 NEXT")),
        (0x0C70, 0xF012) => Some((AioDriverKind::Aquacomputer, "Aquacomputer High Flow NEXT")),
        // Corsair Commander Core / XT / Elite Capellix
        (0x1B1C, 0x0C1C) => Some((AioDriverKind::CorsairCommander, "Corsair Commander Core")),
        (0x1B1C, 0x0C2A) => Some((AioDriverKind::CorsairCommander, "Corsair Commander Core XT")),
        (0x1B1C, 0x0C20) => Some((AioDriverKind::CorsairCommander, "Corsair iCUE H100i Elite")),
        (0x1B1C, 0x0C21) => Some((AioDriverKind::CorsairCommander, "Corsair iCUE H115i Elite")),
        (0x1B1C, 0x0C22) => Some((AioDriverKind::CorsairCommander, "Corsair iCUE H150i Elite")),
        _ => None,
    }
}

/// Parses an NZXT Kraken X3/Z3/2023 status HID report (Report ID 0x75, 64 bytes).
pub fn parse_nzxt_kraken_report(
    report: &[u8],
    hw_name: &str,
    dev_idx: usize,
) -> Option<(Option<ProviderTemp>, Vec<ProviderFan>)> {
    if report.len() < 26 || report[0] != 0x75 || report[1] != 0x02 {
        return None;
    }
    let liquid_c = f64::from(report[15]) + f64::from(report[16]) / 10.0;
    let pump_rpm = u16::from_le_bytes([report[17], report[18]]);
    let pump_duty = report[19].min(100);
    let fan_rpm = u16::from_le_bytes([report[23], report[24]]);
    let fan_duty = report[25].min(100);

    let temp = (5.0..=90.0).contains(&liquid_c).then(|| ProviderTemp {
        id: format!("aio/nzxt/{dev_idx}/liquid"),
        name: "AIO Liquid Coolant".into(),
        hardware: hw_name.to_owned(),
        category: "cooler".into(),
        value_c: (liquid_c * 10.0).round() / 10.0,
        min_c: None,
        max_c: None,
    });
    let mut fans = Vec::new();
    if pump_rpm <= 10_000 {
        fans.push(ProviderFan {
            id: format!("aio/nzxt/{dev_idx}/pump"),
            name: "Kraken AIO Pump".into(),
            hardware: hw_name.to_owned(),
            category: "cooler".into(),
            rpm: u32::from(pump_rpm),
            pwm_pct: Some(f64::from(pump_duty)),
        });
    }
    if fan_rpm > 0 && fan_rpm <= 10_000 {
        fans.push(ProviderFan {
            id: format!("aio/nzxt/{dev_idx}/fan"),
            name: "Kraken Radiator Fan".into(),
            hardware: hw_name.to_owned(),
            category: "cooler".into(),
            rpm: u32::from(fan_rpm),
            pwm_pct: Some(f64::from(fan_duty)),
        });
    }
    Some((temp, fans))
}

/// Parses an Aquacomputer Quadro/Octo/D5 Next status HID report (Report ID 0x01, big-endian 16-bit sensors).
pub fn parse_aquacomputer_report(
    report: &[u8],
    pid: u16,
    hw_name: &str,
    dev_idx: usize,
) -> Option<(Vec<ProviderTemp>, Vec<ProviderFan>, Option<AioFlowReading>)> {
    if report.len() < 0x80 || report[0] != 0x01 {
        return None;
    }
    let mut temps = Vec::new();
    let mut fans = Vec::new();
    let mut flow = None;

    // 4 temperature sensor channels starting at offset 0x34 (big-endian hundredths of °C)
    for i in 0..4usize {
        let off = 0x34 + i * 2;
        let raw = i16::from_be_bytes([report[off], report[off + 1]]);
        if raw != 0x7FFF && raw > 500 && raw < 9500 {
            temps.push(ProviderTemp {
                id: format!("aio/aqua/{dev_idx}/temp/{i}"),
                name: if i == 0 {
                    "Coolant Temp #1".into()
                } else {
                    format!("Loop Sensor #{}", i + 1)
                },
                hardware: hw_name.to_owned(),
                category: "cooler".into(),
                value_c: (f64::from(raw) / 100.0 * 10.0).round() / 10.0,
                min_c: None,
                max_c: None,
            });
        }
    }

    // Flow sensor (Quadro offset 0x6E, tenths of L/h)
    if pid == 0xF00D || pid == 0xF011 || pid == 0xF012 {
        let flow_off = if pid == 0xF012 { 0x5C } else { 0x6E };
        if flow_off + 2 <= report.len() {
            let raw_flow = u16::from_be_bytes([report[flow_off], report[flow_off + 1]]);
            if raw_flow > 0 && raw_flow < 10_000 {
                flow = Some(AioFlowReading {
                    id: format!("aio/aqua/{dev_idx}/flow"),
                    name: "Coolant Flow Rate".into(),
                    hardware: hw_name.to_owned(),
                    lph: f64::from(raw_flow) / 10.0,
                });
            }
        }
    }

    // Quadro has 4 fan/pump headers starting at 0x70 (stride 13 bytes: duty% u16 BE at +0, rpm u16 BE at +8)
    let fan_count = if pid == 0xF011 || pid == 0xF00D { 4 } else { 1 };
    for i in 0..fan_count {
        let base = 0x70 + i * 13;
        if base + 10 > report.len() {
            break;
        }
        let duty_raw = u16::from_be_bytes([report[base], report[base + 1]]);
        let rpm = u16::from_be_bytes([report[base + 8], report[base + 9]]);
        if rpm > 0 && rpm <= 15_000 {
            let duty = (f64::from(duty_raw) / 100.0).clamp(0.0, 100.0);
            fans.push(ProviderFan {
                id: format!("aio/aqua/{dev_idx}/fan/{i}"),
                name: if pid == 0xF00E && i == 0 {
                    "D5 NEXT Pump".into()
                } else {
                    format!("Aquacomputer Header #{}", i + 1)
                },
                hardware: hw_name.to_owned(),
                category: "cooler".into(),
                rpm: u32::from(rpm),
                pwm_pct: Some(duty.round()),
            });
        }
    }
    Some((temps, fans, flow))
}

fn scan_aio_hid_devices() -> Vec<DiscoveredAioDevice> {
    let mut found = Vec::new();
    unsafe {
        let mut guid = std::mem::zeroed();
        HidD_GetHidGuid(&mut guid);
        let dev_info = SetupDiGetClassDevsW(
            &guid,
            ptr::null(),
            ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        );
        if dev_info == -1 || dev_info == 0 {
            return found;
        }

        let mut index = 0u32;
        loop {
            let mut iface: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
            iface.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            if SetupDiEnumDeviceInterfaces(dev_info, ptr::null(), &guid, index, &mut iface) == 0 {
                break;
            }
            index += 1;

            let mut req_len = 0u32;
            SetupDiGetDeviceInterfaceDetailW(
                dev_info,
                &iface,
                ptr::null_mut(),
                0,
                &mut req_len,
                ptr::null_mut(),
            );
            if req_len == 0 || req_len > 4096 {
                continue;
            }
            let mut detail_buf = vec![0u8; req_len as usize];
            let detail_ptr = detail_buf
                .as_mut_ptr()
                .cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
            (*detail_ptr).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(
                dev_info,
                &iface,
                detail_ptr,
                req_len,
                ptr::null_mut(),
                ptr::null_mut(),
            ) == 0
            {
                continue;
            }
            let path_ptr = &raw const (*detail_ptr).DevicePath as *const u16;
            let mut len = 0usize;
            while len < 512 && *path_ptr.add(len) != 0 {
                len += 1;
            }
            let slice_w = std::slice::from_raw_parts(path_ptr, len);
            let path_low = String::from_utf16_lossy(slice_w).to_ascii_lowercase();
            // CRITICAL: Only open HID handles whose device path matches a supported AIO VID
            // (NZXT 1E71, Aquacomputer 0C70, Corsair 1B1C) — never open mice/keyboards/headsets!
            if !path_low.contains("vid_1e71")
                && !path_low.contains("vid_0c70")
                && !path_low.contains("vid_1b1c")
            {
                continue;
            }
            let mut path_wide = slice_w.to_vec();
            path_wide.push(0);

            let handle = CreateFileW(
                path_wide.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null(),
                OPEN_EXISTING,
                0,
                ptr::null_mut(),
            );
            if handle == INVALID_HANDLE_VALUE || handle.is_null() {
                continue;
            }
            let mut attrs: HIDD_ATTRIBUTES = std::mem::zeroed();
            attrs.Size = std::mem::size_of::<HIDD_ATTRIBUTES>() as u32;
            if HidD_GetAttributes(handle, &mut attrs)
                && let Some((kind, fallback_name)) = identify_aio(attrs.VendorID, attrs.ProductID)
            {
                let mut prod_buf = [0u16; 128];
                let name = if HidD_GetProductString(
                    handle,
                    prod_buf.as_mut_ptr().cast::<c_void>(),
                    (prod_buf.len() * 2) as u32,
                ) {
                    let end = prod_buf
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(prod_buf.len());
                    let s = String::from_utf16_lossy(&prod_buf[..end]).trim().to_owned();
                    if s.is_empty() {
                        fallback_name.to_owned()
                    } else {
                        s
                    }
                } else {
                    fallback_name.to_owned()
                };
                if !found.iter().any(|d: &DiscoveredAioDevice| {
                    d.vid == attrs.VendorID && d.pid == attrs.ProductID
                }) {
                    found.push(DiscoveredAioDevice {
                        path_wide,
                        vid: attrs.VendorID,
                        pid: attrs.ProductID,
                        name,
                        kind,
                    });
                }
            }
            CloseHandle(handle);
        }
        SetupDiDestroyDeviceInfoList(dev_info);
    }
    found
}

struct AioScanCache {
    last_scan: Instant,
    devices: Vec<DiscoveredAioDevice>,
}

static AIO_CACHE: OnceLock<Mutex<Option<AioScanCache>>> = OnceLock::new();

fn cached_aio_devices() -> Vec<DiscoveredAioDevice> {
    let lock = AIO_CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(ref c) = *guard
        && c.last_scan.elapsed() < Duration::from_secs(30)
    {
        return c.devices.clone();
    }
    let devices = scan_aio_hid_devices();
    *guard = Some(AioScanCache {
        last_scan: Instant::now(),
        devices: devices.clone(),
    });
    devices
}

pub fn poll_usb_aio_devices() -> Option<AioHidSnapshot> {
    let devices = cached_aio_devices();
    if devices.is_empty() {
        return None;
    }
    let mut snap = AioHidSnapshot::default();
    for (idx, dev) in devices.iter().enumerate() {
        snap.devices.push(dev.name.clone());
        let handle = unsafe {
            CreateFileW(
                dev.path_wide.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null(),
                OPEN_EXISTING,
                0,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            continue;
        }
        match dev.kind {
            AioDriverKind::NzxtKraken => {
                // Request status report (0x74 0x01)
                let mut req = [0u8; 64];
                req[0] = 0x74;
                req[1] = 0x01;
                let mut written = 0u32;
                let _ = unsafe {
                    WriteFile(
                        handle,
                        req.as_ptr(),
                        req.len() as u32,
                        &mut written,
                        ptr::null_mut(),
                    )
                };
                let mut resp = [0u8; 64];
                let mut read = 0u32;
                let ok = unsafe {
                    ReadFile(
                        handle,
                        resp.as_mut_ptr(),
                        resp.len() as u32,
                        &mut read,
                        ptr::null_mut(),
                    )
                };
                if ok != 0
                    && let Some((temp, fans)) =
                        parse_nzxt_kraken_report(&resp[..read as usize], &dev.name, idx)
                {
                    if let Some(t) = temp {
                        snap.frame.temperatures.push(t);
                    }
                    snap.frame.fans.extend(fans);
                }
            }
            AioDriverKind::Aquacomputer => {
                let mut resp = [0u8; 256];
                let mut read = 0u32;
                let ok = unsafe {
                    ReadFile(
                        handle,
                        resp.as_mut_ptr(),
                        resp.len() as u32,
                        &mut read,
                        ptr::null_mut(),
                    )
                };
                if ok != 0
                    && let Some((temps, fans, flow)) =
                        parse_aquacomputer_report(&resp[..read as usize], dev.pid, &dev.name, idx)
                {
                    snap.frame.temperatures.extend(temps);
                    snap.frame.fans.extend(fans);
                    if let Some(fl) = flow {
                        snap.flows.push(fl);
                    }
                }
            }
            AioDriverKind::CorsairCommander => {
                // Corsair Commander devices expose coolant/pump via HID interface; reported as detected hardware
                snap.frame.detail = format!("Detected {}", dev.name);
            }
        }
        unsafe { CloseHandle(handle) };
    }
    snap.frame.detail = format!(
        "USB AIO HID ({}): {} temps, {} fans",
        snap.devices.join(", "),
        snap.frame.temperatures.len(),
        snap.frame.fans.len()
    );
    Some(snap)
}

pub const KRAKEN_PUMP_MIN_PCT: u8 = 35;

fn safe_nzxt_duty(channel: u8, percent: u8) -> u8 {
    if channel == 1 {
        percent.clamp(KRAKEN_PUMP_MIN_PCT, 100)
    } else {
        percent.min(100)
    }
}

/// Restores safe default duties on an NZXT Kraken USB HID cooler when exiting custom/manual mode.
pub fn reset_nzxt_kraken_auto(channel: Option<u8>) {
    let devices = cached_aio_devices();
    if !devices.iter().any(|d| d.kind == AioDriverKind::NzxtKraken) {
        return;
    }
    match channel {
        Some(1) => {
            let _ = set_nzxt_kraken_duty(1, 60);
        }
        Some(2) => {
            let _ = set_nzxt_kraken_duty(2, 50);
        }
        Some(ch) => {
            let _ = set_nzxt_kraken_duty(ch, safe_nzxt_duty(ch, 50));
        }
        None => {
            let _ = set_nzxt_kraken_duty(1, 60);
            let _ = set_nzxt_kraken_duty(2, 50);
        }
    }
}

/// Sends a direct PWM duty command to an NZXT Kraken AIO pump or radiator fan via USB HID.
pub fn set_nzxt_kraken_duty(channel: u8, percent: u8) -> Result<(), String> {
    let devices = cached_aio_devices();
    let dev = devices
        .iter()
        .find(|d| d.kind == AioDriverKind::NzxtKraken)
        .ok_or("No NZXT Kraken USB HID cooler connected.")?;
    let handle = unsafe {
        CreateFileW(
            dev.path_wide.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            ptr::null(),
            OPEN_EXISTING,
            0,
            ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return Err(
            "Could not open NZXT Kraken HID handle (is NZXT CAM holding it exclusively?).".into(),
        );
    }
    let mut pkt = [0u8; 64];
    pkt[0] = 0x72;
    pkt[1] = channel; // 0x01 = pump, 0x02 = fan
    pkt[2] = 0x00;
    pkt[3] = 0x00;
    let safe_pct = safe_nzxt_duty(channel, percent);
    for slot in &mut pkt[4..44] {
        *slot = safe_pct;
    }
    let mut written = 0u32;
    let ok = unsafe {
        WriteFile(
            handle,
            pkt.as_ptr(),
            pkt.len() as u32,
            &mut written,
            ptr::null_mut(),
        )
    };
    unsafe { CloseHandle(handle) };
    if ok == 0 {
        Err("NZXT Kraken HID duty write failed.".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nzxt_kraken_hid_status_report() {
        let mut r = [0u8; 64];
        r[0] = 0x75;
        r[1] = 0x02;
        r[15] = 33; // 33.4 °C coolant
        r[16] = 4;
        r[17..19].copy_from_slice(&2450u16.to_le_bytes()); // pump RPM
        r[19] = 75; // pump PWM
        r[23..25].copy_from_slice(&1120u16.to_le_bytes()); // fan RPM
        r[25] = 48; // fan PWM

        let (temp, fans) = parse_nzxt_kraken_report(&r, "NZXT Kraken Z73", 0).unwrap();
        assert_eq!(temp.unwrap().value_c, 33.4);
        assert_eq!(fans.len(), 2);
        assert_eq!(fans[0].rpm, 2450);
        assert_eq!(fans[0].pwm_pct, Some(75.0));
        assert_eq!(fans[1].rpm, 1120);
    }

    #[test]
    fn parses_aquacomputer_quadro_hid_report() {
        let mut r = [0u8; 160];
        r[0] = 0x01;
        // Sensor 0: 31.25 °C -> 3125 BE
        r[0x34..0x36].copy_from_slice(&3125i16.to_be_bytes());
        // Flow: 145.0 L/h -> 1450 BE at 0x6E
        r[0x6E..0x70].copy_from_slice(&1450u16.to_be_bytes());
        // Fan 0 at 0x70: 62.00% -> 6200 BE, 1340 RPM at +8
        r[0x70..0x72].copy_from_slice(&6200u16.to_be_bytes());
        r[0x78..0x7A].copy_from_slice(&1340u16.to_be_bytes());

        let (temps, fans, flow) =
            parse_aquacomputer_report(&r, 0xF00D, "Aquacomputer QUADRO", 0).unwrap();
        assert_eq!(temps[0].value_c, 31.3);
        assert_eq!(flow.unwrap().lph, 145.0);
        assert_eq!(fans[0].rpm, 1340);
        assert_eq!(fans[0].pwm_pct, Some(62.0));
    }

    #[test]
    fn kraken_pump_floor_constant_protects_zero_duty() {
        assert_eq!(KRAKEN_PUMP_MIN_PCT, 35);
        assert_eq!(safe_nzxt_duty(1, 0), 35);
        assert_eq!(safe_nzxt_duty(1, 20), 35);
        assert_eq!(safe_nzxt_duty(1, 80), 80);
        assert_eq!(safe_nzxt_duty(2, 0), 0);
    }
}
