//! Tareas de IA lanzadas desde otro equipo (teléfono, otro escritorio o la CLI).
//!
//! Se ejecutan con las CLIs ya instaladas (claude, codex, gemini) y respetan el
//! modo de acceso:
//! - turbo: acceso completo, la IA aplica los cambios sin preguntar y termina
//!   con un resumen.
//! - cauteloso: la IA no toca archivos; propone cada cambio y la persona decide
//!   aplicarlo (modo `apply`, que re-ejecuta con permiso para ese encargo).
//! - chat: conversación normal, sin herramientas.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};

const MAX_OUTPUT: usize = 1_000_000;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RunMode {
    Turbo,
    Cauteloso,
    /// Aplicar una propuesta aprobada por la persona (permiso puntual).
    Apply,
    Chat,
}

impl RunMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "turbo" => Some(Self::Turbo),
            "cauteloso" | "cautious" => Some(Self::Cauteloso),
            "apply" | "aplicar" => Some(Self::Apply),
            "chat" => Some(Self::Chat),
            _ => None,
        }
    }
    fn writes(&self) -> bool {
        matches!(self, Self::Turbo | Self::Apply)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskRequest {
    pub prompt: String,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    /// Quién lo pidió (nombre del equipo), para mostrarlo.
    #[serde(default)]
    pub origin: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskView {
    pub id: String,
    pub prompt: String,
    pub provider: String,
    pub project: Option<String>,
    pub mode: RunMode,
    pub status: String, // running | done | error | cancelled
    pub origin: Option<String>,
    pub started: u64,
    pub finished: Option<u64>,
    pub output_len: usize,
}

struct Task {
    view: TaskView,
    output: String,
    child: Option<Arc<Mutex<Child>>>,
}

type Listener = Box<dyn Fn(&TaskView, &str) + Send + Sync>;

fn tasks() -> &'static Mutex<HashMap<String, Task>> {
    static T: OnceLock<Mutex<HashMap<String, Task>>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(HashMap::new()))
}

fn listener() -> &'static Mutex<Option<Listener>> {
    static L: OnceLock<Mutex<Option<Listener>>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(None))
}

/// La app de escritorio se suscribe para mostrar las tareas remotas en vivo.
pub fn set_listener(f: Listener) {
    *listener().lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
}

fn notify(view: &TaskView, chunk: &str) {
    if let Some(f) = listener()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
    {
        f(view, chunk);
    }
}

fn extra_bin_dirs() -> Vec<PathBuf> {
    let mut dirs_out = Vec::new();
    if let Some(home) = dirs::home_dir() {
        for rel in [
            ".orchestadex/node/bin",
            ".orchestadex/bin",
            ".local/bin",
            ".npm-global/bin",
            ".claude/local",
            ".gemini/bin",
            ".cargo/bin",
            ".swiftly/bin",
        ] {
            dirs_out.push(home.join(rel));
        }
    }
    for abs in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        dirs_out.push(PathBuf::from(abs));
    }
    dirs_out
}

/// PATH ampliado para que las CLIs de npm encuentren `node`.
pub fn augmented_path() -> String {
    let sep = if cfg!(windows) { ";" } else { ":" };
    let mut parts: Vec<String> = extra_bin_dirs()
        .into_iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    if let Ok(p) = std::env::var("PATH") {
        parts.push(p);
    }
    parts.join(sep)
}

