use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::process::Command;
use std::process::Stdio;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::time::timeout;

use crate::discovery::{build_async_cli_command, enriched_path, needs_cmd_wrapper, tools_dir, which_cli};
use crate::logs::emit_log;

type SharedWriter = Arc<Mutex<Box<dyn Write + Send>>>;

struct ActiveLogin {
    killer: Box<dyn portable_pty::ChildKiller + Send + Sync>,
    writer: SharedWriter,
}

fn active_logins() -> &'static Mutex<HashMap<String, ActiveLogin>> {
    static LOGINS: OnceLock<Mutex<HashMap<String, ActiveLogin>>> = OnceLock::new();
    LOGINS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Cancela un login en curso (si existe). Permite reintentar sin reiniciar la app.
pub fn cancel_provider_login(provider: &str) -> bool {
    let entry = active_logins().lock().ok().and_then(|mut m| m.remove(provider));
    match entry {
        Some(mut login) => {
            let _ = login.killer.kill();
            true
        }
        None => false,
    }
}

/// Envía texto al proceso de login (p. ej. el código que Claude pide pegar).
pub fn send_provider_login_input(provider: &str, text: &str) -> Result<(), String> {
    let writer = active_logins()
        .lock()
        .ok()
        .and_then(|m| m.get(provider).map(|l| Arc::clone(&l.writer)))
        .ok_or_else(|| "No hay un inicio de sesión en curso.".to_string())?;
    let mut w = writer.lock().map_err(|_| "Login bloqueado".to_string())?;
    w.write_all(format!("{}\r", text.trim()).as_bytes())
        .and_then(|_| w.flush())
        .map_err(|e| format!("No se pudo enviar el código: {e}"))
}

/// Respuesta automática a prompts interactivos de los CLI de login.
/// Gemini pregunta `Do you want to continue? [Y/n]:` sin salto de línea.
pub fn auto_answer_for(text: &str) -> Option<&'static str> {
    let lower = strip_ansi(text).to_lowercase();
    if lower.contains("[y/n]") || lower.contains("(y/n)") {
        Some("y\r")
    } else if lower.contains("press enter") {
        Some("\r")
    } else {
        None
    }
}

#[cfg(target_os = "macos")]
const KEYCHAIN_SERVICE: &str = "cl.novuvitae.orchestadex";
#[cfg(target_os = "macos")]
const LEGACY_KEYCHAIN_SERVICE: &str = "cl.novuvitae.nvcodex";

