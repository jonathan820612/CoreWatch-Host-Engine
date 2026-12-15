use serde::{Deserialize, Serialize};
use windows::Win32::{
    Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
    Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1},
    Media::Audio::{
        DEVICE_STATE_ACTIVE, DEVICE_STATE_NOTPRESENT, DEVICE_STATE_UNPLUGGED, EDataFlow, ERole,
        IDeviceTopology, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eAll, eCapture,
        eCommunications, eConsole, eMultimedia, eRender,
    },
    NetworkManagement::WindowsFirewall::{
        INetFwPolicy2, NET_FW_MODIFY_STATE_OK, NET_FW_PROFILE_TYPE2, NET_FW_PROFILE2_ALL,
        NET_FW_PROFILE2_DOMAIN, NET_FW_PROFILE2_PRIVATE, NET_FW_PROFILE2_PUBLIC, NetFwPolicy2,
    },
    System::Com::{
        CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize, STGM_READ,
        StructuredStorage::{PropVariantClear, PropVariantToStringAlloc},
    },
};
use windows::core::BSTR;

pub struct ComApartment;

impl ComApartment {
    pub fn enter() -> Option<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .is_ok()
                .then_some(Self)
        }
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

pub struct Gpu {
    pub name: String,
    pub dedicated: usize,
    pub high: u32,
    pub low: u32,
    pub single: bool,
}

pub fn gpu() -> Option<Gpu> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut best: Option<Gpu> = None;
        let mut candidates = 0;
        for index in 0.. {
            let Ok(adapter) = factory.EnumAdapters1(index) else {
                break;
            };
            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            candidates += 1;
            if best
                .as_ref()
                .is_some_and(|gpu| gpu.dedicated >= desc.DedicatedVideoMemory)
            {
                continue;
            }
            let length = desc
                .Description
                .iter()
                .position(|&ch| ch == 0)
                .unwrap_or(desc.Description.len());
            best = Some(Gpu {
                name: String::from_utf16_lossy(&desc.Description[..length]),
                dedicated: desc.DedicatedVideoMemory,
                high: desc.AdapterLuid.HighPart as u32,
                low: desc.AdapterLuid.LowPart,
                single: false,
            });
        }
        best.map(|mut gpu| {
            gpu.single = candidates == 1;
            gpu
        })
    }
}

pub fn audio() -> (Option<String>, Option<String>) {
    let Ok(enumerator) = (unsafe {
        CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)
    }) else {
        return (None, None);
    };
    (
        endpoint(&enumerator, eRender),
        endpoint(&enumerator, eCapture),
    )
}

fn endpoint(enumerator: &IMMDeviceEnumerator, flow: EDataFlow) -> Option<String> {
    unsafe {
        let device = enumerator.GetDefaultAudioEndpoint(flow, eMultimedia).ok()?;
        device_friendly_name(&device)
    }
}

fn device_friendly_name(device: &IMMDevice) -> Option<String> {
    unsafe {
        let store = device.OpenPropertyStore(STGM_READ).ok()?;
        let mut value = store.GetValue(&PKEY_Device_FriendlyName).ok()?;
        let result = PropVariantToStringAlloc(&value);
        let _ = PropVariantClear(&mut value);
        let text = result.ok()?;
        let name = text.to_string().ok();
        CoTaskMemFree(Some(text.as_ptr().cast()));
        name
    }
}

fn device_id_string(device: &IMMDevice) -> Option<String> {
    unsafe {
        let raw = device.GetId().ok()?;
        let id = raw.to_string().ok();
        CoTaskMemFree(Some(raw.as_ptr().cast()));
        id
    }
}

#[derive(Debug, Clone)]
pub struct AudioEndpoint {
    pub id: String,
    pub name: String,
    pub default: bool,
}

#[derive(Debug, Clone)]
pub struct AudioDeviceList {
    pub outputs: Vec<AudioEndpoint>,
}

