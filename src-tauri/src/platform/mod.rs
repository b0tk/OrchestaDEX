//! Capa de abstracción específica por sistema operativo.
//!
//! Cada implementación vive en su submódulo (`windows.rs`, `macos.rs`, `unix.rs`)
//! compilado exclusivamente bajo `#[cfg(target_os = "...")]` para aislar mejoras
//! de Windows sin afectar la compatibilidad ni la compilación en macOS o Linux.

use std::path::{Path, PathBuf};

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as imp;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as imp;

#[cfg(all(unix, not(target_os = "macos")))]
mod unix;
#[cfg(all(unix, not(target_os = "macos")))]
use unix as imp;

#[allow(unused_imports)]
pub use imp::{
    async_command, configure_main_window, configure_secondary_window, default_shell,
    default_user_env, hide_async_console_window, hide_console_window, sync_command,
};

#[cfg(target_os = "windows")]
pub use imp::{dpapi_decrypt, dpapi_encrypt};

/// Nombre del sistema operativo en tiempo de compilación (`windows`, `macos`, `linux`).
pub fn os_name() -> &'static str {
    std::env::consts::OS
}

/// Extensiones ejecutables priorizadas al buscar CLIs sin extensión explícita en Windows.
pub fn windows_cli_extensions() -> &'static [&'static str] {
    &[".cmd", ".exe", ".bat", ".com"]
}

/// Indica si `bin` ya incluye una extensión ejecutable nativa de Windows.
#[allow(dead_code)]
pub fn has_windows_executable_ext(bin: &str) -> bool {
    let lower = bin.trim().to_ascii_lowercase();
    lower.ends_with(".exe")
        || lower.ends_with(".cmd")
        || lower.ends_with(".bat")
        || lower.ends_with(".com")
}

/// Devuelve los sufijos a probar en Windows: `[""]` si `bin` ya trae extensión
/// ejecutable, o `windows_cli_extensions()` en caso contrario (evitando elegir shims POSIX sin extensión).
#[allow(dead_code)]
pub fn windows_cli_extensions_for(bin: &str) -> &'static [&'static str] {
    if has_windows_executable_ext(bin) {
        &[""]
    } else {
        windows_cli_extensions()
    }
}

