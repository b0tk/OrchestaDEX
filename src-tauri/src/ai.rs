use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::oneshot;

use crate::auth::{ensure_npm_cli, keychain_get};
use crate::discovery::{build_async_cli_command, which_cli};
use crate::gentle::compile_gentle_prompt;
use crate::logs::emit_log;
use crate::migration::active_migrated_context_prompt;
use crate::project_config::project_skills_and_context_prompt;
use crate::usage;
use odx_core::loop_ctrl::{self, Step, StopReason};

/// Modo IA directa rápida: solo el contexto que manda la UI, sin Gentle,
/// skills ni contexto migrado, para que la primera respuesta llegue antes.
fn compose_lite_system_prompt(system_context: &str) -> String {
    system_context.trim().to_string()
}

fn compose_system_prompt(
    system_context: &str,
    stage: Option<&str>,
    project_root: Option<&str>,
    query: &str,
) -> String {
    let mut parts = Vec::new();
    if !system_context.trim().is_empty() {
        parts.push(system_context.trim().to_string());
    }
    let (skills_block, gentle_override) = project_skills_and_context_prompt(project_root, query);
    if gentle_override.unwrap_or(true) {
        let gentle_block = compile_gentle_prompt(stage);
        let gentle_block = if skills_block.contains("DESCRIPCIÓN DEL PROYECTO ACTIVO") {
            crate::gentle::strip_project_description(&gentle_block)
        } else {
            gentle_block
        };
        if !gentle_block.is_empty() {
            parts.push(gentle_block);
        }
    }
    if !skills_block.is_empty() {
        parts.push(skills_block);
    }
    let migrated_block = active_migrated_context_prompt();
    if !migrated_block.is_empty() {
        parts.push(migrated_block);
    }
    parts.join("\n\n")
}

/// Proyecto de cada ejecución, para lanzar las CLIs dentro de esa carpeta.
static RUN_ROOTS: std::sync::OnceLock<Mutex<HashMap<String, String>>> = std::sync::OnceLock::new();

fn run_roots() -> &'static Mutex<HashMap<String, String>> {
    RUN_ROOTS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Registra el proyecto de una ejecución y lo olvida al terminar (Drop).
struct RunRootGuard(String);

impl RunRootGuard {
    fn new(run_id: &str, root: Option<&str>) -> Self {
        if let Some(r) = root.filter(|r| std::path::Path::new(r).is_dir()) {
            run_roots()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(run_id.to_string(), r.to_string());
        }
        Self(run_id.to_string())
    }
}

impl Drop for RunRootGuard {
    fn drop(&mut self) {
        run_roots()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.0);
    }
}

pub fn access_mode() -> odx_core::settings::AccessMode {
    odx_core::settings::load().access_mode
}

/// Instrucciones según el modo de acceso (Turbo / Cauteloso).
pub fn access_mode_prompt(mode: odx_core::settings::AccessMode) -> &'static str {
    match mode {
        odx_core::settings::AccessMode::Turbo => "[Modo Turbo · acceso completo] Tienes acceso completo a este computador y al proyecto. Completa la tarea de principio a fin sin pedir confirmación: crea o modifica los archivos necesarios (directamente o con bloques <<<FILE:ruta/relativa>>> ... <<<END>>> con el contenido completo) y ejecuta lo que haga falta. Al final entrega una sección \"## Resumen\" con los archivos cambiados, comandos ejecutados y el resultado.",
        odx_core::settings::AccessMode::Cauteloso => "[Modo Cauteloso] No modifiques archivos directamente. Propón cada cambio en un bloque separado <<<FILE:ruta/relativa>>> (contenido completo del archivo) <<<END>>> para que la persona apruebe o rechace cada uno. Termina con una sección \"## Resumen\".",
    }
}

fn with_access_mode(system: String) -> String {
    let block = access_mode_prompt(access_mode());
    if system.trim().is_empty() {
        block.to_string()
    } else {
        format!("{system}\n\n{block}")
    }
}

