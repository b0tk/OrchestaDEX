use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Instant;
use tauri::AppHandle;

use crate::logs::emit_log;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshHostEntry {
    pub alias: String,
    pub hostname: String,
    pub user: String,
    pub port: u16,
    pub identity_file: Option<String>,
    pub source: String, // "ssh_config" | "custom"
}

#[derive(Debug, Clone, Serialize)]
pub struct SshTestResult {
    pub ok: bool,
    pub latency_ms: u64,
    pub remote_info: String,
    pub home_dir: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RemoteFsEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SshExecResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}

fn custom_hosts_path() -> Option<PathBuf> {
    crate::workspace::app_data_dir().map(|d| d.join("ssh_hosts.json"))
}

fn ssh_bin() -> String {
    crate::discovery::which_cli("ssh").unwrap_or_else(|| "ssh".to_string())
}

#[cfg(not(target_os = "windows"))]
fn mux_control_path() -> String {
    if let Some(dir) = crate::workspace::app_data_dir() {
        let _ = fs::create_dir_all(&dir);
        return dir.join("mux_%r_%h_%p").to_string_lossy().to_string();
    }
    std::env::temp_dir()
        .join("orchestadex_mux_%r_%h_%p")
        .to_string_lossy()
        .to_string()
}

pub fn parse_ssh_config_text(text: &str) -> Vec<SshHostEntry> {
    let mut hosts = Vec::new();
    let mut current: Option<SshHostEntry> = None;

    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else {
            continue;
        };
        let rest = parts.collect::<Vec<_>>().join(" ");
        if rest.is_empty() {
            continue;
        }

        match key.to_ascii_lowercase().as_str() {
            "host" => {
                if let Some(prev) = current.take() {
                    if !prev.alias.contains('*') && !prev.alias.contains('?') {
                        hosts.push(prev);
                    }
                }
                let first_alias = rest.split_whitespace().next().unwrap_or("").to_string();
                current = Some(SshHostEntry {
                    alias: first_alias.clone(),
                    hostname: first_alias,
                    user: crate::platform::default_user_env()
                        .unwrap_or_else(|| "root".to_string()),
                    port: 22,
                    identity_file: None,
                    source: "ssh_config".to_string(),
                });
            }
            "hostname" => {
                if let Some(ref mut h) = current {
                    h.hostname = rest;
                }
            }
            "user" => {
                if let Some(ref mut h) = current {
                    h.user = rest;
                }
            }
            "port" => {
                if let Some(ref mut h) = current {
                    if let Ok(p) = rest.parse::<u16>() {
                        h.port = p;
                    }
                }
            }
            "identityfile" => {
                if let Some(ref mut h) = current {
                    h.identity_file = Some(rest);
                }
            }
            _ => {}
        }
    }

    if let Some(prev) = current.take() {
        if !prev.alias.contains('*') && !prev.alias.contains('?') {
            hosts.push(prev);
        }
    }

    hosts
}

pub fn list_ssh_hosts() -> Vec<SshHostEntry> {
    let mut hosts = Vec::new();

    if let Some(home) = dirs::home_dir() {
        let cfg = home.join(".ssh").join("config");
        if let Ok(text) = fs::read_to_string(cfg) {
            hosts.extend(parse_ssh_config_text(&text));
        }
    }

    if let Some(custom_path) = custom_hosts_path() {
        if let Ok(raw) = fs::read_to_string(custom_path) {
            if let Ok(customs) = serde_json::from_str::<Vec<SshHostEntry>>(&raw) {
                for c in customs {
                    if !hosts.iter().any(|h| h.alias == c.alias) {
                        hosts.push(c);
                    }
                }
            }
        }
    }

    hosts
}

pub fn save_custom_ssh_host(mut host: SshHostEntry) -> Result<Vec<SshHostEntry>, String> {
    host.source = "custom".to_string();
    let path = custom_hosts_path().ok_or_else(|| "No se pudo resolver ~/.orchestadex".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Error creando ~/.orchestadex: {e}"))?;
    }
    let mut existing: Vec<SshHostEntry> = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    existing.retain(|h| h.alias != host.alias);
    existing.push(host);
    let json = serde_json::to_string_pretty(&existing).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(list_ssh_hosts())
}

