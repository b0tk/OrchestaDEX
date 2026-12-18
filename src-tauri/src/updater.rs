use serde::Serialize;
use std::time::Duration;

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

pub fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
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

fn asset_matches_arch(name_lower: &str, arch: &str) -> bool {
    match arch {
        "aarch64" => name_lower.contains("aarch64") || name_lower.contains("arm64"),
        "x86_64" => {
            name_lower.contains("x64") || name_lower.contains("x86_64") || name_lower.contains("amd64")
        }
        _ => false,
    }
}

pub fn pick_platform_asset_url_for(
    assets: &[serde_json::Value],
    os: &str,
    arch: &str,
) -> Option<String> {
    let preferred_exts: &[&str] = match os {
        "macos" => &[".dmg"],
        "windows" => &["-setup.exe", ".exe", ".msi"],
        "linux" => &[".appimage", ".deb"],
        _ => &[".dmg", ".exe", ".appimage"],
    };

    let entries: Vec<(String, String)> = assets
        .iter()
        .filter_map(|a| {
            let name = a.get("name")?.as_str()?.to_ascii_lowercase();
            let url = a.get("browser_download_url")?.as_str()?.to_string();
            (!url.is_empty()).then_some((name, url))
        })
        .collect();

    for ext in preferred_exts {
        // Primero el instalador de la misma arquitectura, luego cualquiera.
        if let Some((_, url)) = entries
            .iter()
            .find(|(n, _)| n.ends_with(ext) && asset_matches_arch(n, arch))
        {
            return Some(url.clone());
        }
        if let Some((_, url)) = entries.iter().find(|(n, _)| n.ends_with(ext)) {
            return Some(url.clone());
        }
    }
    None
}

pub fn pick_platform_asset_url(assets: &[serde_json::Value], os: &str) -> Option<String> {
    pick_platform_asset_url_for(assets, os, std::env::consts::ARCH)
}

/// GET JSON con reqwest y, si falla (TLS/proxy en macOS antiguos), con el `curl`
/// del sistema, que usa el almacén de certificados del SO.
async fn http_get_json(url: &str, ua: &str) -> Result<(u16, serde_json::Value), String> {
    let mut first_err = String::new();
    match reqwest::Client::builder().timeout(Duration::from_secs(8)).build() {
        Ok(client) => {
            match client
                .get(url)
                .header("User-Agent", ua)
                .header("Accept", "application/vnd.github+json")
                .send()
                .await
            {
                Ok(resp) => {
                    let status = resp.status().as_u16();
                    match resp.json::<serde_json::Value>().await {
                        Ok(v) => return Ok((status, v)),
                        Err(e) => first_err = format!("respuesta inválida: {e}"),
                    }
                }
                Err(e) => first_err = e.to_string(),
            }
        }
        Err(e) => first_err = e.to_string(),
    }

    #[cfg(unix)]
    {
        let out = tokio::process::Command::new("curl")
            .args([
                "-sL",
                "-m",
                "10",
                "-A",
                ua,
                "-H",
                "Accept: application/vnd.github+json",
                "-w",
                "\n%{http_code}",
                url,
            ])
            .output()
            .await;
        if let Ok(o) = out {
            if o.status.success() {
                let text = String::from_utf8_lossy(&o.stdout).to_string();
                if let Some((body, code)) = text.rsplit_once('\n') {
                    if let (Ok(status), Ok(v)) = (
                        code.trim().parse::<u16>(),
                        serde_json::from_str::<serde_json::Value>(body),
                    ) {
                        return Ok((status, v));
                    }
                }
            }
        }
    }

    Err(format!("No se pudo consultar GitHub: {first_err}"))
}

pub async fn check_github_update() -> Result<UpdateCheckResult, String> {
    let current = app_version();
    let releases_page = format!("https://github.com/{REPO_OWNER}/{REPO_NAME}/releases");
    let latest_api = format!("https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/releases/latest");
    let ua = format!("OrchestaDex/{current}");

    let (status, json) = http_get_json(&latest_api, &ua).await?;

    if status == 404 {
        let tags_api = format!("https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/tags");
        if let Ok((200, tags)) = http_get_json(&tags_api, &ua).await {
            if let Some(tag_name) = tags
                .as_array()
                .and_then(|a| a.first())
                .and_then(|t| t.get("name"))
                .and_then(|v| v.as_str())
            {
                let latest_clean = tag_name.trim_start_matches(['v', 'V']).to_string();
                let update_available = is_newer_version(&current, &latest_clean);
                return Ok(UpdateCheckResult {
                    current_version: current.clone(),
                    latest_version: latest_clean.clone(),
                    update_available,
                    release_url: releases_page,
                    download_url: None,
                    release_notes: String::new(),
                    published_at: String::new(),
                    status_message: if update_available {
                        format!("Nueva versión v{latest_clean} disponible en GitHub.")
                    } else {
                        format!("Estás usando la última versión (v{current}).")
                    },
                });
            }
        }
        return Ok(UpdateCheckResult {
            current_version: current.clone(),
            latest_version: current.clone(),
            update_available: false,
            release_url: releases_page,
            download_url: None,
            release_notes: String::new(),
            published_at: String::new(),
            status_message: format!("Versión local v{current} al día (sin releases publicados aún)."),
        });
    }

    if !(200..300).contains(&status) {
        let detail = json
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("sin detalle");
        return Err(format!("GitHub API respondió {status}: {detail}"));
    }

    let tag_name = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or(&current);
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
    let download_url = pick_platform_asset_url(&assets, std::env::consts::OS);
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
            format!("Nueva versión v{latest_clean} disponible para descargar.")
        } else {
            format!("OrchestaDex v{current} está actualizado.")
        },
    })
}

pub fn open_external_url(url: &str) -> Result<(), String> {
    let clean = url.trim();
    let allowed = clean.starts_with("https://github.com/b0tk/OrchestaDEX")
        || clean.starts_with("https://objects.githubusercontent.com/")
        || clean.starts_with("https://nodejs.org/");
    if !allowed {
        return Err("URL externa no permitida.".to_string());
    }
    open::that(clean).map_err(|e| format!("No se pudo abrir la URL: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_semver_and_compare() {
        assert_eq!(parse_semver("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_semver("0.2.1-beta.1"), Some((0, 2, 1)));
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.2.0", "0.2.1"));
        assert!(is_newer_version("0.2.9", "0.2.10"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
    }

    #[test]
    fn test_app_version_matches_cargo() {
        assert!(parse_semver(&app_version()).is_some());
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

    #[test]
    fn test_pick_macos_asset_by_arch() {
        let assets = vec![
            serde_json::json!({ "name": "OrchestaDex_0.2.3_aarch64.dmg", "browser_download_url": "https://github.com/b0tk/OrchestaDEX/releases/download/v0.2.3/OrchestaDex_0.2.3_aarch64.dmg" }),
            serde_json::json!({ "name": "OrchestaDex_0.2.3_x64.dmg", "browser_download_url": "https://github.com/b0tk/OrchestaDEX/releases/download/v0.2.3/OrchestaDex_0.2.3_x64.dmg" }),
        ];
        assert!(pick_platform_asset_url_for(&assets, "macos", "aarch64").unwrap().contains("aarch64"));
        assert!(pick_platform_asset_url_for(&assets, "macos", "x86_64").unwrap().contains("x64"));
    }
}
