use crate::{dashboard_actions, secrets};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const BACKUP_FILE: &str = "backup-jobs.json";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const VERSION_VAULT_DIR: &str = "_CoreWatch_Previous";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupJob {
    pub id: String,
    pub name: String,
    pub source: String,
    pub destination: String,
    pub mode: String, // incremental | mirror
    #[serde(default)]
    pub versioning: bool,
    pub excludes: Vec<String>,
    pub last_run_ms: Option<u64>,
    pub last_status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRunRecord {
    pub timestamp_ms: u64,
    pub job_name: String,
    pub dry_run: bool,
    pub exit_code: i32,
    pub success: bool,
    #[serde(default)]
    pub files_to_copy: usize,
    #[serde(default)]
    pub files_to_delete: usize,
    #[serde(default)]
    pub versioned_count: usize,
    #[serde(default)]
    pub vault_path: Option<String>,
    pub summary: String,
    pub output_tail: String,
}

#[derive(Debug, Clone, Default)]
pub struct RobocopyDryRunCounts {
    pub to_copy: Vec<PathBuf>,
    pub to_overwrite_in_dest: Vec<PathBuf>,
    pub to_delete_in_dest: Vec<PathBuf>,
}

pub fn parse_robocopy_list_actions(
    stdout: &str,
    src_root: &Path,
    dst_root: &Path,
) -> RobocopyDryRunCounts {
    let mut out = RobocopyDryRunCounts::default();
    let src_key = normalize_backup_path_key(&src_root.to_string_lossy());
    for raw_line in stdout.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Check for "*EXTRA File" lines (tab/multi-space separated before full destination path)
        if let Some(rest) = trimmed.strip_prefix("*EXTRA File") {
            let p_str = rest.trim();
            if !p_str.is_empty() {
                out.to_delete_in_dest.push(PathBuf::from(p_str));
            }
            continue;
        }
        // Standard Robocopy /FP /NS /NC status tags: New File, Newer, Older, Changed, Tweaked, Same
        let (tag, path_part) = if let Some(rest) = trimmed.strip_prefix("New File") {
            ("new", rest.trim())
        } else if let Some(rest) = trimmed.strip_prefix("Newer") {
            ("overwrite", rest.trim())
        } else if let Some(rest) = trimmed.strip_prefix("Older") {
            ("overwrite", rest.trim())
        } else if let Some(rest) = trimmed.strip_prefix("Changed") {
            ("overwrite", rest.trim())
        } else if let Some(rest) = trimmed.strip_prefix("Modified") {
            ("overwrite", rest.trim())
        } else {
            continue;
        };
        if path_part.is_empty() {
            continue;
        }
        let p = PathBuf::from(path_part);
        out.to_copy.push(p.clone());
        if tag == "overwrite" {
            let p_norm = normalize_backup_path_key(path_part);
            if let Some(rel) = p_norm
                .strip_prefix(&src_key)
                .map(|s| s.trim_start_matches('\\'))
                && !rel.is_empty()
            {
                out.to_overwrite_in_dest.push(dst_root.join(rel));
            }
        }
    }
    out
}

fn local_stamp() -> String {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut st = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut st) };
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    )
}