pub fn delete_custom_ssh_host(alias: &str) -> Result<Vec<SshHostEntry>, String> {
    let path = custom_hosts_path().ok_or_else(|| "No se pudo resolver ~/.orchestadex".to_string())?;
    let mut existing: Vec<SshHostEntry> = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    existing.retain(|h| h.alias != alias);
    let json = serde_json::to_string_pretty(&existing).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(list_ssh_hosts())
}

pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn base_ssh_args() -> Vec<String> {
    #[allow(unused_mut)]
    let mut args = vec![
        "-o".into(),
        "BatchMode=yes".into(),
        "-o".into(),
        "ConnectTimeout=8".into(),
    ];
    #[cfg(not(target_os = "windows"))]
    {
        args.extend([
            "-o".into(),
            "ControlMaster=auto".into(),
            "-o".into(),
            "ControlPersist=120".into(),
            "-o".into(),
            format!("ControlPath={}", mux_control_path()),
        ]);
    }
    args
}

pub fn validate_ssh_token(s: &str) -> Result<(), String> {
    let clean = s.trim();
    if clean.is_empty()
        || clean.starts_with('-')
        || !clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '@' | '-' | ':'))
    {
        return Err(format!("Destino SSH inválido: {s}"));
    }
    Ok(())
}

/// Resolves extra ssh CLI args + destination for either ~/.ssh/config aliases or custom hosts.
pub fn resolve_ssh_target_args(target: &str) -> Result<(Vec<String>, String), String> {
    validate_ssh_token(target)?;
    let hosts = list_ssh_hosts();
    if let Some(h) = hosts.into_iter().find(|x| x.alias == target && x.source == "custom") {
        validate_ssh_token(&h.hostname)?;
        validate_ssh_token(&h.user)?;
        let mut extra = vec!["-p".into(), h.port.to_string()];
        if let Some(ref id_file) = h.identity_file {
            if !id_file.trim().is_empty() {
                extra.push("-i".into());
                extra.push(id_file.trim().to_string());
            }
        }
        return Ok((extra, format!("{}@{}", h.user, h.hostname)));
    }
    Ok((Vec::new(), target.to_string()))
}

fn build_ssh_cmd_args(target: &str, remote_cmd: &str) -> Result<Vec<String>, String> {
    let (extra, dest) = resolve_ssh_target_args(target)?;
    let mut args = base_ssh_args();
    args.extend(extra);
    args.push("--".into());
    args.push(dest);
    args.push(remote_cmd.to_string());
    Ok(args)
}

pub fn ssh_test_connection(app: &AppHandle, target: &str) -> SshTestResult {
    let started = Instant::now();
    let remote_cmd = "printf '%s\\t%s\\n' \"$(uname -sn)\" \"$HOME\"";
    let args = match build_ssh_cmd_args(target, remote_cmd) {
        Ok(a) => a,
        Err(e) => {
            return SshTestResult {
                ok: false,
                latency_ms: 0,
                remote_info: e,
                home_dir: "/".to_string(),
            }
        }
    };

    let out = crate::platform::sync_command(&ssh_bin(), &[])
        .args(&args)
        .output();
    let latency_ms = started.elapsed().as_millis() as u64;

    match out {
        Ok(o) if o.status.success() => {
            let text = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let mut parts = text.split('\t');
            let remote_info = parts.next().unwrap_or("SSH conectado").to_string();
            let home_dir = parts.next().unwrap_or("/").to_string();
            emit_log(
                app,
                "ok",
                "ssh",
                format!("Conectado a {target} ({latency_ms} ms) — {remote_info}"),
            );
            SshTestResult {
                ok: true,
                latency_ms,
                remote_info,
                home_dir,
            }
        }
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            emit_log(app, "error", "ssh", format!("Fallo SSH {target}: {err}"));
            SshTestResult {
                ok: false,
                latency_ms,
                remote_info: if err.is_empty() {
                    "Error de conexión SSH".to_string()
                } else {
                    err
                },
                home_dir: "/".to_string(),
            }
        }
        Err(e) => SshTestResult {
            ok: false,
            latency_ms,
            remote_info: format!("No se pudo ejecutar ssh: {e}"),
            home_dir: "/".to_string(),
        },
    }
}