pub fn audio_devices() -> Result<AudioDeviceList, String> {
    let _com = ComApartment::enter();
    let enumerator: IMMDeviceEnumerator = unsafe {
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("Audio enumerator unavailable: {e}"))?
    };
    let default_id = unsafe {
        enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ok()
    }
    .and_then(|d| device_id_string(&d));
    let collection = unsafe {
        enumerator
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .map_err(|e| format!("Failed enumerating audio outputs: {e}"))?
    };
    let count = unsafe { collection.GetCount().unwrap_or(0) };
    let mut outputs = Vec::new();
    for i in 0..count {
        let Ok(dev) = (unsafe { collection.Item(i) }) else {
            continue;
        };
        let Some(id) = device_id_string(&dev) else {
            continue;
        };
        let Some(name) = device_friendly_name(&dev) else {
            continue;
        };
        let is_default = default_id.as_deref() == Some(id.as_str());
        outputs.push(AudioEndpoint {
            id,
            name,
            default: is_default,
        });
    }
    Ok(AudioDeviceList { outputs })
}

fn device_instance_id(device: &IMMDevice) -> Option<String> {
    use windows::Win32::Foundation::PROPERTYKEY;
    // DEVPKEY_Device_InstanceId {78c34fc8-104a-4aca-9ea4-524d52996e57}, pid 256
    const PKEY_DEVICE_INSTANCE_ID: PROPERTYKEY = PROPERTYKEY {
        fmtid: windows::core::GUID::from_u128(0x78c34fc8_104a_4aca_9ea4_524d52996e57),
        pid: 256,
    };
    unsafe {
        let store = device.OpenPropertyStore(STGM_READ).ok()?;
        let mut value = store.GetValue(&PKEY_DEVICE_INSTANCE_ID).ok()?;
        let result = PropVariantToStringAlloc(&value);
        let _ = PropVariantClear(&mut value);
        let text = result.ok()?;
        let id = text.to_string().ok();
        CoTaskMemFree(Some(text.as_ptr().cast()));
        id
    }
}