/// Busca un ejecutable en PATH y en las carpetas habituales de instalación.
pub fn which(bin: &str) -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ""]
    } else {
        &[""]
    };
    let mut dirs_all: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs_all.extend(extra_bin_dirs());
    for d in dirs_all {
        for ext in exts {
            let cand = d.join(format!("{bin}{ext}"));
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

pub fn available_providers() -> Vec<String> {
    ["claude", "codex", "gemini"]
        .iter()
        .filter(|b| which(b).is_some())
        .map(|b| b.to_string())
        .collect()
}

fn mode_instructions(mode: RunMode) -> &'static str {
    match mode {
        RunMode::Turbo | RunMode::Apply => "\n\n[OrchestaDex · modo Turbo] Tienes acceso completo a este equipo. Completa la tarea de principio a fin sin pedir confirmación. Al terminar, cierra con una sección \"## Resumen\" con los archivos cambiados, comandos ejecutados y resultado.",
        RunMode::Cauteloso => "\n\n[OrchestaDex · modo Cauteloso] No modifiques archivos ni ejecutes comandos que cambien el sistema. Propón cada cambio por separado (archivo y diff o contenido completo) para que la persona decida si se aplica, y cierra con una sección \"## Resumen\".",
        RunMode::Chat => "",
    }
}

/// Argumentos de cada CLI según el modo. Público para la app de escritorio.
pub fn cli_args(provider: &str, model: Option<&str>, prompt: &str, mode: RunMode) -> Vec<String> {
    let model = model.filter(|m| !m.trim().is_empty() && *m != "default");
    let mut args: Vec<String> = Vec::new();
    match provider {
        "codex" => {
            args.extend(["exec".into(), "--skip-git-repo-check".into()]);
            if mode.writes() {
                args.push("--dangerously-bypass-approvals-and-sandbox".into());
            } else {
                args.extend(["--sandbox".into(), "read-only".into()]);
            }
            if let Some(m) = model {
                args.extend(["-m".into(), m.into()]);
            }
            args.push(prompt.into());
        }
        "gemini" => {
            args.extend(["-p".into(), prompt.into()]);
            if mode.writes() {
                args.push("--yolo".into());
            }
            if let Some(m) = model {
                args.extend(["-m".into(), m.into()]);
            }
        }
        _ => {
            args.extend([
                "-p".into(),
                prompt.into(),
                "--output-format".into(),
                "text".into(),
            ]);
            match mode {
                RunMode::Turbo | RunMode::Apply => {
                    args.push("--dangerously-skip-permissions".into())
                }
                RunMode::Cauteloso => args.extend(["--permission-mode".into(), "plan".into()]),
                RunMode::Chat => {}
            }
            if let Some(m) = model {
                args.extend(["--model".into(), m.into()]);
            }
        }
    }
    args
}

fn push_output(id: &str, chunk: &str) {
    let view = {
        let mut guard = tasks().lock().unwrap_or_else(|e| e.into_inner());
        let Some(t) = guard.get_mut(id) else { return };
        if t.output.len() < MAX_OUTPUT {
            t.output.push_str(chunk);
        }
        t.view.output_len = t.output.len();
        t.view.clone()
    };
    notify(&view, chunk);
}

fn finish(id: &str, status: &str) {
    let view = {
        let mut guard = tasks().lock().unwrap_or_else(|e| e.into_inner());
        let Some(t) = guard.get_mut(id) else { return };
        if t.view.status == "running" {
            t.view.status = status.to_string();
        }
        t.view.finished = Some(crate::now_secs());
        t.child = None;
        t.view.clone()
    };
    notify(&view, "");
}

/// Lanza una tarea y devuelve su id. La salida se consulta con `status`.
pub fn start(
    req: TaskRequest,
    default_mode: crate::settings::AccessMode,
) -> Result<TaskView, String> {
    let prompt = req.prompt.trim().to_string();
    if prompt.is_empty() {
        return Err("La tarea está vacía.".into());
    }
    let mode = req
        .mode
        .as_deref()
        .and_then(RunMode::parse)
        .unwrap_or(match default_mode {
            crate::settings::AccessMode::Turbo => RunMode::Turbo,
            crate::settings::AccessMode::Cauteloso => RunMode::Cauteloso,
        });
    let provider = match req
        .provider
        .as_deref()
        .filter(|p| !p.is_empty() && *p != "auto")
    {
        Some(p) => p.trim_end_matches("_cli").to_string(),
        None => available_providers()
            .into_iter()
            .next()
            .ok_or("No hay CLIs de IA instaladas en este equipo (claude, codex o gemini).")?,
    };
    let bin = which(&provider)
        .ok_or_else(|| format!("La CLI `{provider}` no está instalada en este equipo."))?;

    let cwd = req
        .project
        .clone()
        .or_else(|| crate::settings::load().default_project)
        .filter(|p| std::path::Path::new(p).is_dir());
    if mode != RunMode::Chat && cwd.is_none() && req.project.is_some() {
        return Err("La carpeta del proyecto no existe en este equipo.".into());
    }

    let full_prompt = format!("{prompt}{}", mode_instructions(mode));
    let args = cli_args(&provider, req.model.as_deref(), &full_prompt, mode);

    let mut cmd = Command::new(&bin);
    cmd.args(&args)
        .env("PATH", augmented_path())
        .env_remove("CLAUDECODE")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd.as_ref() {
        cmd.current_dir(dir);
    } else if let Some(home) = dirs::home_dir() {
        cmd.current_dir(home);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("No se pudo ejecutar {provider}: {e}"))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let id = crate::crypto::random_id(6);
    let view = TaskView {
        id: id.clone(),
        prompt,
        provider: provider.clone(),
        project: cwd,
        mode,
        status: "running".into(),
        origin: req.origin.clone(),
        started: crate::now_secs(),
        finished: None,
        output_len: 0,
    };
    let child = Arc::new(Mutex::new(child));
    tasks().lock().unwrap_or_else(|e| e.into_inner()).insert(
        id.clone(),
        Task {
            view: view.clone(),
            output: String::new(),
            child: Some(child.clone()),
        },
    );
    notify(&view, "");

    let tid = id.clone();
    std::thread::spawn(move || {
        let err_handle = std::thread::spawn(move || {
            let mut buf = String::new();
            if let Some(mut se) = stderr {
                let _ = se.read_to_string(&mut buf);
            }
            buf
        });
        if let Some(out) = stdout {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                push_output(&tid, &format!("{line}\n"));
            }
        }
        let status = loop {
            let res = child.lock().unwrap_or_else(|e| e.into_inner()).try_wait();
            match res {
                Ok(Some(s)) => break Some(s),
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
                Err(_) => break None,
            }
        };
        let err_out = err_handle.join().unwrap_or_default();
        let ok = status.map(|s| s.success()).unwrap_or(false);
        if !ok && !err_out.trim().is_empty() {
            push_output(&tid, &format!("\n[error] {}\n", err_out.trim()));
        }
        finish(&tid, if ok { "done" } else { "error" });
    });

    Ok(view)
}

