use serde::Serialize;
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
    os::windows::ffi::OsStringExt,
    path::{Component, Path, PathBuf, Prefix},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FIND_FIRST_EX_LARGE_FETCH,
        FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
        WIN32_FIND_DATAW,
    },
};

const MAX_ENTRIES: usize = 1_500_000;
const MAX_SCAN_TIME: Duration = Duration::from_secs(45);
const MAX_CHILDREN_RESPONSE: usize = 300;
const MAX_STORED_FILES_PER_DIR: usize = 64;
const MAX_PREVIEW_CHILDREN: usize = 14;
const MAX_FILES: usize = 200;
const MAX_EXTENSIONS: usize = 512;
const MAX_OFFENDERS: usize = 6;
const MAX_RECOVERABLE: usize = 25;

// Win32 Cloud Filter / OneDrive & offline placeholder file attributes & reparse tags
const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
const IO_REPARSE_TAG_ONEDRIVE: u32 = 0x8000_001B;
const IO_REPARSE_TAG_CLOUD_MASK: u32 = 0xFFFF_0000;
const IO_REPARSE_TAG_CLOUD_PREFIX: u32 = 0x9000_0000;

pub fn is_cloud_reparse_tag(tag: u32) -> bool {
    tag == IO_REPARSE_TAG_ONEDRIVE
        || (tag & IO_REPARSE_TAG_CLOUD_MASK) == IO_REPARSE_TAG_CLOUD_PREFIX
}

pub fn is_cloud_only_attrs(attrs: u32) -> bool {
    (attrs
        & (FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_OFFLINE))
        != 0
}

#[derive(Default)]
pub struct State {
    active: Mutex<Option<Arc<AtomicBool>>>,
    cache: Mutex<Option<CachedTree>>,
}

pub struct Job {
    state: Arc<State>,
    cancel: Arc<AtomicBool>,
}

const NO_PARENT: u32 = u32::MAX;

struct TreeNode {
    name: Box<str>,
    bytes: u64,
    cloud_bytes: u64,
    cloud_files: u64,
    files: u64,
    dirs: u64,
    modified_ms: i64,
    parent: u32,
    children: Vec<u32>,
    directory: bool,
    cloud_only: bool,
    removed: bool,
}

struct CachedTree {
    scan_root: String,
    nodes: Vec<TreeNode>,
    /// Directory-only lowercase path index (~85-90% smaller than indexing every file).
    path_index: HashMap<Box<str>, u32>,
    largest: Vec<Entry>,
    extensions: Vec<Extension>,
    inaccessible: u64,
    skipped_links: u64,
    elapsed_ms: u128,
    partial: Option<&'static str>,
}

