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

pub async fn check_github_update() -> Result<UpdateCheckResult, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let releases_page = format!("https://github.com/{REPO_OWNER}/{REPO_NAME}/releases");
    let latest_api = format!("https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/releases/latest");
    let ua = format!("OrchestaDex/{current}");

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| format!("Error iniciando cliente HTTP: {e}"))?;

    let resp = client
        .get(&latest_api)
        .header("User-Agent", &ua)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("No se pudo consultar GitHub Releases: {e}"))?;

    if resp.status().as_u16() == 404 {
        let tags_api = format!("https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/tags");
        let tags_resp = client
            .get(&tags_api)
            .header("User-Agent", &ua)
            .send()
            .await
            .ok();
        if let Some(tr) = tags_resp {
            if tr.status().is_success() {
                if let Ok(tags) = tr.json::<Vec<serde_json::Value>>().await {
                    if let Some(tag_name) = tags
                        .first()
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

    if !resp.status().is_success() {
        return Err(format!("GitHub API respondió con estado {}", resp.status()));
    }

    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Respuesta inválida de GitHub: {e}"))?;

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
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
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