/// Sends official Windows Bluetooth Audio `KSPROPERTY_ONESHOT_RECONNECT` or
/// `KSPROPERTY_ONESHOT_DISCONNECT` via `IKsControl` to all MMDevice audio filters
/// belonging to a paired Bluetooth MAC address (A2DP stereo + HFP hands-free).
pub fn bluetooth_audio_control(
    address_hex: &str,
    device_name: Option<&str>,
    connect: bool,
) -> Result<usize, String> {
    use std::ffi::c_void;
    use windows::core::{GUID, HRESULT, Interface, PCWSTR};

    // IID_IKsControl {28F54685-06FD-11D2-B27A-00A0C9223196}
    const IID_IKS_CONTROL: GUID = GUID::from_u128(0x28f54685_06fd_11d2_b27a_00a0c9223196);
    // KSPROPSETID_BtAudio {7FA06C40-B8F6-4C7E-8556-E8C33A12E54D}
    const KSPROPSETID_BT_AUDIO: GUID = GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d);
    // ksmedia.h: typedef enum { KSPROPERTY_ONESHOT_RECONNECT = 0, KSPROPERTY_ONESHOT_DISCONNECT = 1 } KSPROPERTY_BTAUDIO;
    const KSPROPERTY_ONESHOT_RECONNECT: u32 = 0;
    const KSPROPERTY_ONESHOT_DISCONNECT: u32 = 1;
    const KSPROPERTY_TYPE_GET: u32 = 1;

    #[repr(C)]
    struct KsProperty {
        set: GUID,
        id: u32,
        flags: u32,
    }

    #[repr(C)]
    struct IKsControlVtbl {
        query_interface: usize,
        add_ref: usize,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        ks_property: unsafe extern "system" fn(
            *mut c_void,
            *const KsProperty,
            u32,
            *mut c_void,
            u32,
            *mut u32,
        ) -> HRESULT,
    }

    let mac_upper: String = address_hex
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect::<String>()
        .to_ascii_uppercase();
    if mac_upper.len() != 12 {
        return Err("Bluetooth MAC address must be 12 hex characters.".into());
    }
    let name_lower = device_name
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| s.len() >= 3);

    let _com = ComApartment::enter();
    let enumerator: IMMDeviceEnumerator = unsafe {
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("Audio enumerator unavailable: {e}"))?
    };
    let mask = windows::Win32::Media::Audio::DEVICE_STATE(
        DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0 | DEVICE_STATE_NOTPRESENT.0,
    );
    let collection = unsafe {
        enumerator
            .EnumAudioEndpoints(eAll, mask)
            .map_err(|e| format!("Failed enumerating Bluetooth audio endpoints: {e}"))?
    };
    let count = unsafe { collection.GetCount().unwrap_or(0) };
    let prop = KsProperty {
        set: KSPROPSETID_BT_AUDIO,
        id: if connect {
            KSPROPERTY_ONESHOT_RECONNECT
        } else {
            KSPROPERTY_ONESHOT_DISCONNECT
        },
        flags: KSPROPERTY_TYPE_GET,
    };

    let mut seen_adapters = std::collections::HashSet::new();
    let mut triggered = 0usize;

    for i in 0..count {
        let Ok(endpoint) = (unsafe { collection.Item(i) }) else {
            continue;
        };
        let Ok(topology) = (unsafe { endpoint.Activate::<IDeviceTopology>(CLSCTX_ALL, None) })
        else {
            continue;
        };
        let Ok(connector) = (unsafe { topology.GetConnector(0) }) else {
            continue;
        };
        // Endpoint connector -> connected KS adapter device ID (e.g. {2}.\\?\bthenum#... or bthhfenum#...)
        let Ok(adapter_pwstr) = (unsafe { connector.GetDeviceIdConnectedTo() }) else {
            continue;
        };
        let adapter_id_str = unsafe { adapter_pwstr.to_string().unwrap_or_default() };
        let adapter_dev = unsafe { enumerator.GetDevice(PCWSTR(adapter_pwstr.as_ptr())).ok() };
        unsafe { CoTaskMemFree(Some(adapter_pwstr.as_ptr().cast())) };
        let Some(adapter_dev) = adapter_dev else {
            continue;
        };
        if !seen_adapters.insert(adapter_id_str.clone()) {
            continue;
        }

        let inst_id = device_instance_id(&adapter_dev)
            .unwrap_or_default()
            .to_ascii_uppercase();
        let ep_inst_id = device_instance_id(&endpoint)
            .unwrap_or_default()
            .to_ascii_uppercase();
        let adapter_upper = adapter_id_str.to_ascii_uppercase();
        let norm_hex =
            |s: &str| -> String { s.chars().filter(|c| c.is_ascii_alphanumeric()).collect() };
        let inst_compact = norm_hex(&inst_id);
        let ep_compact = norm_hex(&ep_inst_id);
        let adapter_compact = norm_hex(&adapter_upper);
        let mac_match = inst_compact.contains(&mac_upper)
            || ep_compact.contains(&mac_upper)
            || adapter_compact.contains(&mac_upper);
        let is_bt_filter = inst_id.contains("BTHENUM")
            || inst_id.contains("BTHHFENUM")
            || ep_inst_id.contains("BTHENUM")
            || ep_inst_id.contains("BTHHFENUM")
            || adapter_upper.contains("BTHENUM")
            || adapter_upper.contains("BTHHFENUM");
        let name_match = !mac_match
            && is_bt_filter
            && name_lower.as_deref().is_some_and(|want| {
                device_friendly_name(&endpoint)
                    .map(|n| n.to_ascii_lowercase())
                    .is_some_and(|ep| {
                        if ep.contains(want) || want.contains(ep.as_str()) {
                            return true;
                        }
                        let want_words: Vec<&str> = want
                            .split(|c: char| !c.is_ascii_alphanumeric())
                            .filter(|w| w.len() >= 3)
                            .collect();
                        !want_words.is_empty() && want_words.iter().all(|w| ep.contains(w))
                    })
            });
        if !mac_match && !name_match {
            continue;
        }

        unsafe {
            let mut ks_ptr: *mut c_void = std::ptr::null_mut();
            let hr = (Interface::vtable(&adapter_dev).Activate)(
                Interface::as_raw(&adapter_dev),
                &IID_IKS_CONTROL,
                CLSCTX_ALL,
                std::ptr::null(),
                &mut ks_ptr,
            );
            if hr.is_ok() && !ks_ptr.is_null() {
                let vtbl = &*(*(ks_ptr as *const *const IKsControlVtbl));
                let mut returned = 0u32;
                let ks_hr = (vtbl.ks_property)(
                    ks_ptr,
                    &prop,
                    std::mem::size_of::<KsProperty>() as u32,
                    std::ptr::null_mut(),
                    0,
                    &mut returned,
                );
                (vtbl.release)(ks_ptr);
                if ks_hr.is_ok() {
                    triggered += 1;
                }
            }
        }
    }

    Ok(triggered)
}

