use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use crate::auth::resolve_github_token;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitHubSkillResult {
    pub full_name: String,
    pub description: String,
    pub stars: u64,
    pub html_url: String,
    pub default_branch: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledSkill {
    pub name: String,
    pub source_repo: String,
    pub enabled: bool,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub source: String,
    pub installed: bool,
    pub enabled: bool,
}

fn skills_root() -> Option<PathBuf> {
    crate::workspace::app_data_dir().map(|d| d.join("skills"))
}

fn plugins_file() -> Option<PathBuf> {
    crate::workspace::app_data_dir().map(|d| d.join("plugins.json"))
}

pub async fn search_github_skills(query: &str) -> Result<Vec<GitHubSkillResult>, String> {
    let q = query.trim();
    let search_term = if q.is_empty() {
        "SKILL.md agent skill".to_string()
    } else {
        format!("{q} skill OR SKILL.md")
    };

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;

    let mut req = client
        .get("https://api.github.com/search/repositories")
        .header("User-Agent", "OrchestaDex")
        .header("Accept", "application/vnd.github+json")
        .query(&[("q", search_term.as_str()), ("sort", "stars"), ("per_page", "20")]);

    if let Some(tok) = resolve_github_token() {
        req = req.bearer_auth(tok);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Error buscando en GitHub: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub Search devolvió {}", resp.status()));
    }

    let val: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let items = val
        .get("items")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    Ok(items
        .into_iter()
        .filter_map(|it| {
            Some(GitHubSkillResult {
                full_name: it.get("full_name")?.as_str()?.to_string(),
                description: it
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Sin descripción")
                    .to_string(),
                stars: it
                    .get("stargazers_count")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0),
                html_url: it.get("html_url")?.as_str()?.to_string(),
                default_branch: it
                    .get("default_branch")
                    .and_then(|v| v.as_str())
                    .unwrap_or("main")
                    .to_string(),
            })
        })
        .collect())
}

pub async fn preview_github_skill(full_name: &str, branch: &str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| e.to_string())?;

    for candidate in ["SKILL.md", "skills/SKILL.md", "README.md"] {
        let url = format!("https://raw.githubusercontent.com/{full_name}/{branch}/{candidate}");
        if let Ok(resp) = client.get(&url).header("User-Agent", "OrchestaDex").send().await {
            if resp.status().is_success() {
                if let Ok(text) = resp.text().await {
                    return Ok(text);
                }
            }
        }
    }
    Err("No se encontró SKILL.md ni README.md en la rama principal.".to_string())
}

pub fn install_skill(
    name: &str,
    source_repo: &str,
    content: &str,
) -> Result<Vec<InstalledSkill>, String> {
    let clean_name: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let root = skills_root().ok_or_else(|| "No se pudo resolver ~/.orchestadex/skills".to_string())?;
    let dir = root.join(&clean_name);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let meta = serde_json::json!({
        "name": clean_name,
        "source_repo": source_repo,
        "enabled": true,
    });
    fs::write(dir.join("SKILL.md"), content).map_err(|e| e.to_string())?;
    fs::write(
        dir.join("meta.json"),
        serde_json::to_string_pretty(&meta).unwrap_or_default(),
    )
    .map_err(|e| e.to_string())?;

    Ok(list_skills())
}

