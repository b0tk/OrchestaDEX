//! Discord Rich Presence. Opcional y tolerante a fallos: si Discord no está abierto, no hace nada.
//! Solo muestra texto genérico (nunca proyectos, rutas ni conversaciones).
//! El hilo duerme bloqueado en un canal: sin sondeo constante, casi 0 de RAM/CPU.
use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

/// Application ID de discord.com/developers. Mientras sea el marcador no se conecta;
/// también se puede fijar con la variable de entorno `ORCHESTADEX_DISCORD_APP_ID`.
const CLIENT_ID: &str = "PENDING_DISCORD_APP_ID";
const REPO_URL: &str = "https://github.com/b0tk/OrchestaDEX";

enum Msg {
    Stop,
    State(String),
}

static TX: Mutex<Option<Sender<Msg>>> = Mutex::new(None);

fn client_id() -> Option<String> {
    let id = std::env::var("ORCHESTADEX_DISCORD_APP_ID")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| CLIENT_ID.to_string());
    (!id.starts_with("PENDING")).then_some(id)
}

fn activity_for(state: &str, start: i64) -> activity::Activity<'_> {
    activity::Activity::new()
        .details("Orquestador multi-IA")
        .state(state)
        .timestamps(activity::Timestamps::new().start(start))
        .buttons(vec![activity::Button::new("Ver en GitHub", REPO_URL)])
}

/// Arranca la presencia en un hilo propio. No bloquea el arranque de la app.
pub fn start(enabled: bool) {
    let Some(id) = client_id().filter(|_| enabled) else {
        return;
    };
    let mut slot = match TX.lock() {
        Ok(s) => s,
        Err(_) => return,
    };
    if slot.is_some() {
        return;
    }
    let (tx, rx) = mpsc::channel::<Msg>();
    *slot = Some(tx);
    drop(slot);
    thread::spawn(move || {
        let start = chrono::Utc::now().timestamp();
        let mut state = String::from("Claude · ChatGPT · Gemini");
        let Ok(mut client) = DiscordIpcClient::new(&id) else {
            return;
        };
        let mut connected = false;
        loop {
            if !connected && client.connect().is_ok() {
                connected = client.set_activity(activity_for(&state, start)).is_ok();
            }
            // Conectado: duerme hasta un mensaje. Desconectado: reintenta cada 30 s.
            let wait = Duration::from_secs(if connected { 3600 } else { 30 });
            match rx.recv_timeout(wait) {
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(Msg::State(s)) => {
                    state = s;
                    if connected {
                        connected = client.set_activity(activity_for(&state, start)).is_ok();
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        if connected {
            let _ = client.clear_activity();
            let _ = client.close();
        }
    });
}

/// Cambia el texto de estado (p. ej. «Trabajando en bucle»). Silencioso si no está activa.
pub fn set_state(text: &str) {
    if let Ok(slot) = TX.lock() {
        if let Some(tx) = slot.as_ref() {
            let _ = tx.send(Msg::State(text.chars().take(60).collect()));
        }
    }
}

/// Detiene la presencia (al cerrar o al desactivarla en Ajustes).
pub fn stop() {
    if let Ok(mut slot) = TX.lock() {
        if let Some(tx) = slot.take() {
            let _ = tx.send(Msg::Stop);
        }
    }
}
