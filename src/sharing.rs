use crate::{
    dashboard_actions,
    details::{number, rows, text},
    devices::ComApartment,
    native, system_controls,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, os::windows::process::CommandExt, path::Path, process::Command};
use wmi::WMIConnection;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharePermission {
    pub account: String,
    pub access: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SmbShare {
    pub name: String,
    pub unc_path: String,
    pub path: String,
    pub description: String,
    pub share_type: String,
    pub is_special: bool,
    pub permissions: Vec<SharePermission>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharingState {
    pub is_admin: bool,
    pub shares: Vec<SmbShare>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SharingAction {
    Create {
        name: String,
        path: String,
        description: String,
        #[serde(default)]
        account: Option<String>,
        #[serde(default)]
        access: Option<String>,
        #[serde(default)]
        full_access: bool,
    },
    SetPermissions {
        name: String,
        account: String,
        access: String, // "read" | "change" | "full" | "revoke"
    },
    Remove {
        name: String,
    },
    OpenFolder {
        path: String,
    },
    OpenFsmgmt,
}

fn load_all_share_permissions() -> HashMap<String, Vec<SharePermission>> {
    let ps = "Get-SmbShareAccess -Name * -ErrorAction SilentlyContinue | ForEach-Object { \"$($_.Name)`t$($_.AccountName)`t$($_.AccessRight)\" }";
    let Ok(out) = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return HashMap::new();
    };
    if !out.status.success() {
        return HashMap::new();
    }
    parse_smb_access_lines(&String::from_utf8_lossy(&out.stdout))
}

pub(crate) fn parse_smb_access_lines(raw: &str) -> HashMap<String, Vec<SharePermission>> {
    let mut map: HashMap<String, Vec<SharePermission>> = HashMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(3, '\t');
        let (Some(name), Some(account), Some(access)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let key = name.trim().to_ascii_lowercase();
        let acc = account.trim();
        let right = access.trim();
        if key.is_empty() || acc.is_empty() || right.is_empty() {
            continue;
        }
        map.entry(key).or_default().push(SharePermission {
            account: acc.to_owned(),
            access: right.to_owned(),
        });
    }
    map
}

pub fn list() -> SharingState {
    let _com = ComApartment::enter();
    let wmi = WMIConnection::new().ok();
    let perms_map = load_all_share_permissions();
    let mut shares = Vec::new();
    let computer = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "localhost".into());
    for row in rows(
        wmi.as_ref(),
        "SELECT Name, Path, Description, Type FROM Win32_Share",
    ) {
        let Some(name) = text(&row, "Name") else {
            continue;
        };
        let code = number(&row, "Type").unwrap_or(0);
        let is_special = name.ends_with('$') || (code & 0x8000_0000) != 0;
        let share_type = match code & 0xFF {
            0 => {
                if is_special {
                    "Admin Disk Share"
                } else {
                    "Folder Share"
                }
            }
            1 => "Print Queue",
            3 => "IPC",
            _ => "System Share",
        }
        .to_owned();
        let permissions = perms_map
            .get(&name.to_ascii_lowercase())
            .cloned()
            .unwrap_or_default();
        shares.push(SmbShare {
            unc_path: format!(r"\\{computer}\{name}"),
            name: name.to_owned(),
            path: text(&row, "Path").unwrap_or("").to_owned(),
            description: text(&row, "Description").unwrap_or("").to_owned(),
            share_type,
            is_special,
            permissions,
        });
    }
    shares.sort_by(|a, b| {
        a.is_special
            .cmp(&b.is_special)
            .then_with(|| a.name.cmp(&b.name))
    });
    SharingState {
        is_admin: native::elevated(),
        shares,
    }
}

fn valid_share_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.ends_with('$')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_'))
}

fn valid_principal(account: &str) -> bool {
    !account.is_empty()
        && account.len() <= 64
        && account
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '-' | '_' | '\\' | '@'))
}