/// Switches the active Windows default audio playback device via the standard
/// undocumented `IPolicyConfig` COM interface (`CPolicyConfigClient`).
pub fn set_default_audio_output(endpoint_id: &str) -> Result<(), String> {
    use std::ffi::c_void;
    use windows::core::{GUID, HRESULT, IUnknown, PCWSTR};

    if endpoint_id.trim().is_empty() || endpoint_id.contains('\0') {
        return Err("Invalid audio endpoint identifier.".into());
    }

    // CLSID_CPolicyConfigClient {870af99c-171d-4f9e-af0d-e63df40c2bc9}
    const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    // IID_IPolicyConfig {f8679f50-850a-41cf-9c72-430f290290c8}
    const IID_POLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

    #[repr(C)]
    struct PolicyConfigVtbl {
        // IUnknown (0..=2)
        query_interface: usize,
        add_ref: usize,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        // IPolicyConfig methods 3..=12
        _unused: [usize; 10],
        // Method 13: SetDefaultEndpoint(PCWSTR wszDeviceId, ERole eRole) -> HRESULT
        set_default_endpoint: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT,
    }

    let _com = ComApartment::enter();
    let unknown: IUnknown = unsafe {
        CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("Could not initialize Windows Audio PolicyConfig: {e}"))?
    };
    let mut iface: *mut c_void = std::ptr::null_mut();
    let qi_hr = unsafe {
        (windows::core::Interface::vtable(&unknown).QueryInterface)(
            windows::core::Interface::as_raw(&unknown),
            &IID_POLICY_CONFIG,
            &mut iface,
        )
    };
    if qi_hr.is_err() || iface.is_null() {
        return Err("Windows Audio PolicyConfig interface is unavailable on this OS build.".into());
    }

    let wide: Vec<u16> = endpoint_id.encode_utf16().chain(Some(0)).collect();
    let vtbl = unsafe { &*(*(iface as *const *const PolicyConfigVtbl)) };
    let mut last_err = None;
    for role in [eConsole, eMultimedia, eCommunications] {
        let hr = unsafe { (vtbl.set_default_endpoint)(iface, PCWSTR(wide.as_ptr()), role) };
        if hr.is_err() {
            last_err = Some(hr);
        }
    }
    unsafe { (vtbl.release)(iface) };

    if let Some(hr) = last_err {
        Err(format!("Windows rejected switching audio output ({hr})."))
    } else {
        Ok(())
    }
}

const FIREWALL_PROFILES: [(NET_FW_PROFILE_TYPE2, &str); 3] = [
    (NET_FW_PROFILE2_DOMAIN, "Domain"),
    (NET_FW_PROFILE2_PRIVATE, "Private"),
    (NET_FW_PROFILE2_PUBLIC, "Public"),
];

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirewallGroup {
    Discovery,
    Sharing,
}

impl FirewallGroup {
    fn resource(self) -> BSTR {
        // Built-in indirect names from the firewall rule store, independent of Windows UI language.
        BSTR::from(match self {
            Self::Discovery => "@FirewallAPI.dll,-32752",
            Self::Sharing => "@FirewallAPI.dll,-28502",
        })
    }

    fn label(self) -> &'static str {
        match self {
            Self::Discovery => "Network Discovery",
            Self::Sharing => "File and Printer Sharing",
        }
    }
}

pub struct Firewall {
    policy: INetFwPolicy2,
    active: i32,
}

impl Firewall {
    pub fn read() -> windows::core::Result<Self> {
        let policy: INetFwPolicy2 =
            unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)? };
        let active = unsafe { policy.CurrentProfileTypes()? };
        Ok(Self { policy, active })
    }

    pub fn status(&self) -> Option<String> {
        let mut states = Vec::new();
        for (profile, label) in FIREWALL_PROFILES {
            if self.active & profile.0 != 0 {
                let state = unsafe { self.policy.get_FirewallEnabled(profile).ok()? };
                states.push(format!(
                    "{label} {}",
                    if state.0 != 0 { "on" } else { "off" }
                ));
            }
        }
        (!states.is_empty()).then(|| states.join(" · "))
    }

    pub fn group_status(&self, group: FirewallGroup) -> Option<&'static str> {
        let group = group.resource();
        let mut enabled = 0;
        let mut disabled = 0;
        for (profile, _) in FIREWALL_PROFILES {
            if self.active & profile.0 != 0 {
                if unsafe { self.policy.IsRuleGroupEnabled(profile.0, &group).ok()? }.0 != 0 {
                    enabled += 1;
                } else {
                    disabled += 1;
                }
            }
        }
        match (enabled, disabled) {
            (0, 0) => None,
            (0, _) => Some("Off"),
            (_, 0) => Some("On"),
            _ => Some("Mixed"),
        }
    }
}

