//! xtool: alternativa multiplataforma a Xcode para compilar e instalar apps de
//! iPhone con SwiftPM (https://github.com/xtool-org/xtool).
//!
//! - Linux: se descarga el AppImage oficial a ~/.orchestadex/bin/xtool.
//! - macOS: instalador oficial (`xtool.sh/install.sh`).
//! - Windows: xtool funciona dentro de WSL; se indica cómo hacerlo.

use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::PathBuf;
use std::process::Command;

const RELEASE_BASE: &str = "https://github.com/xtool-org/xtool/releases/latest/download";
const INSTALL_SCRIPT: &str = "https://xtool.sh/install.sh";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct XtoolStatus {
    pub installed: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub swift: Option<String>,
    pub os: String,
    pub supported: bool,
    /// Siguiente paso recomendado, en español.
    pub hint: String,
}

pub fn managed_path() -> PathBuf {
    crate::paths::bin_dir().join(if cfg!(windows) { "xtool.exe" } else { "xtool" })
}

pub fn find() -> Option<PathBuf> {
    let managed = managed_path();
    if managed.is_file() {
        return Some(managed);
    }
    crate::runner::which("xtool")
}

fn first_line(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin)
        .args(args)
        .env("PATH", crate::runner::augmented_path())
        .output()
        .ok()?;
    let text = if out.stdout.is_empty() {
        out.stderr
    } else {
        out.stdout
    };
    String::from_utf8_lossy(&text)
        .lines()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.trim().to_string())
}

pub fn status() -> XtoolStatus {
    let os = std::env::consts::OS.to_string();
    let supported = matches!(os.as_str(), "linux" | "macos");
    let path = find();
    let version = path
        .as_ref()
        .and_then(|p| first_line(&p.to_string_lossy(), &["--version"]));
    let swift = crate::runner::which("swift")
        .and_then(|p| first_line(&p.to_string_lossy(), &["--version"]));
    let hint = if !supported {
        "En Windows, xtool funciona dentro de WSL (Ubuntu). Instala WSL y usa OrchestaDex CLI de Linux ahí.".to_string()
    } else if path.is_none() {
        "Pulsa Instalar xtool.".to_string()
    } else if swift.is_none() {
        if os == "linux" {
            "Falta Swift: instálalo con swiftly (https://swift.org/install/linux/) y luego ejecuta `xtool setup`.".to_string()
        } else {
            "Falta Swift: instala Xcode o las Command Line Tools y luego ejecuta `xtool setup`."
                .to_string()
        }
    } else {
        "Listo. Ejecuta `xtool setup` una vez (pide Xcode.xip y tu Apple ID), luego `xtool new` y `xtool dev`.".to_string()
    };
    XtoolStatus {
        installed: path.is_some(),
        path: path.map(|p| p.to_string_lossy().to_string()),
        version,
        swift,
        os,
        supported,
        hint,
    }
}

fn appimage_name() -> Result<&'static str, String> {
    match std::env::consts::ARCH {
        "x86_64" => Ok("xtool-x86_64.AppImage"),
        "aarch64" => Ok("xtool-aarch64.AppImage"),
        other => Err(format!(
            "xtool no publica binarios para la arquitectura {other}."
        )),
    }
}

pub fn appimage_url() -> Result<String, String> {
    Ok(format!("{RELEASE_BASE}/{}", appimage_name()?))
}

/// Instala xtool. `progress` recibe mensajes legibles.
pub fn install(progress: &dyn Fn(&str)) -> Result<XtoolStatus, String> {
    match std::env::consts::OS {
        "linux" => install_linux(progress)?,
        "macos" => install_macos(progress)?,
        _ => return Err("En Windows instala xtool dentro de WSL: `curl -fsSL https://xtool.sh/install.sh | bash`.".into()),
    }
    Ok(status())
}

fn install_linux(progress: &dyn Fn(&str)) -> Result<(), String> {
    let url = appimage_url()?;
    progress(&format!("Descargando {url}"));
    let resp = ureq::get(&url)
        .call()
        .map_err(|e| format!("No se pudo descargar xtool: {e}"))?;
    let mut bytes = Vec::new();
    resp.into_reader()
        .take(400 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    // Un AppImage es un ELF: si no empieza así, la descarga falló (p. ej. HTML).
    if bytes.len() < 1024 || &bytes[..4] != b"\x7fELF" {
        return Err("La descarga de xtool no es un ejecutable válido.".into());
    }
    let dest = managed_path();
    std::fs::create_dir_all(crate::paths::bin_dir()).map_err(|e| e.to_string())?;
    let tmp = dest.with_extension("part");
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    progress(&format!("xtool instalado en {}", dest.display()));
    if crate::runner::which("fusermount").is_none() && crate::runner::which("fusermount3").is_none()
    {
        progress("Aviso: los AppImage necesitan FUSE (paquete libfuse2/fuse3). Si xtool no arranca, instálalo.");
    }
    Ok(())
}

fn install_macos(progress: &dyn Fn(&str)) -> Result<(), String> {
    progress(&format!(
        "Ejecutando el instalador oficial ({INSTALL_SCRIPT})"
    ));
    let out = Command::new("/bin/bash")
        .args(["-c", &format!("curl -fsSL {INSTALL_SCRIPT} | bash")])
        .env("PATH", crate::runner::augmented_path())
        .output()
        .map_err(|e| e.to_string())?;
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    for line in log.lines().filter(|l| !l.trim().is_empty()).take(40) {
        progress(line);
    }
    if !out.status.success() {
        return Err("El instalador de xtool terminó con error (revisa el registro).".into());
    }
    Ok(())
}

/// Comando de terminal para cada acción de xtool (se ejecuta en el PTY
/// integrado, porque `setup` y `dev` son interactivos).
pub fn command_for(action: &str, arg: Option<&str>) -> Result<String, String> {
    let bin = find().ok_or("xtool no está instalado")?;
    let bin = shell_quote(&bin.to_string_lossy());
    let cmd = match action {
        "setup" => format!("{bin} setup"),
        "auth" => format!("{bin} auth login"),
        "devices" => format!("{bin} devices"),
        "dev" => format!("{bin} dev"),
        "new" => {
            let name = arg
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("Falta el nombre de la app")?;
            if !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return Err("El nombre solo puede tener letras, números, - y _".into());
            }
            format!("{bin} new {name}")
        }
        "version" => format!("{bin} --version"),
        other => return Err(format!("Acción de xtool desconocida: {other}")),
    };
    Ok(cmd)
}

fn shell_quote(s: &str) -> String {
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_and_url() {
        assert_eq!(shell_quote("/usr/bin/xtool"), "/usr/bin/xtool");
        assert_eq!(shell_quote("/Users/a b/xtool"), "'/Users/a b/xtool'");
        if std::env::consts::ARCH == "x86_64" {
            assert!(appimage_url().unwrap().ends_with("xtool-x86_64.AppImage"));
        }
    }
}