pub fn ssh_list_dir(target: &str, remote_path: &str) -> Result<Vec<RemoteFsEntry>, String> {
    let quoted = shell_quote(remote_path);
    let script = format!(
        "python3 -c 'import os,sys; p=sys.argv[1]; \n\
        for n in sorted(os.listdir(p), key=lambda x:(not os.path.isdir(os.path.join(p,x)), x.lower())):\n\
         fp=os.path.join(p,n);\n\
         d=1 if os.path.isdir(fp) else 0;\n\
         s=0 if d else (os.path.getsize(fp) if os.path.exists(fp) else 0);\n\
         print(f\"{{d}}\\t{{s}}\\t{{n}}\")' {quoted} 2>/dev/null || ls -la {quoted}"
    );

    let args = build_ssh_cmd_args(target, &script)?;

    let out = crate::platform::sync_command(&ssh_bin(), &[])
        .args(&args)
        .output()
        .map_err(|e| format!("Error ejecutando ssh: {e}"))?;

    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }

    let text = String::from_utf8_lossy(&out.stdout);
    let base = remote_path.trim_end_matches('/');
    let mut entries = Vec::new();

    for line in text.lines() {
        let cols: Vec<&str> = line.splitn(3, '\t').collect();
        if cols.len() == 3 {
            let is_dir = cols[0] == "1";
            let size = cols[1].parse::<u64>().unwrap_or(0);
            let name = cols[2].to_string();
            if name == "." || name == ".." {
                continue;
            }
            let full = if base.is_empty() {
                format!("/{name}")
            } else {
                format!("{base}/{name}")
            };
            entries.push(RemoteFsEntry {
                name,
                path: full,
                is_dir,
                size,
            });
        }
    }

    Ok(entries)
}

pub fn ssh_read_file(target: &str, remote_path: &str) -> Result<String, String> {
    let quoted = shell_quote(remote_path);
    let cmd = format!("head -c 4194304 -- {quoted}");
    let args = build_ssh_cmd_args(target, &cmd)?;

    let out = crate::platform::sync_command(&ssh_bin(), &[])
        .args(&args)
        .output()
        .map_err(|e| format!("Error leyendo remoto: {e}"))?;

    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    String::from_utf8(out.stdout).map_err(|_| "Archivo binario remoto no editable.".to_string())
}

pub fn ssh_write_file(
    app: &AppHandle,
    target: &str,
    remote_path: &str,
    content: &str,
) -> Result<(), String> {
    let quoted = shell_quote(remote_path);
    let cmd = format!("cat > {quoted}");
    let args = build_ssh_cmd_args(target, &cmd)?;

    let mut child = crate::platform::sync_command(&ssh_bin(), &[])
        .args(&args)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Error iniciando ssh write: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(content.as_bytes())
            .map_err(|e| format!("Error escribiendo stdin SSH: {e}"))?;
    }

    let out = child
        .wait_with_output()
        .map_err(|e| format!("Error esperando ssh: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        emit_log(
            app,
            "error",
            "ssh",
            format!("Error guardando {remote_path} en {target}: {err}"),
        );
        return Err(err);
    }

    emit_log(
        app,
        "ok",
        "ssh",
        format!("Archivo remoto guardado: {target}:{remote_path}"),
    );
    Ok(())
}

pub fn ssh_exec(app: &AppHandle, target: &str, command: &str) -> Result<SshExecResult, String> {
    emit_log(app, "info", "ssh", format!("[{target}] $ {command}"));
    let args = build_ssh_cmd_args(target, command)?;

    let out = crate::platform::sync_command(&ssh_bin(), &[])
        .args(&args)
        .output()
        .map_err(|e| format!("Error ejecutando ssh: {e}"))?;

    let exit_code = out.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();

    if exit_code == 0 {
        emit_log(
            app,
            "ok",
            "ssh",
            format!("[{target}] exit 0 ({} bytes stdout)", stdout.len()),
        );
    } else {
        emit_log(
            app,
            "warn",
            "ssh",
            format!("[{target}] exit {exit_code}: {}", stderr.trim()),
        );
    }

    Ok(SshExecResult {
        exit_code,
        stdout,
        stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_ssh_config() {
        let sample = r#"
# Comentario
Host NovuVitaeRP
    HostName 172.25.100.190
    User root
    Port 22
    IdentityFile ~/.ssh/id_ed25519

Host *
    ServerAliveInterval 60
"#;
        let parsed = parse_ssh_config_text(sample);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].alias, "NovuVitaeRP");
        assert_eq!(parsed[0].hostname, "172.25.100.190");
        assert_eq!(parsed[0].user, "root");
        assert_eq!(parsed[0].port, 22);
    }

    #[test]
    fn test_shell_quote_escapes_single_quotes() {
        assert_eq!(shell_quote("a'b"), "'a'\\''b'");
    }
}
