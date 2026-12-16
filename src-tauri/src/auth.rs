use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::time::timeout;

use crate::discovery::{enriched_path, tools_dir, which_cli};
use crate::logs::emit_log;

const KEYCHAIN_SERVICE: &str = "cl.novuvitae.orchestadex";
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

#[cfg(not(target_os = "macos"))]
fn credentials_file_path() -> Option<PathBuf> {
    crate::workspace::app_data_dir().map(|d| d.join("credentials.json"))
}

#[cfg(not(target_os = "macos"))]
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

#[cfg(not(target_os = "macos"))]
fn save_credentials_map(map: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
    let path = credentials_file_path()
        .ok_or_else(|| "No se pudo resolver ~/.orchestadex/credentials.json".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(&serde_json::Value::Object(map.clone()))
        .map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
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

pub async fn ensure_npm_cli(app: &AppHandle, bin: &str, pkg: &str) -> Result<String, String> {
    if let Some(existing) = which_cli(bin) {
        return Ok(existing);
    }

    let npm_bin = which_cli("npm").ok_or_else(|| {
        format!(
            "No se encontró `npm` para instalar `{pkg}`. Instala Node.js (nodejs.org) o instala `{pkg}` manualmente."
        )
    })?;

    let dir = tools_dir().ok_or_else(|| "No se pudo resolver ~/.orchestadex/tools".to_string())?;
    fs::create_dir_all(&dir).map_err(|e| format!("Error creando ~/.orchestadex/tools: {e}"))?;

    emit_log(
        app,
        "info",
        "auth",
        format!("Instalando {pkg} para inicio de sesión por navegador..."),
    );

    let out = tokio::process::Command::new(&npm_bin)
        .args([
            "install",
            "--prefix",
            &dir.to_string_lossy(),
            "--no-audit",
            "--no-fund",
            pkg,
        ])
        .env("PATH", enriched_path())
        .output()
        .await
        .map_err(|e| format!("Error ejecutando npm install para {pkg}: {e}"))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("No se pudo instalar {pkg}: {stderr}"));
    }

    let installed_bin = dir.join("node_modules").join(".bin").join(bin);
    if installed_bin.is_file() {
        return Ok(installed_bin.to_string_lossy().to_string());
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

    let fut = tokio::process::Command::new(&bin)
        .args(["auth", "status"])
        .env("PATH", enriched_path())
        .env_remove("CLAUDECODE")
        .output();

    let Ok(Ok(out)) = timeout(Duration::from_secs(4), fut).await else {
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
        let fut = tokio::process::Command::new(&bin)
            .args(["login", "status"])
            .env("PATH", enriched_path())
            .output();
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
    let out = Command::new(gh)
        .args(["auth", "token"])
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
        let fut = tokio::process::Command::new(gh)
            .args(["auth", "token"])
            .env("PATH", enriched_path())
            .output();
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
        let _ = Command::new(gh)
            .args(["auth", "logout", "-h", "github.com"])
            .env("PATH", enriched_path())
            .output();
    }
}

pub async fn get_auth_status() -> AuthStatus {
    let (claude, chatgpt, github) =
        tokio::join!(detect_claude_session(), detect_chatgpt_session(), github_session());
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

fn extract_device_code(line: &str) -> Option<String> {
    for token in line.split_whitespace() {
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
    for token in line.split_whitespace() {
        if token.starts_with("https://") {
            return Some(token.trim_end_matches(&['.', ',', ')', ']'][..]).to_string());
        }
    }
    None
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

pub async fn provider_browser_login(
    app: AppHandle,
    provider: &str,
) -> Result<BrowserLoginResult, String> {
    match provider {
        "claude" => {
            let bin = ensure_npm_cli(&app, "claude", "@anthropic-ai/claude-code").await?;
            emit_log(&app, "info", "auth", "Abriendo navegador para iniciar sesión en Claude...");
            let mut cmd = tokio::process::Command::new(&bin);
            cmd.args(["auth", "login", "--claudeai"])
                .env("PATH", enriched_path())
                .env_remove("CLAUDECODE");

            let (ok, out_text, err_text) = run_streaming_login(&app, "claude", cmd, 180).await?;
            if !ok {
                let detail = [err_text.trim(), out_text.trim()]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                return Err(if detail.is_empty() {
                    "No se pudo completar el inicio de sesión en Claude.".to_string()
                } else {
                    detail
                });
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
            let bin = ensure_npm_cli(&app, "codex", "@openai/codex").await?;
            emit_log(&app, "info", "auth", "Abriendo navegador para iniciar sesión en ChatGPT...");
            let mut cmd = tokio::process::Command::new(&bin);
            cmd.args(["login"]).env("PATH", enriched_path());

            let (ok, out_text, err_text) = run_streaming_login(&app, "chatgpt", cmd, 180).await?;
            if !ok {
                let detail = [err_text.trim(), out_text.trim()]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                return Err(if detail.is_empty() {
                    "No se pudo completar el inicio de sesión en ChatGPT.".to_string()
                } else {
                    detail
                });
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
            let bin = ensure_npm_cli(&app, "gemini", "@google/gemini-cli").await?;
            ensure_gemini_oauth_settings()?;
            emit_log(&app, "info", "auth", "Iniciando sesión con Google en el navegador para Gemini...");

            let mut cmd = tokio::process::Command::new(&bin);
            cmd.args(["--skip-trust", "-p", "Respond with OK"])
                .env("PATH", enriched_path());

            let (ok, out_text, err_text) = run_streaming_login(&app, "gemini", cmd, 180).await?;
            let sess = detect_gemini_session();
            if !ok && !sess.connected {
                let detail = [err_text.trim(), out_text.trim()]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                return Err(if detail.is_empty() {
                    "No se pudo completar el inicio de sesión con Google.".to_string()
                } else {
                    detail
                });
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
            let gh = if let Some(existing) = which_cli("gh") {
                existing
            } else if let Some(brew) = which_cli("brew") {
                emit_log(&app, "info", "auth", "Instalando GitHub CLI (gh) con Homebrew...");
                let out = tokio::process::Command::new(&brew)
                    .args(["install", "gh"])
                    .env("PATH", enriched_path())
                    .output()
                    .await
                    .map_err(|e| format!("Error ejecutando brew install gh: {e}"))?;
                if !out.status.success() {
                    return Err("No se pudo instalar GitHub CLI (`gh`) con Homebrew.".to_string());
                }
                which_cli("gh").ok_or_else(|| "No se encontró `gh` tras instalarlo.".to_string())?
            } else {
                return Err(
                    "No se encontró GitHub CLI (`gh`) ni Homebrew. Instala GitHub CLI (cli.github.com) o pega un GitHub PAT en 'Opcional · API Keys / Tokens'."
                        .to_string(),
                );
            };

            emit_log(&app, "info", "auth", "Abriendo navegador para iniciar sesión en GitHub...");
            let mut child = tokio::process::Command::new(&gh)
                .args([
                    "auth",
                    "login",
                    "--hostname",
                    "github.com",
                    "--git-protocol",
                    "https",
                    "--web",
                    "-s",
                    "read:user,repo",
                ])
                .env("PATH", enriched_path())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| format!("Error iniciando gh auth login: {e}"))?;

            let stdin_shared = Arc::new(tokio::sync::Mutex::new(child.stdin.take()));
            let sent_code = Arc::new(AtomicBool::new(false));
            let stderr = child.stderr.take();
            let stdout = child.stdout.take();

            let app_ev = app.clone();
            let sent_err = Arc::clone(&sent_code);
            let stdin_err = Arc::clone(&stdin_shared);
            let stderr_task = tokio::spawn(async move {
                let mut collected = String::new();
                if let Some(se) = stderr {
                    let mut lines = BufReader::new(se).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        collected.push_str(&line);
                        collected.push('\n');
                        if !sent_err.load(Ordering::SeqCst) {
                            if let Some(code) = extract_device_code(&line) {
                                if !sent_err.swap(true, Ordering::SeqCst) {
                                    let _ = app_ev.emit(
                                        "auth://device-code",
                                        DeviceCodeEvent {
                                            provider: "github".to_string(),
                                            user_code: code,
                                            verification_uri: "https://github.com/login/device"
                                                .to_string(),
                                        },
                                    );
                                    let _ = open::that("https://github.com/login/device");
                                    let mut guard = stdin_err.lock().await;
                                    if let Some(ref mut si) = *guard {
                                        let _ = si.write_all(b"\n").await;
                                        let _ = si.flush().await;
                                    }
                                }
                            }
                        }
                        if line.to_lowercase().contains("press enter") {
                            let mut guard = stdin_err.lock().await;
                            if let Some(ref mut si) = *guard {
                                let _ = si.write_all(b"\n").await;
                                let _ = si.flush().await;
                            }
                        }
                    }
                }
                collected
            });

            let app_ev2 = app.clone();
            let sent_out = Arc::clone(&sent_code);
            let stdin_out = Arc::clone(&stdin_shared);
            let stdout_task = tokio::spawn(async move {
                let mut collected = String::new();
                if let Some(so) = stdout {
                    let mut lines = BufReader::new(so).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        collected.push_str(&line);
                        collected.push('\n');
                        if !sent_out.load(Ordering::SeqCst) {
                            if let Some(code) = extract_device_code(&line) {
                                if !sent_out.swap(true, Ordering::SeqCst) {
                                    let _ = app_ev2.emit(
                                        "auth://device-code",
                                        DeviceCodeEvent {
                                            provider: "github".to_string(),
                                            user_code: code,
                                            verification_uri: "https://github.com/login/device"
                                                .to_string(),
                                        },
                                    );
                                    let _ = open::that("https://github.com/login/device");
                                    let mut guard = stdin_out.lock().await;
                                    if let Some(ref mut si) = *guard {
                                        let _ = si.write_all(b"\n").await;
                                        let _ = si.flush().await;
                                    }
                                }
                            }
                        }
                        if line.to_lowercase().contains("press enter") {
                            let mut guard = stdin_out.lock().await;
                            if let Some(ref mut si) = *guard {
                                let _ = si.write_all(b"\n").await;
                                let _ = si.flush().await;
                            }
                        }
                    }
                }
                collected
            });

            let status = match timeout(Duration::from_secs(180), child.wait()).await {
                Ok(res) => res.map_err(|e| e.to_string())?,
                Err(_) => {
                    let _ = child.kill().await;
                    return Err("Tiempo de espera agotado al iniciar sesión en GitHub.".to_string());
                }
            };
            let err_text = stderr_task.await.unwrap_or_default();
            let out_text = stdout_task.await.unwrap_or_default();

            if !status.success() {
                let detail = [err_text.trim(), out_text.trim()]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                return Err(if detail.is_empty() {
                    "No se pudo completar el inicio de sesión en GitHub.".to_string()
                } else {
                    detail
                });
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
                let _ = Command::new(bin)
                    .args(["auth", "logout"])
                    .env("PATH", enriched_path())
                    .env_remove("CLAUDECODE")
                    .output();
            }
        }
        "chatgpt" => {
            if let Some(bin) = which_cli("codex") {
                let _ = Command::new(bin)
                    .args(["logout"])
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
}
