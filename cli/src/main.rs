//! OrchestaDex CLI: versión 100% de terminal (pensada para servidores Linux,
//! VMs y contenedores sin interfaz). Entrega un código para enlazar de forma
//! cifrada todos los escritorios y el teléfono, y ejecuta tareas de IA.

use clap::{Parser, Subcommand};
use odx_core::{
    client, discovery, identity, paths, peers, registry, runner, server, settings, xtool,
};
use serde_json::json;
use std::io::Write;
use std::time::Duration;

#[derive(Parser)]
#[command(
    name = "orchestadex-cli",
    version,
    about = "OrchestaDex sin interfaz: enlace cifrado, control remoto y tareas de IA"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Inicia el enlace (servidor) y muestra el código para enlazar equipos.
    Serve {
        #[arg(long)]
        port: Option<u16>,
        /// Proyecto por defecto para las tareas remotas.
        #[arg(long)]
        project: Option<String>,
        /// turbo | cauteloso
        #[arg(long)]
        mode: Option<String>,
        /// No anunciarse en la red local.
        #[arg(long)]
        no_discovery: bool,
    },
    /// Pide un código de enlace nuevo al servicio que ya está corriendo.
    Code,
    /// Enlaza este equipo con otro OrchestaDex usando su código.
    Pair { host: String, code: String },
    /// Lista los equipos enlazados.
    Peers,
    /// Quita un equipo enlazado.
    Unpair { peer: String },
    /// Busca otros OrchestaDex en la red local.
    Discover {
        #[arg(long, default_value_t = 6)]
        seconds: u64,
    },
    /// Envía una tarea (o un chat) a un equipo enlazado y muestra la salida.
    Ask {
        peer: String,
        prompt: String,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        mode: Option<String>,
        #[arg(long)]
        provider: Option<String>,
        /// Conversación normal, sin tocar archivos.
        #[arg(long)]
        chat: bool,
    },
    /// Ejecuta una tarea de IA en este equipo.
    Run {
        prompt: String,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        mode: Option<String>,
        #[arg(long)]
        provider: Option<String>,
    },
    /// Muestra o cambia el modo de acceso (turbo | cauteloso).
    Mode { mode: Option<String> },
    /// Cambia el nombre con que este equipo aparece en los demás.
    Name { name: String },
    /// Asocia la cuenta GitHub (si no se indica, se toma de `gh`).
    Account { login: Option<String> },
    /// Publica este equipo en el registro privado de tu cuenta GitHub (gist).
    Register,
    /// Estado del equipo, modo y enlace.
    Status,
    /// Imprime una unidad systemd para dejar el enlace como servicio.
    Service,
    /// Herramientas de xtool para apps de iPhone.
    Xtool {
        /// status | install | setup | auth | new | dev | devices
        action: String,
        arg: Option<String>,
    },
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli.cmd) {
        eprintln!("✗ {e}");
        std::process::exit(1);
    }
}

fn me() -> identity::DeviceIdentity {
    identity::load_or_create("cli")
}

fn code_file() -> std::path::PathBuf {
    paths::data_dir().join("link_code.txt")
}
fn code_request() -> std::path::PathBuf {
    paths::data_dir().join("link_code.request")
}

fn print_code(state: &server::ServerState) {
    let code = state.new_code();
    let _ = paths::write_private(&code_file(), &code);
    let ip = discovery::local_ip().unwrap_or_else(|| "IP-DE-ESTE-EQUIPO".into());
    let addr = server::format_addr(&ip, state.port);
    println!();
    println!("  ┌──────────────────────────────────────────────┐");
    println!("  │  Código de enlace:  {code:<25}│");
    println!("  └──────────────────────────────────────────────┘");
    println!("  Dirección:       {addr}");
    println!("  Escritorio:      Equipos → Enlazar con código → {addr}");
    println!("  Otra CLI:        orchestadex-cli pair {addr} {code}");
    println!("  Teléfono:        abre http://{addr} y escribe el código");
    println!("  Válido 15 min, sirve para varios equipos. Pulsa Enter para otro código.");
    println!();
}

