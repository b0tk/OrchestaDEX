use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedConversation {
    pub id: String,
    pub title: String,
    pub project_path: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub messages: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConversationSummary {
    pub id: String,
    pub title: String,
    pub project_path: Option<String>,
    pub updated_at: String,
    pub message_count: usize,
}

fn conversations_dir() -> Option<PathBuf> {
    crate::workspace::app_data_dir().map(|d| d.join("conversations"))
}

fn sanitize_id(id: &str) -> Result<String, String> {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed.len() > 120 {
        return Err("ID de conversación inválido.".to_string());
    }
    if trimmed.contains("..") || trimmed.contains('/') || trimmed.contains('\\') {
        return Err("ID de conversación contiene caracteres no permitidos.".to_string());
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("ID de conversación solo puede usar letras, números, '-' y '_'.".to_string());
    }
    Ok(trimmed.to_string())
}

fn summary_of(conv: &SavedConversation) -> ConversationSummary {
    ConversationSummary {
        id: conv.id.clone(),
        title: conv.title.clone(),
        project_path: conv.project_path.clone(),
        updated_at: conv.updated_at.clone(),
        message_count: conv.messages.len(),
    }
}

pub fn save_conversation_in(
    dir: &Path,
    mut conv: SavedConversation,
) -> Result<ConversationSummary, String> {
    let safe_id = sanitize_id(&conv.id)?;
    conv.id = safe_id.clone();

    fs::create_dir_all(dir)
        .map_err(|e| format!("No se pudo crear directorio de conversaciones: {e}"))?;

    let now = Utc::now().to_rfc3339();
    if conv.created_at.trim().is_empty() {
        conv.created_at = now.clone();
    }
    if conv.updated_at.trim().is_empty() {
        conv.updated_at = now;
    }

    let trimmed_title = conv.title.trim();
    conv.title = if trimmed_title.is_empty() {
        "Nueva conversación".to_string()
    } else {
        trimmed_title.to_string()
    };

    let path = dir.join(format!("{safe_id}.json"));
    let json = serde_json::to_string_pretty(&conv)
        .map_err(|e| format!("Error serializando conversación: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Error guardando conversación: {e}"))?;

    Ok(summary_of(&conv))
}

pub fn list_conversations_in(dir: &Path, project_path: Option<&str>) -> Vec<ConversationSummary> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let filter_proj = project_path.map(str::trim).filter(|p| !p.is_empty());
    let mut items = Vec::new();

    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&p) else {
            continue;
        };
        let Ok(conv) = serde_json::from_str::<SavedConversation>(&raw) else {
            continue;
        };
        if let Some(proj) = filter_proj {
            if conv.project_path.as_deref() != Some(proj) {
                continue;
            }
        }
        items.push(summary_of(&conv));
    }

    items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    items
}

pub fn load_conversation_in(dir: &Path, id: &str) -> Result<SavedConversation, String> {
    let safe_id = sanitize_id(id)?;
    let path = dir.join(format!("{safe_id}.json"));
    let raw = fs::read_to_string(&path)
        .map_err(|e| format!("No se pudo leer la conversación ({safe_id}): {e}"))?;
    serde_json::from_str::<SavedConversation>(&raw)
        .map_err(|e| format!("Formato inválido de conversación ({safe_id}): {e}"))
}

pub fn rename_conversation_in(
    dir: &Path,
    id: &str,
    title: &str,
) -> Result<ConversationSummary, String> {
    let clean = title.trim();
    if clean.is_empty() {
        return Err("El título de la conversación no puede estar vacío.".to_string());
    }
    let mut conv = load_conversation_in(dir, id)?;
    conv.title = clean.to_string();
    conv.updated_at = Utc::now().to_rfc3339();
    save_conversation_in(dir, conv)
}

pub fn delete_conversation_in(dir: &Path, id: &str) -> Result<(), String> {
    let safe_id = sanitize_id(id)?;
    let path = dir.join(format!("{safe_id}.json"));
    if path.exists() {
        fs::remove_file(&path)
            .map_err(|e| format!("No se pudo eliminar la conversación ({safe_id}): {e}"))?;
    }
    Ok(())
}

