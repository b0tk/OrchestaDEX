//! Servidor del enlace: HTTP en la red local, con todo el contenido útil
//! cifrado de extremo a extremo (XSalsa20-Poly1305).
//!
//! Rutas:
//! - `GET /` → control remoto para el teléfono (página web).
//! - `GET /nacl.js` → tweetnacl (cifrado en el navegador).
//! - `GET /api/hello` → identidad pública del equipo (sin secretos).
//! - `POST /api/rpc` → `{k, n, c}`: `k` = "code" al enlazar o el id del equipo
//!   ya enlazado; `n`/`c` = nonce y mensaje cifrados.

use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use crate::crypto::{self, Key};
use crate::identity::DeviceIdentity;
use crate::peers::{self, Peer};
use crate::runner::{self, TaskRequest};
use crate::settings;

const REMOTE_HTML: &str = include_str!("../assets/remote.html");
const NACL_JS: &str = include_str!("../assets/nacl-fast.min.js");
const CODE_TTL: Duration = Duration::from_secs(15 * 60);
const MAX_CODE_FAILURES: u32 = 5;
const MAX_SKEW_SECS: u64 = 300;
const MAX_BODY: u64 = 2_000_000;

struct Pairing {
    code: String,
    key: Key,
    expires: Instant,
    failures: u32,
}

pub struct ServerState {
    pub ident: RwLock<DeviceIdentity>,
    pub port: u16,
    pairing: Mutex<Option<Pairing>>,
    seen: Mutex<(HashSet<String>, VecDeque<String>)>,
    stop: AtomicBool,
}

type EventListener = Box<dyn Fn(&str, &Value) + Send + Sync>;

fn event_listener() -> &'static Mutex<Option<EventListener>> {
    static L: OnceLock<Mutex<Option<EventListener>>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(None))
}

/// La app de escritorio recibe aquí "paired", "unpaired", "mode".
pub fn set_event_listener(f: EventListener) {
    *event_listener().lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
}

fn emit(kind: &str, payload: Value) {
    if let Some(f) = event_listener()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
    {
        f(kind, &payload);
    }
}

fn running() -> &'static Mutex<Option<Arc<ServerState>>> {
    static R: OnceLock<Mutex<Option<Arc<ServerState>>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(None))
}

pub fn current() -> Option<Arc<ServerState>> {
    running().lock().unwrap_or_else(|e| e.into_inner()).clone()
}

impl ServerState {
    /// Crea un código nuevo (válido 15 minutos, sirve para varios equipos).
    pub fn new_code(&self) -> String {
        let code = crypto::new_link_code();
        *self.pairing.lock().unwrap_or_else(|e| e.into_inner()) = Some(Pairing {
            key: crypto::key_from_code(&code),
            code: code.clone(),
            expires: Instant::now() + CODE_TTL,
            failures: 0,
        });
        code
    }

    pub fn active_code(&self) -> Option<(String, u64)> {
        let guard = self.pairing.lock().unwrap_or_else(|e| e.into_inner());
        guard.as_ref().and_then(|p| {
            let now = Instant::now();
            (p.expires > now).then(|| (p.code.clone(), (p.expires - now).as_secs()))
        })
    }