#[derive(Debug, Clone, Serialize, Default)]
pub struct ProviderSession {
    pub connected: bool,
    pub account: String,
    pub detail: Option<String>,
    pub cli_available: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct GitHubProfile {
    pub connected: bool,
    pub login: String,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
    pub cli_available: bool,
    pub auth_source: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthStatus {
    pub claude: ProviderSession,
    pub chatgpt: ProviderSession,
    pub gemini: ProviderSession,
    pub github: GitHubProfile,
    pub has_anthropic_key: bool,
    pub has_gemini_key: bool,
    pub has_openai_key: bool,
    pub has_github_token: bool,
    pub has_npm: bool,
    pub has_brew: bool,
    pub node_version: Option<String>,
    pub node_supported: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct BrowserLoginResult {
    pub ok: bool,
    pub message: String,
    pub user_code: Option<String>,
    pub verification_uri: Option<String>,
    pub needs_terminal_cmd: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct DeviceCodeEvent {
    provider: String,
    user_code: String,
    verification_uri: String,
}

#[derive(Debug, Clone, Serialize)]
struct AuthUrlEvent {
    provider: String,
    url: String,
}

#[derive(Debug, Clone, Serialize)]
struct AuthStatusEvent {
    provider: String,
    message: String,
}

#[cfg(target_os = "macos")]
pub fn keychain_set(account: &str, secret: &str) -> Result<(), String> {
    let status = Command::new("/usr/bin/security")
        .args([
            "add-generic-password",
            "-U",
            "-s",
            KEYCHAIN_SERVICE,
            "-a",
            account,
            "-w",
            secret,
        ])
        .status()
        .map_err(|e| format!("Error guardando en Keychain: {e}"))?;

    if !status.success() {
        return Err("No se pudo guardar la credencial en macOS Keychain.".to_string());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn keychain_get_service(service: &str, account: &str) -> Option<String> {
    let out = Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", service, "-a", account, "-w"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if val.is_empty() {
        None
    } else {
        Some(val)
    }
}

#[cfg(target_os = "macos")]
pub fn keychain_get(account: &str) -> Option<String> {
    keychain_get_service(KEYCHAIN_SERVICE, account)
        .or_else(|| keychain_get_service(LEGACY_KEYCHAIN_SERVICE, account))
}

#[cfg(target_os = "macos")]
pub fn keychain_delete(account: &str) {
    for service in [KEYCHAIN_SERVICE, LEGACY_KEYCHAIN_SERVICE] {
        let _ = Command::new("/usr/bin/security")
            .args(["delete-generic-password", "-s", service, "-a", account])
            .output();
    }
}

#[cfg(target_os = "windows")]
fn dpapi_credentials_path() -> Option<PathBuf> {
    crate::workspace::app_data_dir().map(|d| d.join("credentials.dpapi"))
}

#[cfg(not(target_os = "macos"))]
fn credentials_file_path() -> Option<PathBuf> {
    crate::workspace::app_data_dir().map(|d| d.join("credentials.json"))
}

#[cfg(target_os = "windows")]
fn backup_corrupt_dpapi_file(dpapi_path: &std::path::Path, reason: &str) {
    let bak_path = dpapi_path.with_extension("dpapi.bak");
    eprintln!(
        "[auth][warn] No se pudo cargar {} ({reason}); creando respaldo en {}",
        dpapi_path.display(),
        bak_path.display()
    );
    let _ = fs::copy(dpapi_path, &bak_path);
}

#[cfg(target_os = "windows")]
fn load_credentials_map_at(
    dpapi_path: &std::path::Path,
    legacy_path: Option<&std::path::Path>,
) -> serde_json::Map<String, serde_json::Value> {
    if dpapi_path.is_file() {
        match fs::read(dpapi_path) {
            Ok(blob) => match crate::platform::dpapi_decrypt(&blob) {
                Ok(plain) => match serde_json::from_slice::<serde_json::Value>(&plain) {
                    Ok(serde_json::Value::Object(map)) => return map,
                    Ok(_) => backup_corrupt_dpapi_file(dpapi_path, "contenido JSON no es un objeto"),
                    Err(err) => {
                        backup_corrupt_dpapi_file(dpapi_path, &format!("JSON inválido: {err}"))
                    }
                },
                Err(err) => backup_corrupt_dpapi_file(dpapi_path, &err),
            },
            Err(err) => {
                eprintln!("[auth][warn] Error leyendo {}: {err}", dpapi_path.display());
            }
        }
    }
    // Migración automática desde credentials.json en texto plano si existía.
    if let Some(legacy) = legacy_path {
        if let Ok(raw) = fs::read_to_string(legacy) {
            if let Ok(serde_json::Value::Object(map)) = serde_json::from_str(&raw) {
                if save_credentials_map_at(dpapi_path, Some(legacy), &map).is_ok() {
                    let _ = fs::remove_file(legacy);
                }
                return map;
            }
        }
    }
    serde_json::Map::new()
}

#[cfg(target_os = "windows")]
fn save_credentials_map_at(
    path: &std::path::Path,
    legacy_path: Option<&std::path::Path>,
    map: &serde_json::Map<String, serde_json::Value>,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec(&serde_json::Value::Object(map.clone()))
        .map_err(|e| e.to_string())?;
    let encrypted = crate::platform::dpapi_encrypt(&json)?;
    let tmp_path = path.with_extension("dpapi.tmp");
    {
        let mut file = fs::File::create(&tmp_path).map_err(|e| e.to_string())?;
        file.write_all(&encrypted).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
    }
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "Error reemplazando atómicamente {}: {err}",
            path.display()
        ));
    }
    if let Some(legacy) = legacy_path {
        if legacy.is_file() {
            let _ = fs::remove_file(legacy);
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn load_credentials_map() -> serde_json::Map<String, serde_json::Value> {
    let Some(dpapi_path) = dpapi_credentials_path() else {
        return serde_json::Map::new();
    };
    let legacy = credentials_file_path();
    load_credentials_map_at(&dpapi_path, legacy.as_deref())
}

#[cfg(target_os = "windows")]
fn save_credentials_map(map: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
    let path = dpapi_credentials_path()
        .ok_or_else(|| "No se pudo resolver ~/.orchestadex/credentials.dpapi".to_string())?;
    let legacy = credentials_file_path();
    save_credentials_map_at(&path, legacy.as_deref(), map)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn load_credentials_map() -> serde_json::Map<String, serde_json::Value> {
    let Some(path) = credentials_file_path() else {
        return serde_json::Map::new();
    };
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn save_credentials_map(map: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
    let path = credentials_file_path()
        .ok_or_else(|| "No se pudo resolver ~/.orchestadex/credentials.json".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(&serde_json::Value::Object(map.clone()))
        .map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| e.to_string())?;
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn keychain_set(account: &str, secret: &str) -> Result<(), String> {
    let mut map = load_credentials_map();
    map.insert(account.to_string(), serde_json::Value::String(secret.to_string()));
    save_credentials_map(&map)
}

#[cfg(not(target_os = "macos"))]
pub fn keychain_get(account: &str) -> Option<String> {
    load_credentials_map()
        .get(account)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(not(target_os = "macos"))]
pub fn keychain_delete(account: &str) {
    let mut map = load_credentials_map();
    if map.remove(account).is_some() {
        let _ = save_credentials_map(&map);
    }
}

pub fn save_provider_key(provider: &str, key: &str) -> Result<(), String> {
    let clean = key.trim();
    if clean.is_empty() {
        keychain_delete(provider);
        return Ok(());
    }
    keychain_set(provider, clean)
}

pub fn decode_jwt_claims(token: &str) -> Option<serde_json::Value> {
    let seg = token.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD
        .decode(seg)
        .or_else(|_| URL_SAFE.decode(seg))
        .ok()?;
    serde_json::from_slice::<serde_json::Value>(&bytes).ok()
}

/// Errores TLS típicos de un reloj del sistema mal configurado.
pub fn clock_error_hint(stderr: &str) -> Option<&'static str> {
    let up = stderr.to_ascii_uppercase();
    (up.contains("CERT_NOT_YET_VALID") || up.contains("CERT_HAS_EXPIRED")).then_some(
        "la fecha y hora de este equipo están mal, por eso los certificados HTTPS fallan. \
Activa 'Ajustar fecha y hora automáticamente' en Configuración del Sistema y vuelve a intentarlo.",
    )
}

pub fn parse_node_major(raw: &str) -> Option<u32> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let major_str = clean.split('.').next()?.trim();
    if major_str.is_empty() {
        return None;
    }
    major_str.parse::<u32>().ok()
}

pub fn node_major_supported(major: u32) -> bool {
    major >= 20
}

async fn detect_node_version() -> (Option<String>, bool) {
    let Some(node_bin) = which_cli("node") else {
        return (None, false);
    };
    let fut = build_async_cli_command(&node_bin, &["-v"]).output();
    let Ok(Ok(out)) = timeout(Duration::from_secs(3), fut).await else {
        return (None, false);
    };
    if !out.status.success() {
        return (None, false);
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if raw.is_empty() {
        return (None, false);
    }
    let supported = parse_node_major(&raw).is_some_and(node_major_supported);
    (Some(raw), supported)
}

fn emit_auth_status(app: &AppHandle, provider: &str, message: &str) {
    let _ = app.emit(
        "auth://status",
        AuthStatusEvent {
            provider: provider.to_string(),
            message: message.to_string(),
        },
    );
}

pub async fn ensure_npm_cli(app: &AppHandle, bin: &str, pkg: &str) -> Result<String, String> {
    if let Some(existing) = which_cli(bin) {
        return Ok(existing);
    }

    // Node del sistema ausente, < 20 o roto (p. ej. dyld en macOS antiguo):
    // usa el Node administrado en ~/.orchestadex/node (se descarga una vez).
    let (_, node_ok) = detect_node_version().await;
    if !node_ok {
        emit_auth_status(app, bin, "Preparando Node.js integrado…");
        emit_log(
            app,
            "info",
            "auth",
            "Node.js del sistema no disponible o incompatible; instalando Node.js administrado.".to_string(),
        );
        crate::node_runtime::ensure_managed_node().await?;
    }

    let npm_bin = which_cli("npm").ok_or_else(|| {
        format!("No se encontró `npm` para instalar `{pkg}`. Instala `{pkg}` manualmente.")
    })?;

    let dir = tools_dir().ok_or_else(|| "No se pudo resolver ~/.orchestadex/tools".to_string())?;
    fs::create_dir_all(&dir).map_err(|e| format!("Error creando ~/.orchestadex/tools: {e}"))?;

    emit_auth_status(app, bin, &format!("Instalando {pkg}…"));
    emit_log(
        app,
        "info",
        "auth",
        format!("Instalando {pkg} para inicio de sesión por navegador..."),
    );

    let dir_str = dir.to_string_lossy().to_string();
    let fut = build_async_cli_command(
        &npm_bin,
        &["install", "--prefix", &dir_str, "--no-audit", "--no-fund", pkg],
    )
    .output();

    let out = timeout(Duration::from_secs(180), fut)
        .await
        .map_err(|_| format!("Tiempo de espera agotado instalando {pkg} con npm (180s)."))?
        .map_err(|e| format!("Error ejecutando npm install para {pkg}: {e}"))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if let Some(hint) = clock_error_hint(&stderr) {
            return Err(format!("No se pudo instalar {pkg}: {hint}"));
        }
        return Err(format!("No se pudo instalar {pkg}: {stderr}"));
    }

    let bin_dir = dir.join("node_modules").join(".bin");
    #[cfg(target_os = "windows")]
    if let Some(installed_bin) = crate::platform::resolve_windows_cli_in_dirs(bin, &[bin_dir]) {
        return Ok(installed_bin.to_string_lossy().to_string());
    }
    #[cfg(not(target_os = "windows"))]
    {
        let installed_bin = bin_dir.join(bin);
        if installed_bin.is_file() {
            return Ok(installed_bin.to_string_lossy().to_string());
        }
    }

    which_cli(bin).ok_or_else(|| format!("Se instaló {pkg}, pero no se encontró `{bin}`."))
}

async fn detect_claude_session() -> ProviderSession {
    let Some(bin) = which_cli("claude") else {
        return ProviderSession::default();
    };
    let mut sess = ProviderSession {
        cli_available: true,
        ..Default::default()
    };

    let mut cmd = build_async_cli_command(&bin, &["auth", "status"]);
    cmd.env_remove("CLAUDECODE");
    let fut = cmd.output();

    let Ok(Ok(out)) = timeout(Duration::from_secs(10), fut).await else {
        return sess;
    };

    if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
        if val.get("loggedIn").and_then(|v| v.as_bool()) == Some(true) {
            sess.connected = true;
            sess.account = val
                .get("email")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Cuenta Claude")
                .to_string();
            sess.detail = val
                .get("planTier")
                .or_else(|| val.get("subscriptionType"))
                .or_else(|| val.get("authMethod"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
        }
    }
    sess
}

fn codex_auth_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".codex").join("auth.json"))
}

async fn detect_chatgpt_session() -> ProviderSession {
    let codex_bin = which_cli("codex");
    let mut sess = ProviderSession {
        cli_available: codex_bin.is_some(),
        ..Default::default()
    };

    if let Some(path) = codex_auth_path() {
        if let Ok(raw) = fs::read_to_string(path) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                let id_tok = val.pointer("/tokens/id_token").and_then(|v| v.as_str());
                let access_tok = val.pointer("/tokens/access_token").and_then(|v| v.as_str());
                let has_api_key = val
                    .get("OPENAI_API_KEY")
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| !s.trim().is_empty());

                let has_token = id_tok.is_some_and(|s| !s.is_empty())
                    || access_tok.is_some_and(|s| !s.is_empty());
                if has_token || has_api_key {
                    sess.connected = true;
                    let claims = id_tok
                        .and_then(decode_jwt_claims)
                        .or_else(|| access_tok.and_then(decode_jwt_claims));

                    let email = claims
                        .as_ref()
                        .and_then(|c| c.get("email").and_then(|v| v.as_str()))
                        .map(|s| s.to_string());
                    let plan = claims
                        .as_ref()
                        .and_then(|c| {
                            c.get("https://api.openai.com/auth")
                                .and_then(|a| a.get("chatgpt_plan_type"))
                                .and_then(|v| v.as_str())
                        })
                        .map(|s| format!("ChatGPT {s}"));

                    sess.account = email.unwrap_or_else(|| "Cuenta ChatGPT".to_string());
                    sess.detail = plan.or_else(|| Some("ChatGPT".to_string()));
                    return sess;
                }
            }
        }
    }

    if let Some(bin) = codex_bin {
        let fut = build_async_cli_command(&bin, &["login", "status"]).output();
        if let Ok(Ok(out)) = timeout(Duration::from_secs(3), fut).await {
            if out.status.success() {
                let combined = format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                )
                .to_lowercase();
                if !combined.contains("not logged in") && !combined.contains("logged out") {
                    sess.connected = true;
                    sess.account = "Cuenta ChatGPT".to_string();
                    sess.detail = Some("ChatGPT / Codex".to_string());
                }
            }
        }
    }

