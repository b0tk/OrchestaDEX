//! Discord Rich Presence. Opcional y tolerante a fallos: si Discord no está abierto, no hace nada.
use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use std::sync::mpsc::{self, Sender, TryRecvError};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

/// Pendiente: Application ID de discord.com/developers. Mientras sea el marcador, no se conecta.
const CLIENT_ID: &str = "PENDING_DISCORD_APP_ID";
const REPO_URL: &str = "https://github.com/b0tk/OrchestaDEX";

static STOP_TX: Mutex<Option<Sender<()>>> = Mutex::new(None);

/// Arranca la presencia en un hilo propio. No bloquea el arranque de la app.
pub fn start(enabled: bool) {
    if !enabled || CLIENT_ID.starts_with("PENDING") {
        return;
    }
    let (tx, rx) = mpsc::channel::<()>();
    if let Ok(mut slot) = STOP_TX.lock() {
        *slot = Some(tx);
    }
    thread::spawn(move || {
        let mut client = DiscordIpcClient::new(CLIENT_ID);
        let mut connected = false;
        loop {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                _ => break,
            }
            if !connected {
                // Reintenta sin ruido: Discord puede abrirse después que OrchestaDex.
                connected = client.connect().is_ok();
                if connected {
                    let _ = client.set_activity(
                        activity::Activity::new()
                            .details("Orquestador multi-IA")
                            .state("Claude · ChatGPT · Gemini")
                            .buttons(vec![activity::Button::new("Ver en GitHub", REPO_URL)]),
                    );
                }
            }
            thread::sleep(Duration::from_secs(if connected { 5 } else { 15 }));
        }
        if connected {
            let _ = client.clear_activity();
            let _ = client.close();
        }
    });
}

/// Detiene la presencia al cerrar la app. Silencioso si nunca se inició.
pub fn stop() {
    if let Ok(mut slot) = STOP_TX.lock() {
        if let Some(tx) = slot.take() {
            let _ = tx.send(());
        }
    }
}