pub fn list_skills() -> Vec<InstalledSkill> {
    let Some(root) = skills_root() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let content = fs::read_to_string(dir.join("SKILL.md")).unwrap_or_default();
        let meta: serde_json::Value = fs::read_to_string(dir.join("meta.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let source_repo = meta
            .get("source_repo")
            .and_then(|v| v.as_str())
            .unwrap_or("local")
            .to_string();
        let enabled = meta.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
        out.push(InstalledSkill {
            name,
            source_repo,
            enabled,
            content,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn sanitize_skill_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        return Err("Nombre de skill inválido.".to_string());
    }
    Ok(trimmed
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect())
}

pub fn toggle_skill(name: &str, enabled: bool) -> Result<Vec<InstalledSkill>, String> {
    let clean = sanitize_skill_name(name)?;
    let root = skills_root().ok_or_else(|| "Sin carpeta de skills".to_string())?;
    let meta_path = root.join(&clean).join("meta.json");
    let mut meta: serde_json::Value = fs::read_to_string(&meta_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({ "name": clean, "source_repo": "local" }));
    meta["enabled"] = serde_json::Value::Bool(enabled);
    fs::write(
        meta_path,
        serde_json::to_string_pretty(&meta).unwrap_or_default(),
    )
    .map_err(|e| e.to_string())?;
    Ok(list_skills())
}

pub fn remove_skill(name: &str) -> Result<Vec<InstalledSkill>, String> {
    let clean = sanitize_skill_name(name)?;
    let root = skills_root().ok_or_else(|| "Sin carpeta de skills".to_string())?;
    let dir = root.join(&clean);
    if dir.is_dir() {
        fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
    }
    Ok(list_skills())
}

pub fn active_skills_prompt() -> String {
    let active: Vec<InstalledSkill> = list_skills()
        .into_iter()
        .filter(|s| s.enabled && !s.content.trim().is_empty())
        .collect();
    if active.is_empty() {
        return String::new();
    }
    let mut out = String::from("SKILLS ACTIVAS DEL USUARIO:\n");
    for s in active {
        let excerpt: String = s.content.chars().take(2400).collect();
        out.push_str(&format!("\n### Skill: {} ({})\n{}\n", s.name, s.source_repo, excerpt));
    }
    out
}

fn default_plugins() -> Vec<PluginEntry> {
    vec![
        PluginEntry {
            id: "nv-fivem-lua".into(),
            name: "FiveM Lua & Natives".into(),
            description: "Resaltado Lua 5.4, fxmanifest y plantillas RPC nv-lib.".into(),
            source: "NovuVitae Official".into(),
            installed: true,
            enabled: true,
        },
        PluginEntry {
            id: "nv-rust-analyzer".into(),
            name: "Rust Cargo Runner".into(),
            description: "Atajos rápidos de cargo check / test en el terminal PTY.".into(),
            source: "NovuVitae Official".into(),
            installed: true,
            enabled: true,
        },
        PluginEntry {
            id: "nv-ssh-explorer".into(),
            name: "SSH Multiplex Explorer".into(),
            description: "Navegación y guardado directo sobre hosts ~/.ssh/config.".into(),
            source: "NovuVitae Official".into(),
            installed: true,
            enabled: true,
        },
        PluginEntry {
            id: "nv-git-lens".into(),
            name: "Git Status & Branch".into(),
            description: "Indicador de rama y cambios pendientes en la barra inferior.".into(),
            source: "NovuVitae Official".into(),
            installed: false,
            enabled: false,
        },
    ]
}

pub fn list_plugins() -> Vec<PluginEntry> {
    let Some(path) = plugins_file() else {
        return default_plugins();
    };
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(default_plugins)
}

fn save_plugins(list: &[PluginEntry]) -> Result<(), String> {
    let path = plugins_file().ok_or_else(|| "Sin carpeta ~/.orchestadex".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(path, serde_json::to_string_pretty(list).unwrap_or_default())
        .map_err(|e| e.to_string())
}

pub fn toggle_plugin(id: &str, installed: bool, enabled: bool) -> Result<Vec<PluginEntry>, String> {
    let mut list = list_plugins();
    if let Some(p) = list.iter_mut().find(|x| x.id == id) {
        p.installed = installed;
        p.enabled = enabled;
    }
    save_plugins(&list)?;
    Ok(list)
}

pub fn install_custom_plugin(name: &str, repo_url: &str) -> Result<Vec<PluginEntry>, String> {
    let mut list = list_plugins();
    let id = name
        .trim()
        .to_lowercase()
        .replace(' ', "-");
    if id.is_empty() {
        return Err("Nombre de plugin vacío".to_string());
    }
    list.retain(|x| x.id != id);
    list.push(PluginEntry {
        id,
        name: name.trim().to_string(),
        description: format!("Plugin instalado desde {}", repo_url.trim()),
        source: repo_url.trim().to_string(),
        installed: true,
        enabled: true,
    });
    save_plugins(&list)?;
    Ok(list)
}

pub fn remove_plugin(id: &str) -> Result<Vec<PluginEntry>, String> {
    let mut list = list_plugins();
    list.retain(|x| x.id != id);
    save_plugins(&list)?;
    Ok(list)
}