    sess
}

fn gemini_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".gemini"))
}

fn detect_gemini_session() -> ProviderSession {
    let has_agy = which_cli("agy").is_some();
    let mut sess = ProviderSession {
        cli_available: has_agy || which_cli("gemini").is_some(),
        ..Default::default()
    };

    let has_cli_creds = gemini_dir()
        .map(|d| d.join("oauth_creds.json"))
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .is_some_and(|v| {
            v.get("access_token").and_then(|x| x.as_str()).is_some_and(|s| !s.is_empty())
                || v.get("refresh_token").and_then(|x| x.as_str()).is_some_and(|s| !s.is_empty())
        });

    let has_legacy_oauth = keychain_get("google_oauth_token").is_some();

    if !has_cli_creds && !has_legacy_oauth {
        return sess;
    }

    sess.connected = true;
    let active_email = gemini_dir()
        .map(|d| d.join("google_accounts.json"))
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|v| v.get("active").and_then(|x| x.as_str()).map(|s| s.to_string()))
        .filter(|s| !s.is_empty())
        .or_else(|| {
            keychain_get("google_profile_json")
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
                .and_then(|v| v.get("email").and_then(|x| x.as_str()).map(|s| s.to_string()))
        });

    sess.account = active_email.unwrap_or_else(|| "Cuenta Google".to_string());
    sess.detail = Some(if has_agy {
        "Google · Carbon/Hydrogen/Neon".to_string()
    } else {
        "Google".to_string()
    });
    sess
}

pub fn resolve_github_token() -> Option<String> {
    if let Some(tok) = keychain_get("github_token") {
        return Some(tok);
    }
    let gh = which_cli("gh")?;
    let out = crate::platform::sync_command(&gh, &["auth", "token"])
        .env("PATH", enriched_path())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let tok = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if tok.is_empty() {
        None
    } else {
        Some(tok)
    }
}

#[derive(Deserialize)]
struct GhUserResp {
    login: String,
    name: Option<String>,
    avatar_url: Option<String>,
}

pub async fn fetch_github_profile_with_token(token: &str) -> Result<GitHubProfile, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get("https://api.github.com/user")
        .header("User-Agent", "OrchestaDex")
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| format!("Error conectando con GitHub: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub rechazó el token ({})", resp.status()));
    }
    let user: GhUserResp = resp.json().await.map_err(|e| e.to_string())?;
    Ok(GitHubProfile {
        connected: true,
        login: user.login,
        name: user.name,
        avatar_url: user.avatar_url,
        cli_available: which_cli("gh").is_some(),
        auth_source: None,
    })
}

