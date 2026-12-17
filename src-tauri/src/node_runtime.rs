//! Node.js administrado por la app (~/.orchestadex/node).
//!
//! Se usa cuando el Node del sistema falta, es < 20 o no arranca (p. ej. error
//! `dyld: Symbol not found: __libcpp_verbose_abort` en macOS antiguos).

use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};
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

/// Cadena completa de causas de un error (`a: b: c`).
pub fn format_error_chain(e: &dyn std::error::Error) -> String {
    let mut out = e.to_string();
    let mut cur = e.source();
    while let Some(inner) = cur {
        let msg = inner.to_string();
        if !out.ends_with(&msg) {
            out.push_str(": ");
            out.push_str(&msg);
        }
        cur = inner.source();
    }
    out
}

/// Bases de descarga para una versión mayor, en orden de preferencia.
pub fn candidate_bases(major: u32) -> Vec<String> {
    vec![
        format!("https://nodejs.org/dist/latest-v{major}.x"),
        format!("https://npmmirror.com/mirrors/node/latest-v{major}.x"),
    ]
}

/// Une los errores de cada intento (`Node 22: …; Node 20: …`).
pub fn join_attempt_errors(errors: &[(String, String)]) -> String {
    errors
        .iter()
        .map(|(label, e)| format!("{label}: {e}"))
        .collect::<Vec<_>>()
        .join("; ")
}

