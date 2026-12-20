//! Modo de acceso de la IA (turbo | cauteloso). Antes vivía junto al enlace
//! de equipos, que se retiró en 0.5.2 para ahorrar memoria y superficie.

use odx_core::settings;
use tauri::AppHandle;

use crate::logs::emit_log;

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
pub fn xtool_status() -> odx_core::xtool::XtoolStatus {
    odx_core::xtool::status()
}

#[tauri::command]
pub async fn xtool_install(app: AppHandle) -> Result<odx_core::xtool::XtoolStatus, String> {
    use tauri::Emitter;
    let a = app.clone();
    let res = tokio::task::spawn_blocking(move || {
        odx_core::xtool::install(&|m| emit_log(&a, "info", "xtool", m.to_string()))
    })
    .await
    .map_err(|e| e.to_string())?;
    match &res {
        Ok(_) => emit_log(&app, "ok", "xtool", "xtool instalado"),
        Err(e) => emit_log(&app, "error", "xtool", e.clone()),
    }
    let _ = app.emit("xtool://status", odx_core::xtool::status());
    res
}

#[tauri::command]
pub fn xtool_command(action: String, arg: Option<String>) -> Result<String, String> {
    odx_core::xtool::command_for(&action, arg.as_deref())
}
