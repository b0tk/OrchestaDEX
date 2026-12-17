//! Comandos de la app para la versión 0.4: modos de acceso, equipos
//! enlazados (escritorios, CLI y teléfono) y xtool. La lógica vive en el
//! crate compartido `odx-core`, que también usa `orchestadex-cli`.

use odx_core::{client, discovery, identity, peers, registry, runner, server, settings, xtool};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

use crate::logs::emit_log;

#[derive(Serialize)]
pub struct DiscoveredView {
    pub id: String,
    pub name: String,
    pub os: String,
    pub kind: String,
    pub version: String,
    pub addr: String,
    pub same_account: bool,
    pub paired: bool,
}

#[derive(Serialize)]
pub struct LinkStatus {
    pub running: bool,
    pub port: u16,
    pub code: Option<String>,
    pub code_ttl: u64,
    pub lan_ip: Option<String>,
    pub phone_url: Option<String>,
    pub device: identity::DeviceInfo,
    pub account: Option<String>,
    pub mode: String,
    pub autostart: bool,
    pub peers: Vec<peers::PeerView>,
    pub discovered: Vec<DiscoveredView>,
}

fn me() -> identity::DeviceIdentity {
    identity::load_or_create("desktop")
}

fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> impl std::future::Future<Output = Result<T, String>> {
    async move {
        tokio::task::spawn_blocking(f)
            .await
            .map_err(|e| e.to_string())?
    }
}

/// Conecta los eventos del núcleo con la interfaz. Se llama en `setup`.
pub fn init(app: &AppHandle) {
    let a = app.clone();
    runner::set_listener(Box::new(move |task, chunk| {
        let _ = a.emit("link://task", json!({ "task": task, "chunk": chunk }));
    }));
    let a = app.clone();
    server::set_event_listener(Box::new(move |kind, payload| {
        let _ = a.emit("link://event", json!({ "kind": kind, "payload": payload }));
    }));
    if settings::load().link_autostart {
        if let Err(e) = start_link() {
            emit_log(
                app,
                "warn",
                "link",
                format!("No se pudo iniciar el enlace: {e}"),
            );
        }
    }
}

fn start_link() -> Result<(), String> {
    let s = settings::load();
    let ident = me();
    server::start(ident, s.link_port)?;
    let port = s.link_port;
    discovery::start(move || me().info(Some(port)))?;
    Ok(())
}

pub fn status() -> LinkStatus {
    let s = settings::load();
    let ident = me();
    let srv = server::current();
    let (code, ttl) = srv
        .as_ref()
        .and_then(|st| st.active_code())
        .map(|(c, t)| (Some(c), t))
        .unwrap_or((None, 0));
    let my_hash = ident.account.as_deref().map(identity::account_hash);
    let paired_ids: Vec<String> = peers::list().into_iter().map(|p| p.id).collect();
    let lan_ip = discovery::local_ip();
    LinkStatus {
        running: srv.is_some(),
        port: s.link_port,
        code,
        code_ttl: ttl,
        phone_url: lan_ip
            .as_ref()
            .filter(|_| srv.is_some())
            .map(|ip| format!("http://{}", server::format_addr(ip, s.link_port))),
        lan_ip,
        device: ident.info(Some(s.link_port)),
        account: ident.account.clone(),
        mode: s.access_mode.as_str().to_string(),
        autostart: s.link_autostart,
        peers: peers::views(my_hash.as_deref()),
        discovered: discovery::list()
            .into_iter()
            .map(|d| DiscoveredView {
                same_account: my_hash.is_some() && d.info.account_hash == my_hash,
                paired: paired_ids.contains(&d.info.id),
                id: d.info.id,
                name: d.info.name,
                os: d.info.os,
                kind: d.info.kind,
                version: d.info.version,
                addr: d.addr,
            })
            .collect(),
    }
}

#[tauri::command]
pub fn access_mode_get() -> String {
    settings::load().access_mode.as_str().to_string()
}

#[tauri::command]
pub fn access_mode_set(app: AppHandle, mode: String) -> Result<String, String> {
    let m = settings::AccessMode::parse(&mode).ok_or("Modo inválido (turbo | cauteloso)")?;
    settings::update(|s| s.access_mode = m)?;
    emit_log(
        &app,
        "info",
        "acceso",
        format!("Modo de acceso: {}", m.as_str()),
    );
    Ok(m.as_str().to_string())
}

#[tauri::command]
pub fn link_status() -> LinkStatus {
    status()
}