const HINT: &str = "Instala Node.js 20 o superior desde https://nodejs.org y reintenta, \
o revisa tu conexión, VPN, antivirus o proxy.";

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .user_agent(concat!("OrchestaDex/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("No se pudo crear el cliente HTTP: {}", format_error_chain(&e)))
}

async fn node_runs(bin_dir: &Path) -> bool {
    let bin = bin_dir.join(node_exe());
    let bin_str = bin.to_string_lossy().to_string();
    let fut = crate::platform::async_command(&bin_str, &["-v"]).output();
    matches!(timeout(Duration::from_secs(5), fut).await, Ok(Ok(o)) if o.status.success())
}

#[cfg(target_os = "windows")]
async fn extract_archive(archive: &Path, staging: &Path) -> Result<(), String> {
    let archive_str = archive.to_string_lossy().to_string();
    let staging_str = staging.to_string_lossy().to_string();

    // Usa el bsdtar integrado de Windows (System32\tar.exe) para evitar conflictos
    // con GNU tar de Git Bash/MSYS2, que no descomprime archivos .zip.
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let win_tar = PathBuf::from(system_root).join("System32").join("tar.exe");
    let mut tar_err: Option<String> = None;
    if win_tar.is_file() {
        let win_tar_str = win_tar.to_string_lossy().to_string();
        match crate::platform::async_command(
            &win_tar_str,
            &["-xf", &archive_str, "-C", &staging_str],
        )
        .output()
        .await
        {
            Ok(out) if out.status.success() => return Ok(()),
            Ok(out) => {
                tar_err = Some(String::from_utf8_lossy(&out.stderr).trim().to_string());
            }
            Err(e) => {
                tar_err = Some(e.to_string());
            }
        }
    }

    let ps_quote = |s: &str| format!("'{}'", s.replace('\'', "''"));
    let script = format!(
        "Expand-Archive -LiteralPath {} -DestinationPath {} -Force",
        ps_quote(&archive_str),
        ps_quote(&staging_str)
    );
    let out = crate::platform::async_command(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-Command", &script],
    )
    .output()
    .await
    .map_err(|e| format!("No se pudo descomprimir Node.js: {e}"))?;
    if !out.status.success() {
        let ps_err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let detail = match tar_err.filter(|s| !s.is_empty()) {
            Some(te) if !ps_err.is_empty() => format!("tar: {te}; Expand-Archive: {ps_err}"),
            Some(te) => format!("tar: {te}"),
            None => ps_err,
        };
        return Err(format!("No se pudo descomprimir Node.js: {detail}"));
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
async fn extract_archive(archive: &Path, staging: &Path) -> Result<(), String> {
    let archive_str = archive.to_string_lossy().to_string();
    let staging_str = staging.to_string_lossy().to_string();
    let out = crate::platform::async_command("tar", &["-xf", &archive_str, "-C", &staging_str])
        .output()
        .await
        .map_err(|e| format!("No se pudo ejecutar tar: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "tar falló: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

async fn download_once(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Error descargando {url}: {}", format_error_chain(&e)))?;
    resp.bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|e| format!("Error leyendo {url}: {}", format_error_chain(&e)))
}

/// Descarga con 3 intentos y espera creciente (1 s, 2 s).
async fn download(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let mut last = String::new();
    for attempt in 0..3u64 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_secs(attempt)).await;
        }
        match download_once(client, url).await {
            Ok(b) => return Ok(b),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Instala desde una base concreta; SHASUMS y archivo salen de la misma base.
async fn install_from(client: &reqwest::Client, base: &str) -> Result<(), String> {
    let root = managed_node_dir().ok_or("No se pudo resolver ~/.orchestadex/node")?;
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;

    let sums = String::from_utf8(download(client, &format!("{base}/SHASUMS256.txt")).await?)
        .map_err(|e| format!("SHASUMS256.txt inválido: {e}"))?;
    let asset = pick_asset(&sums, os, arch)
        .ok_or_else(|| format!("Plataforma no soportada para Node administrado: {os}-{arch}"))?;

    let bytes = download(client, &format!("{base}/{}", asset.filename)).await?;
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

    if let Err(e) = extract_archive(&archive, &staging).await {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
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

/// Prueba cada base (nodejs.org, luego espejo) y reúne los errores.
async fn install_major(major: u32) -> Result<(), String> {
    let client = http_client()?;
    let mut errs: Vec<String> = Vec::new();
    for base in candidate_bases(major) {
        match install_from(&client, &base).await {
            Ok(()) => return Ok(()),
            Err(e) => errs.push(e),
        }
    }
    Err(errs.join(" | "))
}

/// Garantiza un Node utilizable en `~/.orchestadex/node` y devuelve su dir de binarios.
/// Reutiliza uno ya instalado si arranca; si no, prueba 22 y cae a 20.
pub async fn ensure_managed_node() -> Result<PathBuf, String> {
    if let Some(dir) = managed_node_bin_dir() {
        if node_runs(&dir).await {
            return Ok(dir);
        }
    }
    let mut errors: Vec<(String, String)> = Vec::new();
    for major in CANDIDATE_MAJORS {
        let label = format!("Node {major}");
        match install_major(major).await {
            Ok(()) => match managed_node_bin_dir() {
                Some(dir) if node_runs(&dir).await => return Ok(dir),
                _ => errors.push((label, "descargado pero no arranca en este sistema.".into())),
            },
            Err(e) => errors.push((label, e)),
        }
    }
    Err(format!(
        "No se pudo preparar Node.js administrado. {} {HINT}",
        join_attempt_errors(&errors)
    ))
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

    #[derive(Debug)]
    struct Inner;
    impl std::fmt::Display for Inner {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "certificate verify failed")
        }
    }
    impl std::error::Error for Inner {}

    #[derive(Debug)]
    struct Outer(Inner);
    impl std::fmt::Display for Outer {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "error sending request")
        }
    }
    impl std::error::Error for Outer {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            Some(&self.0)
        }
    }

    #[test]
    fn error_chain_includes_root_cause() {
        assert_eq!(
            format_error_chain(&Outer(Inner)),
            "error sending request: certificate verify failed"
        );
        assert_eq!(format_error_chain(&Inner), "certificate verify failed");
    }

    #[test]
    fn candidate_bases_primary_first_then_mirror() {
        let b = candidate_bases(20);
        assert_eq!(b[0], "https://nodejs.org/dist/latest-v20.x");
        assert!(b.len() >= 2);
        assert!(b[1].contains("npmmirror.com") && b[1].ends_with("/latest-v20.x"));
    }

    #[test]
    fn attempt_errors_keep_every_version() {
        let msg = join_attempt_errors(&[
            ("Node 22".into(), "fallo A".into()),
            ("Node 20".into(), "fallo B".into()),
        ]);
        assert!(msg.contains("Node 22: fallo A"));
        assert!(msg.contains("Node 20: fallo B"));
    }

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