pub fn execute(action: SharingAction) -> Result<(SharingState, String), String> {
    match action {
        SharingAction::OpenFolder { path } => {
            let p = Path::new(path.trim());
            if !p.is_dir() {
                return Err("Share folder does not exist.".into());
            }
            dashboard_actions::open_directory(p)?;
            Ok((list(), format!("Opened {}", p.display())))
        }
        SharingAction::OpenFsmgmt => {
            dashboard_actions::shell_open("fsmgmt.msc", None, false)?;
            Ok((list(), "Opened Shared Folders MMC (fsmgmt.msc).".into()))
        }
        SharingAction::Create {
            name,
            path,
            description,
            account,
            access,
            full_access,
        } => {
            system_controls::require_admin()?;
            let clean_name = name.trim();
            if !valid_share_name(clean_name) {
                return Err("Share name must use letters, digits, spaces, '-' or '_'.".into());
            }
            let p = Path::new(path.trim());
            if !p.is_absolute() || !p.is_dir() {
                return Err("Target share path must be an existing absolute folder.".into());
            }
            let clean_account = account
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Everyone");
            if !valid_principal(clean_account) {
                return Err("Account name contains invalid characters.".into());
            }
            let access_flag = match access.as_deref().map(str::trim) {
                Some("full") => "FULL",
                Some("change") => "CHANGE",
                Some("read") => "READ",
                Some(other) if !other.is_empty() => {
                    return Err(format!("Unsupported SMB access level '{other}'."));
                }
                _ => {
                    if full_access {
                        "FULL"
                    } else {
                        "READ"
                    }
                }
            };
            let net_exe = crate::network::system_directory()?.join("net.exe");
            let spec = format!("{clean_name}={}", p.to_string_lossy());
            let grant = format!("/GRANT:{clean_account},{access_flag}");
            let mut args = vec!["share".to_owned(), spec, grant];
            let desc = description.trim();
            if !desc.is_empty() {
                args.push(format!("/REMARK:{desc}"));
            }
            let out = Command::new(net_exe)
                .args(&args)
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| format!("Failed invoking net.exe: {e}"))?;
            if out.status.success() {
                Ok((
                    list(),
                    format!("Created SMB share '{clean_name}' ({clean_account}: {access_flag})."),
                ))
            } else {
                Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
            }
        }
        SharingAction::SetPermissions {
            name,
            account,
            access,
        } => {
            system_controls::require_admin()?;
            let clean_name = name.trim();
            if !valid_share_name(clean_name) {
                return Err(
                    "Refused: Administrative ($-shares) or invalid share names cannot be modified."
                        .into(),
                );
            }
            let clean_account = account.trim();
            if !valid_principal(clean_account) {
                return Err("Account name is empty or contains invalid characters.".into());
            }
            let esc_name = clean_name.replace('\'', "''");
            let esc_acc = clean_account.replace('\'', "''");
            let (ps_cmd, summary) = match access.trim().to_ascii_lowercase().as_str() {
                "read" => (
                    format!(
                        "Grant-SmbShareAccess -Name '{esc_name}' -AccountName '{esc_acc}' -AccessRight Read -Force | Out-Null"
                    ),
                    format!("Granted Read access to '{clean_account}' on share '{clean_name}'."),
                ),
                "change" => (
                    format!(
                        "Grant-SmbShareAccess -Name '{esc_name}' -AccountName '{esc_acc}' -AccessRight Change -Force | Out-Null"
                    ),
                    format!(
                        "Granted Change (Read/Write) access to '{clean_account}' on share '{clean_name}'."
                    ),
                ),
                "full" => (
                    format!(
                        "Grant-SmbShareAccess -Name '{esc_name}' -AccountName '{esc_acc}' -AccessRight Full -Force | Out-Null"
                    ),
                    format!("Granted Full Control to '{clean_account}' on share '{clean_name}'."),
                ),
                "revoke" => (
                    format!(
                        "Revoke-SmbShareAccess -Name '{esc_name}' -AccountName '{esc_acc}' -Force | Out-Null"
                    ),
                    format!("Revoked '{clean_account}' access from share '{clean_name}'."),
                ),
                other => return Err(format!("Unsupported permission action '{other}'.")),
            };
            let out = Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", &ps_cmd])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| format!("Failed updating SMB share permissions: {e}"))?;
            if out.status.success() {
                Ok((list(), summary))
            } else {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                Err(if err.is_empty() {
                    "PowerShell could not update SMB share permissions.".into()
                } else {
                    err
                })
            }
        }
        SharingAction::Remove { name } => {
            system_controls::require_admin()?;
            let clean_name = name.trim();
            if clean_name.is_empty() || clean_name.ends_with('$') {
                return Err(
                    "Refused: Protected administrative shares ($-shares) cannot be removed.".into(),
                );
            }
            let net_exe = crate::network::system_directory()?.join("net.exe");
            let out = Command::new(net_exe)
                .args(["share", clean_name, "/DELETE", "/Y"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| format!("Failed invoking net.exe: {e}"))?;
            if out.status.success() {
                Ok((list(), format!("Removed SMB share '{clean_name}'.")))
            } else {
                Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_principals_and_parses_smb_access() {
        assert!(valid_share_name("MediaShare"));
        assert!(!valid_share_name("ADMIN$"));
        assert!(valid_principal("Everyone"));
        assert!(valid_principal(r"BUILTIN\Users"));
        assert!(!valid_principal("bad;rm"));

        let parsed = parse_smb_access_lines(
            "MediaShare\tEveryone\tRead\nMediaShare\tAdministrators\tFull\n",
        );
        let list = parsed.get("mediashare").expect("share perms parsed");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].account, "Everyone");
        assert_eq!(list[0].access, "Read");
        assert_eq!(list[1].access, "Full");
    }
}
