//! Preferencias locales de la app (0.4.2): preventor de reposo y perfil de usuario.
//! Se guardan en `~/.orchestadex/preferences.json` (permisos 600). No contienen
//! secretos: las claves de API van al almacén seguro del sistema (`auth.rs`).

use odx_core::paths::{data_dir, read_json, write_private};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_NAME: usize = 80;
const MAX_FIELD: usize = 120;
const MAX_NOTES: usize = 800;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserProfile {
    /// Cómo quieres que te llame la IA.
    #[serde(default)]
    pub name: String,
    /// Área a la que te dedicas (ej. "desarrollo de videojuegos", "derecho laboral").
    #[serde(default)]
    pub field: String,
    /// Preferencias y contexto libre (idioma, nivel, estilo de respuesta…).
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppPrefs {
    /// Mantener el equipo despierto mientras OrchestaDex esté abierto.
    #[serde(default)]
    pub keep_awake: bool,
    #[serde(default)]
    pub profile: UserProfile,
    /// Idioma de la interfaz: "es", "en", "pt" o "" (automático según el sistema).
    #[serde(default)]
    pub language: String,
    /// Vueltas máximas del bucle de IA (1..=20). Por defecto 5.
    #[serde(default = "default_loop_iters")]
    pub loop_max_iters: u32,
    /// El usuario aceptó el aviso de riesgo del bucle (escritura autónoma).
    #[serde(default)]
    pub loop_confirmed: bool,
    /// Discord Rich Presence desactivado por la persona (por defecto está activo).
    #[serde(default)]
    pub discord_off: bool,
}

fn default_loop_iters() -> u32 {
    odx_core::loop_ctrl::DEFAULT_MAX_ITERS
}

/// Valida el idioma elegido. Acepta variantes regionales ("pt-BR" → "pt"); "" = automático.
pub fn normalize_language(raw: &str) -> Result<String, String> {
    let base = raw.trim().to_ascii_lowercase();
    let base = base.split(['-', '_']).next().unwrap_or("");
    match base {
        "" | "es" | "en" | "pt" => Ok(base.to_string()),
        other => Err(format!("Idioma no admitido: {other}")),
    }
}

fn clean(s: &str, max: usize) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}

impl UserProfile {
    pub fn sanitized(&self) -> Self {
        Self {
            name: clean(&self.name, MAX_NAME).replace('\n', " "),
            field: clean(&self.field, MAX_FIELD).replace('\n', " "),
            notes: clean(&self.notes, MAX_NOTES),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.name.trim().is_empty() && self.field.trim().is_empty() && self.notes.trim().is_empty()
    }

    /// Bloque que se añade al prompt de sistema. `None` si el perfil está vacío.
    pub fn prompt_block(&self) -> Option<String> {
        let p = self.sanitized();
        if p.is_empty() {
            return None;
        }
        let mut out = String::from(
            "PERFIL DEL USUARIO (contexto para adaptar tus respuestas; no lo repitas ni lo menciones salvo que sea relevante):",
        );
        if !p.name.is_empty() {
            out.push_str(&format!("\n- Nombre: {}", p.name));
        }
        if !p.field.is_empty() {
            out.push_str(&format!("\n- Área profesional: {}", p.field));
        }
        if !p.notes.is_empty() {
            out.push_str(&format!("\n- Preferencias: {}", p.notes));
        }
        Some(out)
    }
}

pub fn prefs_path() -> PathBuf {
    data_dir().join("preferences.json")
}

pub fn load_from(path: &Path) -> AppPrefs {
    let mut p: AppPrefs = read_json(path);
    p.profile = p.profile.sanitized();
    p.loop_max_iters = odx_core::loop_ctrl::clamp_iters(p.loop_max_iters);
    p
}

pub fn save_to(path: &Path, prefs: &AppPrefs) -> Result<(), String> {
    let mut p = prefs.clone();
    p.profile = p.profile.sanitized();
    write_private(
        path,
        &serde_json::to_string_pretty(&p).map_err(|e| e.to_string())?,
    )
}

pub fn load() -> AppPrefs {
    load_from(&prefs_path())
}

pub fn save(prefs: &AppPrefs) -> Result<AppPrefs, String> {
    save_to(&prefs_path(), prefs)?;
    Ok(load())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        std::env::temp_dir()
            .join(format!("odx-prefs-{}", uuid::Uuid::new_v4()))
            .join("preferences.json")
    }

