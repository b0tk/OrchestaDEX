//! OrchestaDex 0.4.2: ajustes generales.
//!
//! - Mantener el equipo despierto mientras la app está abierta.
//! - Perfil de la persona (área a la que se dedica), que se añade al prompt.
//! - Cuentas de otras IAs: modelos de chat compatibles con la API de OpenAI
//!   (DeepSeek, Groq, Mistral, OpenRouter, xAI, Perplexity o una propia) y
//!   herramientas creativas (Manus, Runway, HeyGen, Gamma…).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

use crate::auth::{keychain_delete, keychain_get, keychain_set};

// ───────────────────────── Preferencias ─────────────────────────

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct UserProfile {
    #[serde(default)]
    pub name: String,
    /// Área a la que se dedica (desarrollo web, datos, diseño, marketing…).
    #[serde(default)]
    pub area: String,
    /// Cargo o rol (ej. "Backend senior", "Estudiante").
    #[serde(default)]
    pub role: String,
    /// principiante | intermedio | avanzado
    #[serde(default)]
    pub level: String,
    /// Idioma preferido para las respuestas.
    #[serde(default)]
    pub language: String,
    /// Tecnologías o herramientas habituales.
    #[serde(default)]
    pub stack: String,
    /// Texto libre: cómo trabaja, qué espera de la IA.
    #[serde(default)]
    pub about: String,
    /// Si está desactivado no se añade al prompt.
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ExtraAccount {
    /// Id del catálogo (deepseek, manus…) o `custom-<uuid>`.
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// Solo para cuentas propias o para cambiar la URL base.
    #[serde(default)]
    pub base_url: Option<String>,
    /// Modelos de chat que se ofrecerán en el selector.
    #[serde(default)]
    pub models: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Preferences {
    #[serde(default)]
    pub keep_awake: bool,
    #[serde(default)]
    pub profile: UserProfile,
    #[serde(default)]
    pub accounts: Vec<ExtraAccount>,
}

fn prefs_path() -> PathBuf {
    odx_core::paths::data_dir().join("preferences.json")
}

pub fn load_prefs() -> Preferences {
    odx_core::paths::read_json(&prefs_path())
}

fn save_prefs(p: &Preferences) -> Result<(), String> {
    let json = serde_json::to_string_pretty(p).map_err(|e| e.to_string())?;
    odx_core::paths::write_private(&prefs_path(), &json)
}

// ───────────────────────── Perfil ─────────────────────────

/// Bloque de sistema con el perfil, o vacío si no hay datos / está apagado.
pub fn profile_prompt_for(p: &UserProfile) -> String {
    if !p.enabled {
        return String::new();
    }
    let mut lines = Vec::new();
    let mut add = |label: &str, v: &str| {
        let v = v.trim();
        if !v.is_empty() {
            lines.push(format!("- {label}: {v}"));
        }
    };
    add("Nombre", &p.name);
    add("Área", &p.area);
    add("Rol", &p.role);
    add("Nivel", &p.level);
    add("Idioma preferido", &p.language);
    add("Herramientas habituales", &p.stack);
    add("Sobre su trabajo", &p.about);
    if lines.is_empty() {
        return String::new();
    }
    format!(
        "[Perfil de la persona]\n{}\nAdapta ejemplos, vocabulario, nivel de detalle y prioridades a este perfil.",
        lines.join("\n")
    )
}

pub fn profile_prompt() -> String {
    profile_prompt_for(&load_prefs().profile)
}

/// Lee un perfil desde JSON (formato de exportación) o desde texto/Markdown
/// con líneas `Clave: valor`. Lo que no se reconoce va a "Sobre su trabajo".
pub fn parse_profile(text: &str) -> UserProfile {
    if let Ok(p) = serde_json::from_str::<UserProfile>(text) {
        return p;
    }
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(text) {
        if let Some(inner) = v.get("profile") {
            if let Ok(p) = serde_json::from_value::<UserProfile>(inner.clone()) {
                return p;
            }
        }
    }
    let mut p = UserProfile {
        enabled: true,
        ..Default::default()
    };
    let mut rest = Vec::new();
    for raw in text.lines() {
        let line = raw.trim().trim_start_matches(['-', '*', '#', ' ']).trim();
        if line.is_empty() {
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            rest.push(line.to_string());
            continue;
        };
        let key = k.trim().to_lowercase();
        let val = v.trim().to_string();
        match key.as_str() {
            "nombre" | "name" => p.name = val,
            "área" | "area" | "sector" | "especialidad" => p.area = val,
            "rol" | "role" | "cargo" | "puesto" => p.role = val,
            "nivel" | "level" | "experiencia" => p.level = val,
            "idioma" | "language" | "lenguaje" => p.language = val,
            "herramientas" | "stack" | "tecnologías" | "tecnologias" => p.stack = val,
            "sobre mí" | "sobre mi" | "about" | "descripción" | "descripcion" => p.about = val,
            _ => rest.push(line.to_string()),
        }
    }
    if !rest.is_empty() {
        let extra = rest.join("\n");
        p.about = if p.about.is_empty() {
            extra
        } else {
            format!("{}\n{}", p.about, extra)
        };
    }
    p
}

// ───────────────────────── Mantener despierto ─────────────────────────

static AWAKE: Mutex<Option<AwakeGuard>> = Mutex::new(None);

enum AwakeGuard {
    #[allow(dead_code)]
    Process(std::process::Child),
    #[allow(dead_code)]
    Thread(std::sync::mpsc::Sender<()>),
}

impl Drop for AwakeGuard {
    fn drop(&mut self) {
        match self {
            AwakeGuard::Process(child) => {
                let _ = child.kill();
                let _ = child.wait();
            }
            AwakeGuard::Thread(tx) => {
                let _ = tx.send(());
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn start_awake() -> Result<AwakeGuard, String> {
    // -d pantalla, -i reposo por inactividad, -m disco, -s sistema (con corriente).
    // -w: caffeinate termina solo si OrchestaDex se cierra o se cae.
    std::process::Command::new("/usr/bin/caffeinate")
        .args(["-dims", "-w", &std::process::id().to_string()])
        .spawn()
        .map(AwakeGuard::Process)
        .map_err(|e| format!("No se pudo iniciar caffeinate: {e}"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn start_awake() -> Result<AwakeGuard, String> {
    std::process::Command::new("systemd-inhibit")
        .args([
            "--what=idle:sleep",
            "--who=OrchestaDex",
            "--why=OrchestaDex está activo",
            "--mode=block",
            "sleep",
            "infinity",
        ])
        .spawn()
        .map(AwakeGuard::Process)
        .map_err(|e| format!("No se pudo iniciar systemd-inhibit: {e}"))
}

#[cfg(target_os = "windows")]
fn start_awake() -> Result<AwakeGuard, String> {
    use windows_sys::Win32::System::Power::{
        SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
    };
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    std::thread::Builder::new()
        .name("odx-keep-awake".into())
        .spawn(move || {
            // El estado vale mientras este hilo viva; al recibir la señal
            // (o al cerrarse el canal) se restaura y el hilo termina.
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
            }
            let _ = rx.recv();
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS);
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(AwakeGuard::Thread(tx))
}

fn apply_keep_awake(on: bool) -> Result<bool, String> {
    let mut guard = AWAKE.lock().unwrap_or_else(|e| e.into_inner());
    if on {
        if guard.is_none() {
            *guard = Some(start_awake()?);
        }
    } else {
        *guard = None; // Drop detiene caffeinate / el hilo
    }
    Ok(guard.is_some())
}

pub fn keep_awake_active() -> bool {
    AWAKE.lock().map(|g| g.is_some()).unwrap_or(false)
}

/// Al arrancar: respeta la preferencia guardada.
pub fn init() {
    if load_prefs().keep_awake {
        let _ = apply_keep_awake(true);
    }
}

/// Al cerrar la app.
pub fn shutdown() {
    let _ = apply_keep_awake(false);
}

// ───────────────────────── Catálogo de IAs ─────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct CatalogEntry {
    pub id: &'static str,
    pub name: &'static str,
    /// chat | video | presentaciones | imagen | audio | agente
    pub kind: &'static str,
    pub description: &'static str,
    pub web_url: &'static str,
    pub key_url: &'static str,
    /// URL base compatible con OpenAI (sin /chat/completions). Solo chat.
    pub base_url: &'static str,
    pub default_models: &'static [&'static str],
}

pub const CATALOG: &[CatalogEntry] = &[
    CatalogEntry {
        id: "deepseek",
        name: "DeepSeek",
        kind: "chat",
        description: "Modelos de chat y razonamiento muy económicos.",
        web_url: "https://chat.deepseek.com",
        key_url: "https://platform.deepseek.com/api_keys",
        base_url: "https://api.deepseek.com/v1",
        default_models: &["deepseek-chat", "deepseek-reasoner"],
    },
    CatalogEntry {
        id: "groq",
        name: "Groq",
        kind: "chat",
        description: "Llama y otros modelos abiertos a muy alta velocidad.",
        web_url: "https://console.groq.com/playground",
        key_url: "https://console.groq.com/keys",
        base_url: "https://api.groq.com/openai/v1",
        default_models: &["llama-3.3-70b-versatile"],
    },
    CatalogEntry {
        id: "mistral",
        name: "Mistral",
        kind: "chat",
        description: "Mistral Large y Codestral para código.",
        web_url: "https://chat.mistral.ai",
        key_url: "https://console.mistral.ai/api-keys",
        base_url: "https://api.mistral.ai/v1",
        default_models: &["mistral-large-latest", "codestral-latest"],
    },
    CatalogEntry {
        id: "openrouter",
        name: "OpenRouter",
        kind: "chat",
        description: "Una sola clave para cientos de modelos.",
        web_url: "https://openrouter.ai/chat",
        key_url: "https://openrouter.ai/keys",
        base_url: "https://openrouter.ai/api/v1",
        default_models: &["openrouter/auto"],
    },
    CatalogEntry {
        id: "xai",
        name: "xAI Grok",
        kind: "chat",
        description: "Modelos Grok de xAI.",
        web_url: "https://grok.com",
        key_url: "https://console.x.ai",
        base_url: "https://api.x.ai/v1",
        default_models: &["grok-4"],
    },
    CatalogEntry {
        id: "perplexity",
        name: "Perplexity",
        kind: "chat",
        description: "Respuestas con búsqueda web y fuentes.",
        web_url: "https://www.perplexity.ai",
        key_url: "https://www.perplexity.ai/settings/api",
        base_url: "https://api.perplexity.ai",
        default_models: &["sonar-pro", "sonar"],
    },
    CatalogEntry {
        id: "manus",
        name: "Manus",
        kind: "agente",
        description: "Agente autónomo: investigaciones, webs, presentaciones y tareas largas.",
        web_url: "https://manus.im/app",
        key_url: "https://manus.im",
        base_url: "",
        default_models: &[],
    },
    CatalogEntry {
        id: "gamma",
        name: "Gamma",
        kind: "presentaciones",
        description: "Presentaciones, documentos y webs a partir de un texto.",
        web_url: "https://gamma.app",
        key_url: "https://gamma.app/settings",
        base_url: "",
        default_models: &[],
    },
    CatalogEntry {
        id: "canva",
        name: "Canva",
        kind: "presentaciones",
        description: "Diseño, presentaciones y redes sociales con IA.",
        web_url: "https://www.canva.com",
        key_url: "https://www.canva.com/developers",
        base_url: "",
        default_models: &[],
    },
    CatalogEntry {
        id: "runway",
        name: "Runway",
        kind: "video",
        description: "Generación y edición de vídeo con IA.",
        web_url: "https://app.runwayml.com",
        key_url: "https://dev.runwayml.com",
        base_url: "",
        default_models: &[],
    },
    CatalogEntry {
        id: "heygen",
        name: "HeyGen",
        kind: "video",
        description: "Vídeos con avatares y traducción de voz.",
        web_url: "https://app.heygen.com",
        key_url: "https://app.heygen.com/settings",
        base_url: "",
        default_models: &[],
    },
    CatalogEntry {
        id: "synthesia",
        name: "Synthesia",
        kind: "video",
        description: "Vídeos de formación con presentadores virtuales.",
        web_url: "https://app.synthesia.io",
        key_url: "https://app.synthesia.io",
        base_url: "",
        default_models: &[],
    },
    CatalogEntry {
        id: "luma",
        name: "Luma Dream Machine",
        kind: "video",
        description: "Vídeo e imagen a partir de texto.",
        web_url: "https://dream-machine.lumalabs.ai",
        key_url: "https://lumalabs.ai/dream-machine/api/keys",
        base_url: "",
        default_models: &[],
    },
    CatalogEntry {
        id: "midjourney",
        name: "Midjourney",
        kind: "imagen",
        description: "Imágenes artísticas de alta calidad.",
        web_url: "https://www.midjourney.com/imagine",
        key_url: "https://www.midjourney.com/account",
        base_url: "",
        default_models: &[],
    },
    CatalogEntry {
        id: "ideogram",
        name: "Ideogram",
        kind: "imagen",
        description: "Imágenes con texto legible (logos, carteles).",
        web_url: "https://ideogram.ai",
        key_url: "https://ideogram.ai/manage-api",
        base_url: "",
        default_models: &[],
    },
    CatalogEntry {
        id: "elevenlabs",
        name: "ElevenLabs",
        kind: "audio",
        description: "Voces, doblaje y efectos de sonido.",
        web_url: "https://elevenlabs.io/app",
        key_url: "https://elevenlabs.io/app/settings/api-keys",
        base_url: "",
        default_models: &[],
    },
];

pub fn catalog_entry(id: &str) -> Option<&'static CatalogEntry> {
    CATALOG.iter().find(|c| c.id == id)
}

fn secret_account(id: &str) -> String {
    format!("extra_{id}")
}

/// URL de chat (OpenAI-compatible) y clave de una cuenta conectada.
pub fn compat_endpoint(account_id: &str) -> Result<(String, String), String> {
    let prefs = load_prefs();
    let acc = prefs.accounts.iter().find(|a| a.id == account_id);
    let base = acc
        .and_then(|a| a.base_url.clone())
        .filter(|u| !u.trim().is_empty())
        .or_else(|| {
            catalog_entry(account_id)
                .map(|c| c.base_url.to_string())
                .filter(|u| !u.is_empty())
        })
        .ok_or_else(|| format!("La IA «{account_id}» no tiene una URL de API configurada."))?;
    let key = keychain_get(&secret_account(account_id)).unwrap_or_default();
    if key.is_empty() && acc.is_none() {
        return Err(format!("Conecta «{account_id}» en Ajustes → Otras IAs."));
    }
    Ok((chat_url(&base), key))
}

pub fn chat_url(base: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    if b.ends_with("/chat/completions") {
        b.to_string()
    } else {
        format!("{b}/chat/completions")
    }
}

// ───────────────────────── Estado para la UI ─────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct AccountView {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub description: String,
    pub web_url: String,
    pub key_url: String,
    pub base_url: String,
    pub models: Vec<String>,
    pub connected: bool,
    pub has_key: bool,
    pub custom: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExtrasState {
    pub keep_awake: bool,
    pub keep_awake_active: bool,
    pub keep_awake_supported: bool,
    pub os: String,
    pub profile: UserProfile,
    pub accounts: Vec<AccountView>,
}

pub fn state() -> ExtrasState {
    let prefs = load_prefs();
    let mut accounts: Vec<AccountView> = CATALOG
        .iter()
        .map(|c| {
            let saved = prefs.accounts.iter().find(|a| a.id == c.id);
            let has_key = saved.is_some() && keychain_get(&secret_account(c.id)).is_some();
            AccountView {
                id: c.id.into(),
                name: c.name.into(),
                kind: c.kind.into(),
                description: c.description.into(),
                web_url: c.web_url.into(),
                key_url: c.key_url.into(),
                base_url: saved
                    .and_then(|a| a.base_url.clone())
                    .unwrap_or_else(|| c.base_url.to_string()),
                models: saved
                    .map(|a| a.models.clone())
                    .filter(|m| !m.is_empty())
                    .unwrap_or_else(|| c.default_models.iter().map(|s| s.to_string()).collect()),
                connected: saved.is_some(),
                has_key,
                custom: false,
            }
        })
        .collect();
    for a in prefs
        .accounts
        .iter()
        .filter(|a| catalog_entry(&a.id).is_none())
    {
        accounts.push(AccountView {
            id: a.id.clone(),
            name: if a.name.is_empty() {
                a.id.clone()
            } else {
                a.name.clone()
            },
            kind: "chat".into(),
            description: "IA propia compatible con la API de OpenAI.".into(),
            web_url: String::new(),
            key_url: String::new(),
            base_url: a.base_url.clone().unwrap_or_default(),
            models: a.models.clone(),
            connected: true,
            has_key: keychain_get(&secret_account(&a.id)).is_some(),
            custom: true,
        });
    }
    ExtrasState {
        keep_awake: prefs.keep_awake,
        keep_awake_active: keep_awake_active(),
        keep_awake_supported: cfg!(any(unix, windows)),
        os: crate::platform::os_name().to_string(),
        profile: prefs.profile,
        accounts,
    }
}

// ───────────────────────── Comandos ─────────────────────────

#[tauri::command]
pub fn extras_state() -> ExtrasState {
    state()
}

#[tauri::command]
pub fn set_keep_awake(enabled: bool) -> Result<ExtrasState, String> {
    apply_keep_awake(enabled)?;
    let mut prefs = load_prefs();
    prefs.keep_awake = enabled;
    save_prefs(&prefs)?;
    Ok(state())
}

#[tauri::command]
pub fn save_profile(profile: UserProfile) -> Result<ExtrasState, String> {
    let mut prefs = load_prefs();
    prefs.profile = profile;
    save_prefs(&prefs)?;
    Ok(state())
}

/// Abre un archivo .json / .md / .txt con un perfil y lo guarda.
#[tauri::command]
pub async fn import_profile() -> Result<Option<ExtrasState>, String> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("Cargar perfil de usuario")
        .add_filter("Perfil", &["json", "md", "txt"])
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    let text = String::from_utf8_lossy(&file.read().await).to_string();
    let profile = parse_profile(&text);
    save_profile(profile).map(Some)
}

#[tauri::command]
pub async fn export_profile() -> Result<Option<String>, String> {
    let prefs = load_prefs();
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("Guardar perfil de usuario")
        .set_file_name("perfil-orchestadex.json")
        .save_file()
        .await
    else {
        return Ok(None);
    };
    let json = serde_json::to_string_pretty(&prefs.profile).map_err(|e| e.to_string())?;
    file.write(json.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    Ok(Some(file.path().display().to_string()))
}

/// Conecta (o actualiza) una cuenta. `api_key` vacío conserva la anterior.
#[tauri::command]
pub fn connect_extra_account(
    id: Option<String>,
    name: Option<String>,
    api_key: Option<String>,
    base_url: Option<String>,
    models: Option<Vec<String>>,
) -> Result<ExtrasState, String> {
    let id = id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("custom-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]));
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Id de cuenta no válido.".into());
    }
    let is_catalog = catalog_entry(&id).is_some();
    if !is_catalog {
        let url = base_url.as_deref().unwrap_or("").trim();
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err("Indica la URL base de la API (https://…/v1).".into());
        }
    }
    if let Some(k) = api_key.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        keychain_set(&secret_account(&id), k)?;
    }
    let models: Vec<String> = models
        .unwrap_or_default()
        .into_iter()
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .collect();
    let mut prefs = load_prefs();
    let entry = ExtraAccount {
        id: id.clone(),
        name: name.unwrap_or_default().trim().to_string(),
        base_url: base_url
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty()),
        models,
    };
    if let Some(existing) = prefs.accounts.iter_mut().find(|a| a.id == id) {
        *existing = entry;
    } else {
        prefs.accounts.push(entry);
    }
    save_prefs(&prefs)?;
    Ok(state())
}

#[tauri::command]
pub fn disconnect_extra_account(id: String) -> Result<ExtrasState, String> {
    keychain_delete(&secret_account(&id));
    let mut prefs = load_prefs();
    prefs.accounts.retain(|a| a.id != id);
    save_prefs(&prefs)?;
    Ok(state())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_prompt_skips_empty_and_disabled() {
        assert_eq!(profile_prompt_for(&UserProfile::default()), "");
        let p = UserProfile {
            area: "Ciencia de datos".into(),
            level: "avanzado".into(),
            enabled: true,
            ..Default::default()
        };
        let s = profile_prompt_for(&p);
        assert!(s.contains("- Área: Ciencia de datos"));
        assert!(s.contains("- Nivel: avanzado"));
        assert!(!s.contains("Nombre"));
        let off = UserProfile {
            enabled: false,
            ..p
        };
        assert_eq!(profile_prompt_for(&off), "");
    }

    #[test]
    fn parse_profile_from_markdown_and_json() {
        let md = "# Perfil\n- Nombre: Ana\n- Área: Marketing digital\nNivel: intermedio\nMe gusta que me expliquen paso a paso.";
        let p = parse_profile(md);
        assert_eq!(p.name, "Ana");
        assert_eq!(p.area, "Marketing digital");
        assert_eq!(p.level, "intermedio");
        assert!(p.about.contains("paso a paso"));
        assert!(p.enabled);

        let json = r#"{"name":"Leo","area":"DevOps","enabled":true}"#;
        let p = parse_profile(json);
        assert_eq!(p.name, "Leo");
        assert_eq!(p.area, "DevOps");
    }

    #[test]
    fn chat_url_appends_once() {
        assert_eq!(
            chat_url("https://api.x.ai/v1/"),
            "https://api.x.ai/v1/chat/completions"
        );
        assert_eq!(
            chat_url("https://h/v1/chat/completions"),
            "https://h/v1/chat/completions"
        );
    }

    #[test]
    fn catalog_ids_are_unique_and_chat_has_api() {
        let mut ids: Vec<_> = CATALOG.iter().map(|c| c.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len());
        for c in CATALOG.iter().filter(|c| c.kind == "chat") {
            assert!(c.base_url.starts_with("https://"), "{}", c.id);
            assert!(!c.default_models.is_empty(), "{}", c.id);
        }
    }
}