impl State {
    pub fn begin(self: &Arc<Self>) -> Result<Job, String> {
        let mut active = self.active.lock().map_err(|_| "Disk Map is unavailable.")?;
        if active.is_some() {
            return Err("A disk scan is already running.".into());
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *active = Some(cancel.clone());
        Ok(Job {
            state: self.clone(),
            cancel,
        })
    }

    pub fn cancel(&self) {
        if let Ok(active) = self.active.lock()
            && let Some(cancel) = active.as_ref()
        {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Evicts the cached scan arena to release memory immediately when leaving Disk Map or minimizing.
    pub fn clear(&self) {
        if let Ok(mut cache) = self.cache.lock()
            && cache.take().is_some()
        {
            drop(cache);
            crate::native::trim_working_set();
        }
    }

    /// Fast indexed filename search across the most recent scanned tree (`CachedTree.nodes`).
    pub fn find(&self, query: &str, limit: usize) -> Result<Vec<FileMatch>, String> {
        let tokens: Vec<String> = query
            .split_whitespace()
            .map(|t| t.to_ascii_lowercase())
            .filter(|t| !t.is_empty())
            .collect();
        if tokens.is_empty() {
            return Ok(Vec::new());
        }
        let guard = self
            .cache
            .lock()
            .map_err(|_| "Disk Map cache unavailable.")?;
        let Some(tree) = guard.as_ref() else {
            return Err(
                "Scan a drive or folder first so Fast File Finder has a live tree to search."
                    .into(),
            );
        };
        let cap = limit.clamp(1, 200);
        let mut matches = Vec::new();
        for (idx, node) in tree.nodes.iter().enumerate() {
            if idx == 0 || node.removed {
                continue;
            }
            let lower_name = node.name.to_ascii_lowercase();
            let full_path = tree.node_path(idx);
            let lower_path = full_path.to_ascii_lowercase();
            if tokens
                .iter()
                .all(|tok| lower_name.contains(tok) || lower_path.contains(tok))
            {
                matches.push(FileMatch {
                    name: node.name.to_string(),
                    path: full_path,
                    bytes: node.bytes,
                    directory: node.directory,
                    cloud_only: node.cloud_only,
                    modified_ms: node.modified_ms,
                    ext: if node.directory {
                        String::new()
                    } else {
                        extension_label(&node.name)
                    },
                });
            }
        }
        matches.sort_unstable_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
        matches.truncate(cap);
        Ok(matches)
    }

    pub fn node_view(&self, path: &Path) -> Result<Option<Scan>, String> {
        let key = normalize_key(&path.to_string_lossy());
        let guard = self
            .cache
            .lock()
            .map_err(|_| "Disk Map cache unavailable.")?;
        let Some(tree) = guard.as_ref() else {
            return Ok(None);
        };
        let Some(&idx) = tree.path_index.get(key.as_str()) else {
            return Ok(None);
        };
        let idx = idx as usize;
        if tree.nodes[idx].removed || !tree.nodes[idx].directory {
            return Ok(None);
        }
        Ok(Some(tree.view_for(idx, true)))
    }

    pub fn recycle(
        &self,
        path: &Path,
        current_view: Option<&Path>,
    ) -> Result<Option<Scan>, String> {
        if crate::dashboard_actions::is_reparse_or_cloud_stub(path) {
            return Err("Refusing to recycle a junction/symlink or cloud-only placeholder.".into());
        }
        local_path(path)?;
        crate::dashboard_actions::recycle_path(path)?;
        let key = normalize_key(&path.to_string_lossy());
        let mut guard = self
            .cache
            .lock()
            .map_err(|_| "Disk Map cache unavailable.")?;
        let Some(tree) = guard.as_mut() else {
            return Ok(None);
        };
        if let Some(idx) = tree.find_path_index(path, &key)
            && !tree.nodes[idx].removed
        {
            tree.remove_node(idx, &key);
        }
        let target_key = current_view
            .map(|p| normalize_key(&p.to_string_lossy()))
            .unwrap_or_else(|| normalize_key(&tree.scan_root));
        if let Some(&view_idx) = tree.path_index.get(target_key.as_str())
            && !tree.nodes[view_idx as usize].removed
        {
            return Ok(Some(tree.view_for(view_idx as usize, true)));
        }
        if !tree.nodes.is_empty() && !tree.nodes[0].removed {
            return Ok(Some(tree.view_for(0, true)));
        }
        Ok(None)
    }

    pub fn recycle_batch(
        &self,
        paths: &[PathBuf],
        current_view: Option<&Path>,
    ) -> Result<BatchRecycleResult, String> {
        if paths.is_empty() {
            return Err("Select one or more items to recycle.".into());
        }
        let mut recycled = 0usize;
        let mut freed_bytes = 0u64;
        let mut errors = Vec::new();
        let mut succeeded_keys: Vec<(PathBuf, String)> = Vec::new();

        for path in paths.iter().take(64) {
            if crate::dashboard_actions::is_reparse_or_cloud_stub(path) {
                errors.push(format!(
                    "{}: Refusing to recycle a junction/symlink or cloud-only placeholder.",
                    path.display()
                ));
                continue;
            }
            if let Err(err) = local_path(path) {
                errors.push(format!("{}: {err}", path.display()));
                continue;
            }
            let size_est = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            match crate::dashboard_actions::recycle_path(path) {
                Ok(()) => {
                    recycled += 1;
                    freed_bytes = freed_bytes.saturating_add(size_est);
                    succeeded_keys.push((path.clone(), normalize_key(&path.to_string_lossy())));
                }
                Err(err) => errors.push(format!("{}: {err}", path.display())),
            }
        }

        let mut scan = None;
        if let Ok(mut guard) = self.cache.lock()
            && let Some(tree) = guard.as_mut()
        {
            for (path, key) in &succeeded_keys {
                if let Some(idx) = tree.find_path_index(path, key)
                    && !tree.nodes[idx].removed
                {
                    if freed_bytes == 0 || tree.nodes[idx].bytes > 0 {
                        // Prefer cached tree size if item was a directory whose metadata::len() was 0
                        if tree.nodes[idx].directory {
                            freed_bytes = freed_bytes.saturating_add(tree.nodes[idx].bytes);
                        }
                    }
                    tree.remove_node(idx, key);
                }
            }
            let target_key = current_view
                .map(|p| normalize_key(&p.to_string_lossy()))
                .unwrap_or_else(|| normalize_key(&tree.scan_root));
            if let Some(&view_idx) = tree.path_index.get(target_key.as_str())
                && !tree.nodes[view_idx as usize].removed
            {
                scan = Some(tree.view_for(view_idx as usize, true));
            } else if !tree.nodes.is_empty() && !tree.nodes[0].removed {
                scan = Some(tree.view_for(0, true));
            }
        }

        Ok(BatchRecycleResult {
            recycled,
            freed_bytes,
            errors,
            scan,
        })
    }
}

fn mark_removed(nodes: &mut [TreeNode], idx: usize) {
    let mut stack = vec![idx as u32];
    while let Some(n) = stack.pop() {
        let ni = n as usize;
        if nodes[ni].removed {
            continue;
        }
        nodes[ni].removed = true;
        stack.extend_from_slice(&nodes[ni].children);
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        if let Ok(mut active) = self.state.active.lock() {
            *active = None;
        }
    }
}

impl Job {
    pub fn scan(&self, path: PathBuf) -> Result<Scan, String> {
        let resolved = local_path(&path)?;
        if !resolved.is_dir() {
            return Err("Choose a mounted drive or a local folder.".into());
        }
        let tree = scan_tree(path, &self.cancel)?;
        let view = tree.view_for(0, false);
        if let Ok(mut cache) = self.state.cache.lock() {
            *cache = Some(tree);
        }
        Ok(view)
    }
}

fn normalize_key(path: &str) -> String {
    let stripped = path.strip_prefix(r"\\?\").unwrap_or(path);
    let trimmed = if stripped.len() > 3 {
        stripped.trim_end_matches(['\\', '/'])
    } else {
        stripped
    };
    trimmed.to_ascii_lowercase()
}

fn local_path(path: &Path) -> Result<PathBuf, String> {
    fn drive(path: &Path) -> Option<char> {
        match path.components().next()? {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => Some(letter as char),
                _ => None,
            },
            _ => None,
        }
    }
    if !path.is_absolute() || drive(path).is_none() {
        return Err("Disk Map requires a local drive path.".into());
    }
    let mounted = |path| {
        drive(path).is_some_and(|letter| {
            matches!(
                crate::storage::drive_type(Path::new(&format!("{letter}:\\"))),
                "Local Volume" | "Removable" | "Optical Drive" | "RAM Disk"
            )
        })
    };
    if !mounted(path) {
        return Err("The selected drive is not a mounted local volume.".into());
    }
    let resolved = path.canonicalize().map_err(|error| format!("{error}"))?;
    if !mounted(&resolved) {
        return Err("This path resolves outside the local volumes.".into());
    }
    Ok(resolved)
}

pub fn open_path(path: &Path) -> Result<(), String> {
    local_path(path)?;
    if path.is_dir() {
        crate::dashboard_actions::open_directory(path)
    } else {
        crate::dashboard_actions::reveal_in_explorer(path)
    }
}

#[derive(Serialize, Clone)]
pub struct BatchRecycleResult {
    pub recycled: usize,
    pub freed_bytes: u64,
    pub errors: Vec<String>,
    pub scan: Option<Scan>,
}

#[derive(Serialize, Clone, PartialEq, Eq)]
pub struct OffenderItem {
    pub name: String,
    pub path: String,
    pub bytes: u64,
    pub logical_bytes: u64,
    pub directory: bool,
    pub category: &'static str,
    pub recoverable_reason: Option<&'static str>,
    pub safe_to_recycle: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FileMatch {
    pub name: String,
    pub path: String,
    pub bytes: u64,
    pub directory: bool,
    pub cloud_only: bool,
    pub modified_ms: i64,
    pub ext: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownFolderInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub path: String,
    pub exists: bool,
    pub onedrive_redirected: bool,
    pub redirected_custom: bool,
    pub local_bytes: u64,
    pub cloud_bytes: u64,
    pub local_files: u64,
    pub cloud_files: u64,
    pub partial: bool,
}

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetKnownFolderPath(
        rfid: *const Guid,
        dw_flags: u32,
        h_token: *mut core::ffi::c_void,
        ppsz_path: *mut *mut u16,
    ) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(pv: *const core::ffi::c_void);
}

fn known_folder_path(guid: &Guid) -> Option<String> {
    let mut ptr: *mut u16 = std::ptr::null_mut();
    let hr = unsafe { SHGetKnownFolderPath(guid, 0, std::ptr::null_mut(), &mut ptr) };
    if hr < 0 || ptr.is_null() {
        return None;
    }
    let mut len = 0usize;
    unsafe {
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        let out = String::from_utf16_lossy(slice);
        CoTaskMemFree(ptr.cast());
        Some(out)
    }
}

pub fn classify_known_folder_redirection(
    path: &str,
    default_rel_name: &str,
    user_profile: Option<&str>,
    onedrive_roots: &[&str],
) -> (bool, bool) {
    let norm = path
        .trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    let onedrive = (!norm.is_empty())
        && (onedrive_roots.iter().any(|r| {
            let rk = r
                .trim()
                .replace('/', "\\")
                .trim_end_matches('\\')
                .to_ascii_lowercase();
            !rk.is_empty() && (norm == rk || norm.starts_with(&format!("{rk}\\")))
        }) || norm.split('\\').any(|seg| seg.starts_with("onedrive")));
    let custom = match user_profile.map(str::trim).filter(|p| !p.is_empty()) {
        Some(up) => {
            let expected = format!(
                "{}\\{}",
                up.replace('/', "\\")
                    .trim_end_matches('\\')
                    .to_ascii_lowercase(),
                default_rel_name.to_ascii_lowercase()
            );
            norm != expected
        }
        None => onedrive,
    };
    (onedrive, custom)
}

fn measure_known_folder_shallow(root: &Path) -> (u64, u64, u64, u64, bool) {
    let started = Instant::now();
    let mut stack = vec![root.to_path_buf()];
    let mut visited = 0usize;
    let mut local_bytes = 0u64;
    let mut cloud_bytes = 0u64;
    let mut local_files = 0u64;
    let mut cloud_files = 0u64;
    let mut partial = false;

    while let Some(dir) = stack.pop() {
        if visited >= 5_000 || started.elapsed() >= Duration::from_millis(200) {
            partial = true;
            break;
        }
        let mut pattern: Vec<u16> = dir
            .to_string_lossy()
            .trim_end_matches('\\')
            .encode_utf16()
            .chain("\\*\0".encode_utf16())
            .collect();
        if pattern.len() <= 3 {
            pattern.clear();
            pattern.extend(dir.to_string_lossy().encode_utf16());
            pattern.extend("*\0".encode_utf16());
        }
        let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
        let handle = unsafe {
            FindFirstFileExW(
                pattern.as_ptr(),
                FindExInfoBasic,
                (&raw mut data).cast(),
                FindExSearchNameMatch,
                std::ptr::null_mut(),
                FIND_FIRST_EX_LARGE_FETCH,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            continue;
        }
        loop {
            visited += 1;
            let name_len = data
                .cFileName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(data.cFileName.len());
            let name = String::from_utf16_lossy(&data.cFileName[..name_len]);
            if name != "." && name != ".." {
                let attrs = data.dwFileAttributes;
                let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0;
                let is_reparse = (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0;
                if is_dir {
                    if !is_reparse || is_cloud_reparse_tag(data.dwReserved0) {
                        stack.push(dir.join(&name));
                    }
                } else {
                    let size = (u64::from(data.nFileSizeHigh) << 32) | u64::from(data.nFileSizeLow);
                    if is_cloud_only_attrs(attrs) {
                        cloud_files += 1;
                        cloud_bytes = cloud_bytes.saturating_add(size);
                    } else {
                        local_files += 1;
                        local_bytes = local_bytes.saturating_add(size);
                    }
                }
            }
            if visited >= 5_000 || started.elapsed() >= Duration::from_millis(200) {
                partial = true;
                break;
            }
            if unsafe { FindNextFileW(handle, &raw mut data) } == 0 {
                break;
            }
        }
        unsafe { FindClose(handle) };
    }
    (local_bytes, cloud_bytes, local_files, cloud_files, partial)
}

pub fn inspect_known_folders() -> Vec<KnownFolderInfo> {
    const SPECS: &[(&str, &str, &str, Guid)] = &[
        (
            "desktop",
            "Desktop",
            "Desktop",
            Guid {
                data1: 0xB4BFCC3A,
                data2: 0xDB2C,
                data3: 0x424C,
                data4: [0xB0, 0x29, 0x7F, 0xE9, 0x9A, 0x87, 0xC6, 0x41],
            },
        ),
        (
            "documents",
            "Documents",
            "Documents",
            Guid {
                data1: 0xFDD39AD0,
                data2: 0x238F,
                data3: 0x46AF,
                data4: [0xAD, 0xB4, 0x6C, 0x85, 0x48, 0x03, 0x69, 0xC7],
            },
        ),
        (
            "downloads",
            "Downloads",
            "Downloads",
            Guid {
                data1: 0x374DE290,
                data2: 0x123F,
                data3: 0x4565,
                data4: [0x91, 0x64, 0x39, 0xC4, 0x92, 0x5E, 0x46, 0x7B],
            },
        ),
        (
            "pictures",
            "Pictures",
            "Pictures",
            Guid {
                data1: 0x33E28130,
                data2: 0x4E1E,
                data3: 0x4676,
                data4: [0x83, 0x5A, 0x98, 0x39, 0x5C, 0x3B, 0xC3, 0xBB],
            },
        ),
        (
            "videos",
            "Videos",
            "Videos",
            Guid {
                data1: 0x18989B1D,
                data2: 0x99B5,
                data3: 0x455B,
                data4: [0x84, 0x1C, 0xAB, 0x7C, 0x74, 0xE4, 0xDD, 0xFC],
            },
        ),
    ];

    let user_profile = std::env::var("USERPROFILE").ok();
    let od_env: Vec<String> = ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .into_iter()
        .filter_map(|k| std::env::var(k).ok())
        .collect();
    let od_refs: Vec<&str> = od_env.iter().map(String::as_str).collect();

    SPECS
        .iter()
        .map(|(id, name, def_rel, guid)| {
            let resolved = known_folder_path(guid).unwrap_or_default();
            let exists = !resolved.is_empty() && Path::new(&resolved).is_dir();
            let (onedrive_redirected, redirected_custom) = classify_known_folder_redirection(
                &resolved,
                def_rel,
                user_profile.as_deref(),
                &od_refs,
            );
            let (local_bytes, cloud_bytes, local_files, cloud_files, partial) = if exists {
                measure_known_folder_shallow(Path::new(&resolved))
            } else {
                (0, 0, 0, 0, false)
            };
            KnownFolderInfo {
                id,
                name,
                path: resolved,
                exists,
                onedrive_redirected,
                redirected_custom,
                local_bytes,
                cloud_bytes,
                local_files,
                cloud_files,
                partial,
            }
        })
        .collect()
}

#[derive(Serialize, Clone)]
pub struct Scan {
    root: String,
    scan_root: String,
    parent: Option<String>,
    bytes: u64,
    logical_bytes: u64,
    cloud_bytes: u64,
    cloud_files: u64,
    recoverable_bytes: u64,
    files: u64,
    folders: u64,
    inaccessible: u64,
    skipped_links: u64,
    elapsed_ms: u128,
    partial: Option<&'static str>,
    cached: bool,
    entries: Vec<Entry>,
    largest: Vec<Entry>,
    extensions: Vec<Extension>,
    offenders: Vec<OffenderItem>,
    recoverable: Vec<OffenderItem>,
}

#[derive(Serialize, Clone, PartialEq, Eq)]
struct ChildTile {
    name: String,
    path: String,
    bytes: u64,
    directory: bool,
    ext: String,
}

#[derive(Serialize, Clone, PartialEq, Eq)]
struct Entry {
    bytes: u64,
    logical_bytes: u64,
    cloud_only: bool,
    name: String,
    path: String,
    directory: bool,
    files: u64,
    dirs: u64,
    modified_ms: i64,
    ext: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    preview_children: Vec<ChildTile>,
}

impl Ord for Entry {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.bytes
            .cmp(&other.bytes)
            .then_with(|| self.path.cmp(&other.path))
    }
}

impl PartialOrd for Entry {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Serialize, Default, Clone)]
struct Extension {
    name: String,
    bytes: u64,
    files: u64,
    top_file: String,
    top_file_size: u64,
}

impl CachedTree {
    fn remove_node(&mut self, idx: usize, key: &str) {
        let delta_bytes = self.nodes[idx].bytes;
        let delta_cloud = self.nodes[idx].cloud_bytes;
        let delta_cloud_files = self.nodes[idx].cloud_files;
        let delta_files = if self.nodes[idx].directory {
            self.nodes[idx].files
        } else {
            1
        };
        let delta_dirs = if self.nodes[idx].directory {
            self.nodes[idx].dirs + 1
        } else {
            0
        };
        mark_removed(&mut self.nodes, idx);
        let mut cur = self.nodes[idx].parent;
        while cur != NO_PARENT {
            let node = &mut self.nodes[cur as usize];
            node.bytes = node.bytes.saturating_sub(delta_bytes);
            node.cloud_bytes = node.cloud_bytes.saturating_sub(delta_cloud);
            node.cloud_files = node.cloud_files.saturating_sub(delta_cloud_files);
            node.files = node.files.saturating_sub(delta_files);
            node.dirs = node.dirs.saturating_sub(delta_dirs);
            cur = node.parent;
        }
        let prefix = key.to_owned();
        let prefix_slash = format!("{prefix}\\");
        self.largest.retain(|e| {
            let k = normalize_key(&e.path);
            k != prefix && !k.starts_with(&prefix_slash)
        });
    }

    fn node_path(&self, idx: usize) -> String {
        if idx == 0 {
            return self.scan_root.clone();
        }
        let mut parts: Vec<&str> = Vec::new();
        let mut cur = idx;
        while cur != 0 {
            let node = &self.nodes[cur];
            parts.push(&node.name);
            if node.parent == NO_PARENT {
                break;
            }
            cur = node.parent as usize;
        }
        let mut out = self.scan_root.clone();
        for part in parts.into_iter().rev() {
            if !out.ends_with('\\') && !out.ends_with('/') {
                out.push('\\');
            }
            out.push_str(part);
        }
        out
    }

    fn find_path_index(&self, path: &Path, normalized_key: &str) -> Option<usize> {
        if let Some(&idx) = self.path_index.get(normalized_key) {
            return Some(idx as usize);
        }
        let parent_path = path.parent()?;
        let file_name = path.file_name()?.to_string_lossy();
        let parent_key = normalize_key(&parent_path.to_string_lossy());
        let &parent_idx = self.path_index.get(parent_key.as_str())?;
        self.nodes[parent_idx as usize]
            .children
            .iter()
            .copied()
            .find(|&c| {
                let cn = &self.nodes[c as usize];
                !cn.directory && cn.name.eq_ignore_ascii_case(&file_name)
            })
            .map(|c| c as usize)
    }

    fn view_for(&self, idx: usize, cached: bool) -> Scan {
        let node = &self.nodes[idx];
        let node_path = self.node_path(idx);
        let mut child_indices: Vec<usize> = node
            .children
            .iter()
            .map(|&c| c as usize)
            .filter(|&c| !self.nodes[c].removed)
            .collect();
        child_indices.sort_unstable_by(|&a, &b| {
            self.nodes[b]
                .bytes
                .cmp(&self.nodes[a].bytes)
                .then_with(|| self.nodes[a].name.cmp(&self.nodes[b].name))
        });
        let entries: Vec<Entry> = child_indices
            .into_iter()
            .take(MAX_CHILDREN_RESPONSE)
            .map(|c| {
                let child = &self.nodes[c];
                let child_path = join_display_path(&node_path, &child.name);
                let preview_children = if child.directory {
                    let mut subs: Vec<usize> = child
                        .children
                        .iter()
                        .map(|&s| s as usize)
                        .filter(|&s| !self.nodes[s].removed && self.nodes[s].bytes > 0)
                        .collect();
                    subs.sort_unstable_by(|&a, &b| self.nodes[b].bytes.cmp(&self.nodes[a].bytes));
                    subs.into_iter()
                        .take(MAX_PREVIEW_CHILDREN)
                        .map(|s| {
                            let sub = &self.nodes[s];
                            ChildTile {
                                name: sub.name.to_string(),
                                path: join_display_path(&child_path, &sub.name),
                                bytes: sub.bytes,
                                directory: sub.directory,
                                ext: if sub.directory {
                                    String::new()
                                } else {
                                    extension_label(&sub.name)
                                },
                            }
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                Entry {
                    bytes: child.bytes,
                    logical_bytes: child.bytes.saturating_add(child.cloud_bytes),
                    cloud_only: child.cloud_only,
                    name: child.name.to_string(),
                    path: child_path,
                    directory: child.directory,
                    files: child.files,
                    dirs: child.dirs,
                    modified_ms: child.modified_ms,
                    ext: if child.directory {
                        String::new()
                    } else {
                        extension_label(&child.name)
                    },
                    preview_children,
                }
            })
            .collect();

        let scope_prefix = normalize_key(&node_path);
        let scope_prefix_slash = format!("{scope_prefix}\\");
        let largest = if idx == 0 {
            self.largest.clone()
        } else {
            let mut filtered: Vec<Entry> = self
                .largest
                .iter()
                .filter(|e| normalize_key(&e.path).starts_with(&scope_prefix_slash))
                .cloned()
                .collect();
            if filtered.len() < 30 {
                // Collect top files inside this subtree from cached directory file entries.
                let mut seen: std::collections::HashSet<String> =
                    filtered.iter().map(|e| normalize_key(&e.path)).collect();
                let mut stack = vec![idx];
                let mut heap = BinaryHeap::new();
                while let Some(cur) = stack.pop() {
                    for &c in &self.nodes[cur].children {
                        let ci = c as usize;
                        let cn = &self.nodes[ci];
                        if cn.removed {
                            continue;
                        }
                        if cn.directory {
                            stack.push(ci);
                        } else {
                            let full = self.node_path(ci);
                            let full_key = normalize_key(&full);
                            if seen.insert(full_key) {
                                retain_largest(
                                    &mut heap,
                                    Entry {
                                        bytes: cn.bytes,
                                        logical_bytes: cn.bytes.saturating_add(cn.cloud_bytes),
                                        cloud_only: cn.cloud_only,
                                        name: cn.name.to_string(),
                                        path: full,
                                        directory: false,
                                        files: 1,
                                        dirs: 0,
                                        modified_ms: cn.modified_ms,
                                        ext: extension_label(&cn.name),
                                        preview_children: Vec::new(),
                                    },
                                    MAX_FILES,
                                );
                            }
                        }
                    }
                }
                filtered.extend(heap.into_iter().map(|r| r.0));
                filtered.sort_unstable_by_key(|a| std::cmp::Reverse(a.bytes));
                filtered.truncate(MAX_FILES);
            }
            filtered
        };

        let parent = Path::new(&node_path)
            .parent()
            .map(|p| p.to_string_lossy().into_owned());

        let (offenders, recoverable, recoverable_bytes) = build_insights(&entries, &largest);

        Scan {
            root: node_path,
            scan_root: self.scan_root.clone(),
            parent,
            bytes: node.bytes,
            logical_bytes: node.bytes.saturating_add(node.cloud_bytes),
            cloud_bytes: node.cloud_bytes,
            cloud_files: node.cloud_files,
            recoverable_bytes,
            files: node.files,
            folders: node.dirs,
            inaccessible: self.inaccessible,
            skipped_links: self.skipped_links,
            elapsed_ms: self.elapsed_ms,
            partial: self.partial,
            cached,
            entries,
            largest,
            extensions: self.extensions.clone(),
            offenders,
            recoverable,
        }
    }
}

pub fn classify_offender(
    path: &str,
    name: &str,
    bytes: u64,
    directory: bool,
    cloud_only: bool,
) -> (&'static str, Option<&'static str>) {
    if cloud_only || bytes == 0 {
        return ("Cloud-Only Stub", None);
    }
    if crate::dashboard_actions::is_protected_system_path(Path::new(path)) {
        return ("Protected System", None);
    }
    let lower_name = name.to_ascii_lowercase();
    let lower_path = path.to_ascii_lowercase();
    if directory {
        let base = lower_name.as_str();
        if matches!(
            base,
            "cache" | "code cache" | "gpucache" | "shadercache" | "crashdumps" | "temp" | "tmp"
        ) && !lower_path.contains("\\windows\\")
        {
            return ("Temp / Cache", Some("Recreates automatically"));
        }
        return ("Folder", None);
    }
    let in_downloads_or_temp =
        lower_path.contains("\\downloads\\") || lower_path.contains("\\appdata\\local\\temp\\");
    if lower_name.ends_with(".dmp")
        || lower_name.ends_with(".mdmp")
        || lower_name.ends_with(".hdmp")
    {
        return ("Log / Dump", Some("Old crash dump"));
    }
    if lower_name.ends_with(".tmp")
        || lower_name.ends_with(".temp")
        || lower_name.ends_with(".bak")
        || lower_name.ends_with(".old")
        || lower_name.ends_with(".gid")
    {
        return ("Temp / Cache", Some("Temporary or backup file"));
    }
    if lower_name.ends_with(".log") && bytes >= 1024 * 1024 {
        return ("Log / Dump", Some("Large log (>= 1 MiB)"));
    }
    if lower_name.ends_with(".iso")
        || lower_name.ends_with(".img")
        || lower_name.ends_with(".wim")
        || lower_name.ends_with(".esd")
        || lower_name.ends_with(".vhd")
        || lower_name.ends_with(".vhdx")
    {
        return (
            "ISO / Disk Image",
            in_downloads_or_temp.then_some("Downloaded disk image"),
        );
    }
    if in_downloads_or_temp
        && (lower_name.ends_with(".exe")
            || lower_name.ends_with(".msi")
            || lower_name.ends_with(".msix")
            || lower_name.ends_with(".zip")
            || lower_name.ends_with(".7z")
            || lower_name.ends_with(".rar"))
    {
        return (
            "Installer / Archive",
            Some("Installer or archive in Downloads/Temp"),
        );
    }
    ("Large File", None)
}

fn build_insights(
    entries: &[Entry],
    largest: &[Entry],
) -> (Vec<OffenderItem>, Vec<OffenderItem>, u64) {
    let mut offenders = Vec::new();
    let mut recoverable = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for e in largest.iter().chain(entries.iter()) {
        if e.bytes == 0 || e.cloud_only {
            continue;
        }
        let key = normalize_key(&e.path);
        if !seen.insert(key) {
            continue;
        }
        let (category, reason) =
            classify_offender(&e.path, &e.name, e.bytes, e.directory, e.cloud_only);
        let safe_to_recycle =
            !crate::dashboard_actions::is_protected_system_path(Path::new(&e.path));
        let item = OffenderItem {
            name: e.name.clone(),
            path: e.path.clone(),
            bytes: e.bytes,
            logical_bytes: e.logical_bytes,
            directory: e.directory,
            category,
            recoverable_reason: reason,
            safe_to_recycle,
        };
        if reason.is_some() && safe_to_recycle && recoverable.len() < MAX_RECOVERABLE {
            recoverable.push(item.clone());
        }
        offenders.push(item);
    }

    offenders.sort_unstable_by_key(|a| std::cmp::Reverse(a.bytes));
    offenders.truncate(MAX_OFFENDERS);
    recoverable.sort_unstable_by_key(|a| std::cmp::Reverse(a.bytes));
    let recoverable_bytes = recoverable
        .iter()
        .fold(0u64, |acc, it| acc.saturating_add(it.bytes));
    (offenders, recoverable, recoverable_bytes)
}

struct RawEntry {
    name: String,
    local_bytes: u64,
    logical_bytes: u64,
    modified_ms: i64,
    is_dir: bool,
    cloud_only: bool,
    is_non_cloud_reparse: bool,
}

fn filetime_to_unix_ms(low: u32, high: u32) -> i64 {
    let ticks = ((high as u64) << 32) | (low as u64);
    if ticks < 116_444_736_000_000_000 {
        return 0;
    }
    ((ticks - 116_444_736_000_000_000) / 10_000) as i64
}

fn extended_search_pattern(dir: &Path) -> Vec<u16> {
    let raw = dir.to_string_lossy();
    let trimmed = raw.trim_end_matches(['\\', '/']);
    let mut pattern = if trimmed.starts_with(r"\\?\") {
        format!(r"{trimmed}\*")
    } else if trimmed.starts_with(r"\\") {
        format!(r"\\?\UNC\{}\*", trimmed.trim_start_matches('\\'))
    } else {
        format!(r"\\?\{trimmed}\*")
    };
    if pattern.ends_with(r"\\*") {
        pattern = pattern.replace(r"\\*", r"\*");
    }
    pattern.encode_utf16().chain([0]).collect()
}

fn read_dir_win32(dir: &Path) -> Result<Vec<RawEntry>, ()> {
    let pattern = extended_search_pattern(dir);
    let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
    let handle = unsafe {
        FindFirstFileExW(
            pattern.as_ptr(),
            FindExInfoBasic,
            (&mut data as *mut WIN32_FIND_DATAW).cast(),
            FindExSearchNameMatch,
            std::ptr::null(),
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(());
    }
    let mut out = Vec::with_capacity(32);
    loop {
        let len = data
            .cFileName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(data.cFileName.len());
        let name_slice = &data.cFileName[..len];
        let is_dots = (len == 1 && name_slice[0] == b'.' as u16)
            || (len == 2 && name_slice[0] == b'.' as u16 && name_slice[1] == b'.' as u16);
        if !is_dots {
            let name = std::ffi::OsString::from_wide(name_slice)
                .to_string_lossy()
                .into_owned();
            let attrs = data.dwFileAttributes;
            let raw_bytes = ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64);
            let is_dir = attrs & FILE_ATTRIBUTE_DIRECTORY != 0;
            let is_reparse = attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0;
            let cloud_only = !is_dir && is_cloud_only_attrs(attrs);
            let is_non_cloud_reparse = is_reparse && !is_cloud_reparse_tag(data.dwReserved0);
            let modified_ms = filetime_to_unix_ms(
                data.ftLastWriteTime.dwLowDateTime,
                data.ftLastWriteTime.dwHighDateTime,
            );
            out.push(RawEntry {
                name,
                local_bytes: if cloud_only { 0 } else { raw_bytes },
                logical_bytes: raw_bytes,
                modified_ms,
                is_dir,
                cloud_only,
                is_non_cloud_reparse,
            });
        }
        if unsafe { FindNextFileW(handle, &mut data) } == 0 {
            break;
        }
    }
    unsafe {
        FindClose(handle);
    }
    Ok(out)
}

fn extension_label(name: &str) -> String {
    match Path::new(name).extension().filter(|e| !e.is_empty()) {
        Some(ext) => format!(".{}", ext.to_string_lossy().to_ascii_lowercase()),
        None => "No extension".into(),
    }
}

fn join_display_path(base: &str, child: &str) -> String {
    if base.ends_with('\\') || base.ends_with('/') {
        format!("{base}{child}")
    } else {
        format!(r"{base}\{child}")
    }
}

struct SubtreeResult {
    nodes: Vec<TreeNode>,
    inaccessible: u64,
    skipped_links: u64,
    largest: BinaryHeap<Reverse<Entry>>,
    extensions: HashMap<String, Extension>,
    partial: Option<&'static str>,
}

struct SharedLimits<'a> {
    cancelled: &'a AtomicBool,
    start: Instant,
    visited: AtomicUsize,
}

impl SharedLimits<'_> {
    fn check(&self) -> Option<&'static str> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Some("Scan canceled");
        }
        if self.visited.load(Ordering::Relaxed) >= MAX_ENTRIES {
            return Some("Scan reached the entry limit");
        }
        if self.start.elapsed() >= MAX_SCAN_TIME {
            return Some("Scan reached the time limit");
        }
        None
    }

    fn advance(&self) -> Option<&'static str> {
        if let Some(reason) = self.check() {
            return Some(reason);
        }
        self.visited.fetch_add(1, Ordering::Relaxed);
        None
    }
}

fn retain_largest(heap: &mut BinaryHeap<Reverse<Entry>>, item: Entry, limit: usize) {
    if heap.len() < limit {
        heap.push(Reverse(item));
    } else if let Some(mut top) = heap.peek_mut()
        && item > top.0
    {
        *top = Reverse(item);
    }
}

fn record_file(
    path: &str,
    item: &RawEntry,
    ext: &str,
    largest: &mut BinaryHeap<Reverse<Entry>>,
    extensions: &mut HashMap<String, Extension>,
) {
    if item.cloud_only {
        return;
    }
    let local_bytes = item.local_bytes;
    let key = if extensions.len() >= MAX_EXTENSIONS && !extensions.contains_key(ext) {
        "Other extensions".to_owned()
    } else {
        ext.to_owned()
    };
    let total = extensions.entry(key.clone()).or_insert(Extension {
        name: key,
        ..Extension::default()
    });
    total.bytes = total.bytes.saturating_add(local_bytes);
    total.files += 1;
    if local_bytes > total.top_file_size || total.top_file.is_empty() {
        total.top_file_size = local_bytes;
        total.top_file = item.name.clone();
    }
    if largest.len() < MAX_FILES
        || largest
            .peek()
            .is_some_and(|last| local_bytes > last.0.bytes)
    {
        retain_largest(
            largest,
            Entry {
                bytes: local_bytes,
                logical_bytes: item.logical_bytes,
                cloud_only: false,
                name: item.name.clone(),
                path: path.to_owned(),
                directory: false,
                files: 1,
                dirs: 0,
                modified_ms: item.modified_ms,
                ext: ext.to_owned(),
                preview_children: Vec::new(),
            },
            MAX_FILES,
        );
    }
}

fn walk_subtree(
    root_name: String,
    root_path: String,
    root_modified: i64,
    limits: &SharedLimits<'_>,
) -> SubtreeResult {
    let mut nodes = vec![TreeNode {
        name: root_name.into_boxed_str(),
        bytes: 0,
        cloud_bytes: 0,
        cloud_files: 0,
        files: 0,
        dirs: 0,
        modified_ms: root_modified,
        parent: NO_PARENT,
        children: Vec::new(),
        directory: true,
        cloud_only: false,
        removed: false,
    }];
    let mut inaccessible = 0u64;
    let mut skipped_links = 0u64;
    let mut largest = BinaryHeap::new();
    let mut extensions = HashMap::new();
    let mut partial = None;

    // Iterative DFS with transient paths on the stack (zero full paths stored on TreeNodes).
    let mut stack: Vec<(usize, Option<String>)> = vec![(0, Some(root_path))];
    while let Some((dir_idx, maybe_path)) = stack.pop() {
        let Some(dir_path) = maybe_path else {
            let mut sum_bytes = 0u64;
            let mut sum_cloud_bytes = 0u64;
            let mut sum_cloud_files = 0u64;
            let mut sum_files = 0u64;
            let mut sum_dirs = 0u64;
            let children = nodes[dir_idx].children.clone();
            for c in children {
                let cn = &nodes[c as usize];
                if cn.directory {
                    sum_bytes = sum_bytes.saturating_add(cn.bytes);
                    sum_cloud_bytes = sum_cloud_bytes.saturating_add(cn.cloud_bytes);
                    sum_cloud_files = sum_cloud_files.saturating_add(cn.cloud_files);
                    sum_files = sum_files.saturating_add(cn.files);
                    sum_dirs = sum_dirs.saturating_add(cn.dirs + 1);
                }
            }
            nodes[dir_idx].bytes = nodes[dir_idx].bytes.saturating_add(sum_bytes);
            nodes[dir_idx].cloud_bytes = nodes[dir_idx].cloud_bytes.saturating_add(sum_cloud_bytes);
            nodes[dir_idx].cloud_files = nodes[dir_idx].cloud_files.saturating_add(sum_cloud_files);
            nodes[dir_idx].files = nodes[dir_idx].files.saturating_add(sum_files);
            nodes[dir_idx].dirs = nodes[dir_idx].dirs.saturating_add(sum_dirs);
            continue;
        };
        if let Some(reason) = limits.check() {
            partial = Some(reason);
            continue;
        }
        let Ok(raw_items) = read_dir_win32(Path::new(&dir_path)) else {
            inaccessible += 1;
            continue;
        };
        stack.push((dir_idx, None));
        let mut dir_file_bytes = 0u64;
        let mut dir_cloud_bytes = 0u64;
        let mut dir_cloud_files = 0u64;
        let mut dir_file_count = 0u64;
        let mut top_files: Vec<RawEntry> = Vec::new();
        let mut sub_dirs: Vec<(usize, String)> = Vec::new();

        for item in raw_items {
            if let Some(reason) = limits.advance() {
                partial = Some(reason);
                break;
            }
            if item.is_non_cloud_reparse {
                skipped_links += 1;
                continue;
            }
            if item.is_dir {
                let child_path = join_display_path(&dir_path, &item.name);
                let child_idx = nodes.len();
                nodes.push(TreeNode {
                    name: item.name.into_boxed_str(),
                    bytes: 0,
                    cloud_bytes: 0,
                    cloud_files: 0,
                    files: 0,
                    dirs: 0,
                    modified_ms: item.modified_ms,
                    parent: dir_idx as u32,
                    children: Vec::new(),
                    directory: true,
                    cloud_only: false,
                    removed: false,
                });
                nodes[dir_idx].children.push(child_idx as u32);
                sub_dirs.push((child_idx, child_path));
            } else {
                let child_path = join_display_path(&dir_path, &item.name);
                let ext = extension_label(&item.name);
                dir_file_bytes = dir_file_bytes.saturating_add(item.local_bytes);
                if item.cloud_only {
                    dir_cloud_bytes = dir_cloud_bytes.saturating_add(item.logical_bytes);
                    dir_cloud_files += 1;
                }
                dir_file_count += 1;
                record_file(&child_path, &item, &ext, &mut largest, &mut extensions);
                top_files.push(item);
            }
        }
        nodes[dir_idx].bytes = dir_file_bytes;
        nodes[dir_idx].cloud_bytes = dir_cloud_bytes;
        nodes[dir_idx].cloud_files = dir_cloud_files;
        nodes[dir_idx].files = dir_file_count;

        if top_files.len() > MAX_STORED_FILES_PER_DIR {
            top_files.select_nth_unstable_by(MAX_STORED_FILES_PER_DIR, |a, b| {
                b.local_bytes
                    .cmp(&a.local_bytes)
                    .then_with(|| b.logical_bytes.cmp(&a.logical_bytes))
            });
            top_files.truncate(MAX_STORED_FILES_PER_DIR);
        }
        for file in top_files {
            let child_idx = nodes.len();
            nodes.push(TreeNode {
                name: file.name.into_boxed_str(),
                bytes: file.local_bytes,
                cloud_bytes: if file.cloud_only {
                    file.logical_bytes
                } else {
                    0
                },
                cloud_files: u64::from(file.cloud_only),
                files: 1,
                dirs: 0,
                modified_ms: file.modified_ms,
                parent: dir_idx as u32,
                children: Vec::new(),
                directory: false,
                cloud_only: file.cloud_only,
                removed: false,
            });
            nodes[dir_idx].children.push(child_idx as u32);
        }
        for (sub, sub_path) in sub_dirs {
            stack.push((sub, Some(sub_path)));
        }
    }

    SubtreeResult {
        nodes,
        inaccessible,
        skipped_links,
        largest,
        extensions,
        partial,
    }
}

fn scan_tree(path: PathBuf, cancel: &AtomicBool) -> Result<CachedTree, String> {
    let start = Instant::now();
    let root_str = path.to_string_lossy().into_owned();
    let root_name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned();

    let limits = SharedLimits {
        cancelled: cancel,
        start,
        visited: AtomicUsize::new(0),
    };

    let raw_root = read_dir_win32(&path).map_err(|()| {
        format!(
            "Could not scan {}. Access denied or path not found.",
            path.display()
        )
    })?;

    let mut nodes = vec![TreeNode {
        name: root_name.into_boxed_str(),
        bytes: 0,
        cloud_bytes: 0,
        cloud_files: 0,
        files: 0,
        dirs: 0,
        modified_ms: 0,
        parent: NO_PARENT,
        children: Vec::new(),
        directory: true,
        cloud_only: false,
        removed: false,
    }];
    let mut inaccessible = 0u64;
    let mut skipped_links = 0u64;
    let mut largest = BinaryHeap::new();
    let mut extensions: HashMap<String, Extension> = HashMap::new();
    let mut partial = limits.check();

    let mut top_dirs: Vec<RawEntry> = Vec::new();
    let mut root_files: Vec<RawEntry> = Vec::new();
    let mut root_file_bytes = 0u64;
    let mut root_cloud_bytes = 0u64;
    let mut root_cloud_files = 0u64;
    let mut root_file_count = 0u64;

    if partial.is_none() {
        for item in raw_root {
            if let Some(reason) = limits.advance() {
                partial = Some(reason);
                break;
            }
            if item.is_non_cloud_reparse {
                skipped_links += 1;
                continue;
            }
            if item.is_dir {
                top_dirs.push(item);
            } else {
                let child_path = join_display_path(&root_str, &item.name);
                let ext = extension_label(&item.name);
                root_file_bytes = root_file_bytes.saturating_add(item.local_bytes);
                if item.cloud_only {
                    root_cloud_bytes = root_cloud_bytes.saturating_add(item.logical_bytes);
                    root_cloud_files += 1;
                }
                root_file_count += 1;
                record_file(&child_path, &item, &ext, &mut largest, &mut extensions);
                root_files.push(item);
            }
        }
    }

    // Scan top-level directories in parallel across up to 8 worker threads!
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8)
        .min(top_dirs.len().max(1));