/// Busca un ejecutable de Windows en una lista ordenada de directorios respetando `PATHEXT` seguro.
#[allow(dead_code)]
pub fn resolve_windows_cli_in_dirs(bin: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let exts = windows_cli_extensions_for(bin);
    for dir in dirs {
        for ext in exts {
            let cand = dir.join(format!("{bin}{ext}"));
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

/// Indica si un binario de Windows requiere ejecutarse a través de `cmd.exe /C`.
pub fn needs_cmd_wrapper(bin_path: &str) -> bool {
    let lower = bin_path.trim().to_ascii_lowercase();
    lower.ends_with(".cmd") || lower.ends_with(".bat")
}

/// Detecta rutas absolutas de Windows (`C:\...`, `C:/...` o UNC `\\host\share`).
pub fn is_windows_abs_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    let has_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    has_drive || path.starts_with(r"\\")
}

/// Extrae la ruta relativa al entrypoint JS de un shim `.cmd` generado por npm, pnpm o Yarn
/// (p. ej. `"%dp0%\..\@google\gemini-cli\dist\index.js"` o `"%~dp0\.\node_modules\...\cli.js"`).
pub fn parse_npm_cmd_shim_target(content: &str) -> Option<String> {
    for raw_line in content.lines() {
        let line = raw_line.trim();
        let lower = line.to_ascii_lowercase();
        let has_dp0 = lower.contains("%dp0%") || lower.contains("%~dp0");
        if !has_dp0 || (!lower.contains("%_prog%") && !lower.contains("node")) {
            continue;
        }
        let mut rest = line;
        while let Some(open_q) = rest.find('"') {
            let after_open = &rest[open_q + 1..];
            let Some(close_q) = after_open.find('"') else {
                break;
            };
            let quoted = &after_open[..close_q];
            let q_lower = quoted.to_ascii_lowercase();
            let is_js = q_lower.ends_with(".js")
                || q_lower.ends_with(".mjs")
                || q_lower.ends_with(".cjs");
            let has_prefix = q_lower.starts_with("%dp0%") || q_lower.starts_with("%~dp0");
            if is_js && has_prefix {
                let mut rel = quoted[5..].trim_start_matches(['\\', '/']);
                while let Some(stripped) = rel
                    .strip_prefix(r".\")
                    .or_else(|| rel.strip_prefix("./"))
                {
                    rel = stripped.trim_start_matches(['\\', '/']);
                }
                if !rel.is_empty() {
                    return Some(rel.to_string());
                }
            }
            rest = &after_open[close_q + 1..];
        }
    }
    None
}

/// Resuelve un shim `.cmd` de npm a su archivo `.js`/`.mjs`/`.cjs` real en disco
/// para ejecutarlo directamente con `node.exe` sin pasar por `cmd.exe`.
#[allow(dead_code)]
pub fn resolve_npm_cmd_shim(cmd_path: &Path) -> Option<PathBuf> {
    let content = std::fs::read_to_string(cmd_path).ok()?;
    let rel = parse_npm_cmd_shim_target(&content)?;
    let base = cmd_path.parent()?;
    let mut resolved = base.to_path_buf();
    for seg in rel.split(['\\', '/']) {
        if !seg.is_empty() && seg != "." {
            resolved.push(seg);
        }
    }
    resolved.is_file().then_some(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_os_name_is_non_empty() {
        assert!(!os_name().is_empty());
    }

    #[test]
    fn test_needs_cmd_wrapper_variants() {
        assert!(needs_cmd_wrapper(r"C:\Users\dev\AppData\Roaming\npm\claude.cmd"));
        assert!(needs_cmd_wrapper(r"C:\tools\gemini.BAT"));
        assert!(!needs_cmd_wrapper(r"C:\Program Files\GitHub CLI\gh.exe"));
        assert!(!needs_cmd_wrapper("/usr/local/bin/claude"));
    }

    #[test]
    fn test_is_windows_abs_path() {
        assert!(is_windows_abs_path(r"C:\Users\dev\project"));
        assert!(is_windows_abs_path("D:/repos/OrchestaDEX"));
        assert!(is_windows_abs_path(r"\\server\share\code"));
        assert!(!is_windows_abs_path("/Users/dev/project"));
        assert!(!is_windows_abs_path("src/main.rs"));
        assert!(!is_windows_abs_path("C:"));
    }

    #[test]
    fn test_windows_cli_extensions_order() {
        let exts = windows_cli_extensions();
        assert_eq!(exts[0], ".cmd");
        assert_eq!(exts[1], ".exe");
        assert!(!exts.contains(&""));
        assert_eq!(windows_cli_extensions_for("claude"), &[".cmd", ".exe", ".bat", ".com"]);
        assert_eq!(windows_cli_extensions_for("node.exe"), &[""]);
        assert_eq!(windows_cli_extensions_for("GEMINI.CMD"), &[""]);
    }

    #[test]
    fn test_resolve_windows_cli_skips_extensionless_posix_script() {
        let base = std::env::temp_dir().join(format!("orchestadex_cli_ext_test_{}", std::process::id()));
        let dir_posix = base.join("posix_bin");
        let dir_win = base.join("win_npm");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&dir_posix).unwrap();
        std::fs::create_dir_all(&dir_win).unwrap();

        let posix_shim = dir_posix.join("claude");
        let win_shim = dir_win.join("claude.cmd");
        std::fs::write(&posix_shim, "#!/bin/sh\n").unwrap();
        std::fs::write(&win_shim, "@ECHO off\r\n").unwrap();

        let dirs = vec![dir_posix.clone(), dir_win.clone()];
        assert_eq!(resolve_windows_cli_in_dirs("claude", &dirs), Some(win_shim.clone()));
        assert_eq!(resolve_windows_cli_in_dirs("claude.cmd", &dirs), Some(win_shim));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_parse_npm_cmd_shim_target() {
        let shim = r#"@ECHO off
GOTO start
:find_dp0
SET dp0=%~dp0
EXIT /b
:start
SETLOCAL
CALL :find_dp0
IF EXIST "%dp0%\node.exe" (
  SET "_prog=%dp0%\node.exe"
) ELSE (
  SET "_prog=node"
)
endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & "%_prog%"  "%dp0%\..\@google\gemini-cli\dist\index.js" %*
"#;
        assert_eq!(
            parse_npm_cmd_shim_target(shim),
            Some(r"..\@google\gemini-cli\dist\index.js".to_string())
        );

        let pnpm_shim = r#"@SETLOCAL
@IF EXIST "%~dp0\node.exe" (
  @SET "_prog=%~dp0\node.exe"
) ELSE (
  @SET "_prog=node"
)
@SET PATHEXT=%PATHEXT:;.JS;=;%
endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & "%_prog%"  "%~dp0\.\node_modules\.pnpm\pkg\cli.js" %*
"#;
        assert_eq!(
            parse_npm_cmd_shim_target(pnpm_shim),
            Some(r"node_modules\.pnpm\pkg\cli.js".to_string())
        );

        let yarn_shim = r#"@"%~dp0\node.exe" "%~dp0\..\Data\global\node_modules\pkg\bin.mjs" %*"#;
        assert_eq!(
            parse_npm_cmd_shim_target(yarn_shim),
            Some(r"..\Data\global\node_modules\pkg\bin.mjs".to_string())
        );

        assert_eq!(parse_npm_cmd_shim_target("@echo off\necho hello\n"), None);
    }
}
