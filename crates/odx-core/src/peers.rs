use serde::{Deserialize, Serialize};
use std::sync::Mutex;

use crate::crypto::{key_from_b64, Key};
use crate::paths::{data_dir, read_json, write_private};

/// Equipo enlazado (escritorio, servidor CLI o teléfono).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub os: String,
    pub kind: String,
    /// host:puerto donde escucha su enlace (vacío para teléfonos).
    #[serde(default)]
    pub addr: String,
    #[serde(default)]
    pub account_hash: Option<String>,
    /// Clave compartida de 256 bits en base64. Nunca se muestra en la UI.
    pub key: String,
    pub paired_at: u64,
    #[serde(default)]
    pub last_seen: u64,
}

/// Vista pública de un equipo enlazado (sin la clave).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerView {
    pub id: String,
    pub name: String,
    pub os: String,
    pub kind: String,
    pub addr: String,
    pub same_account: bool,
    pub paired_at: u64,
    pub last_seen: u64,
}

static LOCK: Mutex<()> = Mutex::new(());

fn path() -> std::path::PathBuf {
    data_dir().join("peers.json")
}

pub fn list() -> Vec<Peer> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    read_json(&path())
}

fn save(peers: &[Peer]) -> Result<(), String> {
    write_private(
        &path(),
        &serde_json::to_string_pretty(peers).map_err(|e| e.to_string())?,
    )
}

pub fn upsert(peer: Peer) -> Result<(), String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut peers: Vec<Peer> = read_json(&path());
    peers.retain(|p| p.id != peer.id);
    peers.push(peer);
    save(&peers)
}

pub fn remove(id: &str) -> Result<(), String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut peers: Vec<Peer> = read_json(&path());
    peers.retain(|p| p.id != id);
    save(&peers)
}

pub fn touch(id: &str, addr: Option<String>) {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut peers: Vec<Peer> = read_json(&path());
    let mut changed = false;
    for p in peers.iter_mut().filter(|p| p.id == id) {
        p.last_seen = crate::now_secs();
        if let Some(a) = addr.clone() {
            if !a.is_empty() {
                p.addr = a;
            }
        }
        changed = true;
    }
    if changed {
        let _ = save(&peers);
    }
}

pub fn get(id: &str) -> Option<Peer> {
    list().into_iter().find(|p| p.id == id)
}

/// Busca por id, nombre (sin mayúsculas) o prefijo de id.
pub fn find(query: &str) -> Option<Peer> {
    let q = query.trim().to_lowercase();
    let peers = list();
    peers
        .iter()
        .find(|p| p.id == query || p.name.to_lowercase() == q)
        .or_else(|| peers.iter().find(|p| p.id.starts_with(&q)))
        .cloned()
}

pub fn key_of(id: &str) -> Option<Key> {
    get(id).and_then(|p| key_from_b64(&p.key))
}

pub fn views(my_account_hash: Option<&str>) -> Vec<PeerView> {
    list()
        .into_iter()
        .map(|p| PeerView {
            same_account: matches!((my_account_hash, p.account_hash.as_deref()), (Some(a), Some(b)) if a == b),
            id: p.id,
            name: p.name,
            os: p.os,
            kind: p.kind,
            addr: p.addr,
            paired_at: p.paired_at,
            last_seen: p.last_seen,
        })
        .collect()
}