pub async fn github_token_login(token: &str) -> Result<GitHubProfile, String> {
    let clean = token.trim();
    if clean.is_empty() {
        return Err("Token de GitHub vacío.".to_string());
    }
    let mut profile = fetch_github_profile_with_token(clean).await?;
    profile.auth_source = Some("pat".to_string());
    keychain_set("github_token", clean)?;
    Ok(profile)
}

pub async fn github_session() -> GitHubProfile {
    let cli_available = which_cli("gh").is_some();
    let keychain_tok = keychain_get("github_token");
    if let Some(tok) = keychain_tok {
        if let Ok(mut profile) = fetch_github_profile_with_token(&tok).await {
            profile.cli_available = cli_available;
            profile.auth_source = Some("pat".to_string());
            return profile;
        }
    }
    if let Some(gh) = which_cli("gh") {
        let fut = build_async_cli_command(&gh, &["auth", "token"]).output();
        if let Ok(Ok(out)) = timeout(Duration::from_secs(4), fut).await {
            if out.status.success() {
                let tok = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !tok.is_empty() {
                    if let Ok(mut profile) = fetch_github_profile_with_token(&tok).await {
                        profile.cli_available = true;
                        profile.auth_source = Some("browser".to_string());
                        return profile;
                    }
                }
            }
        }
    }
    GitHubProfile {
        cli_available,
        ..Default::default()
    }
}

pub fn github_logout() {
    keychain_delete("github_token");
    if let Some(gh) = which_cli("gh") {
        let _ = crate::platform::sync_command(&gh, &["auth", "logout", "-h", "github.com"])
            .env("PATH", enriched_path())
            .output();
    }
}

pub async fn get_auth_status() -> AuthStatus {
    let (claude, chatgpt, github, node_info) = tokio::join!(
        detect_claude_session(),
        detect_chatgpt_session(),
        github_session(),
        detect_node_version()
    );
    let gemini = detect_gemini_session();

    AuthStatus {
        claude,
        chatgpt,
        gemini,
        github,
        has_anthropic_key: keychain_get("anthropic").is_some(),
        has_gemini_key: keychain_get("gemini").is_some(),
        has_openai_key: keychain_get("openai").is_some(),
        has_github_token: keychain_get("github_token").is_some(),
        has_npm: which_cli("npm").is_some(),
        has_brew: which_cli("brew").is_some(),
        node_version: node_info.0,
        node_supported: node_info.1,
    }
}

fn ensure_gemini_oauth_settings() -> Result<(), String> {
    let Some(dir) = gemini_dir() else {
        return Ok(());
    };
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let settings_path = dir.join("settings.json");
    let mut json: serde_json::Value = fs::read_to_string(&settings_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));

    if !json.is_object() {
        json = serde_json::json!({});
    }
    let root = json.as_object_mut().unwrap();
    let security = root
        .entry("security")
        .or_insert_with(|| serde_json::json!({}));
    if !security.is_object() {
        *security = serde_json::json!({});
    }
    let auth = security
        .as_object_mut()
        .unwrap()
        .entry("auth")
        .or_insert_with(|| serde_json::json!({}));
    if !auth.is_object() {
        *auth = serde_json::json!({});
    }
    auth.as_object_mut()
        .unwrap()
        .insert("selectedType".to_string(), serde_json::json!("oauth-personal"));

    fs::write(
        &settings_path,
        serde_json::to_string_pretty(&json).unwrap_or_default(),
    )
    .map_err(|e| e.to_string())
}

pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    while let Some(nc) = chars.next() {
                        if ('@'..='~').contains(&nc) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(nc) = chars.next() {
                        if nc == '\x07' {
                            break;
                        }
                        if nc == '\x1b' && chars.peek().copied() == Some('\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => break,
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn extract_osc8_https_url(input: &str) -> Option<String> {
    let mut rest = input;
    while let Some(idx) = rest.find("\x1b]8;") {
        let after_prefix = &rest[idx + 4..];
        let Some(semi) = after_prefix.find(';') else {
            break;
        };
        let uri_start = &after_prefix[semi + 1..];
        let end_bel = uri_start.find('\x07');
        let end_st = uri_start.find("\x1b\\");
        let end_idx = match (end_bel, end_st) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        if let Some(end) = end_idx {
            let candidate = uri_start[..end].trim();
            if candidate.starts_with("https://") {
                return Some(candidate.to_string());
            }
            rest = &uri_start[end..];
        } else {
            break;
        }
    }
    None
}

fn extract_device_code(line: &str) -> Option<String> {
    let clean_line = strip_ansi(line);
    for token in clean_line.split_whitespace() {
        let clean = token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
        if clean.len() == 9 && clean.as_bytes()[4] == b'-' {
            let (a, b) = clean.split_at(4);
            let b = &b[1..];
            if a.chars().all(|c| c.is_ascii_alphanumeric())
                && b.chars().all(|c| c.is_ascii_alphanumeric())
            {
                return Some(clean.to_string());
            }
        }
    }
    None
}

fn extract_https_url(line: &str) -> Option<String> {
    if let Some(osc_url) = extract_osc8_https_url(line) {
        return Some(osc_url);
    }
    let clean_line = strip_ansi(line);
    for token in clean_line.split_whitespace() {
        if let Some(pos) = token.find("https://") {
            let slice = &token[pos..];
            let trimmed =
                slice.trim_end_matches(&['.', ',', ')', ']', '>', '"', '\'', ';', '`'][..]);
            if trimmed.len() > "https://".len() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn claude_login_args() -> &'static [&'static str] {
    &["auth", "login", "--claudeai"]
}

fn codex_login_args(device_auth: bool) -> &'static [&'static str] {
    if device_auth {
        &["login", "--device-auth"]
    } else {
        &["login"]
    }
}

fn gemini_login_args() -> &'static [&'static str] {
    &["-p", "Respond with OK"]
}

fn should_retry_codex_device_auth(output: &str) -> bool {
    let lower = output.to_lowercase();
    lower.contains("1455")
        || lower.contains("eaddrinuse")
        || lower.contains("address already in use")
        || lower.contains("failed to bind")
        || lower.contains("callback")
}

fn terminal_fallback_cmd(provider: &str) -> &'static str {
    match provider {
        "claude" => "claude auth login --claudeai",
        "chatgpt" => "codex login --device-auth",
        "gemini" => "gemini",
        "github" => "gh auth login --web",
        _ => "",
    }
}

fn is_auth_login_url(provider: &str, url: &str) -> bool {
    if !url.starts_with("https://") {
        return false;
    }
    let lower = url.to_lowercase();
    match provider {
        "claude" => lower.contains("claude.ai") || lower.contains("anthropic.com"),
        "chatgpt" => {
            lower.contains("auth.openai.com")
                || lower.contains("openai.com")
                || lower.contains("chatgpt.com")
        }
        "gemini" => lower.contains("accounts.google.com") || lower.contains("google.com/o/oauth2"),
        "github" => lower.contains("github.com/login"),
        _ => false,
    }
}

async fn run_streaming_login(
    app: &AppHandle,
    provider: &str,
    mut cmd: tokio::process::Command,
    timeout_secs: u64,
) -> Result<(bool, String, String), String> {
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Error iniciando proceso de login ({provider}): {e}"))?;

    let opened = Arc::new(AtomicBool::new(false));
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let app_out = app.clone();
    let prov_out = provider.to_string();
    let opened_out = Arc::clone(&opened);
    let stdout_task = tokio::spawn(async move {
        let mut collected = String::new();
        if let Some(so) = stdout {
            let mut lines = BufReader::new(so).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                collected.push_str(&line);
                collected.push('\n');
                if let Some(url) = extract_https_url(&line) {
                    if is_auth_login_url(&prov_out, &url) && !opened_out.swap(true, Ordering::SeqCst)
                    {
                        let _ = open::that(&url);
                        let _ = app_out.emit(
                            "auth://login-url",
                            AuthUrlEvent {
                                provider: prov_out.clone(),
                                url,
                            },
                        );
                        emit_log(
                            &app_out,
                            "info",
                            "auth",
                            format!("Navegador abierto para iniciar sesión en {prov_out}."),
                        );
                    }
                }
            }
        }
        collected
    });

    let app_err = app.clone();
    let prov_err = provider.to_string();
    let opened_err = Arc::clone(&opened);
    let stderr_task = tokio::spawn(async move {
        let mut collected = String::new();
        if let Some(se) = stderr {
            let mut lines = BufReader::new(se).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                collected.push_str(&line);
                collected.push('\n');
                if let Some(url) = extract_https_url(&line) {
                    if is_auth_login_url(&prov_err, &url) && !opened_err.swap(true, Ordering::SeqCst)
                    {
                        let _ = open::that(&url);
                        let _ = app_err.emit(
                            "auth://login-url",
                            AuthUrlEvent {
                                provider: prov_err.clone(),
                                url,
                            },
                        );
                        emit_log(
                            &app_err,
                            "info",
                            "auth",
                            format!("Navegador abierto para iniciar sesión en {prov_err}."),
                        );
                    }
                }
            }
        }
        collected
    });

    let status = match timeout(Duration::from_secs(timeout_secs), child.wait()).await {
        Ok(res) => res.map_err(|e| e.to_string())?,
        Err(_) => {
            let _ = child.kill().await;
            return Err(format!("Tiempo de espera agotado al iniciar sesión en {provider}."));
        }
    };

    let out_text = stdout_task.await.unwrap_or_default();
    let err_text = stderr_task.await.unwrap_or_default();
    Ok((status.success(), out_text, err_text))
}

