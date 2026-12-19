use std::{
    fs::File,
    os::windows::{ffi::OsStrExt, io::AsRawHandle},
    path::Path,
    ptr,
};
use windows_sys::Win32::Security::{
    Cryptography::{CERT_NAME_ATTR_TYPE, CertGetNameStringW, szOID_COMMON_NAME},
    WinTrust::{
        WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
        WTD_CHOICE_FILE, WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT, WTD_REVOCATION_CHECK_NONE,
        WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE, WTHelperGetProvCertFromChain,
        WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrustEx,
    },
};

// Microsoft Partner Center identity: CoreWatch.RustCoreWatch
// Package/Identity/Publisher: CN=2295FD1F-8FD6-46D0-88DD-4673418EBBBD
// Package/Properties/PublisherDisplayName: CoreWatch
pub const PUBLISHER: &str = "CoreWatch";
pub const PARTNER_CENTER_PUBLISHER_CN: &str = "2295FD1F-8FD6-46D0-88DD-4673418EBBBD";

fn matches_publisher(common_name: &str) -> bool {
    common_name == PUBLISHER || common_name.eq_ignore_ascii_case(PARTNER_CENTER_PUBLISHER_CN)
}

pub fn verify_installer(path: &Path, file: &File) -> Result<(), String> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: wide.as_ptr(),
        hFile: file.as_raw_handle(),
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let mut trust = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT,
        ..Default::default()
    };
    // Windows owns the returned certificate while the verification state is open.
    unsafe {
        let status = WinVerifyTrustEx(ptr::null_mut(), &mut action, &mut trust);
        let verified = if status == 0 {
            signer_common_name(&trust).is_some_and(|name| matches_publisher(&name))
        } else {
            false
        };
        trust.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrustEx(ptr::null_mut(), &mut action, &mut trust);
        if status != 0 {
            Err(format!(
                "Windows rejected the update signature (0x{:08X}).",
                status as u32
            ))
        } else if !verified {
            Err(format!(
                "The verified installer publisher did not match {PUBLISHER}."
            ))
        } else {
            Ok(())
        }
    }
}

/// Fast local-only Authenticode signature check for arbitrary executables (no network revocation calls).
pub fn inspect_exe_signature(path: &Path) -> (bool, Option<String>) {
    let Ok(file) = File::open(path) else {
        return (false, None);
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: wide.as_ptr(),
        hFile: file.as_raw_handle(),
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let mut trust = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_REVOCATION_CHECK_NONE,
        ..Default::default()
    };
    unsafe {
        let status = WinVerifyTrustEx(ptr::null_mut(), &mut action, &mut trust);
        let publisher = signer_common_name(&trust);
        trust.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrustEx(ptr::null_mut(), &mut action, &mut trust);
        if status == 0 {
            (true, publisher)
        } else {
            (false, None)
        }
    }
}

unsafe fn signer_common_name(trust: &WINTRUST_DATA) -> Option<String> {
    let provider = unsafe { WTHelperProvDataFromStateData(trust.hWVTStateData) };
    if provider.is_null() {
        return None;
    }
    let signer = unsafe { WTHelperGetProvSignerFromChain(provider, 0, 0, 0) };
    if signer.is_null() {
        return None;
    }
    let chain = unsafe { WTHelperGetProvCertFromChain(signer, 0).as_ref()? };
    let oid = szOID_COMMON_NAME.cast();
    let mut name = [0u16; 128];
    let len = unsafe {
        CertGetNameStringW(
            chain.pCert,
            CERT_NAME_ATTR_TYPE,
            0,
            oid,
            name.as_mut_ptr(),
            name.len() as u32,
        )
    } as usize;
    (len > 1 && len < name.len()).then(|| String::from_utf16_lossy(&name[..len - 1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_rejects_an_unsigned_update() {
        let file = tempfile::NamedTempFile::new().unwrap();
        assert!(verify_installer(file.path(), file.as_file()).is_err());
    }

    #[test]
    fn accepts_corewatch_and_partner_center_publisher_cn() {
        assert!(matches_publisher("CoreWatch"));
        assert!(matches_publisher("2295FD1F-8FD6-46D0-88DD-4673418EBBBD"));
        assert!(!matches_publisher("Jonathan Harvey"));
        assert!(!matches_publisher("Unknown Publisher"));
    }
}
