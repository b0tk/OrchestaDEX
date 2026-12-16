use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

use crate::logs::emit_log;

#[derive(Clone, Serialize)]
struct PtyDataEvent {
    id: String,
    data: String,
}

#[derive(Clone, Serialize)]
struct PtyExitEvent {
    id: String,
}

struct PtySession {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn portable_pty::Child + Send>,
}

#[derive(Clone, Default)]
pub struct TerminalManager {
    sessions: Arc<Mutex<HashMap<String, PtySession>>>,
}

impl TerminalManager {
    pub fn spawn(
        &self,
        app: &AppHandle,
        cwd: Option<String>,
        ssh_target: Option<String>,
        cols: u16,
        rows: u16,
    ) -> Result<String, String> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: rows.max(10),
                cols: cols.max(30),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("Error abriendo PTY: {e}"))?;

        let mut cmd = if let Some(ref target) = ssh_target {
            let (extra, dest) = crate::ssh::resolve_ssh_target_args(target)?;
            let ssh = crate::discovery::which_cli("ssh").unwrap_or_else(|| "ssh".to_string());
            let mut c = CommandBuilder::new(ssh);
            c.arg("-tt");
            for a in extra {
                c.arg(a);
            }
            c.arg("--");
            c.arg(dest);
            c
        } else {
            #[cfg(target_os = "windows")]
            {
                let shell = std::env::var("COMSPEC").unwrap_or_else(|_| "powershell.exe".to_string());
                CommandBuilder::new(shell)
            }
            #[cfg(target_os = "macos")]
            {
                let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_string());
                let mut c = CommandBuilder::new(shell);
                c.arg("-l");
                c
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());
                let mut c = CommandBuilder::new(shell);
                c.arg("-l");
                c
            }
        };

        if let Some(ref dir) = cwd {
            if !dir.trim().is_empty() && ssh_target.is_none() {
                cmd.cwd(dir);
            }
        }
        cmd.env("TERM", "xterm-256color");

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("Error iniciando shell/SSH PTY: {e}"))?;

        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("Error clonando reader PTY: {e}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("Error abriendo writer PTY: {e}"))?;

        let id = Uuid::new_v4().to_string();
        {
            let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(
                id.clone(),
                PtySession {
                    master: pair.master,
                    writer,
                    child,
                },
            );
        }

        if let Some(target) = ssh_target {
            emit_log(app, "info", "terminal", format!("Terminal SSH iniciada: {target}"));
        } else {
            emit_log(app, "info", "terminal", "Terminal local zsh iniciada");
        }

        let app_clone = app.clone();
        let id_clone = id.clone();
        let sessions_ref = self.sessions.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let text = String::from_utf8_lossy(&buf[..n]).to_string();
                        let _ = app_clone.emit(
                            "pty://data",
                            PtyDataEvent {
                                id: id_clone.clone(),
                                data: text,
                            },
                        );
                    }
                }
            }
            let _ = app_clone.emit("pty://exit", PtyExitEvent { id: id_clone.clone() });
            let mut guard = sessions_ref.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(mut s) = guard.remove(&id_clone) {
                let _ = s.child.wait();
            }
        });

        Ok(id)
    }

    pub fn write(&self, id: &str, data: &str) -> Result<(), String> {
        let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let session = guard
            .get_mut(id)
            .ok_or_else(|| "Sesión de terminal no encontrada".to_string())?;
        session
            .writer
            .write_all(data.as_bytes())
            .map_err(|e| format!("Error escribiendo en PTY: {e}"))?;
        session.writer.flush().ok();
        Ok(())
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<(), String> {
        let guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let session = guard
            .get(id)
            .ok_or_else(|| "Sesión de terminal no encontrada".to_string())?;
        session
            .master
            .resize(PtySize {
                rows: rows.max(5),
                cols: cols.max(20),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("Error redimensionando PTY: {e}"))
    }

    pub fn kill(&self, id: &str) {
        let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut session) = guard.remove(id) {
            let _ = session.child.kill();
            let _ = session.child.wait();
        }
    }

    pub fn kill_all(&self) {
        let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        for (_, mut session) in guard.drain() {
            let _ = session.child.kill();
            let _ = session.child.wait();
        }
    }
}