pub fn save_conversation(conv: SavedConversation) -> Result<ConversationSummary, String> {
    let dir = conversations_dir()
        .ok_or_else(|| "No se pudo resolver ~/.orchestadex/conversations".to_string())?;
    save_conversation_in(&dir, conv)
}

pub fn list_conversations(project_path: Option<&str>) -> Vec<ConversationSummary> {
    let Some(dir) = conversations_dir() else {
        return Vec::new();
    };
    list_conversations_in(&dir, project_path)
}

pub fn load_conversation(id: &str) -> Result<SavedConversation, String> {
    let dir = conversations_dir()
        .ok_or_else(|| "No se pudo resolver ~/.orchestadex/conversations".to_string())?;
    load_conversation_in(&dir, id)
}

pub fn rename_conversation(id: &str, title: &str) -> Result<ConversationSummary, String> {
    let dir = conversations_dir()
        .ok_or_else(|| "No se pudo resolver ~/.orchestadex/conversations".to_string())?;
    rename_conversation_in(&dir, id, title)
}

pub fn delete_conversation(id: &str) -> Result<(), String> {
    let dir = conversations_dir()
        .ok_or_else(|| "No se pudo resolver ~/.orchestadex/conversations".to_string())?;
    delete_conversation_in(&dir, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_conv_dir(suffix: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "orchestadex_conv_test_{}_{}",
            std::process::id(),
            suffix
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_conversation_save_list_load_rename_delete() {
        let dir = temp_conv_dir("roundtrip");

        let c1 = SavedConversation {
            id: "conv_1".to_string(),
            title: "".to_string(),
            project_path: Some("/tmp/proj-a".to_string()),
            created_at: "2026-12-15T10:00:00Z".to_string(),
            updated_at: "2026-12-15T10:05:00Z".to_string(),
            messages: vec![serde_json::json!({ "role": "user", "content": "hola" })],
        };
        let c2 = SavedConversation {
            id: "conv_2".to_string(),
            title: "Segunda charla".to_string(),
            project_path: Some("/tmp/proj-b".to_string()),
            created_at: "2026-12-15T11:00:00Z".to_string(),
            updated_at: "2026-12-15T11:10:00Z".to_string(),
            messages: vec![
                serde_json::json!({ "role": "user", "content": "uno" }),
                serde_json::json!({ "role": "assistant", "content": "dos" }),
            ],
        };

        let s1 = save_conversation_in(&dir, c1).expect("save c1");
        assert_eq!(s1.title, "Nueva conversación");
        assert_eq!(s1.message_count, 1);

        let _s2 = save_conversation_in(&dir, c2).expect("save c2");

        let all = list_conversations_in(&dir, None);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, "conv_2");
        assert_eq!(all[1].id, "conv_1");

        let proj_a = list_conversations_in(&dir, Some("/tmp/proj-a"));
        assert_eq!(proj_a.len(), 1);
        assert_eq!(proj_a[0].id, "conv_1");

        let loaded = load_conversation_in(&dir, "conv_2").expect("load c2");
        assert_eq!(loaded.messages.len(), 2);

        let renamed = rename_conversation_in(&dir, "conv_1", "Arquitectura NVRP").expect("rename");
        assert_eq!(renamed.title, "Arquitectura NVRP");

        delete_conversation_in(&dir, "conv_1").expect("delete c1");
        let after_del = list_conversations_in(&dir, None);
        assert_eq!(after_del.len(), 1);
        assert_eq!(after_del[0].id, "conv_2");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_sanitize_id_rejects_traversal() {
        assert!(sanitize_id("../evil").is_err());
        assert!(sanitize_id("a/b").is_err());
        assert!(sanitize_id("").is_err());
        assert_eq!(sanitize_id("conv_123-abc").unwrap(), "conv_123-abc");
    }
}
