use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use tauri::AppHandle;
use url::Url;

use crate::gentle::{load_gentle_config, save_gentle_config, set_project_description_if_empty, GentleConfig};
use crate::logs::emit_log;
use crate::skills_plugins::{install_skill, list_skills, InstalledSkill};
use crate::workspace::{add_recent_project, app_data_dir};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigratedMessage {
    pub role: String,
    pub content: String,
    pub timestamp: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalConversationSummary {
    pub id: String,
    pub source: String, // "claude" | "antigravity"
    pub title: String,
    pub project_path: Option<String>,
    pub updated_at: String,
    pub message_count: usize,
    pub file_path: String,
    pub artifact_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadedConversation {
    pub id: String,
    pub source: String,
    pub title: String,
    pub project_path: Option<String>,
    pub updated_at: String,
    pub messages: Vec<MigratedMessage>,
    pub last_context_summary: String,
    pub project_description: String,
    pub artifacts: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SourceOverview {
    pub detected: bool,
    pub projects: Vec<String>,
    pub conversation_count: usize,
    pub skill_count: usize,
    pub config_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MigrationScanReport {
    pub claude: SourceOverview,
    pub antigravity: SourceOverview,
    pub conversations: Vec<ExternalConversationSummary>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MigrationResult {
    pub source: String,
    pub projects_imported: usize,
    pub skills_imported: usize,
    pub config_imported: bool,
    pub primary_project_path: Option<String>,
    pub loaded_conversation: Option<LoadedConversation>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortableMigrationBundle {
    pub schema_version: u32,
    pub exported_at: String,
    pub app: String,
    pub source: String,
    pub description: String,
    pub gentle_config: GentleConfig,
    pub projects: Vec<String>,
    pub config: serde_json::Value,
    pub skills: Vec<InstalledSkill>,
    pub conversations: Vec<LoadedConversation>,
}

fn claude_root() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".claude"))
}

fn gemini_root() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".gemini"))
}

fn file_uri_to_path(uri: &str) -> Option<String> {
    let trimmed = uri.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("file://") {
        if let Ok(parsed) = Url::parse(trimmed) {
            if let Ok(pb) = parsed.to_file_path() {
                return Some(pb.to_string_lossy().to_string());
            }
        }
        return Some(trimmed.trim_start_matches("file://").to_string());
    }
    if trimmed.starts_with('/') || crate::platform::is_windows_abs_path(trimmed) {
        return Some(trimmed.to_string());
    }
    None
}

