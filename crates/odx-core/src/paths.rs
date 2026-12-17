use std::fs;
use std::path::{Path, PathBuf};

/// ~/.orchestadex (se puede cambiar con ORCHESTADEX_HOME, útil en servidores y tests).
pub fn data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("ORCHESTADEX_HOME") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    dirs::home_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join(".orchestadex")
}

pub fn bin_dir() -> PathBuf {
    data_dir().join("bin")
}

/// Escribe un archivo de forma atómica y, en Unix, con permisos 600
/// (los equipos enlazados guardan claves).
pub fn write_private(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, content).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

pub fn read_json<T: serde::de::DeserializeOwned + Default>(path: &Path) -> T {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
