//! Node.js administrado por la app (~/.orchestadex/node).
//!
//! Se usa cuando el Node del sistema falta, es < 20 o no arranca (p. ej. error
//! `dyld: Symbol not found: __libcpp_verbose_abort` en macOS antiguos).

use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::process::Command;
use tokio::time::timeout;

/// Versiones mayores a probar, en orden. La 20 es la red de seguridad para
/// macOS antiguos donde Node 22 no enlaza (`__libcpp_verbose_abort`).
const CANDIDATE_MAJORS: [u32; 2] = [22, 20];

pub struct Asset {
    pub filename: String,
    pub sha256: String,
}

fn platform_suffix(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("macos", "aarch64") => Some("darwin-arm64.tar.gz"),
        ("macos", "x86_64") => Some("darwin-x64.tar.gz"),
        ("linux", "x86_64") => Some("linux-x64.tar.gz"),
        ("linux", "aarch64") => Some("linux-arm64.tar.gz"),
        ("windows", "x86_64") => Some("win-x64.zip"),
        ("windows", "aarch64") => Some("win-arm64.zip"),
        _ => None,
    }
}

/// Elige el archivo de Node correcto dentro de un `SHASUMS256.txt`.
pub fn pick_asset(shasums: &str, os: &str, arch: &str) -> Option<Asset> {
    let suffix = format!("-{}", platform_suffix(os, arch)?);
    shasums.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let sha = parts.next()?;
        let name = parts.next()?;
        (name.starts_with("node-v") && name.ends_with(&suffix)).then(|| Asset {
            filename: name.to_string(),
            sha256: sha.to_string(),
        })
    })
}

pub fn managed_node_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".orchestadex").join("node"))
}

fn node_exe() -> &'static str {
    if cfg!(target_os = "windows") {
        "node.exe"
    } else {
        "node"
    }
}

/// Directorio con el ejecutable `node` administrado, si ya está instalado.
pub fn managed_node_bin_dir() -> Option<PathBuf> {
    let root = managed_node_dir()?;
    let dir = if cfg!(target_os = "windows") { root } else { root.join("bin") };
    dir.join(node_exe()).is_file().then_some(dir)
}

async fn node_runs(bin_dir: &Path) -> bool {
    let fut = Command::new(bin_dir.join(node_exe())).arg("-v").output();
    matches!(timeout(Duration::from_secs(5), fut).await, Ok(Ok(o)) if o.status.success())
}

async fn download(url: &str) -> Result<Vec<u8>, String> {
    let resp = reqwest::get(url)
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Error descargando {url}: {e}"))?;
    resp.bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|e| format!("Error leyendo {url}: {e}"))
}

async fn install_major(major: u32) -> Result<(), String> {
    let root = managed_node_dir().ok_or("No se pudo resolver ~/.orchestadex/node")?;
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let base = format!("https://nodejs.org/dist/latest-v{major}.x");

    let sums = String::from_utf8(download(&format!("{base}/SHASUMS256.txt")).await?)
        .map_err(|e| format!("SHASUMS256.txt inválido: {e}"))?;
    let asset = pick_asset(&sums, os, arch)
        .ok_or_else(|| format!("Plataforma no soportada para Node administrado: {os}-{arch}"))?;

    let bytes = download(&format!("{base}/{}", asset.filename)).await?;
    let digest = format!("{:x}", Sha256::digest(&bytes));
    if !digest.eq_ignore_ascii_case(&asset.sha256) {
        return Err(format!("SHA256 no coincide para {}; descarga rechazada.", asset.filename));
    }

    let parent = root.parent().ok_or("Ruta inválida")?.to_path_buf();
    let staging = parent.join("node-staging");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)
        .map_err(|e| format!("No se pudo crear {}: {e}", staging.display()))?;
    let archive = staging.join(&asset.filename);
    std::fs::write(&archive, &bytes).map_err(|e| format!("No se pudo guardar el archivo: {e}"))?;

    let out = Command::new("tar")
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(&staging)
        .output()
        .await
        .map_err(|e| format!("No se pudo ejecutar tar: {e}"))?;
    if !out.status.success() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("tar falló: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }

    let extracted = std::fs::read_dir(&staging)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_dir())
        .ok_or("El archivo de Node no contenía un directorio")?;
    let _ = std::fs::remove_dir_all(&root);
    std::fs::rename(&extracted, &root).map_err(|e| format!("No se pudo instalar Node: {e}"))?;
    let _ = std::fs::remove_dir_all(&staging);
    Ok(())
}

/// Garantiza un Node utilizable en `~/.orchestadex/node` y devuelve su dir de binarios.
/// Reutiliza uno ya instalado si arranca; si no, prueba 22 y cae a 20.
pub async fn ensure_managed_node() -> Result<PathBuf, String> {
    if let Some(dir) = managed_node_bin_dir() {
        if node_runs(&dir).await {
            return Ok(dir);
        }
    }
    let mut last_err = String::from("sin intentos");
    for major in CANDIDATE_MAJORS {
        match install_major(major).await {
            Ok(()) => match managed_node_bin_dir() {
                Some(dir) if node_runs(&dir).await => return Ok(dir),
                _ => last_err = format!("Node {major} descargado pero no arranca en este sistema."),
            },
            Err(e) => last_err = e,
        }
    }
    Err(format!("No se pudo preparar Node.js administrado: {last_err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUMS: &str = "\
aaa111  node-v22.11.0-darwin-arm64.tar.gz
bbb222  node-v22.11.0-darwin-x64.tar.gz
ccc333  node-v22.11.0-linux-x64.tar.gz
ddd444  node-v22.11.0-win-x64.zip
eee555  node-v22.11.0-darwin-x64.tar.xz
";

    #[test]
    fn picks_macos_intel() {
        let a = pick_asset(SUMS, "macos", "x86_64").unwrap();
        assert_eq!(a.filename, "node-v22.11.0-darwin-x64.tar.gz");
        assert_eq!(a.sha256, "bbb222");
    }

    #[test]
    fn picks_macos_arm() {
        let a = pick_asset(SUMS, "macos", "aarch64").unwrap();
        assert_eq!(a.filename, "node-v22.11.0-darwin-arm64.tar.gz");
    }

    #[test]
    fn picks_windows_zip() {
        let a = pick_asset(SUMS, "windows", "x86_64").unwrap();
        assert_eq!(a.filename, "node-v22.11.0-win-x64.zip");
    }

    #[test]
    fn unsupported_platform_is_none() {
        assert!(pick_asset(SUMS, "freebsd", "x86_64").is_none());
        assert!(pick_asset(SUMS, "linux", "riscv64").is_none());
        assert!(pick_asset("", "macos", "x86_64").is_none());
    }
}
