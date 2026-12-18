use futures_util::StreamExt;
use serde::Serialize;
#[cfg(target_os = "macos")]
use std::path::PathBuf;
use std::path::Path;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

const REPO_OWNER: &str = "b0tk";
const REPO_NAME: &str = "OrchestaDEX";

#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub download_url: Option<String>,
    pub release_notes: String,
    pub published_at: String,
    pub status_message: String,
}

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let main = clean.split('-').next()?.trim();
    let mut parts = main.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(local: &str, remote: &str) -> bool {
    match (parse_semver(local), parse_semver(remote)) {
        (Some(l), Some(r)) => r > l,
        _ => false,
    }
}

fn arch_tokens(arch: &str) -> (&'static [&'static str], &'static [&'static str]) {
    // (preferidos, a evitar) según la arquitectura de esta máquina.
    match arch {
        "aarch64" => (&["aarch64", "arm64", "universal"], &["x64", "x86_64", "amd64"]),
        _ => (&["x64", "x86_64", "amd64", "universal"], &["aarch64", "arm64"]),
    }
}

/// Como `pick_platform_asset_url`, pero eligiendo el instalador de la arquitectura correcta
/// (p. ej. el .dmg x64 en un Mac Intel y el aarch64 en Apple Silicon).
pub fn pick_platform_asset_url_for_arch(
    assets: &[serde_json::Value],
    os: &str,
    arch: &str,
) -> Option<String> {
    let (prefer, avoid) = arch_tokens(arch);
    let name_of = |a: &serde_json::Value| {
        a.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_ascii_lowercase()
    };
    let matching: Vec<serde_json::Value> = assets
        .iter()
        .filter(|a| prefer.iter().any(|t| name_of(a).contains(t)))
        .cloned()
        .collect();
    if let Some(url) = pick_platform_asset_url(&matching, os) {
        return Some(url);
    }
    let neutral: Vec<serde_json::Value> = assets
        .iter()
        .filter(|a| !avoid.iter().any(|t| name_of(a).contains(t)))
        .cloned()
        .collect();
    pick_platform_asset_url(&neutral, os)
}

pub fn pick_platform_asset_url(assets: &[serde_json::Value], os: &str) -> Option<String> {
    let preferred_exts: &[&str] = match os {
        "macos" => &[".dmg", ".app.tar.gz"],
        "windows" => &[".exe", ".msi"],
        "linux" => &[".AppImage", ".deb"],
        _ => &[".dmg", ".exe", ".AppImage"],
    };

    for ext in preferred_exts {
        let lower_ext = ext.to_ascii_lowercase();
        for asset in assets {
            let name = asset
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if name.ends_with(&lower_ext) {
                if let Some(url) = asset
                    .get("browser_download_url")
                    .and_then(|v| v.as_str())
                    .filter(|u| !u.is_empty())
                {
                    return Some(url.to_string());
                }
            }
        }
    }
    None
}

fn http_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(format!("OrchestaDex/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("Error iniciando cliente HTTP: {e}"))
}

/// Elige el release publicado más nuevo (ignora borradores y pre-releases).
pub fn pick_newest_release(releases: &[serde_json::Value]) -> Option<&serde_json::Value> {
    releases
        .iter()
        .filter(|r| !r.get("draft").and_then(|v| v.as_bool()).unwrap_or(false))
        .filter(|r| !r.get("prerelease").and_then(|v| v.as_bool()).unwrap_or(false))
        .filter_map(|r| {
            let tag = r.get("tag_name")?.as_str()?;
            Some((parse_semver(tag)?, r))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, r)| r)
}

pub async fn check_github_update() -> Result<UpdateCheckResult, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let releases_page = format!("https://github.com/{REPO_OWNER}/{REPO_NAME}/releases");
    let api = format!("https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/releases?per_page=20");
    let client = http_client(10)?;

    let resp = client
        .get(&api)
        .header("Accept", "application/vnd.github+json")
        .header("Cache-Control", "no-cache")
        .send()
        .await
        .map_err(|e| format!("No se pudo conectar con GitHub: {e}"))?;

    let status = resp.status();
    if status.as_u16() == 403 || status.as_u16() == 429 {
        return Err("GitHub limitó las consultas (rate limit). Intenta en unos minutos.".to_string());
    }
    if !status.is_success() {
        return Err(format!("GitHub respondió con estado {status}"));
    }

    let releases: Vec<serde_json::Value> = resp
        .json()
        .await
        .map_err(|e| format!("Respuesta inválida de GitHub: {e}"))?;

    let Some(json) = pick_newest_release(&releases) else {
        return Ok(UpdateCheckResult {
            current_version: current.clone(),
            latest_version: current.clone(),
            update_available: false,
            release_url: releases_page,
            download_url: None,
            release_notes: String::new(),
            published_at: String::new(),
            status_message: format!("v{current} · no hay releases publicados."),
        });
    };

    let tag_name = json.get("tag_name").and_then(|v| v.as_str()).unwrap_or(&current);
    let latest_clean = tag_name.trim_start_matches(['v', 'V']).to_string();
    let update_available = is_newer_version(&current, &latest_clean);
    let release_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or(releases_page);
    let assets = json
        .get("assets")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let download_url =
        pick_platform_asset_url_for_arch(&assets, std::env::consts::OS, std::env::consts::ARCH);
    let release_notes = json
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .chars()
        .take(1200)
        .collect::<String>();
    let published_at = json
        .get("published_at")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    Ok(UpdateCheckResult {
        current_version: current.clone(),
        latest_version: latest_clean.clone(),
        update_available,
        release_url,
        download_url,
        release_notes,
        published_at,
        status_message: if update_available {
            format!("Nueva versión v{latest_clean} disponible.")
        } else {
            format!("Estás al día (v{current}).")
        },
    })
}