fn run(cmd: Cmd) -> Result<(), String> {
    match cmd {
        Cmd::Serve {
            port,
            project,
            mode,
            no_discovery,
        } => serve(port, project, mode, no_discovery),
        Cmd::Code => {
            let before = std::fs::read_to_string(code_file()).unwrap_or_default();
            paths::write_private(&code_request(), "1")?;
            for _ in 0..30 {
                std::thread::sleep(Duration::from_millis(200));
                let now = std::fs::read_to_string(code_file()).unwrap_or_default();
                if now != before && !now.is_empty() {
                    println!("{now}");
                    return Ok(());
                }
            }
            let _ = std::fs::remove_file(code_request());
            Err("El servicio no está corriendo. Inícialo con `orchestadex-cli serve`.".into())
        }
        Cmd::Pair { host, code } => {
            let ident = me();
            let port = settings::load().link_port;
            let peer = client::pair(&host, &code, &ident.info(Some(port)))?;
            println!(
                "✓ Enlazado con {} ({}, {}) en {}",
                peer.name, peer.kind, peer.os, peer.addr
            );
            Ok(())
        }
        Cmd::Peers => {
            let ident = me();
            let mine = ident.account.as_deref().map(identity::account_hash);
            let list = peers::views(mine.as_deref());
            if list.is_empty() {
                println!("Sin equipos enlazados. Usa `serve` para mostrar un código o `pair` para enlazar.");
            }
            for p in list {
                println!(
                    "{:<10} {:<22} {:<8} {:<8} {:<22} {}",
                    &p.id[..p.id.len().min(8)],
                    p.name,
                    p.kind,
                    p.os,
                    if p.addr.is_empty() { "—" } else { &p.addr },
                    if p.same_account { "tu cuenta" } else { "" }
                );
            }
            Ok(())
        }
        Cmd::Unpair { peer } => {
            let p = peers::find(&peer).ok_or("No encontré ese equipo")?;
            let ident = me();
            let _ = client::call(&p.id, &ident.id, "unpair", json!({}));
            peers::remove(&p.id)?;
            println!("✓ {} desenlazado", p.name);
            Ok(())
        }
        Cmd::Discover { seconds } => {
            let ident = me();
            let port = settings::load().link_port;
            let info = ident.info(Some(port));
            discovery::start(move || info.clone())?;
            println!("Buscando OrchestaDex en la red local ({seconds}s)…");
            std::thread::sleep(Duration::from_secs(seconds));
            let mine = ident.account.as_deref().map(identity::account_hash);
            let found = discovery::list();
            if found.is_empty() {
                println!("No se encontró ningún equipo (¿tienen el enlace activo y están en la misma red?).");
            }
            for d in found {
                let same = mine.is_some() && d.info.account_hash == mine;
                println!(
                    "{:<22} {:<8} {:<8} {:<22} {}",
                    d.info.name,
                    d.info.kind,
                    d.info.os,
                    d.addr,
                    if same { "tu cuenta" } else { "" }
                );
            }
            Ok(())
        }
        Cmd::Ask {
            peer,
            prompt,
            project,
            mode,
            provider,
            chat,
        } => {
            let p = peers::find(&peer).ok_or("No encontré ese equipo enlazado")?;
            let ident = me();
            let op = if chat { "chat" } else { "run" };
            let t = client::call(
                &p.id,
                &ident.id,
                op,
                json!({ "prompt": prompt, "project": project, "mode": mode, "provider": provider }),
            )?;
            let id = t["id"].as_str().unwrap_or("").to_string();
            eprintln!(
                "→ {} · {} · {}",
                p.name,
                t["provider"].as_str().unwrap_or("?"),
                t["mode"].as_str().unwrap_or("?")
            );
            follow(|from| {
                let r = client::call(&p.id, &ident.id, "task", json!({ "id": id, "from": from }))?;
                Ok((
                    r["output"].as_str().unwrap_or("").to_string(),
                    r["task"]["status"].as_str().unwrap_or("").to_string(),
                ))
            })
        }
        Cmd::Run {
            prompt,
            project,
            mode,
            provider,
        } => {
            let t = runner::start(
                runner::TaskRequest {
                    prompt,
                    provider,
                    model: None,
                    project,
                    mode,
                    origin: Some("cli".into()),
                },
                settings::load().access_mode,
            )?;
            eprintln!("→ {} · {:?}", t.provider, t.mode);
            let id = t.id;
            follow(|from| {
                let (v, out) = runner::status(&id, from).ok_or("tarea perdida")?;
                Ok((out, v.status))
            })
        }
        Cmd::Mode { mode } => {
            if let Some(m) = mode {
                let m = settings::AccessMode::parse(&m)
                    .ok_or("Modo inválido: usa turbo o cauteloso")?;
                settings::update(|s| s.access_mode = m)?;
            }
            let m = settings::load().access_mode;
            println!(
                "Modo: {} — {}",
                m.as_str(),
                match m {
                    settings::AccessMode::Turbo =>
                        "acceso completo; la IA aplica todo y entrega un resumen al final",
                    settings::AccessMode::Cauteloso =>
                        "la IA propone cada cambio y tú decides si aplicarlo",
                }
            );
            Ok(())
        }
        Cmd::Name { name } => {
            let mut ident = me();
            ident.name = name.trim().to_string();
            identity::save(&ident)?;
            println!("✓ Este equipo ahora se llama {}", ident.name);
            Ok(())
        }
        Cmd::Account { login } => {
            let login = login.or_else(registry::github_login).ok_or(
                "No se pudo leer la cuenta de `gh`; indícala: orchestadex-cli account <login>",
            )?;
            let mut ident = me();
            ident.account = Some(login.clone());
            identity::save(&ident)?;
            println!("✓ Cuenta asociada: {login}");
            Ok(())
        }
        Cmd::Register => {
            let ident = me();
            let list = registry::sync(&ident.info(Some(settings::load().link_port)))?;
            println!("Equipos registrados en tu cuenta:");
            for d in list {
                println!(
                    "  {:<22} {:<8} {:<8} v{:<8} {}",
                    d.name,
                    d.kind,
                    d.os,
                    d.version,
                    d.lan_addr.unwrap_or_default()
                );
            }
            Ok(())
        }
        Cmd::Status => {
            let ident = me();
            let s = settings::load();
            println!("Equipo:     {} ({})", ident.name, &ident.id[..8]);
            println!(
                "Sistema:    {} · OrchestaDex CLI v{}",
                ident.os,
                odx_core::VERSION
            );
            println!(
                "Cuenta:     {}",
                ident
                    .account
                    .as_deref()
                    .unwrap_or("— (orchestadex-cli account)")
            );
            println!("Modo:       {}", s.access_mode.as_str());
            println!("Puerto:     {}", s.link_port);
            println!(
                "Proyecto:   {}",
                s.default_project.as_deref().unwrap_or("—")
            );
            println!("IAs:        {}", runner::available_providers().join(", "));
            println!("Enlazados:  {}", peers::list().len());
            let x = xtool::status();
            println!(
                "xtool:      {}",
                x.version.unwrap_or_else(|| if x.installed {
                    "instalado".into()
                } else {
                    "no instalado".into()
                })
            );
            Ok(())
        }
        Cmd::Service => {
            let exe = std::env::current_exe()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|_| "/usr/local/bin/orchestadex-cli".into());
            let user = std::env::var("USER").unwrap_or_else(|_| "root".into());
            println!("# Guarda esto en /etc/systemd/system/orchestadex.service y ejecuta:");
            println!("#   sudo systemctl daemon-reload && sudo systemctl enable --now orchestadex");
            println!("#   orchestadex-cli code   # para obtener un código de enlace");
            println!("[Unit]\nDescription=OrchestaDex CLI (enlace cifrado)\nAfter=network-online.target\nWants=network-online.target\n");
            println!(
                "[Service]\nUser={user}\nExecStart={exe} serve\nRestart=on-failure\nRestartSec=5\n"
            );
            println!("[Install]\nWantedBy=multi-user.target");
            Ok(())
        }
        Cmd::Xtool { action, arg } => match action.as_str() {
            "status" => {
                let s = xtool::status();
                println!("Instalado: {}", if s.installed { "sí" } else { "no" });
                if let Some(p) = s.path {
                    println!("Ruta:      {p}");
                }
                if let Some(v) = s.version {
                    println!("Versión:   {v}");
                }
                println!(
                    "Swift:     {}",
                    s.swift.unwrap_or_else(|| "no encontrado".into())
                );
                println!("→ {}", s.hint);
                Ok(())
            }
            "install" => {
                let s = xtool::install(&|m| println!("  {m}"))?;
                println!("✓ {}", s.hint);
                Ok(())
            }
            other => {
                let cmdline = xtool::command_for(other, arg.as_deref())?;
                let status = std::process::Command::new("/bin/sh")
                    .args(["-c", &cmdline])
                    .env("PATH", runner::augmented_path())
                    .status()
                    .map_err(|e| e.to_string())?;
                if status.success() {
                    Ok(())
                } else {
                    Err(format!("xtool {other} terminó con error"))
                }
            }
        },
    }
}