/// Aplica el modo de acceso a una CLI: carpeta del proyecto y, en Turbo,
/// los permisos completos de cada herramienta.
fn apply_access(cmd: &mut tokio::process::Command, cli: &str, run_id: &str) {
    if let Some(root) = run_roots()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(run_id)
        .cloned()
    {
        cmd.current_dir(root);
    }
    if access_mode() == odx_core::settings::AccessMode::Turbo {
        match cli {
            "claude" => {
                cmd.arg("--dangerously-skip-permissions");
            }
            "gemini" => {
                cmd.arg("--yolo");
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct ModelTarget {
    pub provider: String, // claude_cli | codex_cli | gemini_cli | agy_cli | anthropic | gemini | openai | ollama | local_openai
    pub model: String,
    pub endpoint: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
}

impl ModelTarget {
    fn display(&self) -> String {
        self.label.clone().unwrap_or_else(|| self.model.clone())
    }
}

/// Aviso a la UI: la IA de una fase se quedó sin tokens y se cambió a otra.
#[derive(Debug, Clone, Serialize)]
pub struct AiSwitchEvent {
    pub run_id: String,
    pub stage: String,
    pub from: String,
    pub to: String,
    pub reason: String,
}

/// Orden de intento: la IA elegida primero y luego las alternativas, sin
/// repetir y saltando las que ya están agotadas (salvo que no quede ninguna).
fn candidate_order(
    primary: &ModelTarget,
    fallbacks: &[ModelTarget],
    mut exhausted: impl FnMut(&ModelTarget) -> bool,
) -> Vec<ModelTarget> {
    let mut all: Vec<ModelTarget> = Vec::new();
    for t in std::iter::once(primary).chain(fallbacks.iter()) {
        if !all
            .iter()
            .any(|x| x.provider == t.provider && x.model == t.model)
        {
            all.push(t.clone());
        }
    }
    let alive: Vec<ModelTarget> = all.iter().filter(|t| !exhausted(t)).cloned().collect();
    if alive.is_empty() {
        all
    } else {
        alive
    }
}

pub fn emit_usage(app: &AppHandle) {
    let _ = app.emit("usage://update", usage::snapshot());
}

/// Ejecuta una fase con cambio automático de IA cuando la actual responde
/// que no tiene tokens / cuota. Registra el consumo estimado de tokens.
async fn run_with_fallback(
    app: &AppHandle,
    run_id: &str,
    stage: &str,
    primary: &ModelTarget,
    fallbacks: &[ModelTarget],
    messages: &[ChatMessage],
    system_prompt: &str,
) -> Result<(String, ModelTarget), String> {
    let order = usage::with_store(
        |s, now| candidate_order(primary, fallbacks, |t| s.is_exhausted(&t.provider, now)),
        false,
    );
    let input_tokens = usage::estimate_tokens(system_prompt)
        + messages
            .iter()
            .map(|m| usage::estimate_tokens(&m.content))
            .sum::<u64>();

    let mut last_err = String::from("No hay IAs disponibles.");
    let mut prev: Option<ModelTarget> = None;
    for (idx, target) in order.iter().enumerate() {
        // Si otra IA del mismo grupo de cuota ya se agotó en este run, saltarla.
        if idx > 0 && usage::with_store(|s, now| s.is_exhausted(&target.provider, now), false) {
            continue;
        }
        if let Some(p) = &prev {
            let _ = app.emit(
                "ai://switch",
                AiSwitchEvent {
                    run_id: run_id.to_string(),
                    stage: stage.to_string(),
                    from: p.display(),
                    to: target.display(),
                    reason: last_err.chars().take(160).collect(),
                },
            );
            emit_log(
                app,
                "warn",
                "tokens",
                format!(
                    "{} sin tokens → cambiando a {} ({stage})",
                    p.display(),
                    target.display()
                ),
            );
        }
        let res = run_provider_stream(app, run_id, stage, target, messages, system_prompt).await;
        let quota = match &res {
            Ok(text) => usage::output_is_quota_notice(text),
            Err(e) => usage::detect_quota_error(e),
        };
        if let Some(reset) = quota {
            let msg = match &res {
                Ok(t) => t.trim().to_string(),
                Err(e) => e.clone(),
            };
            usage::with_store(
                |s, now| s.mark_exhausted(&target.provider, reset, &msg, now),
                true,
            );
            emit_usage(app);
            last_err = msg;
            prev = Some(target.clone());
            continue;
        }
        return match res {
            Ok(text) => {
                let tokens = input_tokens + usage::estimate_tokens(&text);
                usage::with_store(|s, now| s.record(&target.provider, tokens, now), true);
                emit_usage(app);
                Ok((text, target.clone()))
            }
            Err(e) => Err(e),
        };
    }
    Err(format!(
        "Todas las IAs disponibles están sin tokens. Último error: {last_err}"
    ))
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    /// Imágenes adjuntas (solo el mensaje actual). Base64 sin prefijo `data:`.
    #[serde(default)]
    pub images: Vec<ImagePart>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ImagePart {
    pub mime: String,
    pub data: String,
}

/// Proveedores con entrada de imágenes: las APIs directas (base64 en la petición)
/// y las cuentas con sesión iniciada (Claude, ChatGPT/Codex, Gemini), que reciben
/// las imágenes como archivos temporales; no requieren API key. `agy_cli` no
/// tiene entrada de imágenes.
pub fn provider_supports_images(provider: &str) -> bool {
    matches!(
        provider,
        "anthropic" | "openai" | "gemini" | "ollama" | "local_openai"
            | "claude_cli" | "codex_cli" | "gemini_cli"
    )
}

/// Imágenes del mensaje volcadas a una carpeta temporal privada para las CLIs.
/// La carpeta se borra al soltar el valor (fin de la ejecución).
pub struct StagedImages {
    pub dir: Option<std::path::PathBuf>,
    pub paths: Vec<std::path::PathBuf>,
}

impl StagedImages {
    /// Texto que se añade al prompt para que la CLI abra las imágenes.
    pub fn prompt_note(&self) -> String {
        if self.paths.is_empty() {
            return String::new();
        }
        let list = self
            .paths
            .iter()
            .map(|p| format!("- {}", p.display()))
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "\n\n[El usuario adjuntó {} imagen(es) como archivos. Ábrelas y analízalas antes de responder:\n{list}]",
            self.paths.len()
        )
    }
}

impl Drop for StagedImages {
    fn drop(&mut self) {
        if let Some(d) = &self.dir {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

fn image_ext(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => "png",
    }
}

/// Escribe las imágenes de los mensajes en `$TMP/orchestadex-img-<run>-<n>/`
/// (permisos 0700 en Unix). Sin imágenes no crea nada.
pub fn stage_images(run_id: &str, messages: &[ChatMessage]) -> Result<StagedImages, String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let images: Vec<&ImagePart> = messages.iter().flat_map(|m| m.images.iter()).collect();
    if images.is_empty() {
        return Ok(StagedImages { dir: None, paths: vec![] });
    }
    let safe: String = run_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("orchestadex-img-{safe}-{nonce}"));
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(&dir)
        .map_err(|e| format!("No se pudo preparar la carpeta temporal de imágenes: {e}"))?;
    let mut staged = StagedImages { dir: Some(dir.clone()), paths: vec![] };
    for (i, img) in images.iter().enumerate() {
        let bytes = STANDARD
            .decode(img.data.as_bytes())
            .map_err(|_| "Una imagen adjunta está dañada (base64 inválido).".to_string())?;
        let path = dir.join(format!("imagen-{}.{}", i + 1, image_ext(&img.mime)));
        std::fs::write(&path, bytes)
            .map_err(|e| format!("No se pudo guardar la imagen adjunta: {e}"))?;
        staged.paths.push(path);
    }
    Ok(staged)
}

/// Con imágenes en el mensaje: la IA elegida debe admitirlas y se descartan
/// las alternativas que no. Error claro si la principal no puede.
pub fn filter_for_images(
    primary: &ModelTarget,
    fallbacks: &[ModelTarget],
) -> Result<Vec<ModelTarget>, String> {
    if !provider_supports_images(&primary.provider) {
        return Err(format!(
            "{} no admite imágenes. Elige Claude, ChatGPT, Gemini u Ollama (con tu sesión iniciada) o quita la imagen.",
            primary.label.clone().unwrap_or_else(|| primary.model.clone())
        ));
    }
    Ok(fallbacks
        .iter()
        .filter(|t| provider_supports_images(&t.provider))
        .cloned()
        .collect())
}

fn anthropic_message_json(m: &ChatMessage) -> serde_json::Value {
    if m.images.is_empty() {
        return serde_json::json!({ "role": m.role, "content": m.content });
    }
    let mut parts: Vec<serde_json::Value> = m
        .images
        .iter()
        .map(|i| {
            serde_json::json!({
                "type": "image",
                "source": { "type": "base64", "media_type": i.mime, "data": i.data }
            })
        })
        .collect();
    parts.push(serde_json::json!({ "type": "text", "text": m.content }));
    serde_json::json!({ "role": m.role, "content": parts })
}

fn openai_message_json(m: &ChatMessage) -> serde_json::Value {
    if m.images.is_empty() {
        return serde_json::json!({ "role": m.role, "content": m.content });
    }
    let mut parts = vec![serde_json::json!({ "type": "text", "text": m.content })];
    for i in &m.images {
        parts.push(serde_json::json!({
            "type": "image_url",
            "image_url": { "url": format!("data:{};base64,{}", i.mime, i.data) }
        }));
    }
    serde_json::json!({ "role": m.role, "content": parts })
}

fn ollama_message_json(m: &ChatMessage) -> serde_json::Value {
    let mut v = serde_json::json!({ "role": m.role, "content": m.content });
    if !m.images.is_empty() {
        v["images"] = serde_json::Value::Array(
            m.images.iter().map(|i| serde_json::Value::String(i.data.clone())).collect(),
        );
    }
    v
}

fn gemini_content_json(m: &ChatMessage) -> serde_json::Value {
    let role = if m.role == "assistant" { "model" } else { "user" };
    let mut parts: Vec<serde_json::Value> = m
        .images
        .iter()
        .map(|i| serde_json::json!({ "inline_data": { "mime_type": i.mime, "data": i.data } }))
        .collect();
    parts.push(serde_json::json!({ "text": m.content }));
    serde_json::json!({ "role": role, "parts": parts })
}

/// Añade el perfil del usuario (si lo definió) al prompt de sistema.
pub fn append_profile(system: String, profile: &crate::prefs::UserProfile) -> String {
    match profile.prompt_block() {
        None => system,
        Some(block) if system.trim().is_empty() => block,
        Some(block) => format!("{system}\n\n{block}"),
    }
}

fn with_profile(system: String) -> String {
    append_profile(system, &crate::prefs::load().profile)
}

#[derive(Debug, Clone, Serialize)]
pub struct AiChunkEvent {
    pub run_id: String,
    pub stage: String,
    pub delta: String,
    pub done: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ProposedFileEdit {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiEditsEvent {
    pub run_id: String,
    pub edits: Vec<ProposedFileEdit>,
}

/// Estado de un bucle en curso: bandera que `cancel` activa para que el bucle
/// no arranque una vuelta nueva aunque no haya una generación registrada.
type LoopFlags = Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>;

#[derive(Clone, Default)]
pub struct AiManager {
    cancels: Arc<Mutex<HashMap<String, oneshot::Sender<()>>>>,
    loop_flags: LoopFlags,
}

/// Evento `ai://loop`: progreso de un bucle (vuelta actual, máximo y motivo de parada).
#[derive(Debug, Clone, Serialize)]
pub struct AiLoopEvent {
    pub run_id: String,
    pub iter: u32,
    pub max: u32,
    pub reason: Option<String>,
    pub detail: Option<String>,
}

/// Resultado final de `ai_loop`.
#[derive(Debug, Clone, Serialize)]
pub struct LoopOutcome {
    pub iterations: u32,
    pub reason: String,
    pub detail: Option<String>,
}

struct LoopFlagGuard {
    flags: LoopFlags,
    run_id: String,
}

impl Drop for LoopFlagGuard {
    fn drop(&mut self) {
        let mut guard = self.flags.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(&self.run_id);
    }
}

fn budget_exhausted(target: &ModelTarget) -> bool {
    usage::with_store(|s, now| s.is_exhausted(&target.provider, now), false)
}

fn emit_loop_event(
    app: &AppHandle,
    run_id: &str,
    iter: u32,
    max: u32,
    reason: Option<String>,
    detail: Option<String>,
) {
    let _ = app.emit(
        "ai://loop",
        AiLoopEvent {
            run_id: run_id.to_string(),
            iter,
            max,
            reason,
            detail,
        },
    );
}

impl AiManager {
    pub fn cancel(&self, run_id: &str) {
        {
            let mut guard = self.cancels.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(tx) = guard.remove(run_id) {
                let _ = tx.send(());
            }
        }
        let flags = self.loop_flags.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(flag) = flags.get(run_id) {
            flag.store(true, Ordering::SeqCst);
        }
    }

    /// Bucle de IA (0.5.1): repite `chat_stream` con el objetivo y el resumen de la
    /// vuelta anterior hasta que la IA escriba `LOOP_DONE`, se agote el presupuesto,
    /// la salida deje de cambiar, se llegue al tope o el usuario cancele.
    /// Cada vuelta usa el mismo `run_id`, así que la UI recibe el texto en un solo mensaje.
    pub async fn run_loop(
        &self,
        app: AppHandle,
        run_id: String,
        goal: String,
        target: ModelTarget,
        system_context: String,
        project_root: String,
        fallbacks: Vec<ModelTarget>,
        max_iters: u32,
    ) -> Result<LoopOutcome, String> {
        let max = loop_ctrl::clamp_iters(max_iters);
        crate::discord::set_state("Trabajando en bucle");
        let stop = Arc::new(AtomicBool::new(false));
        {
            let mut guard = self.loop_flags.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(run_id.clone(), stop.clone());
        }
        let _flag_guard = LoopFlagGuard {
            flags: self.loop_flags.clone(),
            run_id: run_id.clone(),
        };

        emit_log(
            &app,
            "info",
            "loop",
            format!("Bucle iniciado: {} ({}), máximo {max} vueltas", target.provider, target.model),
        );

        let mut prev: Option<String> = None;
        let mut iter: u32 = 0;
        let mut detail: Option<String> = None;
        let reason = loop {
            if stop.load(Ordering::SeqCst) {
                break StopReason::Cancelled;
            }
            iter += 1;
            emit_loop_event(&app, &run_id, iter, max, None, None);
            emit_chunk(
                &app,
                &run_id,
                "chat",
                &format!("\n\n---\n**Vuelta {iter}/{max}**\n\n"),
                false,
                None,
            );
            let msgs = vec![ChatMessage {
                role: "user".into(),
                content: loop_ctrl::build_iteration_prompt(&goal, iter, max, prev.as_deref()),
                images: Vec::new(),
            }];
            let res = self
                .chat_stream(
                    app.clone(),
                    run_id.clone(),
                    target.clone(),
                    msgs,
                    system_context.clone(),
                    Some(project_root.clone()),
                    false,
                    fallbacks.clone(),
                )
                .await;
            let text = match res {
                Ok(t) => t,
                Err(e) => {
                    if stop.load(Ordering::SeqCst) {
                        break StopReason::Cancelled;
                    }
                    detail = Some(e.clone());
                    break StopReason::Error(e);
                }
            };
            let budget_ok = !budget_exhausted(&target);
            match loop_ctrl::decide(iter, max, &text, prev.as_deref(), budget_ok) {
                Step::Continue => prev = Some(text),
                Step::Stop(r) => break r,
            }
        };

        crate::discord::set_state("Claude · ChatGPT · Gemini");
        let reason_str = reason.as_str().to_string();
        emit_loop_event(&app, &run_id, iter, max, Some(reason_str.clone()), detail.clone());
        emit_log(
            &app,
            "info",
            "loop",
            format!("Bucle terminado ({reason_str}) tras {iter} vueltas"),
        );
        Ok(LoopOutcome {
            iterations: iter,
            reason: reason_str,
            detail,
        })
    }

    pub async fn chat_stream(
        &self,
        app: AppHandle,
        run_id: String,
        target: ModelTarget,
        messages: Vec<ChatMessage>,
        system_context: String,
        project_root: Option<String>,
        lite: bool,
        fallbacks: Vec<ModelTarget>,
    ) -> Result<String, String> {
        // Si el mensaje trae imágenes, solo se pueden usar IAs que las admitan.
        let has_images = messages.iter().any(|m| !m.images.is_empty());
        let fallbacks = if has_images {
            filter_for_images(&target, &fallbacks)?
        } else {
            fallbacks
        };

        let (tx, rx) = oneshot::channel::<()>();
        {
            let mut guard = self.cancels.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(run_id.clone(), tx);
        }

        let _root_guard = RunRootGuard::new(&run_id, project_root.as_deref());
        let full_system = with_profile(with_access_mode(if lite {
            compose_lite_system_prompt(&system_context)
        } else {
            compose_system_prompt(&system_context, Some("chat"), project_root.as_deref(), &last_user_text(&messages))
        }));

        emit_log(
            &app,
            "info",
            "ai",
            format!(
                "IA directa{} -> {} ({})",
                if lite { " ⚡" } else { "" },
                target.provider,
                target.model
            ),
        );

        let res = tokio::select! {
            _ = rx => Err("Generación cancelada por el usuario.".to_string()),
            r = run_with_fallback(&app, &run_id, "chat", &target, &fallbacks, &messages, &full_system) => r.map(|(t, _)| t),
        };

        {
            let mut guard = self.cancels.lock().unwrap_or_else(|e| e.into_inner());
            guard.remove(&run_id);
        }

        match &res {
            Ok(text) => {
                let edits = extract_file_edits(text);
                if !edits.is_empty() {
                    let _ = app.emit(
                        "ai://edits",
                        AiEditsEvent {
                            run_id: run_id.clone(),
                            edits,
                        },
                    );
                }
                emit_chunk(&app, &run_id, "chat", "", true, None);
                emit_log(
                    &app,
                    "ok",
                    "ai",
                    format!("Respuesta completada ({} chars)", text.len()),
                );
            }
            Err(err) => {
                emit_chunk(&app, &run_id, "chat", "", true, Some(err.clone()));
                emit_log(&app, "error", "ai", err.clone());
            }
        }

        res
    }

    pub async fn orchestrate(
        &self,
        app: AppHandle,
        run_id: String,
        prompt: String,
        planner: ModelTarget,
        executor: ModelTarget,
        reviewer: Option<ModelTarget>,
        system_context: String,
        project_root: Option<String>,
        fallbacks: Vec<ModelTarget>,
        images: Vec<ImagePart>,
    ) -> Result<(), String> {
        // Las imágenes van al Planner y al Executor: ambos deben poder verlas.
        let fallbacks = if images.is_empty() {
            fallbacks
        } else {
            let fb = filter_for_images(&planner, &fallbacks)?;
            filter_for_images(&executor, &fb)?
        };
        let (tx, mut rx) = oneshot::channel::<()>();
        {
            let mut guard = self.cancels.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(run_id.clone(), tx);
        }

        let _root_guard = RunRootGuard::new(&run_id, project_root.as_deref());
        let base_sys = with_profile(with_access_mode(system_context));

        // Stage 1: Planner
        emit_chunk(&app, &run_id, "planner", "", false, None);
        emit_log(
            &app,
            "info",
            "orchestrator",
            format!("Fase 1/3 Planner: {} ({})", planner.provider, planner.model),
        );
        let plan_msgs = vec![ChatMessage {
            role: "user".into(),
            content: format!(
                "Actúa como Arquitecto Planificador. Analiza el contexto del proyecto y entrega un plan numerado conciso (archivos a tocar y pasos exactos) para resolver:\n\n{prompt}"
            ),
            images: images.clone(),
        }];

        let plan_sys = compose_system_prompt(&base_sys, Some("planner"), project_root.as_deref(), &prompt);
        let plan_res = tokio::select! {
            _ = &mut rx => Err("Orquestación cancelada.".to_string()),
            r = run_with_fallback(&app, &run_id, "planner", &planner, &fallbacks, &plan_msgs, &plan_sys) => r.map(|(t, _)| t),
        };

        let plan_text = match plan_res {
            Ok(t) => {
                emit_chunk(&app, &run_id, "planner", "", true, None);
                t
            }
            Err(e) => {
                emit_chunk(&app, &run_id, "planner", "", true, Some(e.clone()));
                emit_log(&app, "error", "orchestrator", e.clone());
                self.remove_cancel(&run_id);
                return Err(e);
            }
        };

        // Stage 2: Executor
        emit_chunk(&app, &run_id, "executor", "", false, None);
        emit_log(
            &app,
            "info",
            "orchestrator",
            format!(
                "Fase 2/3 Executor: {} ({})",
                executor.provider, executor.model
            ),
        );
        let exec_msgs = vec![ChatMessage {
            role: "user".into(),
            content: format!(
                "Actúa como Ingeniero Ejecutor. Sigue este plan al pie de la letra:\n\n{plan_text}\n\nSolicitud original:\n{prompt}\n\nCuando generes archivos completos o modificados, envuélvelos opcionalmente así:\n<<<FILE:ruta/relativa.ext>>>\n(código completo)\n<<<END>>>"
            ),
            images,
        }];

        let exec_sys = compose_system_prompt(&base_sys, Some("executor"), project_root.as_deref(), &prompt);
        let exec_res = tokio::select! {
            _ = &mut rx => Err("Orquestación cancelada.".to_string()),
            r = run_with_fallback(&app, &run_id, "executor", &executor, &fallbacks, &exec_msgs, &exec_sys) => r.map(|(t, _)| t),
        };

        let exec_text = match exec_res {
            Ok(t) => {
                emit_chunk(&app, &run_id, "executor", "", true, None);
                let edits = extract_file_edits(&t);
                if !edits.is_empty() {
                    let _ = app.emit(
                        "ai://edits",
                        AiEditsEvent {
                            run_id: run_id.clone(),
                            edits,
                        },
                    );
                }
                t
            }
            Err(e) => {
                emit_chunk(&app, &run_id, "executor", "", true, Some(e.clone()));
                emit_log(&app, "error", "orchestrator", e.clone());
                self.remove_cancel(&run_id);
                return Err(e);
            }
        };

        // Stage 3: Reviewer (optional)
        if let Some(rev) = reviewer {
            emit_chunk(&app, &run_id, "reviewer", "", false, None);
            emit_log(
                &app,
                "info",
                "orchestrator",
                format!("Fase 3/3 Reviewer: {} ({})", rev.provider, rev.model),
            );
            let rev_msgs = vec![ChatMessage {
                role: "user".into(),
                content: format!(
                    "Actúa como Revisor Senior. Audita la implementación propuesta en busca de bugs, seguridad o regresiones:\n\n{exec_text}"
                ),
                images: vec![],
            }];

            let rev_sys =
                compose_system_prompt(&base_sys, Some("reviewer"), project_root.as_deref(), &prompt);
            let rev_res = tokio::select! {
                _ = &mut rx => Err("Orquestación cancelada.".to_string()),
                r = run_with_fallback(&app, &run_id, "reviewer", &rev, &fallbacks, &rev_msgs, &rev_sys) => r.map(|(t, _)| t),
            };

            match rev_res {
                Ok(_) => {
                    emit_chunk(&app, &run_id, "reviewer", "", true, None);
                    emit_log(
                        &app,
                        "ok",
                        "orchestrator",
                        "Orquestación completada (3 fases)",
                    );
                }
                Err(e) => {
                    emit_chunk(&app, &run_id, "reviewer", "", true, Some(e.clone()));
                    emit_log(&app, "error", "orchestrator", e.clone());
                }
            }
        } else {
            emit_log(
                &app,
                "ok",
                "orchestrator",
                "Orquestación completada (2 fases)",
            );
        }

        self.remove_cancel(&run_id);
        Ok(())
    }

    fn remove_cancel(&self, run_id: &str) {
        let mut guard = self.cancels.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(run_id);
    }
}

fn emit_chunk(
    app: &AppHandle,
    run_id: &str,
    stage: &str,
    delta: &str,
    done: bool,
    error: Option<String>,
) {
    let _ = app.emit(
        "ai://chunk",
        AiChunkEvent {
            run_id: run_id.to_string(),
            stage: stage.to_string(),
            delta: delta.to_string(),
            done,
            error,
        },
    );
}

async fn run_provider_stream(
    app: &AppHandle,
    run_id: &str,
    stage: &str,
    target: &ModelTarget,
    messages: &[ChatMessage],
    system_prompt: &str,
) -> Result<String, String> {
    let trimmed_msgs = trim_messages(messages);
    let messages = trimmed_msgs.as_slice();
    match target.provider.as_str() {
        "claude_cli" => {
            stream_claude_cli(app, run_id, stage, &target.model, messages, system_prompt).await
        }
        "codex_cli" => {
            stream_codex_cli(app, run_id, stage, &target.model, messages, system_prompt).await
        }
        "gemini_cli" => {
            stream_gemini_cli(app, run_id, stage, &target.model, messages, system_prompt).await
        }
        "agy_cli" => {
            stream_agy_cli(app, run_id, stage, &target.model, messages, system_prompt).await
        }
        "anthropic" => {
            stream_anthropic(app, run_id, stage, &target.model, messages, system_prompt).await
        }
        "gemini" => stream_gemini(app, run_id, stage, &target.model, messages, system_prompt).await,
        "openai" => {
            stream_openai_compat(
                app,
                run_id,
                stage,
                "https://api.openai.com/v1/chat/completions",
                keychain_get("openai").ok_or_else(|| {
                    "Falta API Key de OpenAI (ChatGPT) en IAs y Cuentas.".to_string()
                })?,
                &target.model,
                messages,
                system_prompt,
            )
            .await
        }
        "local_openai" => {
            let base = target
                .endpoint
                .as_deref()
                .unwrap_or("http://127.0.0.1:1234")
                .trim_end_matches('/');
            let url = format!("{base}/v1/chat/completions");
            stream_openai_compat(
                app,
                run_id,
                stage,
                &url,
                "local-key".to_string(),
                &target.model,
                messages,
                system_prompt,
            )
            .await
        }
        "ollama" => {
            let base = target
                .endpoint
                .as_deref()
                .unwrap_or("http://127.0.0.1:11434")
                .trim_end_matches('/');
            stream_ollama(
                app,
                run_id,
                stage,
                base,
                &target.model,
                messages,
                system_prompt,
            )
            .await
        }
        other => Err(format!("Proveedor de IA no soportado: {other}")),
    }
}

/// Texto del último mensaje de la persona (sirve para elegir qué skills adjuntar).
fn last_user_text(messages: &[ChatMessage]) -> String {
    messages
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| m.content.clone())
        .unwrap_or_default()
}

/// Ventana de historial por presupuesto (ahorro nativo de tokens).
fn trim_messages(messages: &[ChatMessage]) -> Vec<ChatMessage> {
    crate::tokens::trim_history(
        messages,
        |m| m.content.chars().count(),
        |m, max| ChatMessage {
            role: m.role.clone(),
            content: crate::tokens::shrink_text(&m.content, max),
            images: m.images.clone(),
        },
    )
}

fn build_cli_prompt(messages: &[ChatMessage], system_prompt: &str) -> String {
    let user_prompt = messages
        .iter()
        .map(|m| format!("{}: {}", m.role, m.content))
        .collect::<Vec<_>>()
        .join("\n\n");
    if system_prompt.trim().is_empty() {
        user_prompt
    } else {
        format!("{system_prompt}\n\n---\n\n{user_prompt}")
    }
}

#[allow(dead_code)]
async fn stream_cli_lines(
    app: &AppHandle,
    run_id: &str,
    stage: &str,
    cmd: tokio::process::Command,
    label: &str,
) -> Result<String, String> {
    stream_cli_lines_with_stdin(app, run_id, stage, cmd, label, None).await
}

async fn stream_cli_lines_with_stdin(
    app: &AppHandle,
    run_id: &str,
    stage: &str,
    mut cmd: tokio::process::Command,
    label: &str,
    stdin_payload: Option<String>,
) -> Result<String, String> {
    if stdin_payload.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Error ejecutando {label}: {e}"))?;

    let stdin_task = stdin_payload.and_then(|payload| {
        child.stdin.take().map(|mut si| {
            tokio::spawn(async move {
                let _ = si.write_all(payload.as_bytes()).await;
                let _ = si.flush().await;
                let _ = si.shutdown().await;
                drop(si);
            })
        })
    });

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| format!("Sin stdout de {label}"))?;
    let stderr = child.stderr.take();
    let stderr_task = tokio::spawn(async move {
        let mut buf = String::new();
        if let Some(se) = stderr {
            let mut lines = BufReader::new(se).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                buf.push_str(&line);
                buf.push('\n');
            }
        }
        buf
    });

    let mut lines = BufReader::new(stdout).lines();
    let mut full = String::new();

    while let Ok(Some(line)) = lines.next_line().await {
        let chunk = format!("{line}\n");
        full.push_str(&chunk);
        emit_chunk(app, run_id, stage, &chunk, false, None);
    }

    if let Some(t) = stdin_task {
        let _ = t.await;
    }
    let status = child.wait().await.map_err(|e| e.to_string())?;
    let err_out = stderr_task.await.unwrap_or_default();
    if !status.success() && full.trim().is_empty() {
        let detail = err_out.trim();
        return Err(if detail.is_empty() {
            format!("{label} terminó con error.")
        } else {
            format!("{label}: {detail}")
        });
    }
    Ok(full)
}

async fn stream_claude_cli(
    app: &AppHandle,
    run_id: &str,
    stage: &str,
    model: &str,
    messages: &[ChatMessage],
    system_prompt: &str,
) -> Result<String, String> {
    let bin = which_cli("claude").ok_or_else(|| {
        "Inicia sesión con Claude en Cuentas e IAs para activar Claude.".to_string()
    })?;
    let staged = stage_images(run_id, messages)?;
    let combined = format!("{}{}", build_cli_prompt(messages, system_prompt), staged.prompt_note());
    let img_dir = staged.dir.as_ref().map(|d| d.to_string_lossy().to_string());

    #[cfg(target_os = "windows")]
    {
        let mut args = vec!["-p", "--output-format", "text"];
        if let Some(d) = img_dir.as_deref() {
            args.push("--add-dir");
            args.push(d);
        }
        if !model.trim().is_empty() && model != "default" {
            args.push("--model");
            args.push(model);
        }
        let mut cmd = build_async_cli_command(&bin, &args);
        cmd.env_remove("CLAUDECODE");
        apply_access(&mut cmd, "claude", run_id);
        stream_cli_lines_with_stdin(app, run_id, stage, cmd, "Claude", Some(combined)).await
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut args = vec!["-p", combined.as_str()];
        if let Some(d) = img_dir.as_deref() {
            args.push("--add-dir");
            args.push(d);
        }
        args.push("--output-format");
        args.push("text");
        if !model.trim().is_empty() && model != "default" {
            args.push("--model");
            args.push(model);
        }
        let mut cmd = build_async_cli_command(&bin, &args);
        cmd.env_remove("CLAUDECODE");
        apply_access(&mut cmd, "claude", run_id);
        stream_cli_lines(app, run_id, stage, cmd, "Claude").await
    }
}

async fn stream_codex_cli(
    app: &AppHandle,
    run_id: &str,
    stage: &str,
    model: &str,
    messages: &[ChatMessage],
    system_prompt: &str,
) -> Result<String, String> {
    let bin = which_cli("codex").ok_or_else(|| {
        "Inicia sesión con ChatGPT en Cuentas e IAs para activar Codex/ChatGPT.".to_string()
    })?;
    let staged = stage_images(run_id, messages)?;
    let combined = build_cli_prompt(messages, system_prompt);
    // `-i` admite varios valores: se coloca siempre antes de otra bandera.
    let img_paths: Vec<String> = staged.paths.iter().map(|p| p.to_string_lossy().to_string()).collect();

    #[cfg(target_os = "windows")]
    {
        let mut args = vec!["exec"];
        for p in &img_paths {
            args.push("-i");
            args.push(p.as_str());
        }
        args.push("--skip-git-repo-check");
        if !model.trim().is_empty() && model != "default" {
            args.push("-m");
            args.push(model);
        }
        if access_mode() == odx_core::settings::AccessMode::Turbo {
            args.push("--dangerously-bypass-approvals-and-sandbox");
        }
        args.push("-");
        let mut cmd = build_async_cli_command(&bin, &args);
        apply_access(&mut cmd, "codex-cwd", run_id);
        stream_cli_lines_with_stdin(app, run_id, stage, cmd, "ChatGPT / Codex", Some(combined))
            .await
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut args = vec!["exec"];
        for p in &img_paths {
            args.push("-i");
            args.push(p.as_str());
        }
        args.push("--skip-git-repo-check");
        if !model.trim().is_empty() && model != "default" {
            args.push("-m");
            args.push(model);
        }
        if access_mode() == odx_core::settings::AccessMode::Turbo {
            args.push("--dangerously-bypass-approvals-and-sandbox");
        }
        args.push(combined.as_str());
        let mut cmd = build_async_cli_command(&bin, &args);
        apply_access(&mut cmd, "codex-cwd", run_id);
        stream_cli_lines(app, run_id, stage, cmd, "ChatGPT / Codex").await
    }
}

async fn stream_gemini_cli(
    app: &AppHandle,
    run_id: &str,
    stage: &str,
    model: &str,
    messages: &[ChatMessage],
    system_prompt: &str,
) -> Result<String, String> {
    let bin = match which_cli("gemini") {
        Some(p) => p,
        None => ensure_npm_cli(app, "gemini", "@google/gemini-cli").await?,
    };
    let staged = stage_images(run_id, messages)?;
    // Gemini lee los archivos referenciados con `@ruta` dentro del espacio de trabajo.
    let at_refs: String = staged.paths.iter().map(|p| format!("\n@{}", p.display())).collect();
    let combined = format!("{}{}{}", build_cli_prompt(messages, system_prompt), staged.prompt_note(), at_refs);
    let img_dir = staged.dir.as_ref().map(|d| d.to_string_lossy().to_string());

    #[cfg(target_os = "windows")]
    {
        if combined.len() <= 24_000 {
            let mut args = vec!["-p", combined.as_str()];
            if let Some(d) = img_dir.as_deref() {
                args.push("--include-directories");
                args.push(d);
            }
            if !model.trim().is_empty() && model != "default" {
                args.push("-m");
                args.push(model);
            }
            let mut cmd = build_async_cli_command(&bin, &args);
            apply_access(&mut cmd, "gemini", run_id);
            stream_cli_lines(app, run_id, stage, cmd, "Gemini").await
        } else {
            let mut args = vec!["-p", ""];
            if let Some(d) = img_dir.as_deref() {
                args.push("--include-directories");
                args.push(d);
            }
            if !model.trim().is_empty() && model != "default" {
                args.push("-m");
                args.push(model);
            }
            let mut cmd = build_async_cli_command(&bin, &args);
            apply_access(&mut cmd, "gemini", run_id);
            stream_cli_lines_with_stdin(app, run_id, stage, cmd, "Gemini", Some(combined)).await
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut args = vec!["-p", combined.as_str()];
        if let Some(d) = img_dir.as_deref() {
            args.push("--include-directories");
            args.push(d);
        }
        if !model.trim().is_empty() && model != "default" {
            args.push("-m");
            args.push(model);
        }
        let mut cmd = build_async_cli_command(&bin, &args);
        apply_access(&mut cmd, "gemini", run_id);
        stream_cli_lines(app, run_id, stage, cmd, "Gemini").await
    }
}

async fn stream_agy_cli(
    app: &AppHandle,
    run_id: &str,
    stage: &str,
    model: &str,
    messages: &[ChatMessage],
    system_prompt: &str,
) -> Result<String, String> {
    let bin = which_cli("agy").ok_or_else(|| {
        "No se encontró el binario `agy` (~/.gemini/bin/agy) para ejecutar Carbon/Hydrogen/Neon."
            .to_string()
    })?;
    let combined = build_cli_prompt(messages, system_prompt);
    let resolved_model = if model.starts_with("gemini-4-") && model.ends_with("-flash") {
        model.replacen("-flash", "-low", 1)
    } else {
        model.to_string()
    };

    #[cfg(target_os = "windows")]
    {
        if combined.len() <= 24_000 {
            let mut args = vec![
                "-p",
                combined.as_str(),
                "--output-format",
                "text",
                "--disable-slash-commands",
            ];
            if !resolved_model.trim().is_empty() && resolved_model != "default" {
                args.push("--model");
                args.push(resolved_model.as_str());
            }
            let mut cmd = build_async_cli_command(&bin, &args);
            apply_access(&mut cmd, "agy", run_id);
            stream_cli_lines(app, run_id, stage, cmd, "Gemini / Antigravity").await
        } else {
            let mut args = vec![
                "-p",
                "--output-format",
                "text",
                "--disable-slash-commands",
            ];
            if !resolved_model.trim().is_empty() && resolved_model != "default" {
                args.push("--model");
                args.push(resolved_model.as_str());
            }
            let mut cmd = build_async_cli_command(&bin, &args);
            apply_access(&mut cmd, "agy", run_id);
            stream_cli_lines_with_stdin(
                app,
                run_id,
                stage,
                cmd,
                "Gemini / Antigravity",
                Some(combined),
            )
            .await
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut args = vec![
            "-p",
            combined.as_str(),
            "--output-format",
            "text",
            "--disable-slash-commands",
        ];
        if !resolved_model.trim().is_empty() && resolved_model != "default" {
            args.push("--model");
            args.push(resolved_model.as_str());
        }
        let mut cmd = build_async_cli_command(&bin, &args);
        apply_access(&mut cmd, "agy", run_id);
        stream_cli_lines(app, run_id, stage, cmd, "Gemini / Antigravity").await
    }
}

async fn stream_anthropic(
    app: &AppHandle,
    run_id: &str,
    stage: &str,
    model: &str,
    messages: &[ChatMessage],
    system_prompt: &str,
) -> Result<String, String> {
    let key = keychain_get("anthropic")
        .ok_or_else(|| "Falta API Key de Anthropic (Claude) en IAs y Cuentas.".to_string())?;
    let client = reqwest::Client::new();
    let msgs: Vec<serde_json::Value> = messages.iter().map(anthropic_message_json).collect();

    let body = serde_json::json!({
        "model": model,
        "max_tokens": 4096,
        "stream": true,
        "system": system_prompt,
        "messages": msgs,
    });

    let resp = client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Error conectando con Anthropic: {e}"))?;

    capture_rate_limit_headers(
        "anthropic",
        resp.headers(),
        "anthropic-ratelimit-tokens-remaining",
        "anthropic-ratelimit-tokens-limit",
    );
    if !resp.status().is_success() {
        let code = resp.status();
        let err_body = resp.text().await.unwrap_or_default();
        return Err(format!("Anthropic {code}: {err_body}"));
    }

    let mut full = String::new();
    let mut stream = resp.bytes_stream();
    let mut buf = String::new();

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| e.to_string())?;
        buf.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(pos) = buf.find('\n') {
            let line = buf[..pos].trim().to_string();
            buf = buf[pos + 1..].to_string();
            if let Some(data) = line.strip_prefix("data: ") {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(data) {
                    if let Some(delta) = val.pointer("/delta/text").and_then(|v| v.as_str()) {
                        full.push_str(delta);
                        emit_chunk(app, run_id, stage, delta, false, None);
                    }
                }
            }
        }
    }

    Ok(full)
}

async fn stream_gemini(
    app: &AppHandle,
    run_id: &str,
    stage: &str,
    model: &str,
    messages: &[ChatMessage],
    system_prompt: &str,
) -> Result<String, String> {
    let api_key = keychain_get("gemini");
    let oauth_token = keychain_get("google_oauth_token");
    if api_key.is_none() && oauth_token.is_none() {
        return Err("Conecta Google o ingresa una Gemini API Key en IAs y Cuentas.".to_string());
    }

    let contents: Vec<serde_json::Value> = messages.iter().map(gemini_content_json).collect();

    let body = serde_json::json!({
        "system_instruction": { "parts": [{ "text": system_prompt }] },
        "contents": contents,
    });

    let client = reqwest::Client::new();
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:streamGenerateContent?alt=sse"
    );

    let mut req = client.post(&url).json(&body);
    if let Some(ref k) = api_key {
        req = req.header("x-goog-api-key", k);
    } else if let Some(tok) = oauth_token {
        req = req.bearer_auth(tok);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Error conectando con Gemini: {e}"))?;

    if !resp.status().is_success() {
        let code = resp.status();
        let err_body = resp.text().await.unwrap_or_default();
        return Err(format!("Gemini {code}: {err_body}"));
    }

    let mut full = String::new();
    let mut stream = resp.bytes_stream();
    let mut buf = String::new();

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| e.to_string())?;
        buf.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(pos) = buf.find('\n') {
            let line = buf[..pos].trim().to_string();
            buf = buf[pos + 1..].to_string();
            if let Some(data) = line.strip_prefix("data: ") {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(data) {
                    if let Some(delta) = val
                        .pointer("/candidates/0/content/parts/0/text")
                        .and_then(|v| v.as_str())
                    {
                        full.push_str(delta);
                        emit_chunk(app, run_id, stage, delta, false, None);
                    }
                }
            }
        }
    }

    Ok(full)
}

async fn stream_openai_compat(
    app: &AppHandle,
    run_id: &str,
    stage: &str,
    url: &str,
    bearer: String,
    model: &str,
    messages: &[ChatMessage],
    system_prompt: &str,
) -> Result<String, String> {
    let mut msgs = vec![serde_json::json!({ "role": "system", "content": system_prompt })];
    for m in messages {
        msgs.push(openai_message_json(m));
    }

    let body = serde_json::json!({
        "model": model,
        "stream": true,
        "messages": msgs,
    });

    let client = reqwest::Client::new();
    let resp = client
        .post(url)
        .bearer_auth(bearer)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Error conectando con modelo OpenAI-compatible: {e}"))?;

    if url.contains("api.openai.com") {
        capture_rate_limit_headers(
            "openai",
            resp.headers(),
            "x-ratelimit-remaining-tokens",
            "x-ratelimit-limit-tokens",
        );
    }
    if !resp.status().is_success() {
        let code = resp.status();
        let err_body = resp.text().await.unwrap_or_default();
        return Err(format!("OpenAI/Local {code}: {err_body}"));
    }

    let mut full = String::new();
    let mut stream = resp.bytes_stream();
    let mut buf = String::new();

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| e.to_string())?;
        buf.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(pos) = buf.find('\n') {
            let line = buf[..pos].trim().to_string();
            buf = buf[pos + 1..].to_string();
            if let Some(data) = line.strip_prefix("data: ") {
                if data == "[DONE]" {
                    continue;
                }
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(data) {
                    if let Some(delta) = val
                        .pointer("/choices/0/delta/content")
                        .and_then(|v| v.as_str())
                    {
                        full.push_str(delta);
                        emit_chunk(app, run_id, stage, delta, false, None);
                    }
                }
            }
        }
    }

    Ok(full)
}