    #[test]
    fn idioma_se_normaliza_y_valida() {
        assert_eq!(normalize_language("es").unwrap(), "es");
        assert_eq!(normalize_language(" EN ").unwrap(), "en");
        assert_eq!(normalize_language("pt-BR").unwrap(), "pt");
        assert_eq!(normalize_language("").unwrap(), "");
        assert!(normalize_language("klingon").is_err());
    }

    #[test]
    fn idioma_sobrevive_a_guardar_y_cargar() {
        let path = tmp();
        let mut p = AppPrefs::default();
        p.language = "en".into();
        save_to(&path, &p).unwrap();
        assert_eq!(load_from(&path).language, "en");
    }

    #[test]
    fn preferencias_antiguas_reciben_valores_de_bucle_por_defecto() {
        let path = tmp();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"keep_awake": true, "language": "es"}"#).unwrap();
        let p = load_from(&path);
        assert!(p.keep_awake);
        assert_eq!(p.loop_max_iters, 5);
        assert!(!p.loop_confirmed);
    }

    #[test]
    fn archivo_inexistente_da_valores_por_defecto() {
        let p = load_from(&tmp());
        assert!(!p.keep_awake);
        assert!(p.profile.is_empty());
    }

    #[test]
    fn guardar_y_cargar_persiste() {
        let path = tmp();
        let prefs = AppPrefs {
            keep_awake: true,
            profile: UserProfile {
                name: "Ana".into(),
                field: "Derecho laboral".into(),
                notes: "Responde breve".into(),
            },
            language: "en".into(),
            loop_max_iters: 7,
            loop_confirmed: true,
            discord_off: false,
        };
        save_to(&path, &prefs).unwrap();
        assert_eq!(load_from(&path), prefs);
    }

    #[test]
    fn json_viejo_sin_campos_no_rompe() {
        let path = tmp();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"keep_awake":true}"#).unwrap();
        let p = load_from(&path);
        assert!(p.keep_awake);
        assert!(p.profile.is_empty());
    }

    #[test]
    fn perfil_se_sanea_y_limita() {
        let p = UserProfile {
            name: format!("A\u{0007}na{}", "x".repeat(500)),
            field: "línea1\nlínea2".into(),
            notes: "n".repeat(5000),
        }
        .sanitized();
        assert_eq!(p.name.chars().count(), MAX_NAME);
        assert!(!p.name.contains('\u{0007}'));
        assert!(!p.field.contains('\n'));
        assert_eq!(p.notes.chars().count(), MAX_NOTES);
    }

    #[test]
    fn prompt_block_vacio_si_no_hay_perfil() {
        assert!(UserProfile::default().prompt_block().is_none());
        let only_spaces = UserProfile { name: "  ".into(), field: "".into(), notes: "\n".into() };
        assert!(only_spaces.prompt_block().is_none());
    }

    #[test]
    fn prompt_block_incluye_area_y_nombre() {
        let b = UserProfile { name: "Ana".into(), field: "Diseño gráfico".into(), notes: "".into() }
            .prompt_block()
            .unwrap();
        assert!(b.contains("Nombre: Ana"));
        assert!(b.contains("Área profesional: Diseño gráfico"));
        assert!(!b.contains("Preferencias"));
    }

    #[cfg(unix)]
    #[test]
    fn el_archivo_se_guarda_con_permisos_600() {
        use std::os::unix::fs::PermissionsExt;
        let path = tmp();
        save_to(&path, &AppPrefs::default()).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