#[derive(Debug, Clone, Serialize)]
struct UpdateProgress {
    stage: String,
    percent: u8,
}

fn emit_progress(app: &AppHandle, stage: &str, percent: u8) {
    let _ = app.emit(
        "update://progress",
        UpdateProgress {
            stage: stage.to_string(),
            percent,
        },
    );
}

fn is_release_asset_url(url: &str) -> bool {
    url.starts_with(&format!(
        "https://github.com/{REPO_OWNER}/{REPO_NAME}/releases/download/"
    ))
}

async fn download_to(app: &AppHandle, url: &str, dest: &Path) -> Result<(), String> {
    let client = http_client(900)?;
    let resp = client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("No se pudo descargar la actualización: {e}"))?;
    let total = resp.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| format!("No se pudo crear {}: {e}", dest.display()))?;
    let mut stream = resp.bytes_stream();
    let mut done: u64 = 0;
    let mut last_pct = 0u8;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Descarga interrumpida: {e}"))?;
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Error escribiendo la descarga: {e}"))?;
        done += chunk.len() as u64;
        if total > 0 {
            let pct = ((done * 100) / total).min(100) as u8;
            if pct != last_pct {
                last_pct = pct;
                emit_progress(app, "Descargando", pct);
            }
        }
    }
    file.flush().await.map_err(|e| e.to_string())?;
    Ok(())
}

/// Descarga el instalador del release y lo aplica sin reinstalar a mano.
/// macOS: reemplaza el .app actual desde el DMG y reinicia.
/// Windows: ejecuta el instalador NSIS y cierra la app.
/// Linux: reemplaza el AppImage actual y reinicia (para .deb abre la descarga).
pub async fn install_update(app: AppHandle, url: String) -> Result<String, String> {
    if !is_release_asset_url(&url) {
        return Err("URL de actualización no permitida.".to_string());
    }
    let file_name = url.rsplit('/').next().unwrap_or("orchestadex-update").to_string();
    let work = std::env::temp_dir().join(format!("orchestadex-update-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&work).map_err(|e| format!("No se pudo crear carpeta temporal: {e}"))?;
    let pkg = work.join(&file_name);

    emit_progress(&app, "Descargando", 0);
    download_to(&app, &url, &pkg).await?;
    emit_progress(&app, "Instalando", 100);

    #[cfg(target_os = "macos")]
    {
        return install_macos(&app, &pkg, &work).await;
    }
    #[cfg(target_os = "windows")]
    {
        let _ = &work;
        let is_msi = pkg
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("msi"))
            .unwrap_or(false);
        let mut cmd = if is_msi {
            let mut c = std::process::Command::new("msiexec.exe");
            c.arg("/i").arg(&pkg);
            c
        } else {
            std::process::Command::new(&pkg)
        };
        cmd.spawn()
            .map_err(|e| format!("No se pudo abrir el instalador: {e}"))?;
        let handle = app.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(800)).await;
            handle.exit(0);
        });
        return Ok("Instalador abierto. OrchestaDex se cerrará para actualizarse.".to_string());
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        return install_linux(&app, &pkg, &url);
    }
    #[allow(unreachable_code)]
    Err("Plataforma no soportada para actualización automática.".to_string())
}

#[cfg(target_os = "macos")]
fn current_app_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
        .map(|p| p.to_path_buf())
}