async fn stream_ollama(
    app: &AppHandle,
    run_id: &str,
    stage: &str,
    base: &str,
    model: &str,
    messages: &[ChatMessage],
    system_prompt: &str,
) -> Result<String, String> {
    let mut msgs = vec![serde_json::json!({ "role": "system", "content": system_prompt })];
    for m in messages {
        msgs.push(ollama_message_json(m));
    }

    let body = serde_json::json!({
        "model": model,
        "stream": true,
        "messages": msgs,
    });

    let client = reqwest::Client::new();
    let resp = client
        .post(format!("{base}/api/chat"))
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Error conectando con Ollama ({base}): {e}"))?;

    if !resp.status().is_success() {
        let code = resp.status();
        let err_body = resp.text().await.unwrap_or_default();
        return Err(format!("Ollama {code}: {err_body}"));
    }

    let mut full = String::new();
    let mut stream = resp.bytes_stream();
    let mut buf = String::new();

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| e.to_string())?;
        buf.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(pos) = buf.find('\n') {
            let line = buf[..pos].trim().to_string();
            buf = buf[pos + 1..].to_string();
            if line.is_empty() {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) {
                if let Some(delta) = val.pointer("/message/content").and_then(|v| v.as_str()) {
                    full.push_str(delta);
                    emit_chunk(app, run_id, stage, delta, false, None);
                }
            }
        }
    }

    Ok(full)
}