fn process_login_line(
    app: &AppHandle,
    provider: &str,
    line: &str,
    opened_url: &AtomicBool,
    sent_code: &AtomicBool,
) {
    if let Some(code) = extract_device_code(line) {
        if !sent_code.swap(true, Ordering::SeqCst) {
            let _ = app.emit(
                "auth://device-code",
                DeviceCodeEvent {
                    provider: provider.to_string(),
                    user_code: code,
                    verification_uri: if provider == "github" {
                        "https://github.com/login/device".to_string()
                    } else {
                        "https://auth.openai.com/codex/device".to_string()
                    },
                },
            );
            if provider == "github" {
                let _ = open::that("https://github.com/login/device");
            }
        }
    }

    if let Some(url) = extract_https_url(line) {
        if is_auth_login_url(provider, &url) && !opened_url.swap(true, Ordering::SeqCst) {
            let _ = open::that(&url);
            let _ = app.emit(
                "auth://login-url",
                AuthUrlEvent {
                    provider: provider.to_string(),
                    url,
                },
            );
            emit_log(
                app,
                "info",
                "auth",
                format!("Navegador abierto para iniciar sesión en {provider}."),
            );
        }
    }
}

async fn run_pty_streaming_login(
    app: &AppHandle,
    provider: &str,
    bin: &str,
    args: &[&str],
    remove_envs: &[&str],
    timeout_secs: u64,
) -> Result<(bool, String), String> {
    let pty_system = native_pty_system();
    let pair = match pty_system.openpty(PtySize {
        rows: 32,
        cols: 110,
        pixel_width: 0,
        pixel_height: 0,
    }) {
        Ok(p) => p,
        Err(_) => {
            let mut cmd = build_async_cli_command(bin, args);
            for key in remove_envs {
                cmd.env_remove(key);
            }
            let (ok, out, err) = run_streaming_login(app, provider, cmd, timeout_secs).await?;
            let combined = [err.trim(), out.trim()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            return Ok((ok, combined));
        }
    };

    #[cfg(target_os = "windows")]
    let mut cmd_builder = if needs_cmd_wrapper(bin) {
        let mut cb = CommandBuilder::new("cmd.exe");
        cb.arg("/C");
        cb.arg(bin);
        cb.args(args);
        cb
    } else {
        let mut cb = CommandBuilder::new(bin);
        cb.args(args);
        cb
    };
    #[cfg(not(target_os = "windows"))]
    let mut cmd_builder = {
        let _ = needs_cmd_wrapper(bin);
        let mut cb = CommandBuilder::new(bin);
        cb.args(args);
        cb
    };

    cmd_builder.env("PATH", enriched_path());
    cmd_builder.env("TERM", "xterm-256color");
    for key in remove_envs {
        cmd_builder.env_remove(key);
    }

    let mut child = pair
        .slave
        .spawn_command(cmd_builder)
        .map_err(|e| format!("Error iniciando login PTY ({provider}): {e}"))?;
    drop(pair.slave);

    let mut killer = child.clone_killer();
    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|e| format!("Error leyendo PTY ({provider}): {e}"))?;
    let writer: SharedWriter = Arc::new(Mutex::new(
        pair.master
            .take_writer()
            .map_err(|e| format!("Error escribiendo PTY ({provider}): {e}"))?,
    ));
    // El master vive mientras dura el login.
    let master = pair.master;

    // Un solo login por proveedor: reintentar cancela el anterior.
    cancel_provider_login(provider);
    if let Ok(mut map) = active_logins().lock() {
        map.insert(
            provider.to_string(),
            ActiveLogin {
                killer: child.clone_killer(),
                writer: Arc::clone(&writer),
            },
        );
    }

    let app_clone = app.clone();
    let prov = provider.to_string();
    let opened_url = Arc::new(AtomicBool::new(false));
    let sent_code = Arc::new(AtomicBool::new(false));
    let opened_r = Arc::clone(&opened_url);
    let sent_r = Arc::clone(&sent_code);
    let writer_r = Arc::clone(&writer);

    let collected_shared = Arc::new(Mutex::new(String::new()));
    let collected_r = Arc::clone(&collected_shared);
    let reader_handle = tokio::task::spawn_blocking(move || {
        let mut line_buf = String::new();
        let mut answered: Vec<&'static str> = Vec::new();
        let mut buf = [0u8; 2048];
        let reply = |answer: &'static str, answered: &mut Vec<&'static str>| {
            if answered.len() < 4 {
                answered.push(answer);
                if let Ok(mut w) = writer_r.lock() {
                    let _ = w.write_all(answer.as_bytes());
                    let _ = w.flush();
                }
            }
        };
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let text = String::from_utf8_lossy(&buf[..n]);
                    if let Ok(mut c) = collected_r.lock() {
                        c.push_str(&text);
                    }
                    line_buf.push_str(&text);
                    while let Some(pos) = line_buf.find(['\n', '\r']) {
                        let line = line_buf[..pos].to_string();
                        line_buf = line_buf[pos + 1..].to_string();
                        if !line.trim().is_empty() {
                            process_login_line(&app_clone, &prov, &line, &opened_r, &sent_r);
                            if let Some(ans) = auto_answer_for(&line) {
                                reply(ans, &mut answered);
                            }
                        }
                    }
                    // Prompts sin salto de línea (p. ej. "[Y/n]: ").
                    if let Some(ans) = auto_answer_for(&line_buf) {
                        process_login_line(&app_clone, &prov, &line_buf, &opened_r, &sent_r);
                        line_buf.clear();
                        reply(ans, &mut answered);
                    }
                }
                Err(_) => break,
            }
        }
        if !line_buf.trim().is_empty() {
            process_login_line(&app_clone, &prov, &line_buf, &opened_r, &sent_r);
        }
    });

    let wait_handle = tokio::task::spawn_blocking(move || child.wait());
    let wait_res = timeout(Duration::from_secs(timeout_secs), wait_handle).await;
    if let Ok(mut map) = active_logins().lock() {
        map.remove(provider);
    }
    let wait_res = match wait_res {
        Ok(res) => res
            .map_err(|e| format!("Error esperando proceso de login: {e}"))?
            .map_err(|e| format!("Error en proceso de login: {e}"))?,
        Err(_) => {
            let _ = killer.kill();
            drop(master);
            return Err(format!(
                "Tiempo de espera agotado al iniciar sesión en {provider}. Puedes volver a intentarlo."
            ));
        }
    };
    drop(master);

    // El lector puede quedar bloqueado en algunos sistemas tras salir el hijo.
    let _ = timeout(Duration::from_secs(3), reader_handle).await;
    let output = collected_shared.lock().map(|c| c.clone()).unwrap_or_default();
    Ok((wait_res.success(), strip_ansi(&output)))
}

