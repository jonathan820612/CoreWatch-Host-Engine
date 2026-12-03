//! Shared short-TTL PnP & WMI snapshot bus.
//!
//! Deduplicates overlapping `Win32_PnPEntity` and `Win32_PnPSignedDriver` WMI queries across
//! System Devices (`devices_tree.rs`), Gaming & Wireless Device Manager (`gamepad.rs`), and
//! future hardware consumers. Concurrent callers coalesce onto a single WMI pass and share
//! immutable `Arc` snapshots; hardware mutations call `invalidate()`, and tray minimize calls
//! `clear_cache()` to release memory immediately.

use crate::{
    details::{number, rows, text},
    devices::ComApartment,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
use wmi::WMIConnection;

const PNP_ENTITIES_TTL: Duration = Duration::from_secs(8);
const SIGNED_DRIVERS_TTL: Duration = Duration::from_secs(15);

#[derive(Debug, Clone)]
pub struct PnpEntity {
    pub name: String,
    pub pnp_class: String,
    pub manufacturer: String,
    pub device_id: String,
    pub error_code: u64,
    #[allow(dead_code)]
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct SignedDriverMeta {
    pub class: String,
    pub manufacturer: String,
    pub version: String,
    pub raw_date: String,
}

struct Cached<T> {
    captured_at: Instant,
    data: Arc<T>,
}

type DriverMap = HashMap<String, SignedDriverMeta>;

static ENTITIES_CACHE: OnceLock<Mutex<Option<Cached<Vec<PnpEntity>>>>> = OnceLock::new();
static DRIVERS_CACHE: OnceLock<Mutex<Option<Cached<DriverMap>>>> = OnceLock::new();

fn fetch_pnp_entities_live() -> Vec<PnpEntity> {
    let _com = ComApartment::enter();
    let wmi = WMIConnection::new().ok();
    rows(
        wmi.as_ref(),
        "SELECT Name, PNPClass, Manufacturer, DeviceID, ConfigManagerErrorCode, Status FROM Win32_PnPEntity WHERE Name IS NOT NULL",
    )
    .iter()
    .filter_map(|row| {
        let name = text(row, "Name")?.to_owned();
        Some(PnpEntity {
            name,
            pnp_class: text(row, "PNPClass").unwrap_or("").to_owned(),
            manufacturer: text(row, "Manufacturer").unwrap_or("Generic").to_owned(),
            device_id: text(row, "DeviceID").unwrap_or("").to_owned(),
            error_code: number(row, "ConfigManagerErrorCode").unwrap_or(0),
            status: text(row, "Status").unwrap_or("").to_owned(),
        })
    })
    .collect()
}

fn fetch_signed_drivers_live() -> HashMap<String, SignedDriverMeta> {
    let _com = ComApartment::enter();
    let wmi = WMIConnection::new().ok();
    let mut map = HashMap::new();
    for row in rows(
        wmi.as_ref(),
        "SELECT DeviceClass, Manufacturer, DriverVersion, DriverDate, DeviceID FROM Win32_PnPSignedDriver",
    ) {
        let Some(id) = text(&row, "DeviceID") else {
            continue;
        };
        map.insert(
            id.to_ascii_lowercase(),
            SignedDriverMeta {
                class: text(&row, "DeviceClass").unwrap_or("Other").to_owned(),
                manufacturer: text(&row, "Manufacturer").unwrap_or("Generic").to_owned(),
                version: text(&row, "DriverVersion").unwrap_or("—").to_owned(),
                raw_date: text(&row, "DriverDate").unwrap_or("").to_owned(),
            },
        );
    }
    map
}

/// Returns a shared short-TTL snapshot of all `Win32_PnPEntity` devices.
pub fn pnp_entities(force_refresh: bool) -> Arc<Vec<PnpEntity>> {
    let lock = ENTITIES_CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if !force_refresh
        && let Some(cached) = guard.as_ref()
        && cached.captured_at.elapsed() < PNP_ENTITIES_TTL
    {
        return cached.data.clone();
    }
    let fresh = Arc::new(fetch_pnp_entities_live());
    *guard = Some(Cached {
        captured_at: Instant::now(),
        data: fresh.clone(),
    });
    fresh
}

/// Filters the shared `Win32_PnPEntity` snapshot in memory by `PNPClass` (case-insensitive).
pub fn pnp_entities_by_classes(classes: &[&str], force_refresh: bool) -> Vec<PnpEntity> {
    let all = pnp_entities(force_refresh);
    filter_entities_by_classes(&all, classes)
}

fn filter_entities_by_classes(entities: &[PnpEntity], classes: &[&str]) -> Vec<PnpEntity> {
    entities
        .iter()
        .filter(|e| {
            classes
                .iter()
                .any(|c| e.pnp_class.eq_ignore_ascii_case(c))
        })
        .cloned()
        .collect()
}

/// Returns a shared short-TTL snapshot of `Win32_PnPSignedDriver` metadata keyed by lowercased `DeviceID`.
pub fn signed_drivers(force_refresh: bool) -> Arc<HashMap<String, SignedDriverMeta>> {
    let lock = DRIVERS_CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if !force_refresh
        && let Some(cached) = guard.as_ref()
        && cached.captured_at.elapsed() < SIGNED_DRIVERS_TTL
    {
        return cached.data.clone();
    }
    let fresh = Arc::new(fetch_signed_drivers_live());
    *guard = Some(Cached {
        captured_at: Instant::now(),
        data: fresh.clone(),
    });
    fresh
}

/// Invalidates all cached PnP/WMI snapshots (call after hardware changes, BT unpair, or rescan).
pub fn invalidate() {
    clear_cache();
}

/// Releases cached PnP/WMI snapshots to reclaim memory (e.g. when minimizing to tray).
pub fn clear_cache() {
    if let Some(lock) = ENTITIES_CACHE.get() {
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    if let Some(lock) = DRIVERS_CACHE.get() {
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_filter_matches_case_insensitively() {
        let sample = vec![
            PnpEntity {
                name: "Xbox Wireless Controller".into(),
                pnp_class: "HIDClass".into(),
                manufacturer: "Microsoft".into(),
                device_id: "HID\\VID_045E".into(),
                error_code: 0,
                status: "OK".into(),
            },
            PnpEntity {
                name: "PCI Express Root Port".into(),
                pnp_class: "System".into(),
                manufacturer: "Intel".into(),
                device_id: "PCI\\VEN_8086".into(),
                error_code: 0,
                status: "OK".into(),
            },
            PnpEntity {
                name: "Intel Wireless Bluetooth".into(),
                pnp_class: "bluetooth".into(),
                manufacturer: "Intel".into(),
                device_id: "USB\\VID_8087".into(),
                error_code: 0,
                status: "OK".into(),
            },
        ];
        let matched = filter_entities_by_classes(&sample, &["HIDClass", "Bluetooth"]);
        assert_eq!(matched.len(), 2);
        assert_eq!(matched[0].name, "Xbox Wireless Controller");
        assert_eq!(matched[1].name, "Intel Wireless Bluetooth");
    }

    #[test]
    fn cache_seed_and_invalidate_clears_entries() {
        let lock = ENTITIES_CACHE.get_or_init(|| Mutex::new(None));
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = Some(Cached {
            captured_at: Instant::now(),
            data: Arc::new(vec![PnpEntity {
                name: "Cached Test Device".into(),
                pnp_class: "HIDClass".into(),
                manufacturer: "Test".into(),
                device_id: "HID\\TEST".into(),
                error_code: 0,
                status: "OK".into(),
            }]),
        });
        let hit = pnp_entities(false);
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].name, "Cached Test Device");
        invalidate();
        assert!(lock.lock().unwrap_or_else(|e| e.into_inner()).is_none());
    }
}