    let queue = Mutex::new(top_dirs);
    let results: Mutex<Vec<SubtreeResult>> = Mutex::new(Vec::new());

    if workers <= 1 {
        let items = queue.into_inner().unwrap_or_else(|e| e.into_inner());
        let mut out = Vec::with_capacity(items.len());
        for dir in items {
            let child_path = join_display_path(&root_str, &dir.name);
            out.push(walk_subtree(dir.name, child_path, dir.modified_ms, &limits));
        }
        *results.lock().unwrap_or_else(|e| e.into_inner()) = out;
    } else {
        std::thread::scope(|s| {
            for _ in 0..workers {
                let queue = &queue;
                let results = &results;
                let limits = &limits;
                let root_ref = &root_str;
                s.spawn(move || {
                    loop {
                        let next = queue.lock().unwrap_or_else(|e| e.into_inner()).pop();
                        let Some(dir) = next else { break };
                        let child_path = join_display_path(root_ref, &dir.name);
                        let sub = walk_subtree(dir.name, child_path, dir.modified_ms, limits);
                        results.lock().unwrap_or_else(|e| e.into_inner()).push(sub);
                    }
                });
            }
        });
    }

    nodes[0].bytes = root_file_bytes;
    nodes[0].cloud_bytes = root_cloud_bytes;
    nodes[0].cloud_files = root_cloud_files;
    nodes[0].files = root_file_count;

