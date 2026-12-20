use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::migration::read_project_description;
use crate::skills_plugins::{list_skills, InstalledSkill};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectOrchestratorConfig {
    pub mode: String,           // "orchestrator" | "chat"
    pub preset: String,         // "neon-claude" | "full-neon" | "hybrid-local" | "custom"
    pub planner_model: String,
    pub executor_model: String,
    pub reviewer_model: String,
    pub chat_model: String,
}

impl Default for ProjectOrchestratorConfig {
    fn default() -> Self {
        Self {
            mode: "orchestrator".to_string(),
            preset: "neon-claude".to_string(),
            planner_model: String::new(),
            executor_model: String::new(),
            reviewer_model: String::new(),
            chat_model: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectConfig {
    pub project_path: String,
    pub description: String,
    pub orchestrator: ProjectOrchestratorConfig,
    pub override_skills: bool,
    pub enabled_skills: Vec<String>,
    pub gentle_enabled: Option<bool>,
}

impl ProjectConfig {
    pub fn default_for(project_path: &str) -> Self {
        let desc: String = read_project_description(project_path)
            .chars()
            .take(1200)
            .collect();
        Self {
            project_path: project_path.to_string(),
            description: desc,
            orchestrator: ProjectOrchestratorConfig::default(),
            override_skills: false,
            enabled_skills: Vec::new(),
            gentle_enabled: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectStatePayload {
    pub config: ProjectConfig,
    pub local_skills: Vec<InstalledSkill>,
}

fn project_dir(project_path: &str) -> PathBuf {
    Path::new(project_path).join(".orchestadex")
}

fn project_config_file(project_path: &str) -> PathBuf {
    project_dir(project_path).join("project.json")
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

fn scan_skills_dir(dir: &Path, source_repo: &str) -> Vec<InstalledSkill> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let skill_md = p.join("SKILL.md");
        if skill_md.is_file() {
            if let Ok(content) = fs::read_to_string(&skill_md) {
                let name = entry.file_name().to_string_lossy().to_string();
                out.push(InstalledSkill {
                    name,
                    source_repo: source_repo.to_string(),
                    enabled: true,
                    content,
                });
            }
        }
    }
    out
}

pub fn list_project_local_skills(project_path: &str) -> Vec<InstalledSkill> {
    let root = Path::new(project_path);
    let mut skills = scan_skills_dir(&root.join(".orchestadex").join("skills"), "project-local");
    let mut seen: BTreeSet<String> = skills.iter().map(|s| s.name.clone()).collect();

    for claude_skill in scan_skills_dir(&root.join(".claude").join("skills"), "project-claude") {
        if seen.insert(claude_skill.name.clone()) {
            skills.push(claude_skill);
        }
    }
    skills.sort_by(|a, b| a.name.cmp(&b.name));
    skills
}

pub fn get_project_config(project_path: &str) -> ProjectStatePayload {
    let cfg_path = project_config_file(project_path);
    let mut config = fs::read_to_string(&cfg_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<ProjectConfig>(&raw).ok())
        .unwrap_or_else(|| ProjectConfig::default_for(project_path));

    if config.project_path.is_empty() {
        config.project_path = project_path.to_string();
    }

    ProjectStatePayload {
        config,
        local_skills: list_project_local_skills(project_path),
    }
}

pub fn save_project_config(mut config: ProjectConfig) -> Result<ProjectStatePayload, String> {
    if config.project_path.trim().is_empty() {
        return Err("Ruta de proyecto vacía.".to_string());
    }
    let dir = project_dir(&config.project_path);
    fs::create_dir_all(&dir).map_err(|e| format!("Error creando .orchestadex: {e}"))?;
    let path = project_config_file(&config.project_path);
    config.description = config.description.chars().take(2500).collect();
    let json = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| format!("Error guardando project.json: {e}"))?;
    Ok(get_project_config(&config.project_path))
}

pub fn save_project_skill(
    project_path: &str,
    name: &str,
    content: &str,
) -> Result<ProjectStatePayload, String> {
    let clean = sanitize_skill_name(name)?;
    let skill_dir = project_dir(project_path).join("skills").join(&clean);
    fs::create_dir_all(&skill_dir).map_err(|e| format!("Error creando skill local: {e}"))?;
    fs::write(skill_dir.join("SKILL.md"), content)
        .map_err(|e| format!("Error escribiendo SKILL.md: {e}"))?;
    Ok(get_project_config(project_path))
}

pub fn delete_project_skill(
    project_path: &str,
    name: &str,
) -> Result<ProjectStatePayload, String> {
    let clean = sanitize_skill_name(name)?;
    let skill_dir = project_dir(project_path).join("skills").join(&clean);
    if skill_dir.is_dir() {
        fs::remove_dir_all(&skill_dir)
            .map_err(|e| format!("Error eliminando skill local: {e}"))?;
    }
    Ok(get_project_config(project_path))
}

pub fn project_skills_and_context_prompt(project_root: Option<&str>, query: &str) -> (String, Option<bool>) {
    let Some(root) = project_root.filter(|s| !s.trim().is_empty()) else {
        return (crate::skills_plugins::active_skills_prompt(query), None);
    };

    let payload = get_project_config(root);
    let mut out = String::new();

    if !payload.config.description.trim().is_empty() {
        out.push_str(&format!(
            "DESCRIPCIÓN DEL PROYECTO ACTIVO ({}):\n{}\n",
            root,
            crate::tokens::project_description(&payload.config.description, "")
        ));
    }

    let global_skills = list_skills();
    let mut active_skills: Vec<InstalledSkill> = if payload.config.override_skills {
        global_skills
            .into_iter()
            .filter(|s| payload.config.enabled_skills.contains(&s.name) && !s.content.trim().is_empty())
            .collect()
    } else {
        global_skills
            .into_iter()
            .filter(|s| s.enabled && !s.content.trim().is_empty())
            .collect()
    };

    let mut seen: BTreeSet<String> = active_skills.iter().map(|s| s.name.clone()).collect();
    for local in payload.local_skills {
        if !local.content.trim().is_empty()
            && (!payload.config.override_skills || payload.config.enabled_skills.contains(&local.name))
            && seen.insert(local.name.clone())
        {
            active_skills.push(local);
        }
    }

    if !active_skills.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        let list: Vec<(String, String, String)> = active_skills
            .into_iter()
            .map(|s| (s.name, s.source_repo, s.content))
            .collect();
        out.push_str(&crate::tokens::skills_block("SKILLS ACTIVAS DEL PROYECTO", &list, query));
    }

    (out, payload.config.gentle_enabled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_project_dir(suffix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("orchestadex_proj_{suffix}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_project_config_roundtrip() {
        let dir = temp_project_dir("roundtrip");
        let path_str = dir.to_string_lossy().to_string();

        let mut cfg = ProjectConfig::default_for(&path_str);
        cfg.description = "Servidor FiveM Lua".to_string();
        cfg.orchestrator.preset = "full-neon".to_string();
        cfg.gentle_enabled = Some(false);

        let saved = save_project_config(cfg).expect("save should succeed");
        assert_eq!(saved.config.description, "Servidor FiveM Lua");
        assert_eq!(saved.config.orchestrator.preset, "full-neon");
        assert_eq!(saved.config.gentle_enabled, Some(false));

        let loaded = get_project_config(&path_str);
        assert_eq!(loaded.config.orchestrator.preset, "full-neon");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_project_skills_save_delete_and_prompt() {
        let dir = temp_project_dir("skills");
        let path_str = dir.to_string_lossy().to_string();

        let after_save = save_project_skill(&path_str, "lua-rules", "Usa local variables.")
            .expect("save skill should succeed");
        assert_eq!(after_save.local_skills.len(), 1);
        assert_eq!(after_save.local_skills[0].name, "lua-rules");

        let mut cfg = after_save.config;
        cfg.override_skills = true;
        cfg.enabled_skills = vec!["lua-rules".to_string()];
        cfg.description = "Proyecto de prueba".to_string();
        save_project_config(cfg).unwrap();

        let (prompt, gentle_ov) = project_skills_and_context_prompt(Some(&path_str), "usa lua-rules");
        assert!(prompt.contains("Proyecto de prueba"));
        assert!(prompt.contains("Skill: lua-rules"));
        assert!(prompt.contains("Usa local variables."));
        assert_eq!(gentle_ov, None);

        let after_del = delete_project_skill(&path_str, "lua-rules").expect("delete should succeed");
        assert!(after_del.local_skills.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