    pub fn clear_code(&self) {
        *self.pairing.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    fn fresh_rid(&self, rid: &str) -> bool {
        let mut guard = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        if rid.len() < 8 || guard.0.contains(rid) {
            return false;
        }
        guard.0.insert(rid.to_string());
        guard.1.push_back(rid.to_string());
        if guard.1.len() > 4096 {
            if let Some(old) = guard.1.pop_front() {
                guard.0.remove(&old);
            }
        }
        true
    }
}

/// Arranca el servidor en segundo plano. Si ya está corriendo lo devuelve.
pub fn start(ident: DeviceIdentity, port: u16) -> Result<Arc<ServerState>, String> {
    if let Some(s) = current() {
        return Ok(s);
    }
    let server = tiny_http::Server::http(("0.0.0.0", port))
        .map_err(|e| format!("No se pudo abrir el puerto {port}: {e}"))?;
    let state = Arc::new(ServerState {
        ident: RwLock::new(ident),
        port,
        pairing: Mutex::new(None),
        seen: Mutex::new((HashSet::new(), VecDeque::new())),
        stop: AtomicBool::new(false),
    });
    *running().lock().unwrap_or_else(|e| e.into_inner()) = Some(state.clone());
    let st = state.clone();
    std::thread::spawn(move || {
        while !st.stop.load(Ordering::Relaxed) {
            match server.recv_timeout(Duration::from_millis(400)) {
                Ok(Some(req)) => {
                    let st2 = st.clone();
                    std::thread::spawn(move || handle(&st2, req));
                }
                Ok(None) => {}
                Err(_) => break,
            }
        }
    });
    Ok(state)
}

pub fn stop() {
    if let Some(s) = running().lock().unwrap_or_else(|e| e.into_inner()).take() {
        s.stop.store(true, Ordering::Relaxed);
    }
}

fn header(name: &str, value: &str) -> tiny_http::Header {
    tiny_http::Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("cabecera válida")
}

fn respond(req: tiny_http::Request, status: u16, ctype: &str, body: String) {
    let resp = tiny_http::Response::from_string(body)
        .with_status_code(status)
        .with_header(header("Content-Type", ctype))
        .with_header(header("Cache-Control", "no-store"))
        .with_header(header("X-Content-Type-Options", "nosniff"))
        .with_header(header("Referrer-Policy", "no-referrer"));
    let _ = req.respond(resp);
}

fn respond_json(req: tiny_http::Request, status: u16, body: Value) {
    respond(
        req,
        status,
        "application/json; charset=utf-8",
        body.to_string(),
    );
}

#[derive(Deserialize)]
struct Envelope {
    k: String,
    n: String,
    c: String,
}

fn handle(state: &Arc<ServerState>, mut req: tiny_http::Request) {
    let url = req.url().split('?').next().unwrap_or("/").to_string();
    let method = req.method().clone();
    let remote_ip = req
        .remote_addr()
        .map(|a| a.ip().to_string())
        .unwrap_or_default();

    match (method, url.as_str()) {
        (tiny_http::Method::Get, "/") | (tiny_http::Method::Get, "/m") => {
            let resp = tiny_http::Response::from_string(REMOTE_HTML)
                .with_header(header("Content-Type", "text/html; charset=utf-8"))
                .with_header(header("Cache-Control", "no-store"))
                .with_header(header(
                    "Content-Security-Policy",
                    "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; connect-src 'self'; img-src 'self' data:",
                ));
            let _ = req.respond(resp);
        }
        (tiny_http::Method::Get, "/nacl.js") => respond(
            req,
            200,
            "application/javascript; charset=utf-8",
            NACL_JS.to_string(),
        ),
        (tiny_http::Method::Get, "/api/hello") => {
            let ident = state
                .ident
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            let mut info = serde_json::to_value(ident.info(Some(state.port))).unwrap_or(json!({}));
            info["pairing_open"] = json!(state.active_code().is_some());
            info["odx"] = json!(1);
            respond_json(req, 200, info);
        }
        (tiny_http::Method::Post, "/api/rpc") => {
            let mut body = String::new();
            if req
                .as_reader()
                .take(MAX_BODY)
                .read_to_string(&mut body)
                .is_err()
            {
                return respond_json(req, 400, json!({"error": "cuerpo inválido"}));
            }
            match handle_rpc(state, &body, &remote_ip) {
                Ok((key, value)) => {
                    let (n, c) = crypto::seal(&key, value.to_string().as_bytes());
                    respond_json(req, 200, json!({ "n": n, "c": c }));
                }
                Err((status, msg)) => respond_json(req, status, json!({ "error": msg })),
            }
        }
        _ => respond_json(req, 404, json!({"error": "no encontrado"})),
    }
}

type RpcError = (u16, String);

fn handle_rpc(
    state: &Arc<ServerState>,
    body: &str,
    remote_ip: &str,
) -> Result<(Key, Value), RpcError> {
    let env: Envelope =
        serde_json::from_str(body).map_err(|_| (400, "mensaje inválido".to_string()))?;

    let (key, peer_id) = if env.k == "code" {
        let guard = state.pairing.lock().unwrap_or_else(|e| e.into_inner());
        match guard.as_ref() {
            Some(p) if p.expires > Instant::now() => (p.key, None),
            _ => {
                return Err((
                    401,
                    "No hay un código de enlace activo en este equipo.".into(),
                ))
            }
        }
    } else {
        let key = peers::key_of(&env.k).ok_or((401, "Equipo no enlazado.".to_string()))?;
        (key, Some(env.k.clone()))
    };

    let plain = match crypto::open(&key, &env.n, &env.c) {
        Ok(p) => p,
        Err(e) => {
            if peer_id.is_none() {
                let mut guard = state.pairing.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(p) = guard.as_mut() {
                    p.failures += 1;
                    if p.failures >= MAX_CODE_FAILURES {
                        *guard = None; // demasiados intentos: el código deja de servir
                    }
                }
            }
            return Err((401, e));
        }
    };
    let msg: Value =
        serde_json::from_slice(&plain).map_err(|_| (400, "mensaje inválido".to_string()))?;

    let ts = msg.get("ts").and_then(Value::as_u64).unwrap_or(0);
    let now = crate::now_secs();
    if ts.abs_diff(now) > MAX_SKEW_SECS {
        return Err((400, "Reloj desincronizado o mensaje repetido.".into()));
    }
    let rid = msg.get("rid").and_then(Value::as_str).unwrap_or("");
    if !state.fresh_rid(rid) {
        return Err((400, "Mensaje repetido.".into()));
    }

    let op = msg.get("op").and_then(Value::as_str).unwrap_or("");
    if let Some(pid) = &peer_id {
        peers::touch(pid, None);
    }
    let result = match (op, &peer_id) {
        ("pair", None) => op_pair(state, &msg, remote_ip),
        (_, None) => Err("Primero enlaza este equipo con el código.".to_string()),
        (op, Some(pid)) => dispatch(state, op, &msg, pid),
    };
    let value = match result {
        Ok(v) => json!({ "ok": true, "data": v }),
        Err(e) => json!({ "ok": false, "error": e }),
    };
    Ok((key, value))
}

fn op_pair(state: &Arc<ServerState>, msg: &Value, remote_ip: &str) -> Result<Value, String> {
    let dev = msg.get("device").cloned().unwrap_or(json!({}));
    let id = dev
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if id.len() < 8 {
        return Err("Identificador de equipo inválido.".into());
    }
    let s = |k: &str| dev.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let port = dev.get("port").and_then(Value::as_u64).unwrap_or(0);
    let peer_key = crypto::random_key();
    let peer = Peer {
        id: id.clone(),
        name: if s("name").is_empty() {
            "Equipo".into()
        } else {
            s("name")
        },
        os: s("os"),
        kind: if s("kind").is_empty() {
            "desktop".into()
        } else {
            s("kind")
        },
        addr: if port > 0 && !remote_ip.is_empty() {
            format_addr(remote_ip, port as u16)
        } else {
            String::new()
        },
        account_hash: dev
            .get("account_hash")
            .and_then(Value::as_str)
            .map(str::to_string),
        key: crypto::key_to_b64(&peer_key),
        paired_at: crate::now_secs(),
        last_seen: crate::now_secs(),
    };
    peers::upsert(peer.clone())?;
    emit(
        "paired",
        json!({ "id": peer.id, "name": peer.name, "kind": peer.kind }),
    );
    let ident = state
        .ident
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    Ok(json!({
        "device": ident.info(Some(state.port)),
        "peer_key": crypto::key_to_b64(&peer_key),
    }))
}

pub fn format_addr(ip: &str, port: u16) -> String {
    if ip.contains(':') {
        format!("[{ip}]:{port}")
    } else {
        format!("{ip}:{port}")
    }
}

fn str_field(msg: &Value, k: &str) -> Option<String> {
    msg.get(k)
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.is_empty())
}

