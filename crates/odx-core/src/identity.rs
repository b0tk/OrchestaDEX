use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::paths::{data_dir, read_json, write_private};

/// Identidad de este equipo. Se crea una vez y se guarda en ~/.orchestadex/device.json.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DeviceIdentity {
    pub id: String,
    pub name: String,
    pub os: String,
    /// desktop | cli | phone
    pub kind: String,
    /// Login de GitHub de la cuenta registrada (solo se guarda localmente).
    #[serde(default)]
    pub account: Option<String>,
}

/// Lo que un equipo cuenta de sí mismo a los demás (sin datos sensibles).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub os: String,
    pub kind: String,
    pub version: String,
    /// Huella de la cuenta (sha256 truncado), para reconocer "mis equipos".
    #[serde(default)]
    pub account_hash: Option<String>,
    #[serde(default)]
    pub port: Option<u16>,
}

pub fn account_hash(login: &str) -> String {
    let digest = Sha256::digest(format!("odx-account:{}", login.trim().to_lowercase()).as_bytes());
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

fn identity_path() -> std::path::PathBuf {
    data_dir().join("device.json")
}

fn default_name() -> String {
    std::env::var("HOSTNAME")
        .ok()
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .or_else(|| {
            std::process::Command::new("hostname")
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "OrchestaDex".to_string())
}

/// Carga (o crea) la identidad. `kind` se actualiza a la variante que corre.
pub fn load_or_create(kind: &str) -> DeviceIdentity {
    let path = identity_path();
    let mut ident: DeviceIdentity = read_json(&path);
    let mut changed = false;
    if ident.id.is_empty() {
        ident.id = uuid::Uuid::new_v4().to_string();
        changed = true;
    }
    if ident.name.is_empty() {
        ident.name = default_name();
        changed = true;
    }
    let os = std::env::consts::OS.to_string();
    if ident.os != os {
        ident.os = os;
        changed = true;
    }
    if ident.kind != kind {
        ident.kind = kind.to_string();
        changed = true;
    }
    if changed {
        let _ = save(&ident);
    }
    ident
}

pub fn save(ident: &DeviceIdentity) -> Result<(), String> {
    let json = serde_json::to_string_pretty(ident).map_err(|e| e.to_string())?;
    write_private(&identity_path(), &json)
}

impl DeviceIdentity {
    pub fn info(&self, port: Option<u16>) -> DeviceInfo {
        DeviceInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            os: self.os.clone(),
            kind: self.kind.clone(),
            version: crate::VERSION.to_string(),
            account_hash: self.account.as_deref().map(account_hash),
            port,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_hash_is_case_insensitive() {
        assert_eq!(account_hash("B0tk"), account_hash(" b0tk "));
        assert_ne!(account_hash("b0tk"), account_hash("otro"));
        assert_eq!(account_hash("b0tk").len(), 16);
    }
}