    if root_files.len() > MAX_STORED_FILES_PER_DIR {
        root_files.select_nth_unstable_by(MAX_STORED_FILES_PER_DIR, |a, b| {
            b.local_bytes
                .cmp(&a.local_bytes)
                .then_with(|| b.logical_bytes.cmp(&a.logical_bytes))
        });
        root_files.truncate(MAX_STORED_FILES_PER_DIR);
    }
    for file in root_files {
        let idx = nodes.len();
        nodes.push(TreeNode {
            name: file.name.into_boxed_str(),
            bytes: file.local_bytes,
            cloud_bytes: if file.cloud_only {
                file.logical_bytes
            } else {
                0
            },
            cloud_files: u64::from(file.cloud_only),
            files: 1,
            dirs: 0,
            modified_ms: file.modified_ms,
            parent: 0,
            children: Vec::new(),
            directory: false,
            cloud_only: file.cloud_only,
            removed: false,
        });
        nodes[0].children.push(idx as u32);
    }

    for sub in results.into_inner().unwrap_or_else(|e| e.into_inner()) {
        inaccessible += sub.inaccessible;
        skipped_links += sub.skipped_links;
        if partial.is_none() && sub.partial.is_some() {
            partial = sub.partial;
        }
        for Reverse(entry) in sub.largest {
            retain_largest(&mut largest, entry, MAX_FILES);
        }
        for (ext_key, ext_val) in sub.extensions {
            let key = if extensions.len() >= MAX_EXTENSIONS && !extensions.contains_key(&ext_key) {
                "Other extensions".to_owned()
            } else {
                ext_key
            };
            let target = extensions.entry(key.clone()).or_insert(Extension {
                name: key,
                ..Extension::default()
            });
            target.bytes = target.bytes.saturating_add(ext_val.bytes);
            target.files += ext_val.files;
            if ext_val.top_file_size > target.top_file_size || target.top_file.is_empty() {
                target.top_file_size = ext_val.top_file_size;
                target.top_file = ext_val.top_file;
            }
        }
        if sub.nodes.is_empty() {
            continue;
        }
        let base_offset = nodes.len() as u32;
        let sub_root_bytes = sub.nodes[0].bytes;
        let sub_root_cloud_bytes = sub.nodes[0].cloud_bytes;
        let sub_root_cloud_files = sub.nodes[0].cloud_files;
        let sub_root_files = sub.nodes[0].files;
        let sub_root_dirs = sub.nodes[0].dirs;
        for (local_idx, mut node) in sub.nodes.into_iter().enumerate() {
            node.parent = if local_idx == 0 {
                0
            } else if node.parent != NO_PARENT {
                node.parent + base_offset
            } else {
                NO_PARENT
            };
            for c in &mut node.children {
                *c += base_offset;
            }
            nodes.push(node);
        }
        nodes[0].children.push(base_offset);
        nodes[0].bytes = nodes[0].bytes.saturating_add(sub_root_bytes);
        nodes[0].cloud_bytes = nodes[0].cloud_bytes.saturating_add(sub_root_cloud_bytes);
        nodes[0].cloud_files = nodes[0].cloud_files.saturating_add(sub_root_cloud_files);
        nodes[0].files = nodes[0].files.saturating_add(sub_root_files);
        nodes[0].dirs = nodes[0].dirs.saturating_add(sub_root_dirs + 1);
    }

