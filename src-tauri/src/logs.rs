use chrono::Local;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize)]
pub struct WorkLogEntry {
    pub ts: String,
    pub level: String,
    pub source: String,
    pub message: String,
}

pub fn emit_log(app: &AppHandle, level: &str, source: &str, message: impl Into<String>) {
    let entry = WorkLogEntry {
        ts: Local::now().format("%H:%M:%S").to_string(),
        level: level.to_string(),
        source: source.to_string(),
        message: message.into(),
    };
    let _ = app.emit("logs://event", &entry);
}
