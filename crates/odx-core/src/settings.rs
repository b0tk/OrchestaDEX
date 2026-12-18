use serde::{Deserialize, Serialize};

use crate::paths::{data_dir, read_json, write_private};

/// Modo de acceso al equipo donde está instalado OrchestaDex.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum AccessMode {
    /// Acceso completo: la IA ejecuta y aplica todo sin preguntar y al final
    /// entrega un resumen de lo que hizo.
    Turbo,
    /// Cada cambio en el código se muestra y se aplica solo si lo apruebas.
    #[default]
    Cauteloso,
}

impl AccessMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "turbo" => Some(Self::Turbo),
            "cauteloso" | "cautious" | "safe" => Some(Self::Cauteloso),
            _ => None,
        }
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Turbo => "turbo",
            Self::Cauteloso => "cauteloso",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub access_mode: AccessMode,
    #[serde(default = "default_port")]
    pub link_port: u16,
    /// Si la app de escritorio debe abrir el enlace al iniciar.
    #[serde(default)]
    pub link_autostart: bool,
    /// Proyecto por defecto para tareas remotas (CLI / teléfono).
    #[serde(default)]
    pub default_project: Option<String>,
}

fn default_port() -> u16 {
    crate::DEFAULT_PORT
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            access_mode: AccessMode::default(),
            link_port: default_port(),
            link_autostart: false,
            default_project: None,
        }
    }
}

fn path() -> std::path::PathBuf {
    data_dir().join("link_settings.json")
}

pub fn load() -> Settings {
    read_json(&path())
}

pub fn save(s: &Settings) -> Result<(), String> {
    write_private(
        &path(),
        &serde_json::to_string_pretty(s).map_err(|e| e.to_string())?,
    )
}

pub fn update(f: impl FnOnce(&mut Settings)) -> Result<Settings, String> {
    let mut s = load();
    f(&mut s);
    save(&s)?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_modes() {
        assert_eq!(AccessMode::parse("TURBO"), Some(AccessMode::Turbo));
        assert_eq!(AccessMode::parse("cautious"), Some(AccessMode::Cauteloso));
        assert_eq!(AccessMode::parse("x"), None);
        assert_eq!(AccessMode::default(), AccessMode::Cauteloso);
    }
}