    nodes.shrink_to_fit();
    for node in &mut nodes {
        node.children.shrink_to_fit();
    }

    let largest_sorted: Vec<Entry> = largest
        .into_sorted_vec()
        .into_iter()
        .map(|item| item.0)
        .collect();
    let mut ext_sorted: Vec<Extension> = extensions.into_values().collect();
    ext_sorted.sort_unstable_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));

    let mut tree = CachedTree {
        scan_root: root_str,
        nodes,
        path_index: HashMap::new(),
        largest: largest_sorted,
        extensions: ext_sorted,
        inaccessible,
        skipped_links,
        elapsed_ms: start.elapsed().as_millis(),
        partial,
    };

    // Index directories only (cuts path_index memory ~85-90%).
    let dir_count = tree.nodes.iter().filter(|n| n.directory).count();
    let mut path_index = HashMap::with_capacity(dir_count);
    for (idx, node) in tree.nodes.iter().enumerate() {
        if node.directory {
            let full = tree.node_path(idx);
            path_index.insert(normalize_key(&full).into_boxed_str(), idx as u32);
        }
    }
    tree.path_index = path_index;

    Ok(tree)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn scan_totals_and_largest_files_match_the_tree() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        let dir = tempfile::tempdir_in(base).unwrap();
        let child = dir.path().join("files");
        fs::create_dir(&child).unwrap();
        let long_file = child.join("long.txt");
        fs::write(&long_file, [0; 35]).unwrap();
        fs::write(dir.path().join("short.txt"), [0; 5]).unwrap();
        let tree = scan_tree(dir.path().to_path_buf(), &AtomicBool::new(false)).unwrap();
        let result = tree.view_for(0, false);
        assert_eq!((result.files, result.folders, result.bytes), (2, 1, 40));
        assert_eq!(result.entries[0].name, "files");
        assert_eq!(result.entries[0].preview_children.len(), 1);
        assert_eq!(result.largest[0].bytes, 35);
        assert_eq!(result.extensions[0].bytes, 40);
        // Verify instant cached drill-down to child folder and directory-only path_index lookup
        let child_key = normalize_key(&child.to_string_lossy());
        let child_idx = *tree.path_index.get(child_key.as_str()).unwrap() as usize;
        let sub = tree.view_for(child_idx, true);
        assert_eq!(sub.bytes, 35);
        assert_eq!(sub.entries[0].name, "long.txt");
        // Verify file lookup still works via parent directory in directory-only index
        let file_key = normalize_key(&long_file.to_string_lossy());
        assert!(!tree.path_index.contains_key(file_key.as_str()));
        let file_idx = tree.find_path_index(&long_file, &file_key).unwrap();
        assert_eq!(tree.nodes[file_idx].bytes, 35);
        assert!(
            scan_tree(dir.path().to_path_buf(), &AtomicBool::new(true))
                .unwrap()
                .partial
                .is_some()
        );
    }

    #[test]
    fn cloud_attribute_and_reparse_classification() {
        assert!(is_cloud_only_attrs(FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS));
        assert!(is_cloud_only_attrs(FILE_ATTRIBUTE_OFFLINE));
        assert!(!is_cloud_only_attrs(0x20)); // FILE_ATTRIBUTE_ARCHIVE

        assert!(is_cloud_reparse_tag(0x9000_001A));
        assert!(is_cloud_reparse_tag(IO_REPARSE_TAG_ONEDRIVE));
        assert!(!is_cloud_reparse_tag(0xA000_000C)); // IO_REPARSE_TAG_SYMLINK
        assert!(!is_cloud_reparse_tag(0xA000_0003)); // IO_REPARSE_TAG_MOUNT_POINT
    }

    #[test]
    fn offender_and_recoverable_candidate_filtering() {
        let (cat_stub, rec_stub) = classify_offender(
            r"C:\Users\Alice\OneDrive\video.mp4",
            "video.mp4",
            5_000_000_000,
            false,
            true,
        );
        assert_eq!(cat_stub, "Cloud-Only Stub");
        assert!(rec_stub.is_none());

        let (cat_sys, rec_sys) = classify_offender(
            r"C:\Windows\System32\huge.dmp",
            "huge.dmp",
            500_000_000,
            false,
            false,
        );
        assert_eq!(cat_sys, "Protected System");
        assert!(rec_sys.is_none());

        let (cat_tmp, rec_tmp) = classify_offender(
            r"C:\Users\Alice\AppData\Local\Temp\crash.dmp",
            "crash.dmp",
            128_000_000,
            false,
            false,
        );
        assert_eq!(cat_tmp, "Log / Dump");
        assert!(rec_tmp.is_some());

        let entries = vec![
            Entry {
                bytes: 2_000_000_000,
                logical_bytes: 2_000_000_000,
                cloud_only: false,
                name: "big.iso".into(),
                path: r"C:\Users\Alice\Downloads\big.iso".into(),
                directory: false,
                files: 1,
                dirs: 0,
                modified_ms: 0,
                ext: ".iso".into(),
                preview_children: Vec::new(),
            },
            Entry {
                bytes: 0,
                logical_bytes: 9_000_000_000,
                cloud_only: true,
                name: "cloud.mkv".into(),
                path: r"C:\Users\Alice\OneDrive\cloud.mkv".into(),
                directory: false,
                files: 1,
                dirs: 0,
                modified_ms: 0,
                ext: ".mkv".into(),
                preview_children: Vec::new(),
            },
        ];
        let (offenders, recoverable, rec_bytes) = build_insights(&entries, &[]);
        assert_eq!(offenders.len(), 1);
        assert_eq!(recoverable.len(), 1);
        assert_eq!(rec_bytes, 2_000_000_000);
    }

    #[test]
    fn detects_onedrive_and_custom_known_folder_redirection() {
        let (od, custom) = classify_known_folder_redirection(
            r"C:\Users\Alice\OneDrive\Desktop",
            "Desktop",
            Some(r"C:\Users\Alice"),
            &[r"C:\Users\Alice\OneDrive"],
        );
        assert!(od);
        assert!(custom);

        let (od2, custom2) = classify_known_folder_redirection(
            r"D:\Media\Videos",
            "Videos",
            Some(r"C:\Users\Alice"),
            &[r"C:\Users\Alice\OneDrive"],
        );
        assert!(!od2);
        assert!(custom2);

        let (od3, custom3) = classify_known_folder_redirection(
            r"C:\Users\Alice\Downloads",
            "Downloads",
            Some(r"C:\Users\Alice"),
            &[r"C:\Users\Alice\OneDrive"],
        );
        assert!(!od3);
        assert!(!custom3);
    }

    #[test]
    fn fast_file_finder_queries_cached_tree_by_name_and_ext() {
        let state = Arc::new(State::default());
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("logs")).unwrap();
        fs::write(
            dir.path().join("logs").join("crash_2026.log"),
            vec![1u8; 42],
        )
        .unwrap();
        fs::write(dir.path().join("notes.txt"), vec![2u8; 10]).unwrap();
        let job = State::begin(&state).unwrap();
        let _ = job.scan(dir.path().to_path_buf()).unwrap();

        let hits = state.find("crash .log", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "crash_2026.log");
        assert_eq!(hits[0].bytes, 42);
    }
}
