//! Cliente del enlace: enlazar con un código y llamar a equipos enlazados.

use serde_json::{json, Value};
use std::time::Duration;

use crate::crypto::{self, Key};
use crate::identity::DeviceInfo;
use crate::peers::{self, Peer};

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(30))
        .build()
}

/// Acepta "192.168.1.10", "192.168.1.10:47800" o "http://host:puerto".
pub fn normalize_addr(addr: &str) -> String {
    let a = addr
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_end_matches('/');
    let port = crate::DEFAULT_PORT;
    if a.starts_with('[') {
        if a.contains("]:") {
            a.to_string()
        } else {
            format!("{a}:{port}")
        }
    } else {
        match a.matches(':').count() {
            0 => format!("{a}:{port}"),
            1 => a.to_string(),
            _ => format!("[{a}]:{port}"),
        }
    }
}

pub fn hello(addr: &str) -> Result<Value, String> {
    let url = format!("http://{}/api/hello", normalize_addr(addr));
    agent()
        .get(&url)
        .timeout(Duration::from_secs(4))
        .call()
        .map_err(|e| format!("No responde {addr}: {e}"))?
        .into_json::<Value>()
        .map_err(|e| e.to_string())
}

fn rpc(addr: &str, key_id: &str, key: &Key, mut msg: Value) -> Result<Value, String> {
    msg["ts"] = json!(crate::now_secs());
    msg["rid"] = json!(crypto::random_id(12));
    let (n, c) = crypto::seal(key, msg.to_string().as_bytes());
    let url = format!("http://{}/api/rpc", normalize_addr(addr));
    let resp = agent()
        .post(&url)
        .send_json(json!({ "k": key_id, "n": n, "c": c }));
    let body: Value = match resp {
        Ok(r) => r.into_json().map_err(|e| e.to_string())?,
        Err(ureq::Error::Status(_, r)) => {
            let v: Value = r.into_json().unwrap_or(json!({}));
            return Err(v["error"]
                .as_str()
                .unwrap_or("Error del equipo remoto")
                .to_string());
        }
        Err(e) => return Err(format!("No se pudo conectar con {addr}: {e}")),
    };
    let plain = crypto::open(
        key,
        body["n"].as_str().unwrap_or(""),
        body["c"].as_str().unwrap_or(""),
    )?;
    let v: Value = serde_json::from_slice(&plain).map_err(|e| e.to_string())?;
    if v["ok"].as_bool() == Some(true) {
        Ok(v["data"].clone())
    } else {
        Err(v["error"].as_str().unwrap_or("Error remoto").to_string())
    }
}

/// Enlaza este equipo con otro usando su código. Guarda el equipo y su clave.
pub fn pair(addr: &str, code: &str, me: &DeviceInfo) -> Result<Peer, String> {
    let addr = normalize_addr(addr);
    let key = crypto::key_from_code(code);
    let data = rpc(&addr, "code", &key, json!({ "op": "pair", "device": me }))?;
    let dev: DeviceInfo = serde_json::from_value(data["device"].clone())
        .map_err(|_| "Respuesta de enlace inválida".to_string())?;
    let peer_key = data["peer_key"]
        .as_str()
        .ok_or("Respuesta de enlace sin clave")?;
    crypto::key_from_b64(peer_key).ok_or("Clave inválida")?;
    let peer = Peer {
        id: dev.id,
        name: dev.name,
        os: dev.os,
        kind: dev.kind,
        addr: addr.clone(),
        account_hash: dev.account_hash,
        key: peer_key.to_string(),
        paired_at: crate::now_secs(),
        last_seen: crate::now_secs(),
    };
    peers::upsert(peer.clone())?;
    Ok(peer)
}

/// Llama a un equipo enlazado. `my_id` es el id de este equipo, que el otro
/// usa para encontrar la clave compartida.
pub fn call(peer_id: &str, my_id: &str, op: &str, mut payload: Value) -> Result<Value, String> {
    let peer = peers::get(peer_id).ok_or("Equipo no enlazado")?;
    if peer.addr.is_empty() {
        return Err(format!(
            "{} no tiene dirección de red (¿es un teléfono?).",
            peer.name
        ));
    }
    let key = crypto::key_from_b64(&peer.key).ok_or("Clave dañada; vuelve a enlazar")?;
    if !payload.is_object() {
        payload = json!({});
    }
    payload["op"] = json!(op);
    let res = rpc(&peer.addr, my_id, &key, payload);
    if res.is_ok() {
        peers::touch(&peer.id, None);
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addr_normalization() {
        assert_eq!(normalize_addr("10.0.0.5"), "10.0.0.5:47800");
        assert_eq!(normalize_addr("http://10.0.0.5:9000/"), "10.0.0.5:9000");
        assert_eq!(normalize_addr("[fe80::1]:47800"), "[fe80::1]:47800");
        assert_eq!(normalize_addr("fe80::1"), "[fe80::1]:47800");
    }
}
