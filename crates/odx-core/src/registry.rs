//! Registro de equipos en la cuenta GitHub: un gist privado
//! (`orchestadex-devices.json`) donde cada instalación anota su nombre, sistema
//! y dirección LAN. Así se identifica, con la misma cuenta, en qué otros
//! computadores está instalado OrchestaDex aunque estén en otra red.
//! No guarda claves ni códigos de enlace.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

use crate::identity::DeviceInfo;

const GIST_DESC: &str = "OrchestaDex · equipos registrados (no borrar)";
const GIST_FILE: &str = "orchestadex-devices.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RegisteredDevice {
    pub id: String,
    pub name: String,
    pub os: String,
    pub kind: String,
    pub version: String,
    #[serde(default)]
    pub lan_addr: Option<String>,
    pub updated: u64,
}

fn gh(args: &[&str], input: Option<&str>) -> Result<String, String> {
    let bin = crate::runner::which("gh")
        .ok_or("Necesitas GitHub CLI (gh) con sesión iniciada para usar el registro de equipos.")?;
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .env("PATH", crate::runner::augmented_path())
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    if let (Some(data), Some(mut stdin)) = (input, child.stdin.take()) {
        stdin
            .write_all(data.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "gh: {}",
            String::from_utf8_lossy(&out.stderr)
                .trim()
                .lines()
                .last()
                .unwrap_or("error")
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Login de la cuenta GitHub con sesión en `gh`, si la hay.
pub fn github_login() -> Option<String> {
    gh(&["api", "user", "--jq", ".login"], None)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn find_gist() -> Result<Option<String>, String> {
    let raw = gh(&["api", "gists?per_page=100"], None)?;
    let list: Vec<Value> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    Ok(list
        .iter()
        .find(|g| g["files"].get(GIST_FILE).is_some())
        .and_then(|g| g["id"].as_str().map(str::to_string)))
}

fn read_devices(gist_id: &str) -> Result<Vec<RegisteredDevice>, String> {
    let raw = gh(&["api", &format!("gists/{gist_id}")], None)?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let content = v["files"][GIST_FILE]["content"].as_str().unwrap_or("[]");
    Ok(serde_json::from_str(content).unwrap_or_default())
}

pub fn merge(mut list: Vec<RegisteredDevice>, me: RegisteredDevice) -> Vec<RegisteredDevice> {
    list.retain(|d| d.id != me.id);
    list.push(me);
    list.sort_by(|a, b| b.updated.cmp(&a.updated));
    list.truncate(50);
    list
}

/// Publica este equipo en el registro de la cuenta y devuelve todos los equipos.
pub fn sync(me: &DeviceInfo) -> Result<Vec<RegisteredDevice>, String> {
    let entry = RegisteredDevice {
        id: me.id.clone(),
        name: me.name.clone(),
        os: me.os.clone(),
        kind: me.kind.clone(),
        version: me.version.clone(),
        lan_addr: crate::discovery::local_ip()
            .map(|ip| crate::server::format_addr(&ip, me.port.unwrap_or(crate::DEFAULT_PORT))),
        updated: crate::now_secs(),
    };
    let gist = find_gist()?;
    let current = match &gist {
        Some(id) => read_devices(id)?,
        None => Vec::new(),
    };
    let merged = merge(current, entry);
    let content = serde_json::to_string_pretty(&merged).map_err(|e| e.to_string())?;
    let body = json!({
        "description": GIST_DESC,
        "public": false,
        "files": { GIST_FILE: { "content": content } },
    })
    .to_string();
    match gist {
        Some(id) => gh(
            &["api", "-X", "PATCH", &format!("gists/{id}"), "--input", "-"],
            Some(&body),
        )?,
        None => gh(&["api", "-X", "POST", "gists", "--input", "-"], Some(&body))?,
    };
    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(id: &str, t: u64) -> RegisteredDevice {
        RegisteredDevice {
            id: id.into(),
            name: id.into(),
            os: "linux".into(),
            kind: "cli".into(),
            version: "0.4.0".into(),
            lan_addr: None,
            updated: t,
        }
    }

    #[test]
    fn merge_replaces_same_device() {
        let out = merge(vec![d("a", 1), d("b", 2)], d("a", 5));
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].id, "a");
        assert_eq!(out[0].updated, 5);
    }
}