pub fn set_firewall_group(group: FirewallGroup, enabled: bool) -> Result<(), String> {
    let label = group.label();
    if !crate::native::elevated() {
        return Err(format!(
            "Restart CoreWatch as administrator to change {label}."
        ));
    }
    let _com = ComApartment::enter().ok_or("Could not initialize Windows Firewall access.")?;
    let problem = |error| format!("Could not change {label}. {error}");
    let firewall = Firewall::read().map_err(problem)?;
    let group = group.resource();
    unsafe {
        if firewall.policy.LocalPolicyModifyState().map_err(problem)? != NET_FW_MODIFY_STATE_OK {
            return Err(format!(
                "Windows Firewall policy prevents a local change to {label}."
            ));
        }
        // The PowerShell dashboard changes the built-in group across all profiles.
        firewall
            .policy
            .EnableRuleGroup(NET_FW_PROFILE2_ALL.0, &group, enabled.into())
            .map_err(problem)?;
        for (profile, name) in FIREWALL_PROFILES {
            let result = firewall
                .policy
                .IsRuleGroupEnabled(profile.0, &group)
                .map_err(|error| {
                    format!(
                        "Windows could not verify {label} on the {name} firewall profile. {error}"
                    )
                })?;
            if (result.0 != 0) != enabled {
                return Err(format!(
                    "Windows did not report the requested {label} state on the {name} firewall profile."
                ));
            }
        }
    }
    Ok(())
}

