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

/// Extensiones ejecutables priorizadas al buscar CLIs en Windows.
pub fn windows_cli_extensions() -> &'static [&'static str] {
    &[".cmd", ".exe", ".bat", ".com", ""]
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

/// Extrae la ruta relativa al entrypoint JS de un shim `.cmd` generado por npm
/// (p. ej. `"%dp0%\..\@google\gemini-cli\dist\index.js"`).
pub fn parse_npm_cmd_shim_target(content: &str) -> Option<String> {
    for raw_line in content.lines() {
        let line = raw_line.trim();
        let lower = line.to_ascii_lowercase();
        if !lower.contains("%dp0%") || (!lower.contains("%_prog%") && !lower.contains("node")) {
            continue;
        }
        let mut search = line;
        while let Some(idx) = search.find("\"%dp0%") {
            let after_open = &search[idx + 1..];
            let Some(end_quote) = after_open.find('"') else {
                break;
            };
            let quoted = &after_open[..end_quote];
            let q_lower = quoted.to_ascii_lowercase();
            if q_lower.ends_with(".js") || q_lower.ends_with(".mjs") || q_lower.ends_with(".cjs") {
                let rel = quoted
                    .strip_prefix("%dp0%")
                    .unwrap_or(quoted)
                    .trim_start_matches(['\\', '/']);
                if !rel.is_empty() {
                    return Some(rel.to_string());
                }
            }
            search = &after_open[end_quote + 1..];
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
        assert_eq!(exts[exts.len() - 1], "");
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
        assert_eq!(parse_npm_cmd_shim_target("@echo off\necho hello\n"), None);
    }
}