fn capture_rate_limit_headers(
    provider: &str,
    headers: &reqwest::header::HeaderMap,
    remaining_header: &str,
    limit_header: &str,
) {
    let num = |h: &str| {
        headers
            .get(h)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok())
    };
    let remaining = num(remaining_header);
    let limit = num(limit_header);
    if remaining.is_some() || limit.is_some() {
        usage::with_store(
            |s, now| s.set_api_limits(provider, remaining, limit, now),
            true,
        );
    }
}

pub fn extract_file_edits(text: &str) -> Vec<ProposedFileEdit> {
    let mut edits = Vec::new();
    let mut rest = text;
    while let Some(start_tag) = rest.find("<<<FILE:") {
        let after_tag = &rest[start_tag + 8..];
        let Some(end_path) = after_tag.find(">>>") else {
            break;
        };
        let path = after_tag[..end_path].trim().to_string();
        let body_start = &after_tag[end_path + 3..];
        let Some(end_block) = body_start.find("<<<END>>>") else {
            break;
        };
        let content = body_start[..end_block]
            .trim_start_matches(['\r', '\n'])
            .to_string();
        if !path.is_empty() {
            edits.push(ProposedFileEdit { path, content });
        }
        rest = &body_start[end_block + 9..];
    }
    edits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(provider: &str, model: &str) -> ModelTarget {
        ModelTarget {
            provider: provider.into(),
            model: model.into(),
            endpoint: None,
            label: None,
        }
    }

    fn msg(images: Vec<ImagePart>) -> ChatMessage {
        ChatMessage { role: "user".into(), content: "hola".into(), images }
    }
    fn img() -> ImagePart {
        ImagePart { mime: "image/png".into(), data: "QUJD".into() }
    }

    #[test]
    fn sin_imagenes_el_contenido_sigue_siendo_texto_plano() {
        assert_eq!(anthropic_message_json(&msg(vec![]))["content"], "hola");
        assert_eq!(openai_message_json(&msg(vec![]))["content"], "hola");
        assert!(ollama_message_json(&msg(vec![])).get("images").is_none());
        assert_eq!(gemini_content_json(&msg(vec![]))["parts"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn anthropic_envia_bloques_image_base64() {
        let v = anthropic_message_json(&msg(vec![img()]));
        let c = v["content"].as_array().unwrap();
        assert_eq!(c[0]["type"], "image");
        assert_eq!(c[0]["source"]["type"], "base64");
        assert_eq!(c[0]["source"]["media_type"], "image/png");
        assert_eq!(c[0]["source"]["data"], "QUJD");
        assert_eq!(c[1]["type"], "text");
    }

    #[test]
    fn openai_envia_image_url_data_uri() {
        let v = openai_message_json(&msg(vec![img()]));
        let c = v["content"].as_array().unwrap();
        assert_eq!(c[0]["type"], "text");
        assert_eq!(c[1]["type"], "image_url");
        assert_eq!(c[1]["image_url"]["url"], "data:image/png;base64,QUJD");
    }

    #[test]
    fn ollama_envia_images_sin_prefijo() {
        let v = ollama_message_json(&msg(vec![img()]));
        assert_eq!(v["images"][0], "QUJD");
        assert_eq!(v["content"], "hola");
    }

    #[test]
    fn gemini_envia_inline_data() {
        let v = gemini_content_json(&msg(vec![img()]));
        let parts = v["parts"].as_array().unwrap();
        assert_eq!(parts[0]["inline_data"]["mime_type"], "image/png");
        assert_eq!(parts[0]["inline_data"]["data"], "QUJD");
        assert_eq!(parts[1]["text"], "hola");
    }

    #[test]
    fn apis_y_cuentas_con_sesion_admiten_imagenes() {
        for p in [
            "anthropic", "openai", "gemini", "ollama", "local_openai",
            "claude_cli", "codex_cli", "gemini_cli",
        ] {
            assert!(provider_supports_images(p), "{p}");
        }
        assert!(!provider_supports_images("agy_cli"));
    }

    #[test]
    fn imagen_con_ia_sin_soporte_da_error_claro() {
        let primary = t("agy_cli", "x");
        let err = filter_for_images(&primary, &[]).unwrap_err();
        assert!(err.contains("no admite imágenes"), "{err}");
        assert!(!err.contains("API"), "no debe exigir API: {err}");
    }

    #[test]
    fn imagen_descarta_fallbacks_sin_soporte() {
        let primary = t("anthropic", "a");
        let fb = vec![t("agy_cli", "c"), t("openai", "o")];
        let out = filter_for_images(&primary, &fb).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].provider, "openai");
    }

    #[test]
    fn stage_images_escribe_archivos_y_los_borra_al_soltar() {
        let m = ChatMessage {
            role: "user".into(),
            content: "hola".into(),
            images: vec![ImagePart { mime: "image/png".into(), data: "QUJD".into() }],
        };
        let dir;
        {
            let staged = stage_images("run_test/../x", &[m]).unwrap();
            assert_eq!(staged.paths.len(), 1);
            let path = &staged.paths[0];
            assert_eq!(path.extension().unwrap(), "png");
            assert_eq!(std::fs::read(path).unwrap(), b"ABC");
            dir = staged.dir.clone().unwrap();
            assert!(dir.starts_with(std::env::temp_dir()), "{dir:?}");
            assert!(staged.prompt_note().contains(path.to_str().unwrap()));
        }
        assert!(!dir.exists());
    }

    #[test]
    fn stage_images_sin_imagenes_no_crea_nada() {
        let staged = stage_images("r", &[msg(vec![])]).unwrap();
        assert!(staged.dir.is_none() && staged.paths.is_empty());
        assert!(staged.prompt_note().is_empty());
    }

    #[test]
    fn stage_images_rechaza_base64_invalido() {
        let m = msg(vec![ImagePart { mime: "image/png".into(), data: "***".into() }]);
        assert!(stage_images("r", &[m]).is_err());
    }

    #[test]
    fn el_perfil_se_agrega_al_prompt_de_sistema() {
        let p = crate::prefs::UserProfile { name: "Ana".into(), field: "Derecho".into(), notes: "".into() };
        let out = append_profile("base".into(), &p);
        assert!(out.starts_with("base"));
        assert!(out.contains("Área profesional: Derecho"));
        assert_eq!(append_profile("base".into(), &Default::default()), "base");
    }

    #[test]
    fn candidate_order_dedupes_and_skips_exhausted() {
        let primary = t("claude_cli", "sonnet");
        let fb = vec![
            t("claude_cli", "sonnet"),
            t("codex_cli", "default"),
            t("ollama", "qwen"),
        ];
        let order = candidate_order(&primary, &fb, |x| x.provider == "claude_cli");
        assert_eq!(order, vec![t("codex_cli", "default"), t("ollama", "qwen")]);
        // Si todas están agotadas, igual se intenta (puede haberse reiniciado la cuota).
        let order = candidate_order(&primary, &[], |_| true);
        assert_eq!(order, vec![primary]);
    }

    #[test]
    fn test_lite_prompt_skips_harness() {
        assert_eq!(compose_lite_system_prompt("  hola  "), "hola");
        assert_eq!(compose_lite_system_prompt(""), "");
    }

    #[test]
    fn test_extract_file_edits() {
        let sample = r#"
Aquí tienes el cambio:
<<<FILE:src/main.rs>>>
fn main() {
    println!("OrchestaDex");
}
<<<END>>>
"#;
        let edits = extract_file_edits(sample);
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].path, "src/main.rs");
        assert!(edits[0].content.contains("OrchestaDex"));
    }
}