#[cfg(target_os = "macos")]
async fn install_macos(app: &AppHandle, dmg: &Path, work: &Path) -> Result<String, String> {
    use tokio::process::Command;

    let target = current_app_bundle()
        .ok_or("No se encontró el .app en ejecución.")?;
    let target_str = target.to_string_lossy().to_string();
    if target_str.contains("AppTranslocation") || target_str.starts_with("/Volumes/") {
        let _ = open::that(dmg);
        return Err(
            "Mueve OrchestaDex a Aplicaciones para actualizar automáticamente. Abrí el DMG nuevo."
                .to_string(),
        );
    }

    let mount = work.join("mnt");
    std::fs::create_dir_all(&mount).map_err(|e| e.to_string())?;
    let out = Command::new("hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"])
        .arg(&mount)
        .arg(dmg)
        .output()
        .await
        .map_err(|e| format!("No se pudo montar el DMG: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "hdiutil attach falló: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }

    let result = async {
        let new_app = std::fs::read_dir(&mount)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
            .ok_or("El DMG no contiene un .app")?;
        let parent = target.parent().ok_or("Ruta de app inválida")?;
        let staged = parent.join(".OrchestaDex-update.app");
        let backup = parent.join(".OrchestaDex-old.app");
        let _ = std::fs::remove_dir_all(&staged);
        let _ = std::fs::remove_dir_all(&backup);

        let copy = Command::new("ditto")
            .arg(&new_app)
            .arg(&staged)
            .output()
            .await
            .map_err(|e| format!("No se pudo copiar la app: {e}"))?;
        if !copy.status.success() {
            return Err(format!(
                "No se pudo copiar la nueva versión ({}). ¿Tienes permisos de escritura en {}?",
                String::from_utf8_lossy(&copy.stderr).trim(),
                parent.display()
            ));
        }
        let _ = Command::new("xattr")
            .args(["-dr", "com.apple.quarantine"])
            .arg(&staged)
            .output()
            .await;

        std::fs::rename(&target, &backup).map_err(|e| format!("No se pudo reemplazar la app: {e}"))?;
        if let Err(e) = std::fs::rename(&staged, &target) {
            let _ = std::fs::rename(&backup, &target);
            return Err(format!("No se pudo instalar la nueva versión: {e}"));
        }
        let _ = std::fs::remove_dir_all(&backup);
        Ok::<(), String>(())
    }
    .await;

    let _ = Command::new("hdiutil")
        .args(["detach", "-quiet", "-force"])
        .arg(&mount)
        .output()
        .await;
    result?;

    relaunch(app, &format!("sleep 1; open -n \"{}\"", target_str.replace('"', "\\\"")));
    Ok("Actualización instalada. Reiniciando OrchestaDex…".to_string())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn install_linux(app: &AppHandle, pkg: &Path, url: &str) -> Result<String, String> {
    use std::os::unix::fs::PermissionsExt;
    let appimage = std::env::var("APPIMAGE").ok().filter(|p| !p.is_empty());
    let is_appimage = pkg
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("appimage"));
    match appimage {
        Some(current) if is_appimage => {
            let staged = format!("{current}.new");
            std::fs::copy(pkg, &staged).map_err(|e| format!("No se pudo copiar el AppImage: {e}"))?;
            std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
            std::fs::rename(&staged, &current)
                .map_err(|e| format!("No se pudo reemplazar el AppImage: {e}"))?;
            relaunch(app, &format!("sleep 1; \"{}\" >/dev/null 2>&1 &", current.replace('"', "\\\"")));
            Ok("Actualización instalada. Reiniciando OrchestaDex…".to_string())
        }
        _ => {
            open_external_url(url)?;
            Ok("Descarga abierta en el navegador; instala el paquete para actualizar.".to_string())
        }
    }
}

#[cfg(unix)]
fn relaunch(app: &AppHandle, shell_cmd: &str) {
    let _ = std::process::Command::new("/bin/sh").arg("-c").arg(shell_cmd).spawn();
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        handle.exit(0);
    });
}

pub fn is_allowed_external_url(url: &str) -> bool {
    let clean = url.trim();
    clean.starts_with("https://github.com/b0tk/OrchestaDEX")
        || clean.starts_with("https://objects.githubusercontent.com/")
        || clean.starts_with("https://release-assets.githubusercontent.com/")
        || clean.starts_with("https://nodejs.org/")
        // Conectores (0.4.2): tareas de Manus y su documentación.
        || clean.starts_with("https://manus.im/app/")
        || clean.starts_with("https://open.manus.ai/docs/")
}

