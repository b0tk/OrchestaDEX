//! Descubrimiento en la red local: cada OrchestaDex con el enlace activo
//! anuncia por UDP (broadcast) su identidad pública y su puerto. Así un
//! escritorio ve qué otros equipos de la misma cuenta tienen OrchestaDex.
//! El anuncio no lleva secretos; enlazar exige el código.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use crate::identity::DeviceInfo;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeenDevice {
    pub info: DeviceInfo,
    pub addr: String,
    pub last_seen: u64,
}

fn seen() -> &'static Mutex<HashMap<String, SeenDevice>> {
    static S: OnceLock<Mutex<HashMap<String, SeenDevice>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

fn stop_flag() -> &'static Mutex<Option<Arc<AtomicBool>>> {
    static F: OnceLock<Mutex<Option<Arc<AtomicBool>>>> = OnceLock::new();
    F.get_or_init(|| Mutex::new(None))
}

fn bind_socket() -> std::io::Result<UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    sock.set_reuse_address(true)?;
    #[cfg(all(unix, not(target_os = "solaris")))]
    let _ = sock.set_reuse_port(true);
    sock.set_broadcast(true)?;
    let addr: SocketAddr = ([0, 0, 0, 0], crate::DISCOVERY_PORT).into();
    sock.bind(&addr.into())?;
    let udp: UdpSocket = sock.into();
    udp.set_read_timeout(Some(Duration::from_millis(500)))?;
    Ok(udp)
}

/// Empieza a anunciar este equipo y a escuchar a los demás. `info` se pide
/// en cada anuncio para reflejar cambios (nombre, cuenta).
pub fn start(info: impl Fn() -> DeviceInfo + Send + 'static) -> Result<(), String> {
    let mut guard = stop_flag().lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_some() {
        return Ok(());
    }
    let sock = bind_socket().map_err(|e| format!("Descubrimiento LAN no disponible: {e}"))?;
    let flag = Arc::new(AtomicBool::new(false));
    *guard = Some(flag.clone());
    drop(guard);

    std::thread::spawn(move || {
        let mut buf = [0u8; 2048];
        let mut last_announce = std::time::Instant::now() - Duration::from_secs(60);
        while !flag.load(Ordering::Relaxed) {
            if last_announce.elapsed() >= Duration::from_secs(5) {
                let me = info();
                let msg = serde_json::json!({ "odx": 1, "info": me }).to_string();
                let _ = sock.send_to(msg.as_bytes(), ("255.255.255.255", crate::DISCOVERY_PORT));
                last_announce = std::time::Instant::now();
            }
            if let Ok((len, from)) = sock.recv_from(&mut buf) {
                record(&buf[..len], from, &info().id);
            }
        }
    });
    Ok(())
}

fn record(raw: &[u8], from: SocketAddr, my_id: &str) {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(raw) else {
        return;
    };
    if v["odx"].as_u64() != Some(1) {
        return;
    }
    let Ok(info) = serde_json::from_value::<DeviceInfo>(v["info"].clone()) else {
        return;
    };
    if info.id == my_id || info.id.is_empty() {
        return;
    }
    let port = info.port.unwrap_or(crate::DEFAULT_PORT);
    let addr = crate::server::format_addr(&from.ip().to_string(), port);
    seen().lock().unwrap_or_else(|e| e.into_inner()).insert(
        info.id.clone(),
        SeenDevice {
            info,
            addr,
            last_seen: crate::now_secs(),
        },
    );
}

pub fn stop() {
    if let Some(f) = stop_flag().lock().unwrap_or_else(|e| e.into_inner()).take() {
        f.store(true, Ordering::Relaxed);
    }
}

/// Equipos vistos en los últimos 30 segundos.
pub fn list() -> Vec<SeenDevice> {
    let now = crate::now_secs();
    let mut v: Vec<SeenDevice> = seen()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .values()
        .filter(|d| now.saturating_sub(d.last_seen) <= 30)
        .cloned()
        .collect();
    v.sort_by(|a, b| a.info.name.cmp(&b.info.name));
    v
}

/// IP local preferida (sin enviar paquetes: solo elige la interfaz de salida).
pub fn local_ip() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("192.0.2.1:9").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then(|| ip.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_ignores_self_and_garbage() {
        let from: SocketAddr = "10.0.0.9:47801".parse().unwrap();
        record(b"basura", from, "yo");
        let me = serde_json::json!({"odx":1,"info":{"id":"yo","name":"a","os":"linux","kind":"cli","version":"0.4.0"}});
        record(me.to_string().as_bytes(), from, "yo");
        let other = serde_json::json!({"odx":1,"info":{"id":"otro-equipo","name":"b","os":"macos","kind":"desktop","version":"0.4.0","port":47800}});
        record(other.to_string().as_bytes(), from, "yo");
        let l = list();
        assert!(l.iter().all(|d| d.info.id != "yo"));
        let d = l.iter().find(|d| d.info.id == "otro-equipo").unwrap();
        assert_eq!(d.addr, "10.0.0.9:47800");
    }
}
