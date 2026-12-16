use crate::{dashboard_actions, secrets};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

const JIRA_FILE: &str = "jira-config.json";
const DEFAULT_JQL: &str = "assignee = currentUser() ORDER BY updated DESC";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JiraConfig {
    pub base_url: String,
    pub email: String,
    /// Stored DPAPI-encrypted on disk (`dpapi:<base64>`), decrypted in memory when loaded.
    pub api_token: String,
    pub jql: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JiraPublicConfig {
    pub base_url: String,
    pub email: String,
    pub has_token: bool,
    pub jql: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JiraIssue {
    pub key: String,
    pub summary: String,
    pub status: String,
    pub priority: String,
    pub issue_type: String,
    pub assignee: String,
    pub updated: String,
    pub last_change: String,
    pub browse_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JiraTransition {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JiraComment {
    pub author: String,
    pub created: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JiraAttachment {
    pub id: String,
    pub filename: String,
    pub size: u64,
    pub created: String,
    pub author: String,
    pub content_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JiraSubtask {
    pub key: String,
    pub summary: String,
    pub status: String,
    pub issue_type: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JiraLinkedIssue {
    pub relationship: String,
    pub key: String,
    pub summary: String,
    pub status: String,
    pub priority: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JiraHistoryItem {
    pub field: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JiraHistoryEntry {
    pub author: String,
    pub created: String,
    pub items: Vec<JiraHistoryItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JiraIssueDetail {
    pub key: String,
    pub project_key: String,
    pub issue_type: String,
    pub summary: String,
    pub description: String,
    pub status: String,
    pub priority: String,
    pub assignee: String,
    pub reporter: String,
    pub created: String,
    pub updated: String,
    pub browse_url: String,
    pub labels: Vec<String>,
    pub transitions: Vec<JiraTransition>,
    pub comments: Vec<JiraComment>,
    pub subtasks: Vec<JiraSubtask>,
    pub attachments: Vec<JiraAttachment>,
    pub links: Vec<JiraLinkedIssue>,
    pub history: Vec<JiraHistoryEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum JiraAction {
    SaveConfig {
        base_url: String,
        email: String,
        api_token: String,
        jql: String,
    },
    ClearConfig,
    FetchIssues {
        jql: Option<String>,
    },
    GetIssueDetail {
        key: String,
    },
    TransitionIssue {
        key: String,
        transition_id: String,
    },
    AddComment {
        key: String,
        body: String,
    },
    CreateSubtask {
        parent_key: String,
        summary: String,
    },
    UploadAttachment {
        key: String,
        file_path: String,
    },
    OpenAttachment {
        url: String,
    },
    AssignToMe {
        key: String,
    },
    OpenIssue {
        key: String,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JiraResponse {
    pub config: JiraPublicConfig,
    pub issues: Vec<JiraIssue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<JiraIssueDetail>,
    pub message: String,
}

pub struct JiraManager {
    file: Option<PathBuf>,
    config: Mutex<JiraConfig>,
}

impl JiraManager {
    pub fn open(dir: Option<&Path>) -> Self {
        let file = dir.map(|d| d.join(JIRA_FILE));
        let mut needs_migration = false;
        let mut config = file
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str::<JiraConfig>(&raw).ok())
            .unwrap_or_default();
        if !config.api_token.is_empty() {
            if !config.api_token.starts_with("dpapi:") {
                needs_migration = true;
            }
            config.api_token = secrets::unprotect_secret(&config.api_token).unwrap_or_default();
        }
        if config.jql.trim().is_empty() {
            config.jql = DEFAULT_JQL.into();
        }
        let mgr = Self {
            file,
            config: Mutex::new(config.clone()),
        };
        if needs_migration && !config.api_token.is_empty() {
            mgr.persist(&config);
        }
        mgr
    }

    fn lock_cfg(&self) -> std::sync::MutexGuard<'_, JiraConfig> {
        self.config.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn public_config(&self) -> JiraPublicConfig {
        let cfg = self.lock_cfg();
        JiraPublicConfig {
            base_url: cfg.base_url.clone(),
            email: cfg.email.clone(),
            has_token: !cfg.api_token.is_empty(),
            jql: cfg.jql.clone(),
        }
    }

    fn persist(&self, cfg: &JiraConfig) {
        let Some(path) = &self.file else {
            return;
        };
        let mut disk_cfg = cfg.clone();
        if !disk_cfg.api_token.is_empty() {
            match secrets::protect_secret(&disk_cfg.api_token) {
                Ok(enc) => disk_cfg.api_token = enc,
                Err(_) => return, // Never fall back to writing plaintext secrets to disk.
            }
        }
        secrets::write_json_atomic(path, &disk_cfg);
    }

    pub fn execute(&self, action: JiraAction) -> Result<JiraResponse, String> {
        match action {
            JiraAction::SaveConfig {
                base_url,
                email,
                api_token,
                jql,
            } => {
                let clean_url = base_url.trim().trim_end_matches('/').to_owned();
                if !clean_url.starts_with("https://") {
                    return Err("Jira Base URL must start with https:// (e.g. https://yourteam.atlassian.net).".into());
                }
                let updated = {
                    let mut guard = self.lock_cfg();
                    guard.base_url = clean_url;
                    guard.email = email.trim().to_owned();
                    if !api_token.trim().is_empty() {
                        guard.api_token = api_token.trim().to_owned();
                    }
                    guard.jql = if jql.trim().is_empty() {
                        DEFAULT_JQL.into()
                    } else {
                        jql.trim().to_owned()
                    };
                    guard.clone()
                };
                self.persist(&updated);
                Ok(JiraResponse {
                    config: self.public_config(),
                    issues: Vec::new(),
                    detail: None,
                    message:
                        "Saved Jira connection settings (API token encrypted with Windows DPAPI)."
                            .into(),
                })
            }
            JiraAction::ClearConfig => {
                let empty = JiraConfig {
                    jql: DEFAULT_JQL.into(),
                    ..JiraConfig::default()
                };
                *self.lock_cfg() = empty.clone();
                self.persist(&empty);
                Ok(JiraResponse {
                    config: self.public_config(),
                    issues: Vec::new(),
                    detail: None,
                    message: "Cleared Jira credentials.".into(),
                })
            }
            JiraAction::OpenIssue { key } => {
                let cfg = self.lock_cfg().clone();
                if cfg.base_url.is_empty() {
                    return Err("Configure your Jira Base URL first.".into());
                }
                let clean = validate_issue_key(&key)?;
                let url = format!("{}/browse/{clean}", cfg.base_url);
                dashboard_actions::shell_open(&url, None, false)?;
                Ok(JiraResponse {
                    config: self.public_config(),
                    issues: Vec::new(),
                    detail: None,
                    message: format!("Opened {clean} in browser."),
                })
            }
            JiraAction::FetchIssues { jql } => {
                let cfg = self.lock_cfg().clone();
                if cfg.base_url.is_empty() || cfg.api_token.is_empty() {
                    return Err("Configure your Jira Base URL, Email, and API Token first.".into());
                }
                let query = jql
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&cfg.jql);
                let issues = fetch_issues_http(&cfg, query)?;
                let count = issues.len();
                Ok(JiraResponse {
                    config: self.public_config(),
                    issues,
                    detail: None,
                    message: format!("Loaded {count} Jira issue(s)."),
                })
            }
            JiraAction::GetIssueDetail { key } => {
                let cfg = self.lock_cfg().clone();
                if cfg.base_url.is_empty() || cfg.api_token.is_empty() {
                    return Err("Configure Jira credentials first.".into());
                }
                let clean = validate_issue_key(&key)?;
                let detail = fetch_issue_detail_http(&cfg, clean)?;
                Ok(JiraResponse {
                    config: self.public_config(),
                    issues: Vec::new(),
                    detail: Some(detail),
                    message: format!("Loaded details for {clean}."),
                })
            }
            JiraAction::TransitionIssue { key, transition_id } => {
                let cfg = self.lock_cfg().clone();
                if cfg.base_url.is_empty() || cfg.api_token.is_empty() {
                    return Err("Configure Jira credentials first.".into());
                }
                let clean = validate_issue_key(&key)?;
                let tid = transition_id.trim();
                if tid.is_empty() || !tid.chars().all(|c| c.is_ascii_digit()) {
                    return Err("Invalid Jira transition ID.".into());
                }
                let url = format!("{}/rest/api/2/issue/{clean}/transitions", cfg.base_url);
                let payload = serde_json::json!({ "transition": { "id": tid } }).to_string();
                jira_post_json(&cfg, &url, &payload)?;
                let detail = fetch_issue_detail_http(&cfg, clean).ok();
                Ok(JiraResponse {
                    config: self.public_config(),
                    issues: Vec::new(),
                    detail,
                    message: format!("Updated workflow status on {clean}."),
                })
            }
            JiraAction::AddComment { key, body } => {
                let cfg = self.lock_cfg().clone();
                if cfg.base_url.is_empty() || cfg.api_token.is_empty() {
                    return Err("Configure Jira credentials first.".into());
                }
                let clean_key = validate_issue_key(&key)?;
                let clean_body = body.trim();
                if clean_body.is_empty() {
                    return Err("Comment text is required.".into());
                }
                let url = format!("{}/rest/api/2/issue/{clean_key}/comment", cfg.base_url);
                let payload = serde_json::json!({ "body": clean_body }).to_string();
                jira_post_json(&cfg, &url, &payload)?;
                let detail = fetch_issue_detail_http(&cfg, clean_key).ok();
                Ok(JiraResponse {
                    config: self.public_config(),
                    issues: Vec::new(),
                    detail,
                    message: format!("Added comment to {clean_key}."),
                })
            }
            JiraAction::CreateSubtask {
                parent_key,
                summary,
            } => {
                let cfg = self.lock_cfg().clone();
                if cfg.base_url.is_empty() || cfg.api_token.is_empty() {
                    return Err("Configure Jira credentials first.".into());
                }
                let clean_parent = validate_issue_key(&parent_key)?;
                let clean_summary = summary.trim();
                if clean_summary.is_empty() {
                    return Err("Subtask summary is required.".into());
                }
                let project_key = clean_parent.split('-').next().unwrap_or(clean_parent);
                let subtask_type_id = find_subtask_type_id(&cfg, project_key);
                let issue_type_val = match subtask_type_id {
                    Some(id) => serde_json::json!({ "id": id }),
                    None => serde_json::json!({ "name": "Sub-task" }),
                };
                let url = format!("{}/rest/api/2/issue", cfg.base_url);
                let payload = serde_json::json!({
                    "fields": {
                        "project": { "key": project_key },
                        "parent": { "key": clean_parent },
                        "summary": clean_summary,
                        "issuetype": issue_type_val
                    }
                })
                .to_string();
                let resp_bytes = jira_post_json(&cfg, &url, &payload)?;
                let created_key = serde_json::from_slice::<serde_json::Value>(&resp_bytes)
                    .ok()
                    .and_then(|v| v.get("key").and_then(|k| k.as_str()).map(str::to_owned))
                    .unwrap_or_else(|| "subtask".into());
                let detail = fetch_issue_detail_http(&cfg, clean_parent).ok();
                Ok(JiraResponse {
                    config: self.public_config(),
                    issues: Vec::new(),
                    detail,
                    message: format!("Created subtask {created_key} under {clean_parent}."),
                })
            }
            JiraAction::UploadAttachment { key, file_path } => {
                let cfg = self.lock_cfg().clone();
                if cfg.base_url.is_empty() || cfg.api_token.is_empty() {
                    return Err("Configure Jira credentials first.".into());
                }
                let clean_key = validate_issue_key(&key)?;
                let path = Path::new(file_path.trim());
                let meta = fs::metadata(path)
                    .map_err(|e| format!("Cannot read '{}': {e}", path.display()))?;
                if !meta.is_file() {
                    return Err("Selected attachment is not a regular file.".into());
                }
                const MAX_ATTACH_BYTES: u64 = 25 * 1024 * 1024;
                if meta.len() > MAX_ATTACH_BYTES {
                    return Err("Attachment exceeds 25 MiB upload limit.".into());
                }
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("attachment.bin")
                    .replace(['"', '\r', '\n'], "_");
                let bytes = fs::read(path).map_err(|e| format!("Failed reading file: {e}"))?;
                let url = format!("{}/rest/api/2/issue/{clean_key}/attachments", cfg.base_url);
                jira_post_attachment(&cfg, &url, &file_name, &bytes)?;
                let detail = fetch_issue_detail_http(&cfg, clean_key).ok();
                Ok(JiraResponse {
                    config: self.public_config(),
                    issues: Vec::new(),
                    detail,
                    message: format!("Uploaded '{file_name}' to {clean_key}."),
                })
            }
            JiraAction::OpenAttachment { url } => {
                let clean = url.trim();
                if !clean.starts_with("https://") {
                    return Err("Attachment URL must use https://.".into());
                }
                dashboard_actions::shell_open(clean, None, false)?;
                Ok(JiraResponse {
                    config: self.public_config(),
                    issues: Vec::new(),
                    detail: None,
                    message: "Opened attachment in browser.".into(),
                })
            }
            JiraAction::AssignToMe { key } => {
                let cfg = self.lock_cfg().clone();
                if cfg.base_url.is_empty() || cfg.api_token.is_empty() {
                    return Err("Configure Jira credentials first.".into());
                }
                let clean_key = validate_issue_key(&key)?;
                let me_bytes = jira_get_json(&cfg, &format!("{}/rest/api/2/myself", cfg.base_url))?;
                let me: serde_json::Value =
                    serde_json::from_slice(&me_bytes).map_err(|e| e.to_string())?;
                let payload = if let Some(account_id) = me.get("accountId").and_then(|v| v.as_str())
                {
                    serde_json::json!({ "accountId": account_id }).to_string()
                } else if let Some(name) = me.get("name").and_then(|v| v.as_str()) {
                    serde_json::json!({ "name": name }).to_string()
                } else {
                    return Err("Could not determine current Jira account.".into());
                };
                let url = format!("{}/rest/api/2/issue/{clean_key}/assignee", cfg.base_url);
                jira_put_json(&cfg, &url, &payload)?;
                let detail = fetch_issue_detail_http(&cfg, clean_key).ok();
                Ok(JiraResponse {
                    config: self.public_config(),
                    issues: Vec::new(),
                    detail,
                    message: format!("Assigned {clean_key} to you."),
                })
            }
        }
    }
}

fn validate_issue_key(key: &str) -> Result<&str, String> {
    let clean = key.trim();
    if clean.is_empty() || !clean.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("Invalid Jira issue key.".into());
    }
    Ok(clean)
}

fn auth_header(cfg: &JiraConfig) -> String {
    if cfg.email.is_empty() {
        format!("Bearer {}", cfg.api_token)
    } else {
        let pair = format!("{}:{}", cfg.email, cfg.api_token);
        format!("Basic {}", secrets::base64_encode(pair.as_bytes()))
    }
}

fn jira_send_json(
    cfg: &JiraConfig,
    method: &str,
    url: &str,
    body: &str,
) -> Result<Vec<u8>, String> {
    let auth = auth_header(cfg);
    let resp = secrets::http_request(
        method,
        url,
        &[
            ("Authorization", auth.as_str()),
            ("Content-Type", "application/json"),
            ("Accept", "application/json"),
        ],
        Some(body.as_bytes()),
        15_000,
        false,
        4 * 1024 * 1024,
    )?;
    if !(200..300).contains(&resp.status) {
        let detail = String::from_utf8_lossy(&resp.body);
        let brief = detail.trim().chars().take(240).collect::<String>();
        return Err(format!("Jira HTTP {}: {}", resp.status, brief));
    }
    Ok(resp.body)
}

fn jira_post_json(cfg: &JiraConfig, url: &str, body: &str) -> Result<Vec<u8>, String> {
    jira_send_json(cfg, "POST", url, body)
}

fn jira_put_json(cfg: &JiraConfig, url: &str, body: &str) -> Result<Vec<u8>, String> {
    jira_send_json(cfg, "PUT", url, body)
}

fn jira_post_attachment(
    cfg: &JiraConfig,
    url: &str,
    file_name: &str,
    bytes: &[u8],
) -> Result<Vec<u8>, String> {
    let auth = auth_header(cfg);
    let boundary = "----CoreWatchJiraUploadBoundary9f3c7e";
    let content_type = format!("multipart/form-data; boundary={boundary}");
    let mut body = Vec::with_capacity(bytes.len() + 256);
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\n")
            .as_bytes(),
    );
    body.extend_from_slice(b"Content-Type: application/octet-stream\r\n\r\n");
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let resp = secrets::http_request(
        "POST",
        url,
        &[
            ("Authorization", auth.as_str()),
            ("X-Atlassian-Token", "no-check"),
            ("Content-Type", content_type.as_str()),
            ("Accept", "application/json"),
        ],
        Some(&body),
        30_000,
        false,
        4 * 1024 * 1024,
    )?;
    if !(200..300).contains(&resp.status) {
        let detail = String::from_utf8_lossy(&resp.body);
        let brief = detail.trim().chars().take(240).collect::<String>();
        return Err(format!("Jira HTTP {}: {}", resp.status, brief));
    }
    Ok(resp.body)
}

fn find_subtask_type_id(cfg: &JiraConfig, project_key: &str) -> Option<String> {
    let url = format!("{}/rest/api/2/project/{project_key}", cfg.base_url);
    let bytes = jira_get_json(cfg, &url).ok()?;
    let val: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    val.get("issueTypes")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter()
                .find(|t| t.get("subtask").and_then(|b| b.as_bool()) == Some(true))
        })
        .and_then(|t| t.get("id").and_then(|id| id.as_str()).map(str::to_owned))
}

fn format_jira_ts(raw: &str) -> String {
    if raw.len() >= 16 && raw.as_bytes().get(10) == Some(&b'T') {
        format!("{} {}", &raw[..10], &raw[11..16])
    } else if raw.len() >= 10 {
        raw[..10].to_owned()
    } else {
        raw.to_owned()
    }
}

fn jira_get_json(cfg: &JiraConfig, url: &str) -> Result<Vec<u8>, String> {
    let auth = auth_header(cfg);
    let resp = secrets::http_request(
        "GET",
        url,
        &[
            ("Authorization", auth.as_str()),
            ("Accept", "application/json"),
        ],
        None,
        12_000,
        false,
        4 * 1024 * 1024,
    )?;
    if !(200..300).contains(&resp.status) {
        return Err(format!("Jira HTTP {}", resp.status));
    }
    Ok(resp.body)
}

fn fetch_issues_http(cfg: &JiraConfig, jql: &str) -> Result<Vec<JiraIssue>, String> {
    let url = format!("{}/rest/api/3/search/jql", cfg.base_url);
    let v3_expand_body = serde_json::json!({
        "jql": jql,
        "maxResults": 50,
        "expand": "changelog",
        "fields": ["summary", "status", "priority", "issuetype", "assignee", "updated", "comment"]
    })
    .to_string();
    let v3_plain_body = serde_json::json!({
        "jql": jql,
        "maxResults": 50,
        "fields": ["summary", "status", "priority", "issuetype", "assignee", "updated", "comment"]
    })
    .to_string();
    let v2_body = serde_json::json!({
        "jql": jql,
        "maxResults": 50,
        "expand": ["changelog"],
        "fields": ["summary", "status", "priority", "issuetype", "assignee", "updated", "comment"]
    })
    .to_string();
    let bytes = jira_post_json(cfg, &url, &v3_expand_body)
        .or_else(|_| jira_post_json(cfg, &url, &v3_plain_body))
        .or_else(|_| {
            let fallback_url = format!("{}/rest/api/2/search", cfg.base_url);
            jira_post_json(cfg, &fallback_url, &v2_body)
        })?;

    let val: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    if let Some(arr) = val.get("issues").and_then(|v| v.as_array()) {
        for item in arr {
            let key = item
                .get("key")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned();
            let fields = item.get("fields");
            let summary = fields
                .and_then(|f| f.get("summary"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned();
            let status = fields
                .and_then(|f| f.get("status"))
                .and_then(|s| s.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("Open")
                .to_owned();
            let priority = fields
                .and_then(|f| f.get("priority"))
                .and_then(|p| p.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("—")
                .to_owned();
            let issue_type = fields
                .and_then(|f| f.get("issuetype"))
                .and_then(|t| t.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("Task")
                .to_owned();
            let assignee = fields
                .and_then(|f| f.get("assignee"))
                .and_then(|a| a.get("displayName"))
                .and_then(|v| v.as_str())
                .unwrap_or("Unassigned")
                .to_owned();
            let updated_raw = fields
                .and_then(|f| f.get("updated"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let updated = updated_raw.get(..10).unwrap_or("").to_owned();
            let last_change = summarize_last_change(item, fields, updated_raw);
            if !key.is_empty() {
                let browse_url = format!("{}/browse/{key}", cfg.base_url);
                out.push(JiraIssue {
                    key,
                    summary,
                    status,
                    priority,
                    issue_type,
                    assignee,
                    updated,
                    last_change,
                    browse_url,
                });
            }
        }
    }
    Ok(out)
}

fn summarize_last_change(
    item: &serde_json::Value,
    fields: Option<&serde_json::Value>,
    updated_raw: &str,
) -> String {
    if let Some(latest) = item
        .get("changelog")
        .and_then(|c| c.get("histories"))
        .and_then(|h| h.as_array())
        .and_then(|arr| arr.last())
    {
        let author = latest
            .get("author")
            .and_then(|a| a.get("displayName"))
            .and_then(|v| v.as_str())
            .unwrap_or("User");
        let ts = latest
            .get("created")
            .and_then(|v| v.as_str())
            .map(format_jira_ts)
            .unwrap_or_default();
        if let Some(first_item) = latest
            .get("items")
            .and_then(|i| i.as_array())
            .and_then(|a| a.first())
        {
            let field = first_item
                .get("field")
                .and_then(|v| v.as_str())
                .unwrap_or("field");
            let from = first_item
                .get("fromString")
                .and_then(|v| v.as_str())
                .unwrap_or("—");
            let to = first_item
                .get("toString")
                .and_then(|v| v.as_str())
                .unwrap_or("—");
            return format!("{field}: {from} → {to} · {author} ({ts})");
        }
    }
    if let Some(last_comment) = fields
        .and_then(|f| f.get("comment"))
        .and_then(|c| c.get("comments"))
        .and_then(|a| a.as_array())
        .and_then(|arr| arr.last())
    {
        let author = last_comment
            .get("author")
            .and_then(|a| a.get("displayName"))
            .and_then(|v| v.as_str())
            .unwrap_or("User");
        let ts = last_comment
            .get("created")
            .and_then(|v| v.as_str())
            .map(format_jira_ts)
            .unwrap_or_default();
        return format!("Comment by {author} ({ts})");
    }
    if !updated_raw.is_empty() {
        format!("Updated {}", format_jira_ts(updated_raw))
    } else {
        "—".into()
    }
}

fn parse_issue_detail_json(base_url: &str, key: &str, val: &serde_json::Value) -> JiraIssueDetail {
    let fields = val.get("fields");
    let str_field = |name: &str| {
        fields
            .and_then(|f| f.get(name))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned()
    };
    let nested_name = |name: &str, key_name: &str, fallback: &str| {
        fields
            .and_then(|f| f.get(name))
            .and_then(|o| o.get(key_name))
            .and_then(|v| v.as_str())
            .unwrap_or(fallback)
            .to_owned()
    };
    let labels = fields
        .and_then(|f| f.get("labels"))
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let transitions = val
        .get("transitions")
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|t| {
                    Some(JiraTransition {
                        id: t.get("id")?.as_str()?.to_owned(),
                        name: t.get("name")?.as_str()?.to_owned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let comments = fields
        .and_then(|f| f.get("comment"))
        .and_then(|c| c.get("comments"))
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .rev()
                .take(30)
                .map(|c| JiraComment {
                    author: c
                        .get("author")
                        .and_then(|a| a.get("displayName"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("User")
                        .to_owned(),
                    created: c
                        .get("created")
                        .and_then(|v| v.as_str())
                        .map(format_jira_ts)
                        .unwrap_or_default(),
                    body: c
                        .get("body")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_owned(),
                })
                .collect()
        })
        .unwrap_or_default();
    let subtasks = fields
        .and_then(|f| f.get("subtasks"))
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|s| {
                    let skey = s.get("key")?.as_str()?.to_owned();
                    let sf = s.get("fields");
                    Some(JiraSubtask {
                        key: skey,
                        summary: sf
                            .and_then(|f| f.get("summary"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_owned(),
                        status: sf
                            .and_then(|f| f.get("status"))
                            .and_then(|st| st.get("name"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("Open")
                            .to_owned(),
                        issue_type: sf
                            .and_then(|f| f.get("issuetype"))
                            .and_then(|it| it.get("name"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("Sub-task")
                            .to_owned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let attachments = fields
        .and_then(|f| f.get("attachment"))
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .rev()
                .filter_map(|a| {
                    Some(JiraAttachment {
                        id: a
                            .get("id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_owned(),
                        filename: a.get("filename")?.as_str()?.to_owned(),
                        size: a.get("size").and_then(|v| v.as_u64()).unwrap_or(0),
                        created: a
                            .get("created")
                            .and_then(|v| v.as_str())
                            .map(format_jira_ts)
                            .unwrap_or_default(),
                        author: a
                            .get("author")
                            .and_then(|u| u.get("displayName"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("User")
                            .to_owned(),
                        content_url: a
                            .get("content")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_owned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let links = fields
        .and_then(|f| f.get("issuelinks"))
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|l| {
                    let link_type = l.get("type");
                    let (rel, target) = if let Some(out) = l.get("outwardIssue") {
                        (
                            link_type
                                .and_then(|t| t.get("outward"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("relates to"),
                            out,
                        )
                    } else {
                        let inw = l.get("inwardIssue")?;
                        (
                            link_type
                                .and_then(|t| t.get("inward"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("relates to"),
                            inw,
                        )
                    };
                    let lkey = target.get("key")?.as_str()?.to_owned();
                    let tf = target.get("fields");
                    Some(JiraLinkedIssue {
                        relationship: rel.to_owned(),
                        key: lkey,
                        summary: tf
                            .and_then(|f| f.get("summary"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_owned(),
                        status: tf
                            .and_then(|f| f.get("status"))
                            .and_then(|s| s.get("name"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("Open")
                            .to_owned(),
                        priority: tf
                            .and_then(|f| f.get("priority"))
                            .and_then(|p| p.get("name"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("—")
                            .to_owned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let history = val
        .get("changelog")
        .and_then(|c| c.get("histories"))
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .rev()
                .take(40)
                .filter_map(|h| {
                    let items: Vec<JiraHistoryItem> = h
                        .get("items")
                        .and_then(|i| i.as_array())
                        .map(|list| {
                            list.iter()
                                .map(|it| JiraHistoryItem {
                                    field: it
                                        .get("field")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("field")
                                        .to_owned(),
                                    from: it
                                        .get("fromString")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("—")
                                        .to_owned(),
                                    to: it
                                        .get("toString")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("—")
                                        .to_owned(),
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    if items.is_empty() {
                        return None;
                    }
                    Some(JiraHistoryEntry {
                        author: h
                            .get("author")
                            .and_then(|a| a.get("displayName"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("User")
                            .to_owned(),
                        created: h
                            .get("created")
                            .and_then(|v| v.as_str())
                            .map(format_jira_ts)
                            .unwrap_or_default(),
                        items,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let project_key = nested_name("project", "key", key.split('-').next().unwrap_or(""));
    JiraIssueDetail {
        key: key.to_owned(),
        project_key,
        issue_type: nested_name("issuetype", "name", "Task"),
        summary: str_field("summary"),
        description: str_field("description"),
        status: nested_name("status", "name", "Open"),
        priority: nested_name("priority", "name", "—"),
        assignee: nested_name("assignee", "displayName", "Unassigned"),
        reporter: nested_name("reporter", "displayName", "—"),
        created: format_jira_ts(&str_field("created")),
        updated: format_jira_ts(&str_field("updated")),
        browse_url: format!("{base_url}/browse/{key}"),
        labels,
        transitions,
        comments,
        subtasks,
        attachments,
        links,
        history,
    }
}

fn fetch_issue_detail_http(cfg: &JiraConfig, key: &str) -> Result<JiraIssueDetail, String> {
    let url = format!(
        "{}/rest/api/2/issue/{key}?expand=transitions,changelog",
        cfg.base_url
    );
    let bytes = jira_get_json(cfg, &url)?;
    let val: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    Ok(parse_issue_detail_json(&cfg.base_url, key, &val))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_changelog_subtasks_attachments_and_links() {
        let sample = serde_json::json!({
            "key": "TAS-101",
            "transitions": [{ "id": "21", "name": "In Progress" }],
            "changelog": {
                "histories": [{
                    "author": { "displayName": "Jonathan" },
                    "created": "2026-09-19T14:22:00.000-0700",
                    "items": [{ "field": "status", "fromString": "To Do", "toString": "In Progress" }]
                }]
            },
            "fields": {
                "project": { "key": "TAS" },
                "issuetype": { "name": "Task" },
                "summary": "Bay door seals",
                "description": "Inspect seals",
                "status": { "name": "In Progress" },
                "priority": { "name": "Medium" },
                "assignee": { "displayName": "Jonathan" },
                "reporter": { "displayName": "Ops" },
                "created": "2026-09-01T10:00:00.000-0700",
                "updated": "2026-09-19T14:22:00.000-0700",
                "subtasks": [{
                    "key": "TAS-102",
                    "fields": { "summary": "Order seal", "status": { "name": "To Do" }, "issuetype": { "name": "Sub-task" } }
                }],
                "attachment": [{
                    "id": "10",
                    "filename": "seal.jpg",
                    "size": 2048,
                    "created": "2026-09-19T14:10:00.000-0700",
                    "author": { "displayName": "Jonathan" },
                    "content": "https://loftaero.atlassian.net/rest/api/2/attachment/content/10"
                }],
                "issuelinks": [{
                    "type": { "outward": "relates to" },
                    "outwardIssue": {
                        "key": "TAS-104",
                        "fields": { "summary": "Monthly check", "status": { "name": "To Do" }, "priority": { "name": "Medium" } }
                    }
                }]
            }
        });
        let detail = parse_issue_detail_json("https://loftaero.atlassian.net", "TAS-101", &sample);
        assert_eq!(detail.project_key, "TAS");
        assert_eq!(detail.subtasks.len(), 1);
        assert_eq!(detail.attachments.len(), 1);
        assert_eq!(detail.links.len(), 1);
        assert_eq!(detail.history.len(), 1);
        assert_eq!(detail.history[0].items[0].to, "In Progress");
        let last = summarize_last_change(
            &sample,
            sample.get("fields"),
            "2026-09-19T14:22:00.000-0700",
        );
        assert!(last.contains("To Do → In Progress"));
    }
}