pub fn open_external_url(url: &str) -> Result<(), String> {
    let clean = url.trim();
    if !is_allowed_external_url(clean) {
        return Err("URL externa no permitida.".to_string());
    }
    open::that(clean).map_err(|e| format!("No se pudo abrir la URL: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_urls_allowlist() {
        assert!(is_allowed_external_url("https://github.com/b0tk/OrchestaDEX/releases/tag/v0.4.2"));
        assert!(is_allowed_external_url("https://manus.im/app/abc123"));
        assert!(is_allowed_external_url("https://open.manus.ai/docs/v2"));
        // Prefijos engañosos y esquemas no permitidos.
        assert!(!is_allowed_external_url("https://manus.im.evil.example/app/x"));
        assert!(!is_allowed_external_url("https://manus.im/login"));
        assert!(!is_allowed_external_url("http://manus.im/app/abc"));
        assert!(!is_allowed_external_url("https://open.manus.ai.evil.example/docs/"));
        assert!(!is_allowed_external_url("file:///etc/passwd"));
    }

    #[test]
    fn test_parse_semver_and_compare() {
        assert_eq!(parse_semver("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_semver("0.2.1-beta.1"), Some((0, 2, 1)));
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.2.0", "0.2.1"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
    }

    #[test]
    fn test_pick_newest_release_skips_drafts_and_prereleases() {
        let releases = vec![
            serde_json::json!({ "tag_name": "v0.2.0", "draft": false, "prerelease": false }),
            serde_json::json!({ "tag_name": "v0.4.0", "draft": true, "prerelease": false }),
            serde_json::json!({ "tag_name": "v0.3.1-beta", "draft": false, "prerelease": true }),
            serde_json::json!({ "tag_name": "v0.3.0", "draft": false, "prerelease": false }),
            serde_json::json!({ "tag_name": "v0.2.1", "draft": false, "prerelease": false }),
        ];
        let best = pick_newest_release(&releases).unwrap();
        assert_eq!(best["tag_name"], "v0.3.0");
        assert!(pick_newest_release(&[]).is_none());
    }

    #[test]
    fn test_release_asset_url_allowlist() {
        assert!(is_release_asset_url("https://github.com/b0tk/OrchestaDEX/releases/download/v0.3.0/x.dmg"));
        assert!(!is_release_asset_url("https://evil.example/x.dmg"));
        assert!(!is_release_asset_url("https://github.com/other/repo/releases/download/v1/x.dmg"));
    }

    #[test]
    fn test_pick_asset_by_arch() {
        let mk = |n: &str| serde_json::json!({ "name": n, "browser_download_url": format!("https://github.com/b0tk/OrchestaDEX/releases/download/v0.3.1/{n}") });
        let assets = vec![
            mk("OrchestaDex_0.3.1_aarch64.dmg"),
            mk("OrchestaDex_0.3.1_x64.dmg"),
            mk("OrchestaDex_0.3.1_x64-setup.exe"),
        ];
        assert!(pick_platform_asset_url_for_arch(&assets, "macos", "x86_64").unwrap().ends_with("_x64.dmg"));
        assert!(pick_platform_asset_url_for_arch(&assets, "macos", "aarch64").unwrap().ends_with("_aarch64.dmg"));
        let only_arm = vec![mk("OrchestaDex_0.3.1_aarch64.dmg")];
        assert!(pick_platform_asset_url_for_arch(&only_arm, "macos", "x86_64").is_none());
        // Windows x64 en ARM: sin instalador arm, no hay coincidencia segura.
        assert!(pick_platform_asset_url_for_arch(&assets, "windows", "x86_64").unwrap().ends_with(".exe"));
    }

    #[test]
    fn test_pick_platform_asset_url() {
        let assets = vec![
            serde_json::json!({ "name": "OrchestaDex_0.2.0_x64.dmg", "browser_download_url": "https://github.com/b0tk/OrchestaDEX/releases/download/v0.2.0/OrchestaDex_0.2.0_x64.dmg" }),
            serde_json::json!({ "name": "OrchestaDex_0.2.0_x64-setup.exe", "browser_download_url": "https://github.com/b0tk/OrchestaDEX/releases/download/v0.2.0/OrchestaDex_0.2.0_x64-setup.exe" }),
            serde_json::json!({ "name": "orchestadex_0.2.0_amd64.AppImage", "browser_download_url": "https://github.com/b0tk/OrchestaDEX/releases/download/v0.2.0/orchestadex_0.2.0_amd64.AppImage" }),
        ];
        assert!(pick_platform_asset_url(&assets, "macos").unwrap().ends_with(".dmg"));
        assert!(pick_platform_asset_url(&assets, "windows").unwrap().ends_with(".exe"));
        assert!(pick_platform_asset_url(&assets, "linux").unwrap().ends_with(".AppImage"));
    }
}