/// Sigue la salida de una tarea hasta que termine.
fn follow(mut poll: impl FnMut(usize) -> Result<(String, String), String>) -> Result<(), String> {
    let mut from = 0usize;
    loop {
        let (out, status) = poll(from)?;
        if !out.is_empty() {
            from += out.len();
            print!("{out}");
            let _ = std::io::stdout().flush();
        }
        if status != "running" {
            eprintln!("\n[{status}]");
            return if status == "done" {
                Ok(())
            } else {
                Err(format!("la tarea terminó: {status}"))
            };
        }
        std::thread::sleep(Duration::from_millis(700));
    }
}

fn serve(
    port: Option<u16>,
    project: Option<String>,
    mode: Option<String>,
    no_discovery: bool,
) -> Result<(), String> {
    let mut s = settings::load();
    if let Some(p) = port {
        s.link_port = p;
    }
    if let Some(p) = project {
        let abs = std::fs::canonicalize(&p).map_err(|_| format!("No existe la carpeta {p}"))?;
        s.default_project = Some(abs.to_string_lossy().to_string());
    }
    if let Some(m) = mode {
        s.access_mode =
            settings::AccessMode::parse(&m).ok_or("Modo inválido: usa turbo o cauteloso")?;
    }
    settings::save(&s)?;

    let mut ident = me();
    if ident.account.is_none() {
        if let Some(login) = registry::github_login() {
            ident.account = Some(login);
            let _ = identity::save(&ident);
        }
    }
    let state = server::start(ident.clone(), s.link_port)?;
    println!(
        "OrchestaDex CLI v{} · {} · modo {}",
        odx_core::VERSION,
        ident.name,
        s.access_mode.as_str()
    );
    println!("IAs disponibles: {}", {
        let p = runner::available_providers();
        if p.is_empty() {
            "ninguna (instala claude, codex o gemini)".to_string()
        } else {
            p.join(", ")
        }
    });
    if !no_discovery {
        let info = ident.info(Some(s.link_port));
        if let Err(e) = discovery::start(move || info.clone()) {
            eprintln!("Aviso: {e}");
        }
    }
    server::set_event_listener(Box::new(|kind, v| match kind {
        "paired" => println!(
            "✓ Enlazado: {} ({})",
            v["name"].as_str().unwrap_or("?"),
            v["kind"].as_str().unwrap_or("?")
        ),
        "unpaired" => println!("· Un equipo se desenlazó"),
        "mode" => println!("· Modo cambiado a {}", v["mode"].as_str().unwrap_or("?")),
        _ => {}
    }));
    runner::set_listener(Box::new(|t, chunk| {
        if chunk.is_empty() {
            println!(
                "· Tarea {} [{}] de {}: {}",
                t.id,
                t.status,
                t.origin.as_deref().unwrap_or("?"),
                t.prompt.chars().take(60).collect::<String>()
            );
        }
    }));
    print_code(&state);

    let _ = ctrlc::set_handler(|| {
        let _ = std::fs::remove_file(code_file());
        println!("\nEnlace detenido.");
        std::process::exit(0);
    });

    // Enter en la terminal → código nuevo. `orchestadex-cli code` → idem.
    let st = state.clone();
    std::thread::spawn(move || {
        let mut line = String::new();
        while std::io::stdin()
            .read_line(&mut line)
            .map(|n| n > 0)
            .unwrap_or(false)
        {
            print_code(&st);
            line.clear();
        }
    });
    loop {
        if code_request().exists() {
            let _ = std::fs::remove_file(code_request());
            print_code(&state);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}