pub fn set_firewall(enabled: bool) -> Result<(), String> {
    let _com = ComApartment::enter().ok_or("Could not initialize Windows Firewall access.")?;
    let error = |error| format!("Windows Firewall rejected the change. {error}");
    let firewall = Firewall::read().map_err(error)?;
    let mut original = Vec::new();
    for (profile, _) in FIREWALL_PROFILES {
        original.push((
            profile,
            unsafe { firewall.policy.get_FirewallEnabled(profile) }.map_err(error)?,
        ));
    }
    for (index, &(profile, value)) in original.iter().enumerate() {
        if (value.0 != 0) == enabled {
            continue;
        }
        if let Err(failure) =
            unsafe { firewall.policy.put_FirewallEnabled(profile, enabled.into()) }
        {
            let mut restored = true;
            for &(profile, value) in &original[..index] {
                if (value.0 != 0) != enabled {
                    restored &=
                        unsafe { firewall.policy.put_FirewallEnabled(profile, value).is_ok() };
                }
            }
            return Err(if restored {
                error(failure)
            } else {
                format!(
                    "{} Review the profiles for partial changes.",
                    error(failure)
                )
            });
        }
    }
    for (profile, label) in FIREWALL_PROFILES {
        if (unsafe { firewall.policy.get_FirewallEnabled(profile) }
            .map_err(error)?
            .0
            != 0)
            != enabled
        {
            return Err(format!(
                "Windows did not report the requested firewall state for the {label} profile."
            ));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuDriverUpdateInfo {
    pub vendor: String,
    pub gpu_name: String,
    pub installed_raw: String,
    pub installed_display: String,
    pub latest_version: Option<String>,
    pub release_date: Option<String>,
    pub update_available: bool,
    pub status_text: String,
    pub download_url: String,
}

/// Converts a Windows NVIDIA WDDM driver string (e.g. `32.0.16.2147`) into the
/// public GeForce/Studio release version (`621.47`).
pub fn format_nvidia_wddm_version(raw: &str) -> Option<String> {
    let parts: Vec<&str> = raw.trim().split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    let third = parts[2].trim();
    let fourth = parts[3].trim();
    if third.is_empty() || fourth.len() < 4 || !fourth.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let lead = third.chars().last()?;
    let tail4 = &fourth[fourth.len() - 4..];
    Some(format!("{lead}{}.{}", &tail4[..2], &tail4[2..4]))
}

fn parse_ver_pair(ver: &str) -> Option<(u32, u32)> {
    let (maj, min) = ver.trim().split_once('.')?;
    Some((maj.parse::<u32>().ok()?, min.parse::<u32>().ok()?))
}

fn read_amd_radeon_version() -> Option<String> {
    use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let base = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    for sub in ["0000", "0001", "0002", "0003"] {
        if let Ok(key) = hklm.open_subkey(format!("{base}\\{sub}"))
            && let Ok(ver) = key.get_value::<String, _>("RadeonSoftwareVersion")
        {
            let clean = ver.trim().to_owned();
            if !clean.is_empty() {
                return Some(clean);
            }
        }
    }
    None
}

pub fn check_gpu_driver_update(
    gpu_name: &str,
    installed_raw: &str,
) -> Result<GpuDriverUpdateInfo, String> {
    let name_trim = gpu_name.trim().to_owned();
    let raw_trim = installed_raw.trim().to_owned();
    let low = name_trim.to_ascii_lowercase();

    if low.contains("nvidia")
        || low.contains("geforce")
        || low.contains("rtx")
        || low.contains("gtx")
    {
        let installed_display =
            format_nvidia_wddm_version(&raw_trim).unwrap_or_else(|| raw_trim.clone());
        let psid = if low.contains("5090")
            || low.contains("5080")
            || low.contains("5070")
            || low.contains("5060")
        {
            131
        } else if low.contains("4090")
            || low.contains("4080")
            || low.contains("4070")
            || low.contains("4060")
        {
            127
        } else if low.contains("3090")
            || low.contains("3080")
            || low.contains("3070")
            || low.contains("3060")
            || low.contains("3050")
        {
            120
        } else if low.contains("1660") || low.contains("1650") || low.contains("1630") {
            112
        } else if low.contains("2080") || low.contains("2070") || low.contains("2060") {
            107
        } else {
            127
        };

        let url = format!(
            "https://gfwsl.geforce.com/services_toolkit/services/com/nvidia/services/AjaxDriverService.php?func=DriverManualLookup&psid={psid}&osID=57&languageCode=1033&isWHQL=1&dch=1&sort1=0&numberOfResults=1"
        );
        let resp = crate::secrets::http_request("GET", &url, &[], None, 8000, false, 512 * 1024)?;
        if !(200..300).contains(&resp.status) {
            return Err(format!(
                "NVIDIA driver lookup returned HTTP {}.",
                resp.status
            ));
        }
        let body = String::from_utf8_lossy(&resp.body);
        let val: serde_json::Value = serde_json::from_str(&body)
            .map_err(|e| format!("Failed parsing NVIDIA driver feed: {e}"))?;
        let info = &val["IDS"][0]["downloadInfo"];
        let latest = info["Version"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let release_date = info["ReleaseDateTime"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let dl_url = info["DownloadURL"]
            .as_str()
            .map(str::trim)
            .filter(|s| s.starts_with("https://"))
            .unwrap_or("https://www.nvidia.com/en-us/drivers/")
            .to_owned();

        let update_available = match (
            parse_ver_pair(&installed_display),
            latest.as_deref().and_then(parse_ver_pair),
        ) {
            (Some(inst), Some(lat)) => lat > inst,
            _ => false,
        };
        let status_text = match &latest {
            Some(lat) if update_available => {
                format!("Update available: {lat} (installed {installed_display})")
            }
            Some(lat) => format!("Up to date: {installed_display} (latest WHQL {lat})"),
            None => format!("Installed: {installed_display} — check nvidia.com for updates."),
        };

        return Ok(GpuDriverUpdateInfo {
            vendor: "NVIDIA".into(),
            gpu_name: name_trim,
            installed_raw: raw_trim,
            installed_display,
            latest_version: latest,
            release_date,
            update_available,
            status_text,
            download_url: dl_url,
        });
    }

    if low.contains("amd") || low.contains("radeon") {
        let installed_display = read_amd_radeon_version().unwrap_or_else(|| raw_trim.clone());
        return Ok(GpuDriverUpdateInfo {
            vendor: "AMD".into(),
            gpu_name: name_trim,
            installed_raw: raw_trim,
            installed_display: installed_display.clone(),
            latest_version: None,
            release_date: None,
            update_available: false,
            status_text: format!(
                "Installed Adrenalin {installed_display} — click to check amd.com."
            ),
            download_url: "https://www.amd.com/en/support/download/drivers.html".into(),
        });
    }

    if low.contains("intel") || low.contains("arc") || low.contains("uhd") || low.contains("iris") {
        return Ok(GpuDriverUpdateInfo {
            vendor: "Intel".into(),
            gpu_name: name_trim,
            installed_raw: raw_trim.clone(),
            installed_display: raw_trim.clone(),
            latest_version: None,
            release_date: None,
            update_available: false,
            status_text: format!("Installed {raw_trim} — click to check Intel Graphics drivers."),
            download_url: "https://www.intel.com/content/www/us/en/download/785597/intel-arc-iris-xe-graphics-windows.html".into(),
        });
    }

    Ok(GpuDriverUpdateInfo {
        vendor: "Display Adapter".into(),
        gpu_name: name_trim,
        installed_raw: raw_trim.clone(),
        installed_display: raw_trim,
        latest_version: None,
        release_date: None,
        update_available: false,
        status_text: "Open Windows Update to check display adapter drivers.".into(),
        download_url: "ms-settings:windowsupdate".into(),
    })
}

pub fn open_gpu_driver_url(url: &str) -> Result<String, String> {
    let clean = url.trim();
    let allowed = clean == "ms-settings:windowsupdate"
        || clean.starts_with("https://www.nvidia.com/")
        || clean.starts_with("https://us.download.nvidia.com/")
        || clean.starts_with("https://www.amd.com/")
        || clean.starts_with("https://www.intel.com/");
    if !allowed {
        return Err("Refusing to open untrusted GPU driver URL.".into());
    }
    crate::dashboard_actions::shell_open(clean, None, false)?;
    Ok("Opened official GPU driver download page.".into())
}

pub fn install_gpu_driver(url: &str, version: &str) -> Result<String, String> {
    use std::{os::windows::process::CommandExt, path::PathBuf, process::Command};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let clean = url.trim();
    let allowed = clean == "ms-settings:windowsupdate"
        || clean.starts_with("https://www.nvidia.com/")
        || clean.starts_with("https://us.download.nvidia.com/")
        || clean.starts_with("https://www.amd.com/")
        || clean.starts_with("https://www.intel.com/");
    if !allowed {
        return Err("Refusing to download from untrusted GPU driver URL.".into());
    }

    if clean.starts_with("https://us.download.nvidia.com/")
        && clean.to_ascii_lowercase().ends_with(".exe")
        && !clean.contains('\'')
        && !clean.contains('"')
    {
        let safe_ver: String = version
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            .collect();
        let ver_tag = if safe_ver.is_empty() {
            "latest".to_owned()
        } else {
            safe_ver
        };
        let dest = std::env::temp_dir().join(format!("CoreWatch-NVIDIA-{ver_tag}.exe"));
        let dest_str = dest.to_string_lossy().into_owned();
        if !dest.is_file() {
            let ps = crate::network::system_directory()
                .map(|d| d.join(r"WindowsPowerShell\v1.0\powershell.exe"))
                .ok()
                .filter(|p| p.is_file())
                .unwrap_or_else(|| PathBuf::from("powershell.exe"));
            let script = format!(
                "Invoke-WebRequest -Uri '{clean}' -OutFile '{}' -UseBasicParsing",
                dest_str.replace('\'', "''")
            );
            let out = Command::new(ps)
                .args([
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    &script,
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| format!("Failed launching PowerShell to download driver: {e}"))?;
            if !out.status.success() || !dest.is_file() {
                return Err(format!(
                    "Failed downloading NVIDIA {ver_tag} driver ({}).",
                    out.status
                ));
            }
        }
        crate::dashboard_actions::shell_open(&dest_str, None, false)?;
        return Ok(format!(
            "Downloaded & launched official NVIDIA {ver_tag} installer."
        ));
    }

    crate::dashboard_actions::shell_open(clean, None, false)?;
    Ok("Opened official GPU driver download page.".into())
}