fn dispatch(
    state: &Arc<ServerState>,
    op: &str,
    msg: &Value,
    peer_id: &str,
) -> Result<Value, String> {
    let origin = peers::get(peer_id).map(|p| p.name);
    match op {
        "ping" => Ok(json!({ "pong": crate::now_secs() })),
        "info" => {
            let ident = state
                .ident
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            let s = settings::load();
            Ok(json!({
                "device": ident.info(Some(state.port)),
                "mode": s.access_mode.as_str(),
                "default_project": s.default_project,
                "providers": runner::available_providers(),
                "projects": recent_projects(),
            }))
        }
        "chat" | "run" => {
            let req = TaskRequest {
                prompt: str_field(msg, "prompt").unwrap_or_default(),
                provider: str_field(msg, "provider"),
                model: str_field(msg, "model"),
                project: if op == "chat" {
                    None
                } else {
                    str_field(msg, "project")
                },
                mode: if op == "chat" {
                    Some("chat".into())
                } else {
                    str_field(msg, "mode")
                },
                origin,
            };
            let view = runner::start(req, settings::load().access_mode)?;
            Ok(serde_json::to_value(view).unwrap_or(json!({})))
        }
        "task" => {
            let id = str_field(msg, "id").ok_or("Falta id")?;
            let from = msg.get("from").and_then(Value::as_u64).unwrap_or(0) as usize;
            let (view, out) = runner::status(&id, from).ok_or("Tarea no encontrada")?;
            Ok(json!({ "task": view, "output": out }))
        }
        "tasks" => Ok(serde_json::to_value(runner::list()).unwrap_or(json!([]))),
        "cancel" => {
            let id = str_field(msg, "id").ok_or("Falta id")?;
            Ok(json!({ "cancelled": runner::cancel(&id) }))
        }
        "set_mode" => {
            let mode = str_field(msg, "mode")
                .and_then(|m| settings::AccessMode::parse(&m))
                .ok_or("Modo inválido (turbo | cauteloso)")?;
            settings::update(|s| s.access_mode = mode)?;
            emit("mode", json!({ "mode": mode.as_str() }));
            Ok(json!({ "mode": mode.as_str() }))
        }
        "conversations" => Ok(json!(list_conversations())),
        "conversation" => {
            let id = str_field(msg, "id").ok_or("Falta id")?;
            load_conversation(&id)
        }
        "unpair" => {
            peers::remove(peer_id)?;
            emit("unpaired", json!({ "id": peer_id }));
            Ok(json!({ "removed": true }))
        }
        other => Err(format!("Operación no soportada: {other}")),
    }
}