pub fn stage_mirror_versions(
    dst_root: &Path,
    counts: &RobocopyDryRunCounts,
    stamp: &str,
) -> Result<(usize, Option<PathBuf>), String> {
    let vault_root = dst_root.join(VERSION_VAULT_DIR).join(stamp);
    let mut copied = 0usize;
    let vault_norm = normalize_backup_path_key(&dst_root.join(VERSION_VAULT_DIR).to_string_lossy());
    for dst_file in counts
        .to_delete_in_dest
        .iter()
        .chain(counts.to_overwrite_in_dest.iter())
    {
        if !dst_file.is_file() {
            continue;
        }
        let file_norm = normalize_backup_path_key(&dst_file.to_string_lossy());
        if file_norm.starts_with(&vault_norm) {
            continue;
        }
        let Ok(rel) = dst_file.strip_prefix(dst_root) else {
            // Fallback using case-insensitive normalized key strip when casing differs on Windows
            let dst_key = normalize_backup_path_key(&dst_root.to_string_lossy());
            let Some(rel_str) = file_norm
                .strip_prefix(&dst_key)
                .map(|s| s.trim_start_matches('\\'))
            else {
                continue;
            };
            if rel_str.is_empty() {
                continue;
            }
            let target = vault_root.join(rel_str);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating vault dir: {e}"))?;
            }
            fs::copy(dst_file, &target)
                .map_err(|e| format!("Failed versioning '{}': {e}", dst_file.display()))?;
            copied += 1;
            continue;
        };
        let target = vault_root.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed creating vault dir: {e}"))?;
        }
        fs::copy(dst_file, &target)
            .map_err(|e| format!("Failed versioning '{}': {e}", dst_file.display()))?;
        copied += 1;
    }
    Ok((copied, (copied > 0).then_some(vault_root)))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupState {
    pub jobs: Vec<BackupJob>,
    pub history: Vec<BackupRunRecord>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BackupAction {
    SaveJob { job: BackupJob },
    DeleteJob { id: String },
    RunJob { id: String, dry_run: bool },
    OpenFolder { path: String },
    ClearHistory,
}

pub struct BackupManager {
    file: Option<PathBuf>,
    state: Mutex<BackupState>,
}

fn normalize_backup_path_key(raw: &str) -> String {
    let p = Path::new(raw.trim());
    let resolved = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let s = resolved.to_string_lossy();
    s.strip_prefix(r"\\?\")
        .unwrap_or(&s)
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

fn validate_backup_job_safety(job: &BackupJob) -> Result<(), String> {
    let src_k = normalize_backup_path_key(&job.source);
    let dst_k = normalize_backup_path_key(&job.destination);
    if src_k == dst_k {
        return Err("Source and destination folders must be different.".into());
    }
    if src_k.starts_with(&format!("{dst_k}\\")) || dst_k.starts_with(&format!("{src_k}\\")) {
        return Err(
            "Refused: Source and destination folders cannot be nested inside each other (risks infinite/recursive overwrite)."
                .into(),
        );
    }
    if job.mode == "mirror"
        && dashboard_actions::is_protected_system_path(Path::new(job.destination.trim()))
    {
        return Err("Refused: Mirror mode cannot target a protected Windows system folder.".into());
    }
    if let Some(bad) = job.excludes.iter().find(|ex| ex.trim().starts_with('/')) {
        return Err(format!(
            "Refused: Invalid exclude folder '{bad}' (excludes must be folder names/paths, not Robocopy flags starting with '/')."
        ));
    }
    Ok(())
}

impl BackupManager {
    pub fn open(dir: Option<&Path>) -> Self {
        let file = dir.map(|d| d.join(BACKUP_FILE));
        let state = file
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str::<BackupState>(&raw).ok())
            .unwrap_or_default();
        Self {
            file,
            state: Mutex::new(state),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BackupState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn snapshot(&self) -> BackupState {
        self.lock().clone()
    }

    fn persist(&self, state: &BackupState) {
        if let Some(path) = &self.file {
            secrets::write_json_atomic(path, state);
        }
    }

    pub fn execute(&self, action: BackupAction) -> Result<(BackupState, String), String> {
        match action {
            BackupAction::OpenFolder { path } => {
                let p = Path::new(path.trim());
                if !p.is_dir() {
                    return Err("Folder does not exist on disk yet.".into());
                }
                dashboard_actions::open_directory(p)?;
                Ok((self.snapshot(), format!("Opened {}", p.display())))
            }
            BackupAction::SaveJob { mut job } => {
                if job.name.trim().is_empty()
                    || job.source.trim().is_empty()
                    || job.destination.trim().is_empty()
                {
                    return Err(
                        "Job name, source folder, and destination folder are required.".into(),
                    );
                }
                if job.id.trim().is_empty() {
                    job.id = format!("job-{}", now_ms());
                }
                job.name = job.name.trim().to_owned();
                job.source = job.source.trim().to_owned();
                job.destination = job.destination.trim().to_owned();
                if job.mode != "mirror" {
                    job.mode = "incremental".into();
                }
                validate_backup_job_safety(&job)?;
                let mut guard = self.lock();
                if let Some(existing) = guard.jobs.iter_mut().find(|j| j.id == job.id) {
                    *existing = job.clone();
                } else {
                    guard.jobs.push(job.clone());
                }
                self.persist(&guard);
                Ok((guard.clone(), format!("Saved backup job '{}'.", job.name)))
            }
            BackupAction::DeleteJob { id } => {
                let mut guard = self.lock();
                let before = guard.jobs.len();
                guard.jobs.retain(|j| j.id != id);
                if guard.jobs.len() == before {
                    return Err("Backup job not found.".into());
                }
                self.persist(&guard);
                Ok((guard.clone(), "Deleted backup job.".into()))
            }
            BackupAction::ClearHistory => {
                let mut guard = self.lock();
                guard.history.clear();
                self.persist(&guard);
                Ok((guard.clone(), "Cleared backup run history.".into()))
            }
            BackupAction::RunJob { id, dry_run } => {
                let job = self
                    .lock()
                    .jobs
                    .iter()
                    .find(|j| j.id == id)
                    .cloned()
                    .ok_or("Backup job not found.")?;
                if !Path::new(&job.source).is_dir() {
                    return Err(format!("Source directory does not exist: {}", job.source));
                }
                validate_backup_job_safety(&job)?;
                if job.mode == "mirror" {
                    let has_entries = fs::read_dir(&job.source)
                        .map_err(|e| format!("Could not inspect source directory: {e}"))?
                        .next()
                        .is_some();
                    if !has_entries {
                        return Err(format!(
                            "Mirror (/MIR) aborted safely because source '{}' is empty (prevents wiping '{}' if a drive was unmounted).",
                            job.source, job.destination
                        ));
                    }
                }
                let robocopy = crate::network::system_directory()?.join("robocopy.exe");
                let src_path = PathBuf::from(&job.source);
                let dst_path = PathBuf::from(&job.destination);

                let mut xd: Vec<String> = job
                    .excludes
                    .iter()
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect();
                if !xd.iter().any(|s| s.eq_ignore_ascii_case(VERSION_VAULT_DIR)) {
                    xd.push(VERSION_VAULT_DIR.to_owned());
                }

                // Run /L inspection for Dry-Run counts OR pre-mirror versioning capture
                let mut dry_counts = RobocopyDryRunCounts::default();
                let mut versioned_count = 0usize;
                let mut vault_path: Option<String> = None;

                if dry_run || (job.mode == "mirror" && job.versioning && dst_path.is_dir()) {
                    let mut list_args = vec![
                        job.source.clone(),
                        job.destination.clone(),
                        if job.mode == "mirror" { "/MIR" } else { "/E" }.to_owned(),
                        "/L".into(),
                        "/NJH".into(),
                        "/NJS".into(),
                        "/NDL".into(),
                        "/FP".into(),
                        "/NS".into(),
                        "/NC".into(),
                        "/NP".into(),
                        "/XD".into(),
                    ];
                    list_args.extend(xd.clone());
                    let list_out = Command::new(&robocopy)
                        .args(&list_args)
                        .creation_flags(CREATE_NO_WINDOW)
                        .output()
                        .map_err(|e| format!("Failed to inspect mirror delta via robocopy: {e}"))?;
                    let list_stdout = String::from_utf8_lossy(&list_out.stdout);
                    dry_counts = parse_robocopy_list_actions(&list_stdout, &src_path, &dst_path);

                    if !dry_run && job.mode == "mirror" && job.versioning {
                        let (copied, vault) =
                            stage_mirror_versions(&dst_path, &dry_counts, &local_stamp())?;
                        versioned_count = copied;
                        vault_path = vault.map(|p| p.to_string_lossy().into_owned());
                    }
                }

                let mut args = vec![
                    job.source.clone(),
                    job.destination.clone(),
                    if job.mode == "mirror" { "/MIR" } else { "/E" }.to_owned(),
                    "/R:2".into(),
                    "/W:2".into(),
                    "/NP".into(),
                    "/NDL".into(),
                    "/MT:8".into(),
                ];
                if dry_run {
                    args.push("/L".into());
                }
                if !xd.is_empty() {
                    args.push("/XD".into());
                    args.extend(xd);
                }
                let output = Command::new(robocopy)
                    .args(&args)
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                    .map_err(|e| format!("Failed to execute robocopy: {e}"))?;
                let code = output.status.code().unwrap_or(-1);
                let success = (0..=7).contains(&code);
                let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
                let tail: Vec<&str> = stdout.lines().rev().take(24).collect();
                let output_tail = tail.into_iter().rev().collect::<Vec<_>>().join("\n");
                let files_to_copy = dry_counts.to_copy.len();
                let files_to_delete = dry_counts.to_delete_in_dest.len();
                let mut extra_notes = vec![format!("{} → {}", job.source, job.destination)];
                if dry_run {
                    extra_notes.push(format!(
                        "{files_to_copy} to copy · {files_to_delete} to delete"
                    ));
                } else if versioned_count > 0 {
                    extra_notes.push(format!(
                        "{versioned_count} replaced/deleted file(s) preserved in {}",
                        vault_path.as_deref().unwrap_or(VERSION_VAULT_DIR)
                    ));
                }
                let summary = format!(
                    "{} {} (robocopy exit {code}: {}) [{}]",
                    if dry_run { "Dry-run" } else { "Sync" },
                    if success { "completed" } else { "failed" },
                    decode_robocopy_exit(code),
                    extra_notes.join(" · ")
                );
                let ts = now_ms();
                let mut guard = self.lock();
                if let Some(j) = guard.jobs.iter_mut().find(|j| j.id == id) {
                    j.last_run_ms = Some(ts);
                    j.last_status = Some(summary.clone());
                }
                guard.history.insert(
                    0,
                    BackupRunRecord {
                        timestamp_ms: ts,
                        job_name: job.name.clone(),
                        dry_run,
                        exit_code: code,
                        success,
                        files_to_copy,
                        files_to_delete,
                        versioned_count,
                        vault_path,
                        summary: summary.clone(),
                        output_tail,
                    },
                );
                guard.history.truncate(50);
                self.persist(&guard);
                Ok((guard.clone(), summary))
            }
        }
    }
}

pub fn decode_robocopy_exit(code: i32) -> &'static str {
    match code {
        0 => "No changes needed",
        1 => "Files copied successfully",
        2 => "Extra files/dirs detected",
        3 => "Files copied + extra items",
        4..=7 => "Completed with minor mismatches",
        _ => "Copy error or access denied",
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_robocopy_exit_codes() {
        assert_eq!(decode_robocopy_exit(0), "No changes needed");
        assert_eq!(decode_robocopy_exit(1), "Files copied successfully");
        assert_eq!(decode_robocopy_exit(16), "Copy error or access denied");

        let mut nested = BackupJob {
            id: "1".into(),
            name: "test".into(),
            source: r"D:\Data".into(),
            destination: r"D:\Data\Mirror".into(),
            mode: "mirror".into(),
            versioning: true,
            excludes: vec![],
            last_run_ms: None,
            last_status: None,
        };
        assert!(validate_backup_job_safety(&nested).is_err());

        nested.destination = r"E:\Backup".into();
        nested.excludes = vec!["/MOVE".into()];
        assert!(validate_backup_job_safety(&nested).is_err());

        nested.excludes = vec!["node_modules".into()];
        assert!(validate_backup_job_safety(&nested).is_ok());
    }

    #[test]
    fn parse_robocopy_extra_and_copy_lines() {
        let sample = "\
\t    New File  \t\t D:\\Src\\docs\\readme.md\n\
\t    Newer     \t\t D:\\Src\\app.exe\n\
\t  *EXTRA File \t\t E:\\Dst\\stale.log\n";
        let counts =
            parse_robocopy_list_actions(sample, Path::new(r"D:\Src"), Path::new(r"E:\Dst"));
        assert_eq!(counts.to_copy.len(), 2);
        assert_eq!(
            counts.to_overwrite_in_dest,
            vec![PathBuf::from(r"E:\Dst\app.exe")]
        );
        assert_eq!(
            counts.to_delete_in_dest,
            vec![PathBuf::from(r"E:\Dst\stale.log")]
        );
    }

    #[test]
    fn mirror_versioning_copies_replaced_files_into_vault() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        let dst = tmp.path().join("dst");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&dst).unwrap();
        fs::write(dst.join("old.txt"), b"legacy").unwrap();
        fs::write(dst.join("keep.txt"), b"v1").unwrap();

        let counts = RobocopyDryRunCounts {
            to_copy: vec![src.join("keep.txt")],
            to_overwrite_in_dest: vec![dst.join("keep.txt")],
            to_delete_in_dest: vec![dst.join("old.txt")],
        };
        let (copied, vault) = stage_mirror_versions(&dst, &counts, "20261208-120000").unwrap();
        assert_eq!(copied, 2);
        let v = vault.unwrap();
        assert_eq!(fs::read(v.join("old.txt")).unwrap(), b"legacy");
        assert_eq!(fs::read(v.join("keep.txt")).unwrap(), b"v1");
    }
}