fn failed_login_result(provider: &str, detail: &str, fallback_msg: &str) -> BrowserLoginResult {
    let clean = detail.trim();
    BrowserLoginResult {
        ok: false,
        message: if clean.is_empty() {
            fallback_msg.to_string()
        } else {
            clean.to_string()
        },
        user_code: None,
        verification_uri: None,
        needs_terminal_cmd: Some(terminal_fallback_cmd(provider).to_string()),
    }
}

pub async fn provider_browser_login(
    app: AppHandle,
    provider: &str,
) -> Result<BrowserLoginResult, String> {
    match provider {
        "claude" => {
            emit_auth_status(&app, "claude", "Preparando Claude CLI…");
            let bin = ensure_npm_cli(&app, "claude", "@anthropic-ai/claude-code").await?;
            emit_auth_status(&app, "claude", "Abriendo navegador…");
            emit_log(&app, "info", "auth", "Abriendo navegador para iniciar sesión en Claude...");

            let (ok, output) = run_pty_streaming_login(
                &app,
                "claude",
                &bin,
                claude_login_args(),
                &["CLAUDECODE"],
                330,
            )
            .await?;

            if !ok {
                return Ok(failed_login_result(
                    "claude",
                    &output,
                    "No se pudo completar el inicio de sesión en Claude.",
                ));
            }
            emit_log(&app, "ok", "auth", "Sesión de Claude iniciada en el navegador.");
            Ok(BrowserLoginResult {
                ok: true,
                message: "Sesión de Claude iniciada en el navegador.".to_string(),
                user_code: None,
                verification_uri: None,
                needs_terminal_cmd: None,
            })
        }
        "chatgpt" => {
            emit_auth_status(&app, "chatgpt", "Preparando Codex CLI…");
            let bin = ensure_npm_cli(&app, "codex", "@openai/codex").await?;
            emit_auth_status(&app, "chatgpt", "Abriendo navegador…");
            emit_log(&app, "info", "auth", "Abriendo navegador para iniciar sesión en ChatGPT...");

            let (mut ok, mut output) = run_pty_streaming_login(
                &app,
                "chatgpt",
                &bin,
                codex_login_args(false),
                &[],
                330,
            )
            .await?;

            if !ok && should_retry_codex_device_auth(&output) {
                emit_auth_status(&app, "chatgpt", "Reintentando con --device-auth…");
                emit_log(
                    &app,
                    "info",
                    "auth",
                    "Puerto de callback ocupado; reintentando ChatGPT con --device-auth...",
                );
                let retry = run_pty_streaming_login(
                    &app,
                    "chatgpt",
                    &bin,
                    codex_login_args(true),
                    &[],
                    330,
                )
                .await?;
                ok = retry.0;
                output = retry.1;
            }

            if !ok {
                return Ok(failed_login_result(
                    "chatgpt",
                    &output,
                    "No se pudo completar el inicio de sesión en ChatGPT.",
                ));
            }
            emit_log(&app, "ok", "auth", "Sesión de ChatGPT iniciada en el navegador.");
            Ok(BrowserLoginResult {
                ok: true,
                message: "Sesión de ChatGPT iniciada en el navegador.".to_string(),
                user_code: None,
                verification_uri: None,
                needs_terminal_cmd: None,
            })
        }
        "gemini" => {
            emit_auth_status(&app, "gemini", "Preparando Gemini CLI…");
            let bin = ensure_npm_cli(&app, "gemini", "@google/gemini-cli").await?;
            ensure_gemini_oauth_settings()?;
            emit_auth_status(&app, "gemini", "Abriendo Google OAuth…");
            emit_log(&app, "info", "auth", "Iniciando sesión con Google en el navegador para Gemini...");

            let (ok, output) = run_pty_streaming_login(
                &app,
                "gemini",
                &bin,
                gemini_login_args(),
                &["CI", "DEBIAN_FRONTEND"],
                330,
            )
            .await?;

            let sess = detect_gemini_session();
            if !ok && !sess.connected {
                return Ok(failed_login_result(
                    "gemini",
                    &output,
                    "No se pudo completar el inicio de sesión con Google.",
                ));
            }

            emit_log(&app, "ok", "auth", "Sesión de Google / Gemini iniciada.");
            Ok(BrowserLoginResult {
                ok: true,
                message: "Sesión de Google / Gemini iniciada.".to_string(),
                user_code: None,
                verification_uri: None,
                needs_terminal_cmd: None,
            })
        }
        "github" => {
            emit_auth_status(&app, "github", "Preparando GitHub CLI…");
            let gh = if let Some(existing) = which_cli("gh") {
                existing
            } else {
                #[cfg(target_os = "windows")]
                {
                    if let Some(winget) = which_cli("winget") {
                        emit_auth_status(&app, "github", "Instalando gh con winget…");
                        emit_log(&app, "info", "auth", "Instalando GitHub CLI (gh) con winget...");
                        let out = build_async_cli_command(
                            &winget,
                            &[
                                "install",
                                "--id",
                                "GitHub.cli",
                                "-e",
                                "--accept-package-agreements",
                                "--accept-source-agreements",
                                "--silent",
                            ],
                        )
                        .output()
                        .await
                        .map_err(|e| format!("Error ejecutando winget install GitHub.cli: {e}"))?;
                        if !out.status.success() {
                            return Ok(failed_login_result(
                                "github",
                                "No se pudo instalar GitHub CLI (`gh`) con winget.",
                                "No se pudo instalar GitHub CLI (`gh`) con winget.",
                            ));
                        }
                        which_cli("gh")
                            .ok_or_else(|| "No se encontró `gh` tras instalarlo.".to_string())?
                    } else if let Some(scoop) = which_cli("scoop") {
                        emit_auth_status(&app, "github", "Instalando gh con Scoop…");
                        emit_log(&app, "info", "auth", "Instalando GitHub CLI (gh) con Scoop...");
                        let out = build_async_cli_command(&scoop, &["install", "gh"])
                            .output()
                            .await
                            .map_err(|e| format!("Error ejecutando scoop install gh: {e}"))?;
                        if !out.status.success() {
                            return Ok(failed_login_result(
                                "github",
                                "No se pudo instalar GitHub CLI (`gh`) con Scoop.",
                                "No se pudo instalar GitHub CLI (`gh`) con Scoop.",
                            ));
                        }
                        which_cli("gh")
                            .ok_or_else(|| "No se encontró `gh` tras instalarlo.".to_string())?
                    } else {
                        return Ok(failed_login_result(
                            "github",
                            "No se encontró GitHub CLI (`gh`) ni winget/scoop. Instala GitHub CLI (cli.github.com) o pega un GitHub PAT en 'Opcional · API Keys / Tokens'.",
                            "Falta GitHub CLI (`gh`).",
                        ));
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    if let Some(brew) = which_cli("brew") {
                        emit_auth_status(&app, "github", "Instalando gh con Homebrew…");
                        emit_log(&app, "info", "auth", "Instalando GitHub CLI (gh) con Homebrew...");
                        let out = build_async_cli_command(&brew, &["install", "gh"])
                            .output()
                            .await
                            .map_err(|e| format!("Error ejecutando brew install gh: {e}"))?;
                        if !out.status.success() {
                            return Ok(failed_login_result(
                                "github",
                                "No se pudo instalar GitHub CLI (`gh`) con Homebrew.",
                                "No se pudo instalar GitHub CLI (`gh`) con Homebrew.",
                            ));
                        }
                        which_cli("gh")
                            .ok_or_else(|| "No se encontró `gh` tras instalarlo.".to_string())?
                    } else {
                        return Ok(failed_login_result(
                            "github",
                            "No se encontró GitHub CLI (`gh`) ni Homebrew. Instala GitHub CLI (cli.github.com) o pega un GitHub PAT en 'Opcional · API Keys / Tokens'.",
                            "Falta GitHub CLI (`gh`).",
                        ));
                    }
                }
            };

            emit_auth_status(&app, "github", "Abriendo GitHub en navegador…");
            emit_log(&app, "info", "auth", "Abriendo navegador para iniciar sesión en GitHub...");
            let (ok, output) = run_pty_streaming_login(
                &app,
                "github",
                &gh,
                &[
                    "auth",
                    "login",
                    "--hostname",
                    "github.com",
                    "--git-protocol",
                    "https",
                    "--web",
                    "-s",
                    "read:user,repo",
                ],
                &[],
                330,
            )
            .await?;

            if !ok {
                return Ok(failed_login_result(
                    "github",
                    &output,
                    "No se pudo completar el inicio de sesión en GitHub.",
                ));
            }

            emit_log(&app, "ok", "auth", "Sesión de GitHub iniciada en el navegador.");
            Ok(BrowserLoginResult {
                ok: true,
                message: "Sesión de GitHub iniciada en el navegador.".to_string(),
                user_code: None,
                verification_uri: None,
                needs_terminal_cmd: None,
            })
        }
        other => Err(format!("Proveedor desconocido: {other}")),
    }
}

pub fn provider_logout(app: &AppHandle, provider: &str) -> Result<(), String> {
    match provider {
        "claude" => {
            if let Some(bin) = which_cli("claude") {
                let _ = crate::platform::sync_command(&bin, &["auth", "logout"])
                    .env("PATH", enriched_path())
                    .env_remove("CLAUDECODE")
                    .output();
            }
        }
        "chatgpt" => {
            if let Some(bin) = which_cli("codex") {
                let _ = crate::platform::sync_command(&bin, &["logout"])
                    .env("PATH", enriched_path())
                    .output();
            }
            if let Some(path) = codex_auth_path() {
                let _ = fs::remove_file(path);
            }
        }
        "gemini" => {
            if let Some(dir) = gemini_dir() {
                let _ = fs::remove_file(dir.join("oauth_creds.json"));
                let acc_path = dir.join("google_accounts.json");
                if acc_path.is_file() {
                    let _ = fs::write(acc_path, r#"{"active":null,"old":[]}"#);
                }
            }
            keychain_delete("google_oauth_token");
            keychain_delete("google_profile_json");
        }
        "github" => {
            github_logout();
        }
        other => return Err(format!("Proveedor desconocido: {other}")),
    }
    emit_log(app, "info", "auth", format!("Sesión cerrada: {provider}"));
    Ok(())
}

pub fn open_provider_web(_app: &AppHandle, provider: &str) -> Result<(), String> {
    let url = match provider {
        "claude" => "https://claude.ai",
        "chatgpt" => "https://chatgpt.com",
        "gemini" => "https://gemini.google.com",
        "github" => "https://github.com/login",
        "github-device" => "https://github.com/login/device",
        "nodejs" => "https://nodejs.org/en/download",
        other => return Err(format!("Proveedor web desconocido: {other}")),
    };

    open::that(url).map_err(|e| format!("No se pudo abrir el navegador ({url}): {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_jwt_claims_extracts_email() {
        // header: {"alg":"none"}, payload: {"email":"user@example.com","sub":"123"}
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"none"}"#);
        let payload = URL_SAFE_NO_PAD.encode(r#"{"email":"user@example.com","sub":"123"}"#);
        let jwt = format!("{header}.{payload}.");
        let claims = decode_jwt_claims(&jwt).expect("should decode claims");
        assert_eq!(
            claims.get("email").and_then(|v| v.as_str()),
            Some("user@example.com")
        );
    }

    #[test]
    fn test_extract_device_code() {
        assert_eq!(
            extract_device_code("! First copy your one-time code: A1B2-C3D4"),
            Some("A1B2-C3D4".to_string())
        );
        assert_eq!(extract_device_code("no code here"), None);
    }

    #[test]
    fn test_is_auth_login_url() {
        assert!(is_auth_login_url("claude", "https://claude.ai/oauth/authorize?client_id=1"));
        assert!(is_auth_login_url("chatgpt", "https://auth.openai.com/authorize?state=abc"));
        assert!(is_auth_login_url("gemini", "https://accounts.google.com/o/oauth2/v2/auth"));
        assert!(is_auth_login_url("github", "https://github.com/login/device"));
        assert!(!is_auth_login_url("claude", "http://localhost:8080/callback"));
        assert!(!is_auth_login_url("gemini", "https://evil.example.com/phish"));
    }

    #[test]
    fn test_extract_https_url() {
        assert_eq!(
            extract_https_url("Open https://accounts.google.com/o/oauth2/v2/auth?foo=1."),
            Some("https://accounts.google.com/o/oauth2/v2/auth?foo=1".to_string())
        );
        assert_eq!(extract_https_url("no link here"), None);
    }

    #[test]
    fn test_parse_node_major_and_support() {
        assert_eq!(parse_node_major("v18.20.4"), Some(18));
        assert_eq!(parse_node_major("v20.11.0\n"), Some(20));
        assert_eq!(parse_node_major("v22.1.0"), Some(22));
        assert_eq!(parse_node_major("invalid"), None);
        assert!(!node_major_supported(18));
        assert!(node_major_supported(20));
        assert!(node_major_supported(22));
    }

    #[test]
    fn test_strip_ansi_and_extract_https_url_variants() {
        let ansi = "\x1b[36mOpen\x1b[0m (\x1b[4mhttps://claude.ai/oauth/authorize?code=1\x1b[0m)";
        assert_eq!(
            strip_ansi(ansi),
            "Open (https://claude.ai/oauth/authorize?code=1)"
        );
        assert_eq!(
            extract_https_url(ansi),
            Some("https://claude.ai/oauth/authorize?code=1".to_string())
        );
        assert_eq!(
            extract_https_url("<https://auth.openai.com/authorize?x=1>"),
            Some("https://auth.openai.com/authorize?x=1".to_string())
        );
        assert_eq!(
            extract_https_url("\"https://accounts.google.com/o/oauth2/auth?x=2\""),
            Some("https://accounts.google.com/o/oauth2/auth?x=2".to_string())
        );
        let osc8 = "Click \x1b]8;;https://github.com/login/device\x07here\x1b]8;;\x07";
        assert_eq!(
            extract_https_url(osc8),
            Some("https://github.com/login/device".to_string())
        );
    }

    #[test]
    fn test_auto_answer_for_prompts() {
        assert_eq!(
            auto_answer_for("\r\nOpening authentication page in your browser. Do you want to continue? [Y/n]: "),
            Some("y\r")
        );
        assert_eq!(auto_answer_for("\x1b[1mPress Enter to continue\x1b[0m"), Some("\r"));
        assert_eq!(auto_answer_for("Paste code here if prompted > "), None);
    }

    #[test]
    fn test_clock_error_hint() {
        assert!(clock_error_hint("npm error code CERT_NOT_YET_VALID").is_some());
        assert!(clock_error_hint("npm error code E404").is_none());
    }

    #[test]
    fn test_cancel_without_active_login() {
        assert!(!cancel_provider_login("nobody"));
        assert!(send_provider_login_input("nobody", "abc").is_err());
    }

    #[test]
    fn test_extract_device_code_with_ansi() {
        let line = "\x1b[1m! First copy your one-time code: \x1b[32mA1B2-C3D4\x1b[0m";
        assert_eq!(extract_device_code(line), Some("A1B2-C3D4".to_string()));
    }

    #[test]
    fn test_provider_login_args_and_codex_retry() {
        assert_eq!(claude_login_args(), &["auth", "login", "--claudeai"]);
        assert_eq!(codex_login_args(false), &["login"]);
        assert_eq!(codex_login_args(true), &["login", "--device-auth"]);
        assert!(!gemini_login_args().contains(&"--skip-trust"));
        assert!(should_retry_codex_device_auth("Error: EADDRINUSE 127.0.0.1:1455"));
        assert!(!should_retry_codex_device_auth("User cancelled"));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn test_atomic_dpapi_save_and_corrupt_backup() {
        let base = std::env::temp_dir().join(format!("orchestadex_dpapi_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        let dpapi_path = base.join("credentials.dpapi");
        let tmp_path = base.join("credentials.dpapi.tmp");
        let bak_path = base.join("credentials.dpapi.bak");
        let legacy_path = base.join("credentials.json");

        let mut map = serde_json::Map::new();
        map.insert("anthropic".to_string(), serde_json::Value::String("sk-test".to_string()));
        save_credentials_map_at(&dpapi_path, Some(&legacy_path), &map).unwrap();
        assert!(dpapi_path.is_file());
        assert!(!tmp_path.exists());

        let loaded = load_credentials_map_at(&dpapi_path, Some(&legacy_path));
        assert_eq!(loaded.get("anthropic").and_then(|v| v.as_str()), Some("sk-test"));

        // Si el archivo DPAPI se corrompe, load_credentials_map_at debe respaldarlo en .dpapi.bak
        fs::write(&dpapi_path, b"corrupted-dpapi-blob").unwrap();
        let recovered = load_credentials_map_at(&dpapi_path, None);
        assert!(recovered.is_empty());
        assert!(bak_path.is_file());

        let _ = fs::remove_dir_all(&base);
    }
}