fn recent_projects() -> Vec<String> {
    crate::paths::read_json::<Vec<String>>(&crate::paths::data_dir().join("projects.json"))
}

fn safe_id(id: &str) -> Option<String> {
    let ok = !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    ok.then(|| id.to_string())
}

/// Resumen de las conversaciones guardadas (~/.orchestadex/conversations).
pub fn list_conversations() -> Vec<Value> {
    let dir = crate::paths::data_dir().join("conversations");
    let mut out: Vec<Value> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().map(|x| x == "json").unwrap_or(false))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|s| serde_json::from_str::<Value>(&s).ok())
        .map(|v| {
            json!({
                "id": v.get("id"),
                "title": v.get("title"),
                "project_path": v.get("project_path"),
                "updated_at": v.get("updated_at"),
                "message_count": v.get("messages").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0),
            })
        })
        .collect();
    out.sort_by(|a, b| {
        b["updated_at"]
            .as_str()
            .unwrap_or("")
            .cmp(a["updated_at"].as_str().unwrap_or(""))
    });
    out.truncate(200);
    out
}

pub fn load_conversation(id: &str) -> Result<Value, String> {
    let id = safe_id(id).ok_or("Id inválido")?;
    let path = crate::paths::data_dir()
        .join("conversations")
        .join(format!("{id}.json"));
    let s = std::fs::read_to_string(path).map_err(|_| "Conversación no encontrada".to_string())?;
    serde_json::from_str(&s).map_err(|e| e.to_string())
}