fn encode_sqlite_uri_path(normalized: &str) -> String {
    let mut out = String::with_capacity(normalized.len() + 16);
    for &b in normalized.as_bytes() {
        let safe = matches!(
            b,
            b'A'..=b'Z'
                | b'a'..=b'z'
                | b'0'..=b'9'
                | b'-'
                | b'.'
                | b'_'
                | b'~'
                | b'/'
                | b':'
                | b'@'
                | b'!'
                | b'$'
                | b'&'
                | b'\''
                | b'('
                | b')'
                | b'*'
                | b'+'
                | b','
                | b';'
                | b'='
        );
        if safe {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Construye un URI SQLite de solo lectura compatible tanto con Unix (`/path`)
/// como con Windows (`C:\path` → `file:///C:/path` y UNC `\\host\share\db` → `file:////host/share/db`),
/// codificando caracteres reservados de URI (`%`, `?`, `#`, espacios, etc.).
pub fn sqlite_readonly_uri(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let raw_str = raw.as_ref();

    if raw_str
        .get(..8)
        .map(|p| p.eq_ignore_ascii_case(r"\\?\UNC\"))
        .unwrap_or(false)
    {
        let unc_rest = raw_str[8..].replace('\\', "/");
        let encoded = encode_sqlite_uri_path(unc_rest.trim_start_matches('/'));
        return format!("file:////{encoded}?mode=ro&immutable=1");
    }
    let stripped = raw_str.strip_prefix(r"\\?\").unwrap_or(raw_str);

    if stripped.starts_with(r"\\") {
        let unc_rest = stripped.trim_start_matches('\\').replace('\\', "/");
        let encoded = encode_sqlite_uri_path(&unc_rest);
        return format!("file:////{encoded}?mode=ro&immutable=1");
    }

    let normalized = stripped.replace('\\', "/");
    let encoded = encode_sqlite_uri_path(&normalized);
    if crate::platform::is_windows_abs_path(stripped) {
        format!("file:///{encoded}?mode=ro&immutable=1")
    } else {
        format!("file:{encoded}?mode=ro&immutable=1")
    }
}

fn mtime_iso(path: &Path) -> String {
    let secs = fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    DateTime::<Utc>::from_timestamp(secs, 0)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_default()
}

pub fn strip_user_request_tags(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_open = trimmed
        .strip_prefix("<USER_REQUEST>")
        .unwrap_or(trimmed)
        .trim();
    without_open
        .strip_suffix("</USER_REQUEST>")
        .unwrap_or(without_open)
        .trim()
        .to_string()
}

fn first_line_title(text: &str, fallback: &str) -> String {
    let line = text
        .lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty() && !l.starts_with('<'))
        .unwrap_or(fallback);
    let mut title: String = line.chars().take(90).collect();
    if line.chars().count() > 90 {
        title.push('…');
    }
    if title.is_empty() {
        fallback.to_string()
    } else {
        title
    }
}

pub fn parse_claude_jsonl_line(line: &str) -> Option<(Option<String>, Option<String>, Option<MigratedMessage>)> {
    let val: serde_json::Value = serde_json::from_str(line).ok()?;
    let cwd = val
        .get("cwd")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());
    let ts = val
        .get("timestamp")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let typ = val.get("type").and_then(|v| v.as_str())?;
    if typ != "user" && typ != "assistant" {
        return Some((cwd, ts, None));
    }

    let content_val = val.pointer("/message/content")?;
    let text = match content_val {
        serde_json::Value::String(s) => s.trim().to_string(),
        serde_json::Value::Array(arr) => {
            let mut parts = Vec::new();
            for item in arr {
                if item.get("type").and_then(|v| v.as_str()) == Some("text") {
                    if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                        if !t.trim().is_empty() {
                            parts.push(t.trim().to_string());
                        }
                    }
                }
            }
            parts.join("\n")
        }
        _ => String::new(),
    };

    if text.is_empty() {
        return Some((cwd, ts, None));
    }

    Some((
        cwd,
        ts.clone(),
        Some(MigratedMessage {
            role: typ.to_string(),
            content: text,
            timestamp: ts,
        }),
    ))
}

pub fn parse_antigravity_transcript_line(line: &str) -> Option<(Option<String>, Option<MigratedMessage>)> {
    let val: serde_json::Value = serde_json::from_str(line).ok()?;
    let typ = val.get("type").and_then(|v| v.as_str())?;
    let ts = val
        .get("created_at")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    match typ {
        "USER_INPUT" => {
            let raw = val.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let clean = strip_user_request_tags(raw);
            if clean.is_empty() {
                return Some((ts, None));
            }
            Some((
                ts.clone(),
                Some(MigratedMessage {
                    role: "user".to_string(),
                    content: clean,
                    timestamp: ts,
                }),
            ))
        }
        "PLANNER_RESPONSE" => {
            let raw = val
                .get("content")
                .or_else(|| val.get("response"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if raw.is_empty() {
                return Some((ts, None));
            }
            Some((
                ts.clone(),
                Some(MigratedMessage {
                    role: "assistant".to_string(),
                    content: raw.to_string(),
                    timestamp: ts,
                }),
            ))
        }
        _ => None,
    }
}

pub fn read_project_description(project_path: &str) -> String {
    let root = Path::new(project_path);
    if !root.is_dir() {
        return String::new();
    }
    let mut parts = Vec::new();
    for file in ["CLAUDE.md", "GEMINI.md", "README.md"] {
        let p = root.join(file);
        if let Ok(raw) = fs::read_to_string(p) {
            let excerpt: String = raw.trim().chars().take(1800).collect();
            if !excerpt.is_empty() {
                parts.push(format!("[{file}]\n{excerpt}"));
            }
        }
    }
    parts.join("\n\n")
}

fn build_last_context_summary(
    messages: &[MigratedMessage],
    artifacts: &[(String, String)],
    project_desc: &str,
) -> String {
    let mut out = String::new();
    if !project_desc.trim().is_empty() {
        let short_desc: String = project_desc.trim().chars().take(800).collect();
        out.push_str(&format!("Descripción del proyecto:\n{short_desc}\n\n"));
    }
    if !artifacts.is_empty() {
        let names: Vec<&str> = artifacts.iter().map(|(n, _)| n.as_str()).collect();
        out.push_str(&format!("Artefactos recientes: {}\n\n", names.join(", ")));
    }
    if !messages.is_empty() {
        out.push_str("Últimos mensajes de contexto:\n");
        let tail_start = messages.len().saturating_sub(6);
        for m in &messages[tail_start..] {
            let excerpt: String = m.content.trim().chars().take(420).collect();
            out.push_str(&format!("- [{}]: {}\n", m.role, excerpt));
        }
    }
    out.trim().to_string()
}

fn scan_claude_conversations() -> (Vec<String>, Vec<ExternalConversationSummary>) {
    let mut projects = BTreeSet::new();
    let mut convs = Vec::new();
    let Some(root) = claude_root() else {
        return (Vec::new(), Vec::new());
    };
    let proj_dir = root.join("projects");
    let Ok(project_folders) = fs::read_dir(&proj_dir) else {
        return (Vec::new(), Vec::new());
    };

    let mut jsonl_files: Vec<PathBuf> = Vec::new();
    for pf in project_folders.flatten() {
        let p = pf.path();
        if !p.is_dir() {
            continue;
        }
        if let Ok(entries) = fs::read_dir(&p) {
            for e in entries.flatten() {
                let fp = e.path();
                if fp.extension().and_then(|x| x.to_str()) == Some("jsonl") {
                    jsonl_files.push(fp);
                }
            }
        }
    }

    jsonl_files.sort_by(|a, b| {
        let ma = fs::metadata(a).and_then(|m| m.modified()).ok();
        let mb = fs::metadata(b).and_then(|m| m.modified()).ok();
        mb.cmp(&ma)
    });

    for fp in jsonl_files.into_iter().take(35) {
        let Ok(raw) = fs::read_to_string(&fp) else {
            continue;
        };
        let mut cwd: Option<String> = None;
        let mut last_ts: Option<String> = None;
        let mut msg_count = 0usize;
        let mut first_user = String::new();

        for line in raw.lines() {
            if let Some((c, ts, msg)) = parse_claude_jsonl_line(line) {
                if cwd.is_none() {
                    if let Some(ref p) = c {
                        if Path::new(p).is_dir() {
                            projects.insert(p.clone());
                        }
                        cwd = Some(p.clone());
                    }
                }
                if ts.is_some() {
                    last_ts = ts;
                }
                if let Some(m) = msg {
                    if first_user.is_empty() && m.role == "user" {
                        first_user = m.content.clone();
                    }
                    msg_count += 1;
                }
            }
        }

        if msg_count == 0 {
            continue;
        }
        let id = fp
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("claude-conv")
            .to_string();
        let updated_at = last_ts.unwrap_or_else(|| mtime_iso(&fp));
        let title = first_line_title(&first_user, &format!("Claude · {id}"));

        convs.push(ExternalConversationSummary {
            id,
            source: "claude".to_string(),
            title,
            project_path: cwd,
            updated_at,
            message_count: msg_count,
            file_path: fp.to_string_lossy().to_string(),
            artifact_names: Vec::new(),
        });
    }

    (projects.into_iter().collect(), convs)
}

fn collect_claude_skills() -> Vec<InstalledSkill> {
    let mut out = Vec::new();
    let Some(root) = claude_root() else {
        return out;
    };
    let skills_dir = root.join("skills");
    if !skills_dir.is_dir() {
        return out;
    }

    let mut seen = BTreeSet::new();
    if let Ok(entries) = fs::read_dir(&skills_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "synced" {
                if let Ok(buckets) = fs::read_dir(&p) {
                    for b in buckets.flatten() {
                        if !b.path().is_dir() {
                            continue;
                        }
                        if let Ok(sub) = fs::read_dir(b.path()) {
                            for s in sub.flatten() {
                                let sp = s.path();
                                let skill_md = sp.join("SKILL.md");
                                if skill_md.is_file() {
                                    let sname = s.file_name().to_string_lossy().to_string();
                                    if seen.insert(sname.clone()) {
                                        if let Ok(content) = fs::read_to_string(&skill_md) {
                                            out.push(InstalledSkill {
                                                name: sname,
                                                source_repo: "claude-synced".to_string(),
                                                enabled: true,
                                                content,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                continue;
            }
            let skill_md = p.join("SKILL.md");
            if skill_md.is_file() && seen.insert(name.clone()) {
                if let Ok(content) = fs::read_to_string(&skill_md) {
                    out.push(InstalledSkill {
                        name,
                        source_repo: "claude-local".to_string(),
                        enabled: true,
                        content,
                    });
                }
            }
        }
    }
    out
}

fn collect_antigravity_projects() -> Vec<String> {
    let mut projects = BTreeSet::new();
    let Some(root) = gemini_root() else {
        return Vec::new();
    };

    // ~/.gemini/projects.json
    if let Ok(raw) = fs::read_to_string(root.join("projects.json")) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(obj) = val.get("projects").and_then(|v| v.as_object()) {
                for key in obj.keys() {
                    if key != "/" && Path::new(key).is_dir() {
                        projects.insert(key.clone());
                    }
                }
            }
        }
    }

    // ~/.gemini/config/projects/*.json
    if let Ok(entries) = fs::read_dir(root.join("config").join("projects")) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(&p) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(arr) = val
                        .pointer("/projectResources/resources")
                        .and_then(|v| v.as_array())
                    {
                        for item in arr {
                            if let Some(uri) = item.get("folderUri").and_then(|v| v.as_str()) {
                                if let Some(dir) = file_uri_to_path(uri) {
                                    if dir != "/" && Path::new(&dir).is_dir() {
                                        projects.insert(dir);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    projects.into_iter().collect()
}

fn query_antigravity_db_metadata() -> Vec<(String, String, Option<String>, String)> {
    let Some(root) = gemini_root() else {
        return Vec::new();
    };
    let db = root.join("antigravity").join("conversation_summaries.db");
    if !db.is_file() {
        return Vec::new();
    }
    let Some(sqlite_bin) = crate::discovery::which_cli("sqlite3") else {
        return Vec::new();
    };
    let uri = sqlite_readonly_uri(&db);
    let out = crate::platform::sync_command(
        &sqlite_bin,
        &[
            "-json",
            &uri,
            "SELECT conversation_id, title, workspace_uris, last_modified_time FROM conversation_summaries ORDER BY last_modified_time DESC LIMIT 40;",
        ],
    )
    .output();

    let Ok(out) = out else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let Ok(rows) = serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout) else {
        return Vec::new();
    };

    rows.into_iter()
        .filter_map(|row| {
            let id = row.get("conversation_id")?.as_str()?.to_string();
            let title = row
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let updated_at = row
                .get("last_modified_time")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let ws_raw = row
                .get("workspace_uris")
                .and_then(|v| v.as_str())
                .unwrap_or("[]");
            let proj = serde_json::from_str::<Vec<String>>(ws_raw)
                .ok()
                .and_then(|arr| arr.into_iter().find_map(|u| file_uri_to_path(&u)));
            Some((id, title, proj, updated_at))
        })
        .collect()
}

fn scan_antigravity_conversations() -> (Vec<String>, Vec<ExternalConversationSummary>) {
    let mut projects: BTreeSet<String> = collect_antigravity_projects().into_iter().collect();
    let Some(root) = gemini_root() else {
        return (Vec::new(), Vec::new());
    };
    let brain_root = root.join("antigravity").join("brain");
    let db_meta = query_antigravity_db_metadata();

    let mut convs = Vec::new();
    let mut seen_ids = BTreeSet::new();

    for (id, db_title, proj_path, updated_at) in db_meta {
        if let Some(ref p) = proj_path {
            if p != "/" && Path::new(p).is_dir() {
                projects.insert(p.clone());
            }
        }
        let brain_dir = brain_root.join(&id);
        let transcript = brain_dir
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");
        if !transcript.is_file() {
            continue;
        }
        if let Some(summary) =
            summarize_antigravity_brain(&id, &brain_dir, &transcript, &db_title, proj_path, &updated_at)
        {
            seen_ids.insert(id);
            convs.push(summary);
        }
    }

    // Also pick up any brain transcripts not yet in conversation_summaries.db
    if let Ok(entries) = fs::read_dir(&brain_root) {
        for entry in entries.flatten() {
            let brain_dir = entry.path();
            if !brain_dir.is_dir() {
                continue;
            }
            let id = entry.file_name().to_string_lossy().to_string();
            if seen_ids.contains(&id) || id == "tempmediaStorage" {
                continue;
            }
            let transcript = brain_dir
                .join(".system_generated")
                .join("logs")
                .join("transcript.jsonl");
            if !transcript.is_file() {
                continue;
            }
            let updated = mtime_iso(&transcript);
            if let Some(summary) =
                summarize_antigravity_brain(&id, &brain_dir, &transcript, "", None, &updated)
            {
                convs.push(summary);
            }
        }
    }

    (projects.into_iter().collect(), convs)
}

fn summarize_antigravity_brain(
    id: &str,
    brain_dir: &Path,
    transcript: &Path,
    db_title: &str,
    project_path: Option<String>,
    updated_at: &str,
) -> Option<ExternalConversationSummary> {
    let raw = fs::read_to_string(transcript).ok()?;
    let mut msg_count = 0usize;
    let mut first_user = String::new();
    let mut last_ts = None;

    for line in raw.lines() {
        if let Some((ts, msg)) = parse_antigravity_transcript_line(line) {
            if ts.is_some() {
                last_ts = ts;
            }
            if let Some(m) = msg {
                if first_user.is_empty() && m.role == "user" {
                    first_user = m.content;
                }
                msg_count += 1;
            }
        }
    }
    if msg_count == 0 {
        return None;
    }

    let mut artifact_names = Vec::new();
    if let Ok(entries) = fs::read_dir(brain_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("md") {
                if let Some(name) = p.file_name().and_then(|x| x.to_str()) {
                    artifact_names.push(name.to_string());
                }
            }
        }
    }

    let title = if !db_title.trim().is_empty() {
        db_title.trim().to_string()
    } else {
        first_line_title(&first_user, &format!("Antigravity · {id}"))
    };

    Some(ExternalConversationSummary {
        id: id.to_string(),
        source: "antigravity".to_string(),
        title,
        project_path,
        updated_at: if updated_at.trim().is_empty() {
            last_ts.unwrap_or_else(|| mtime_iso(transcript))
        } else {
            updated_at.to_string()
        },
        message_count: msg_count,
        file_path: transcript.to_string_lossy().to_string(),
        artifact_names,
    })
}

fn collect_antigravity_skills() -> Vec<InstalledSkill> {
    let mut out = Vec::new();
    let Some(root) = gemini_root() else {
        return out;
    };
    let skills_dir = root.join("config").join("skills");
    if let Ok(entries) = fs::read_dir(skills_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let skill_md = p.join("SKILL.md");
            if skill_md.is_file() {
                if let Ok(content) = fs::read_to_string(skill_md) {
                    out.push(InstalledSkill {
                        name,
                        source_repo: "antigravity-local".to_string(),
                        enabled: true,
                        content,
                    });
                }
            }
        }
    }
    out
}

pub fn scan_migration_sources() -> MigrationScanReport {
    let (claude_projects, claude_convs) = scan_claude_conversations();
    let claude_skills = collect_claude_skills();
    let mut claude_configs = Vec::new();
    if let Some(cr) = claude_root() {
        for f in ["settings.json", "CLAUDE.md"] {
            if cr.join(f).is_file() {
                claude_configs.push(f.to_string());
            }
        }
    }
    let claude = SourceOverview {
        detected: claude_root().is_some_and(|p| p.is_dir()),
        projects: claude_projects,
        conversation_count: claude_convs.len(),
        skill_count: claude_skills.len(),
        config_files: claude_configs,
    };

    let (agy_projects, agy_convs) = scan_antigravity_conversations();
    let agy_skills = collect_antigravity_skills();
    let mut agy_configs = Vec::new();
    if let Some(gr) = gemini_root() {
        for (rel, label) in [
            ("config/mcp_config.json", "mcp_config.json"),
            ("config/config.json", "config.json"),
            ("GEMINI.md", "GEMINI.md"),
        ] {
            if gr.join(rel).is_file() {
                agy_configs.push(label.to_string());
            }
        }
    }
    let antigravity = SourceOverview {
        detected: gemini_root().is_some_and(|p| p.join("antigravity").is_dir() || p.join("config").is_dir()),
        projects: agy_projects,
        conversation_count: agy_convs.len(),
        skill_count: agy_skills.len(),
        config_files: agy_configs,
    };

    let mut conversations = Vec::new();
    conversations.extend(claude_convs);
    conversations.extend(agy_convs);
    conversations.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    conversations.truncate(50);

    MigrationScanReport {
        claude,
        antigravity,
        conversations,
    }
}

pub fn load_external_conversation(source: &str, conversation_id: &str) -> Result<LoadedConversation, String> {
    let report = scan_migration_sources();
    let summary = report
        .conversations
        .into_iter()
        .find(|c| c.source == source && c.id == conversation_id)
        .ok_or_else(|| format!("No se encontró la conversación {source}:{conversation_id}"))?;

    let raw = fs::read_to_string(&summary.file_path)
        .map_err(|e| format!("Error leyendo conversación: {e}"))?;

    let mut messages = Vec::new();
    if source == "claude" {
        for line in raw.lines() {
            if let Some((_, _, Some(m))) = parse_claude_jsonl_line(line) {
                messages.push(m);
            }
        }
    } else {
        for line in raw.lines() {
            if let Some((_, Some(m))) = parse_antigravity_transcript_line(line) {
                messages.push(m);
            }
        }
    }

    let mut artifacts = Vec::new();
    if source == "antigravity" {
        if let Some(gr) = gemini_root() {
            let brain_dir = gr.join("antigravity").join("brain").join(conversation_id);
            for name in summary.artifact_names.iter().take(3) {
                if let Ok(md) = fs::read_to_string(brain_dir.join(name)) {
                    let excerpt: String = md.chars().take(3000).collect();
                    artifacts.push((name.clone(), excerpt));
                }
            }
        }
    }

    let project_description = summary
        .project_path
        .as_deref()
        .map(read_project_description)
        .unwrap_or_default();

    let last_context_summary = build_last_context_summary(&messages, &artifacts, &project_description);

    Ok(LoadedConversation {
        id: summary.id,
        source: summary.source,
        title: summary.title,
        project_path: summary.project_path,
        updated_at: summary.updated_at,
        messages,
        last_context_summary,
        project_description,
        artifacts,
    })
}

fn collect_sanitized_config(source: &str) -> serde_json::Value {
    let mut cfg = serde_json::Map::new();
    if source == "claude" || source == "both" {
        if let Some(cr) = claude_root() {
            let mut claude_obj = serde_json::Map::new();
            if let Ok(raw) = fs::read_to_string(cr.join("settings.json")) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                    claude_obj.insert("settings".to_string(), v);
                }
            }
            if let Ok(md) = fs::read_to_string(cr.join("CLAUDE.md")) {
                claude_obj.insert("instructions".to_string(), serde_json::json!(md.chars().take(4000).collect::<String>()));
            }
            cfg.insert("claude".to_string(), serde_json::Value::Object(claude_obj));
        }
    }
    if source == "antigravity" || source == "both" {
        if let Some(gr) = gemini_root() {
            let mut agy_obj = serde_json::Map::new();
            if let Ok(raw) = fs::read_to_string(gr.join("config").join("mcp_config.json")) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                    agy_obj.insert("mcp_config".to_string(), v);
                }
            }
            if let Ok(md) = fs::read_to_string(gr.join("GEMINI.md")) {
                agy_obj.insert("instructions".to_string(), serde_json::json!(md.chars().take(4000).collect::<String>()));
            }
            cfg.insert("antigravity".to_string(), serde_json::Value::Object(agy_obj));
        }
    }
    serde_json::Value::Object(cfg)
}

fn migrated_context_path() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("migrated_context.json"))
}

fn save_migrated_context(val: &serde_json::Value) {
    if let Some(path) = migrated_context_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, serde_json::to_string_pretty(val).unwrap_or_default());
    }
}

fn save_conversation_snapshot(conv: &LoadedConversation) {
    if let Some(dir) = app_data_dir().map(|d| d.join("conversations")) {
        let _ = fs::create_dir_all(&dir);
        let file = dir.join(format!("{}_{}.json", conv.source, conv.id));
        let _ = fs::write(file, serde_json::to_string_pretty(conv).unwrap_or_default());
    }
}

pub fn active_migrated_context_prompt() -> String {
    let Some(path) = migrated_context_path() else {
        return String::new();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return String::new();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return String::new();
    };

    let mut out = String::new();
    if let Some(mcp) = val.pointer("/antigravity/mcp_config/mcpServers").and_then(|v| v.as_object()) {
        let names: Vec<&str> = mcp.keys().map(|k| k.as_str()).collect();
        if !names.is_empty() {
            out.push_str(&format!("MCPs migrados disponibles de referencia: {}\n", names.join(", ")));
        }
    }
    for (label, ptr) in [
        ("Instrucciones Claude (CLAUDE.md)", "/claude/instructions"),
        ("Instrucciones Antigravity (GEMINI.md)", "/antigravity/instructions"),
    ] {
        if let Some(txt) = val.pointer(ptr).and_then(|v| v.as_str()) {
            let clean = txt.trim();
            if !clean.is_empty() {
                let excerpt: String = clean.chars().take(1100).collect();
                out.push_str(&format!("\n{label}:\n{excerpt}\n"));
            }
        }
    }
    out.trim().to_string()
}

pub fn migrate_from_source(
    app: &AppHandle,
    source: &str,
    conversation_id: Option<String>,
    import_projects: bool,
    import_skills: bool,
    import_config: bool,
) -> Result<MigrationResult, String> {
    let report = scan_migration_sources();

    let mut projects_imported = 0usize;
    let mut primary_project_path: Option<String> = None;
    if import_projects {
        let mut proj_list = Vec::new();
        if source == "claude" || source == "both" {
            proj_list.extend(report.claude.projects.clone());
        }
        if source == "antigravity" || source == "both" {
            proj_list.extend(report.antigravity.projects.clone());
        }
        for p in proj_list {
            if Path::new(&p).is_dir() {
                if primary_project_path.is_none() {
                    primary_project_path = Some(p.clone());
                }
                add_recent_project(&p);
                projects_imported += 1;
            }
        }
    }

    let mut skills_imported = 0usize;
    if import_skills {
        let existing: BTreeSet<String> = list_skills().into_iter().map(|s| s.name).collect();
        let mut to_install = Vec::new();
        if source == "claude" || source == "both" {
            to_install.extend(collect_claude_skills());
        }
        if source == "antigravity" || source == "both" {
            to_install.extend(collect_antigravity_skills());
        }
        for sk in to_install {
            if !existing.contains(&sk.name) && install_skill(&sk.name, &sk.source_repo, &sk.content).is_ok() {
                skills_imported += 1;
            }
        }
    }

    if import_config {
        let cfg = collect_sanitized_config(source);
        save_migrated_context(&cfg);
    }

    let target_conv = if let Some(cid) = conversation_id {
        report
            .conversations
            .iter()
            .find(|c| c.id == cid && (source == "both" || c.source == source))
            .cloned()
    } else {
        report
            .conversations
            .iter()
            .find(|c| source == "both" || c.source == source)
            .cloned()
    };

    let loaded_conversation = if let Some(c) = target_conv {
        if let Ok(loaded) = load_external_conversation(&c.source, &c.id) {
            if primary_project_path.is_none() {
                primary_project_path = loaded.project_path.clone();
            }
            if !loaded.project_description.is_empty() {
                set_project_description_if_empty(&loaded.project_description);
            }
            save_conversation_snapshot(&loaded);
            Some(loaded)
        } else {
            None
        }
    } else {
        None
    };

    let summary = format!(
        "Migración ({source}): {projects_imported} proyectos, {skills_imported} skills nuevas{}",
        if loaded_conversation.is_some() {
            " + último contexto cargado"
        } else {
            ""
        }
    );
    emit_log(app, "ok", "migration", &summary);

    Ok(MigrationResult {
        source: source.to_string(),
        projects_imported,
        skills_imported,
        config_imported: import_config,
        primary_project_path,
        loaded_conversation,
        summary,
    })
}

fn render_bundle_markdown(bundle: &PortableMigrationBundle) -> String {
    let mut md = format!(
        "# OrchestaDex — Exportación de Migración ({})\n\n- **Fecha:** {}\n- **Origen:** {}\n\n",
        bundle.source, bundle.exported_at, bundle.source
    );
    if !bundle.description.trim().is_empty() {
        md.push_str(&format!("## Descripción\n{}\n\n", bundle.description.trim()));
    }
    md.push_str(&format!(
        "## Parámetros Gentle Skills\n- **Activo:** {}\n- **Persona:** {}\n- **Modo:** {}\n- **ClarifyFirst:** {} · **TestFirst:** {} · **EvidenceBudget:** {}\n- **Skills activas:** {}\n- **Lentes de revisión:** {}\n\n",
        bundle.gentle_config.enabled,
        bundle.gentle_config.persona,
        bundle.gentle_config.work_mode,
        bundle.gentle_config.clarify_first,
        bundle.gentle_config.test_first,
        bundle.gentle_config.evidence_budget,
        bundle.gentle_config.enabled_skills.join(", "),
        bundle.gentle_config.review_lenses.join(", "),
    ));
    if !bundle.projects.is_empty() {
        md.push_str("## Proyectos\n");
        for p in &bundle.projects {
            md.push_str(&format!("- `{p}`\n"));
        }
        md.push('\n');
    }
    if !bundle.skills.is_empty() {
        md.push_str("## Skills\n");
        for s in &bundle.skills {
            md.push_str(&format!("- **{}** ({})\n", s.name, s.source_repo));
        }
        md.push('\n');
    }
    md.push_str("## Configuración (Sanitizada)\n```json\n");
    md.push_str(&serde_json::to_string_pretty(&bundle.config).unwrap_or_default());
    md.push_str("\n```\n\n");

    for conv in &bundle.conversations {
        md.push_str(&format!(
            "## Conversación: {} ({})\n- **Proyecto:** `{}`\n- **Actualizado:** {}\n\n",
            conv.title,
            conv.source,
            conv.project_path.as_deref().unwrap_or("Sin proyecto"),
            conv.updated_at
        ));
        if !conv.last_context_summary.is_empty() {
            md.push_str(&format!("### Último contexto\n{}\n\n", conv.last_context_summary));
        }
        md.push_str("### Mensajes\n");
        for m in conv.messages.iter().rev().take(30).rev() {
            md.push_str(&format!("**{}:**\n{}\n\n", m.role.to_uppercase(), m.content));
        }
    }
    md
}

pub async fn export_migration_bundle(
    app: &AppHandle,
    source: &str,
    format: &str,
    conversation_id: Option<String>,
    description: String,
) -> Result<Option<String>, String> {
    let report = scan_migration_sources();

    let mut projects = BTreeSet::new();
    if source == "claude" || source == "both" {
        projects.extend(report.claude.projects.clone());
    }
    if source == "antigravity" || source == "both" {
        projects.extend(report.antigravity.projects.clone());
    }

    let mut skills = list_skills();
    if source == "claude" || source == "both" {
        skills.extend(collect_claude_skills());
    }
    if source == "antigravity" || source == "both" {
        skills.extend(collect_antigravity_skills());
    }

    let mut conversations = Vec::new();
    if let Some(cid) = conversation_id {
        for cand_src in ["claude", "antigravity"] {
            if (source == "both" || source == cand_src)
                && report
                    .conversations
                    .iter()
                    .any(|c| c.id == cid && c.source == cand_src)
            {
                if let Ok(loaded) = load_external_conversation(cand_src, &cid) {
                    conversations.push(loaded);
                    break;
                }
            }
        }
    } else {
        for c in report
            .conversations
            .iter()
            .filter(|c| source == "both" || c.source == source)
            .take(8)
        {
            if let Ok(loaded) = load_external_conversation(&c.source, &c.id) {
                conversations.push(loaded);
            }
        }
    }

    let bundle = PortableMigrationBundle {
        schema_version: 1,
        exported_at: Local::now().to_rfc3339(),
        app: "OrchestaDex".to_string(),
        source: source.to_string(),
        description,
        gentle_config: load_gentle_config(),
        projects: projects.into_iter().collect(),
        config: collect_sanitized_config(source),
        skills,
        conversations,
    };

    let is_md = format == "md";
    let default_name = if is_md {
        format!("orchestadex-{source}-export.md")
    } else {
        format!("orchestadex-{source}-bundle.json")
    };

    let dialog = rfd::AsyncFileDialog::new()
        .set_title("Exportar migración de OrchestaDex")
        .set_file_name(&default_name);
    let Some(handle) = dialog.save_file().await else {
        return Ok(None);
    };

    let content = if is_md {
        render_bundle_markdown(&bundle)
    } else {
        serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())?
    };

    let path = handle.path().to_path_buf();
    fs::write(&path, content).map_err(|e| format!("Error guardando exportación: {e}"))?;
    let path_str = path.to_string_lossy().to_string();
    emit_log(app, "ok", "migration", format!("Exportación guardada en {path_str}"));
    Ok(Some(path_str))
}

pub async fn import_migration_bundle(app: &AppHandle) -> Result<Option<MigrationResult>, String> {
    let Some(handle) = rfd::AsyncFileDialog::new()
        .set_title("Importar paquete de OrchestaDex (.json)")
        .add_filter("OrchestaDex JSON", &["json"])
        .pick_file()
        .await
    else {
        return Ok(None);
    };

    let raw = fs::read_to_string(handle.path())
        .map_err(|e| format!("Error leyendo paquete: {e}"))?;
    let bundle: PortableMigrationBundle = serde_json::from_str(&raw)
        .map_err(|e| format!("Archivo JSON inválido para OrchestaDex: {e}"))?;

    let mut projects_imported = 0usize;
    let mut primary_project_path = None;
    for p in &bundle.projects {
        if Path::new(p).is_dir() {
            if primary_project_path.is_none() {
                primary_project_path = Some(p.clone());
            }
            add_recent_project(p);
            projects_imported += 1;
        }
    }

    let existing: BTreeSet<String> = list_skills().into_iter().map(|s| s.name).collect();
    let mut skills_imported = 0usize;
    for sk in &bundle.skills {
        if !existing.contains(&sk.name) && install_skill(&sk.name, &sk.source_repo, &sk.content).is_ok() {
            skills_imported += 1;
        }
    }

    let mut gentle_cfg = bundle.gentle_config;
    if gentle_cfg.project_description.trim().is_empty() && !bundle.description.trim().is_empty() {
        gentle_cfg.project_description = bundle.description.clone();
    }
    let _ = save_gentle_config(gentle_cfg);
    save_migrated_context(&bundle.config);

    let loaded_conversation = bundle.conversations.into_iter().next();
    if let Some(ref conv) = loaded_conversation {
        if primary_project_path.is_none() {
            primary_project_path = conv.project_path.clone();
        }
        save_conversation_snapshot(conv);
    }

    let summary = format!(
        "Paquete importado ({}): {projects_imported} proyectos, {skills_imported} skills",
        bundle.source
    );
    emit_log(app, "ok", "migration", &summary);

    Ok(Some(MigrationResult {
        source: bundle.source,
        projects_imported,
        skills_imported,
        config_imported: true,
        primary_project_path,
        loaded_conversation,
        summary,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_user_request_tags() {
        let raw = "<USER_REQUEST>\nhola mundo\n</USER_REQUEST>";
        assert_eq!(strip_user_request_tags(raw), "hola mundo");
    }

    #[test]
    fn test_parse_claude_jsonl_user_and_assistant() {
        let user_line = r#"{"type":"user","cwd":"/tmp/proj","timestamp":"2026-12-15T00:00:00Z","message":{"role":"user","content":"Hola Claude"}}"#;
        let (cwd, _, msg) = parse_claude_jsonl_line(user_line).unwrap();
        assert_eq!(cwd.as_deref(), Some("/tmp/proj"));
        let msg = msg.unwrap();
        assert_eq!(msg.role, "user");
        assert_eq!(msg.content, "Hola Claude");

        let assistant_line = r#"{"type":"assistant","timestamp":"2026-12-15T00:01:00Z","message":{"role":"assistant","content":[{"type":"thinking","thinking":"..."},{"type":"text","text":"Listo!"}]}}"#;
        let (_, _, amsg) = parse_claude_jsonl_line(assistant_line).unwrap();
        let amsg = amsg.unwrap();
        assert_eq!(amsg.role, "assistant");
        assert_eq!(amsg.content, "Listo!");
    }

    #[test]
    fn test_parse_antigravity_transcript_line() {
        let u = r#"{"type":"USER_INPUT","created_at":"2026-12-15T00:00:00Z","content":"<USER_REQUEST>\nMigrar app\n</USER_REQUEST>"}"#;
        let (_, um) = parse_antigravity_transcript_line(u).unwrap();
        assert_eq!(um.unwrap().content, "Migrar app");

        let a = r#"{"type":"PLANNER_RESPONSE","created_at":"2026-12-15T00:01:00Z","content":"Plan completado."}"#;
        let (_, am) = parse_antigravity_transcript_line(a).unwrap();
        assert_eq!(am.unwrap().content, "Plan completado.");
    }

    #[test]
    fn test_windows_paths_and_sqlite_uri() {
        assert_eq!(
            file_uri_to_path(r"C:\Users\dev\OrchestaDEX").as_deref(),
            Some(r"C:\Users\dev\OrchestaDEX")
        );
        assert_eq!(
            file_uri_to_path("/Users/dev/OrchestaDEX").as_deref(),
            Some("/Users/dev/OrchestaDEX")
        );
        assert_eq!(
            sqlite_readonly_uri(Path::new(r"C:\Users\dev\.gemini\antigravity\conversation_summaries.db")),
            "file:///C:/Users/dev/.gemini/antigravity/conversation_summaries.db?mode=ro&immutable=1"
        );
        assert_eq!(
            sqlite_readonly_uri(Path::new("/Users/dev/.gemini/antigravity/conversation_summaries.db")),
            "file:/Users/dev/.gemini/antigravity/conversation_summaries.db?mode=ro&immutable=1"
        );
    }

    #[test]
    fn test_sqlite_readonly_uri_unc_and_reserved_chars() {
        assert_eq!(
            sqlite_readonly_uri(Path::new(r"\\nas01\team\conversation_summaries.db")),
            "file:////nas01/team/conversation_summaries.db?mode=ro&immutable=1"
        );
        assert_eq!(
            sqlite_readonly_uri(Path::new(r"\\nas01\team share\db#1.sqlite")),
            "file:////nas01/team%20share/db%231.sqlite?mode=ro&immutable=1"
        );
        assert_eq!(
            sqlite_readonly_uri(Path::new(r"C:\Users\dev\My Project #1\100%real?yes.db")),
            "file:///C:/Users/dev/My%20Project%20%231/100%25real%3Fyes.db?mode=ro&immutable=1"
        );
        assert_eq!(
            sqlite_readonly_uri(Path::new(r"\\?\C:\Users\dev\a#b.db")),
            "file:///C:/Users/dev/a%23b.db?mode=ro&immutable=1"
        );
        assert_eq!(
            sqlite_readonly_uri(Path::new(r"\\?\UNC\nas01\share\a.db")),
            "file:////nas01/share/a.db?mode=ro&immutable=1"
        );
        assert_eq!(
            sqlite_readonly_uri(Path::new("/Users/dev/dir #1/a?b%c.db")),
            "file:/Users/dev/dir%20%231/a%3Fb%25c.db?mode=ro&immutable=1"
        );
    }
}