#[tauri::command]
pub fn link_start(app: AppHandle, autostart: Option<bool>) -> Result<LinkStatus, String> {
    if let Some(a) = autostart {
        settings::update(|s| s.link_autostart = a)?;
    }
    start_link()?;
    emit_log(&app, "ok", "link", "Enlace de equipos activo");
    Ok(status())
}

#[tauri::command]
pub fn link_stop(app: AppHandle) -> LinkStatus {
    server::stop();
    discovery::stop();
    let _ = settings::update(|s| s.link_autostart = false);
    emit_log(&app, "info", "link", "Enlace de equipos detenido");
    status()
}

#[tauri::command]
pub fn link_new_code() -> Result<LinkStatus, String> {
    if server::current().is_none() {
        start_link()?;
    }
    server::current()
        .ok_or("El enlace no está activo")?
        .new_code();
    Ok(status())
}

#[tauri::command]
pub async fn link_pair(addr: String, code: String) -> Result<peers::PeerView, String> {
    blocking(move || {
        let port = settings::load().link_port;
        let p = client::pair(&addr, &code, &me().info(Some(port)))?;
        let my_hash = me().account.as_deref().map(identity::account_hash);
        peers::views(my_hash.as_deref())
            .into_iter()
            .find(|v| v.id == p.id)
            .ok_or_else(|| "Enlace guardado pero no encontrado".to_string())
    })
    .await
}

#[tauri::command]
pub async fn link_unpair(peer_id: String) -> Result<(), String> {
    blocking(move || {
        let _ = client::call(&peer_id, &me().id, "unpair", json!({}));
        peers::remove(&peer_id)
    })
    .await
}

#[tauri::command]
pub async fn link_call(
    peer_id: String,
    op: String,
    payload: Option<Value>,
) -> Result<Value, String> {
    blocking(move || client::call(&peer_id, &me().id, &op, payload.unwrap_or(json!({})))).await
}

#[tauri::command]
pub fn link_set_profile(
    name: Option<String>,
    account: Option<String>,
) -> Result<LinkStatus, String> {
    let mut ident = me();
    if let Some(n) = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()) {
        ident.name = n;
    }
    if let Some(a) = account {
        let a = a.trim().trim_start_matches('@').to_string();
        ident.account = (!a.is_empty()).then_some(a);
    }
    identity::save(&ident)?;
    Ok(status())
}

#[tauri::command]
pub async fn link_registry_sync() -> Result<Vec<registry::RegisteredDevice>, String> {
    blocking(|| {
        let port = settings::load().link_port;
        registry::sync(&me().info(Some(port)))
    })
    .await
}

/// Trae una conversación de otro equipo y la guarda aquí (con un id nuevo).
#[tauri::command]
pub async fn link_import_conversation(
    peer_id: String,
    conversation_id: String,
) -> Result<String, String> {
    blocking(move || {
        let peer = peers::get(&peer_id).ok_or("Equipo no enlazado")?;
        let conv = client::call(
            &peer_id,
            &me().id,
            "conversation",
            json!({ "id": conversation_id }),
        )?;
        let mut saved: crate::conversations::SavedConversation =
            serde_json::from_value(conv).map_err(|e| format!("Conversación inválida: {e}"))?;
        saved.id = format!(
            "{}-{}",
            peer.id.chars().take(8).collect::<String>(),
            saved.id
        );
        if !saved.title.contains(&peer.name) {
            saved.title = format!("{} · {}", saved.title, peer.name);
        }
        let id = saved.id.clone();
        crate::conversations::save_conversation(saved)?;
        Ok(id)
    })
    .await
}

#[tauri::command]
pub fn xtool_status() -> xtool::XtoolStatus {
    xtool::status()
}

#[tauri::command]
pub async fn xtool_install(app: AppHandle) -> Result<xtool::XtoolStatus, String> {
    let a = app.clone();
    let res =
        blocking(move || xtool::install(&|m| emit_log(&a, "info", "xtool", m.to_string()))).await;
    match &res {
        Ok(_) => emit_log(&app, "ok", "xtool", "xtool instalado"),
        Err(e) => emit_log(&app, "error", "xtool", e.clone()),
    }
    let _ = app.emit("xtool://status", xtool::status());
    res
}

#[tauri::command]
pub fn xtool_command(action: String, arg: Option<String>) -> Result<String, String> {
    xtool::command_for(&action, arg.as_deref())
}