/// Devuelve el estado y la salida desde `from` (en bytes).
pub fn status(id: &str, from: usize) -> Option<(TaskView, String)> {
    let guard = tasks().lock().unwrap_or_else(|e| e.into_inner());
    let t = guard.get(id)?;
    let mut start = from.min(t.output.len());
    while start > 0 && !t.output.is_char_boundary(start) {
        start -= 1;
    }
    Some((t.view.clone(), t.output[start..].to_string()))
}

pub fn list() -> Vec<TaskView> {
    let guard = tasks().lock().unwrap_or_else(|e| e.into_inner());
    let mut v: Vec<TaskView> = guard.values().map(|t| t.view.clone()).collect();
    v.sort_by(|a, b| b.started.cmp(&a.started));
    v
}

pub fn cancel(id: &str) -> bool {
    let child = {
        let mut guard = tasks().lock().unwrap_or_else(|e| e.into_inner());
        match guard.get_mut(id) {
            Some(t) if t.view.status == "running" => {
                t.view.status = "cancelled".into();
                t.child.clone()
            }
            _ => None,
        }
    };
    if let Some(c) = child {
        let _ = c.lock().unwrap_or_else(|e| e.into_inner()).kill();
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_follow_access_mode() {
        let turbo = cli_args("claude", None, "hola", RunMode::Turbo);
        assert!(turbo.contains(&"--dangerously-skip-permissions".to_string()));
        let safe = cli_args("claude", Some("opus"), "hola", RunMode::Cauteloso);
        assert!(safe.windows(2).any(|w| w == ["--permission-mode", "plan"]));
        assert!(safe.windows(2).any(|w| w == ["--model", "opus"]));
        let codex = cli_args("codex", None, "x", RunMode::Cauteloso);
        assert!(codex.windows(2).any(|w| w == ["--sandbox", "read-only"]));
        assert_eq!(codex.last().map(String::as_str), Some("x"));
        let gem = cli_args("gemini", None, "x", RunMode::Apply);
        assert!(gem.contains(&"--yolo".to_string()));
        let chat = cli_args("gemini", None, "x", RunMode::Chat);
        assert!(!chat.contains(&"--yolo".to_string()));
    }
}
