//! Núcleo compartido de OrchestaDex 0.4: lo usan la app de escritorio (Tauri)
//! y la versión 100% CLI para Linux (`orchestadex-cli`).
//!
//! - `crypto`: código de enlace y cifrado XSalsa20-Poly1305 (NaCl secretbox),
//!   compatible con el control remoto web del teléfono (tweetnacl).
//! - `identity` / `peers`: identidad del equipo y equipos enlazados.
//! - `server` / `client`: API cifrada sobre HTTP en la red local.
//! - `discovery`: anuncio UDP en la LAN para encontrar otros OrchestaDex.
//! - `registry`: registro de equipos en la cuenta GitHub (gist privado).
//! - `runner`: ejecución de tareas con las CLIs de IA según el modo de acceso.
//! - `xtool`: instalación y uso de xtool para apps de iPhone.

pub mod client;
pub mod crypto;
pub mod discovery;
pub mod identity;
pub mod loop_ctrl;
pub mod paths;
pub mod peers;
pub mod registry;
pub mod runner;
pub mod server;
pub mod settings;
pub mod xtool;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_PORT: u16 = 47800;
pub const DISCOVERY_PORT: u16 = 47801;

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
