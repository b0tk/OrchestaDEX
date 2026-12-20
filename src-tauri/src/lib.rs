mod access;
mod ai;
mod attachments;
mod auth;
mod connectors;
mod conversations;
mod discord;
mod discovery;
mod gentle;
mod keepawake;
mod logs;
mod migration;
mod node_runtime;
mod platform;
mod prefs;
mod project_config;
mod skills_plugins;
mod ssh;
mod terminal;
mod tokens;
mod updater;
mod usage;
mod workspace;

use ai::{AiManager, ChatMessage, ModelTarget};
use auth::{AuthStatus, BrowserLoginResult, GitHubProfile};
use conversations::{ConversationSummary, SavedConversation};
use discovery::DiscoveryReport;
use skills_plugins::{GitHubSkillResult, InstalledSkill, PluginEntry};
use ssh::{RemoteFsEntry, SshExecResult, SshHostEntry, SshTestResult};
use tauri::{AppHandle, Manager, RunEvent, State, WindowEvent};
use terminal::TerminalManager;
use updater::UpdateCheckResult;
use workspace::{FsEntry, GitChangedFile, GitInfo, SearchMatch, WorkspaceFileItem};

#[derive(Default)]
struct AppState {
    pty: TerminalManager,
    ai: AiManager,
    keep_awake: keepawake::KeepAwake,
}

// ───────────── Ajustes, perfil, adjuntos y conectores (0.4.2) ─────────────

#[derive(serde::Serialize)]
struct PrefsView {
    keep_awake: bool,
    keep_awake_active: bool,
    keep_awake_supported: bool,
    profile: prefs::UserProfile,
    language: String,
    loop_max_iters: u32,
    loop_confirmed: bool,
    discord_presence: bool,
}

fn prefs_view(state: &AppState, p: prefs::AppPrefs) -> PrefsView {
    PrefsView {
        keep_awake: p.keep_awake,
        keep_awake_active: state.keep_awake.is_active(),
        keep_awake_supported: cfg!(target_os = "macos"),
        profile: p.profile,
        language: p.language,
        loop_max_iters: p.loop_max_iters,
        loop_confirmed: p.loop_confirmed,
        discord_presence: !p.discord_off,
    }
}

/// Traduce la preferencia de la UI ("light" | "dark" | "system") al tema de la ventana.
/// `None` devuelve el control al sistema operativo.
fn parse_window_theme(theme: &str) -> Result<Option<tauri::Theme>, String> {
    match theme {
        "light" => Ok(Some(tauri::Theme::Light)),
        "dark" => Ok(Some(tauri::Theme::Dark)),
        "system" => Ok(None),
        other => Err(format!("tema desconocido: {other}")),
    }
}

/// Cambia el aspecto nativo de la ventana (barra, sombra, material) al tema elegido.
#[tauri::command]
fn set_window_theme(window: tauri::WebviewWindow, theme: String) -> Result<(), String> {
    let t = parse_window_theme(&theme)?;
    window.set_theme(t).map_err(|e| e.to_string())
}

#[cfg(test)]
mod window_theme_tests {
    use super::parse_window_theme;

    #[test]
    fn maps_known_themes() {
        assert_eq!(parse_window_theme("light").unwrap(), Some(tauri::Theme::Light));
        assert_eq!(parse_window_theme("dark").unwrap(), Some(tauri::Theme::Dark));
        assert_eq!(parse_window_theme("system").unwrap(), None);
    }

    #[test]
    fn rejects_unknown_theme() {
        assert!(parse_window_theme("neon").is_err());
        assert!(parse_window_theme("").is_err());
    }
}

#[tauri::command]
fn get_prefs(state: State<'_, AppState>) -> PrefsView {
    prefs_view(&state, prefs::load())
}

/// Activa o libera el bloqueo de reposo y persiste la preferencia solo si se aplicó.
#[tauri::command]
fn set_keep_awake(state: State<'_, AppState>, enabled: bool) -> Result<PrefsView, String> {
    state.keep_awake.apply(enabled)?;
    let mut p = prefs::load();
    p.keep_awake = enabled;
    let saved = prefs::save(&p)?;
    Ok(prefs_view(&state, saved))
}

/// Activa o desactiva Discord Rich Presence y persiste la preferencia.
#[tauri::command]
fn set_discord_presence(state: State<'_, AppState>, enabled: bool) -> Result<PrefsView, String> {
    let mut p = prefs::load();
    p.discord_off = !enabled;
    let saved = prefs::save(&p)?;
    if enabled {
        discord::start(true);
    } else {
        discord::stop();
    }
    Ok(prefs_view(&state, saved))
}

/// Guarda el idioma de la interfaz ("es" | "en" | "pt" | "" = automático).
#[tauri::command]
fn set_language(state: State<'_, AppState>, language: String) -> Result<PrefsView, String> {
    let lang = prefs::normalize_language(&language)?;
    let mut p = prefs::load();
    p.language = lang;
    let saved = prefs::save(&p)?;
    Ok(prefs_view(&state, saved))
}

#[tauri::command]
fn save_profile(
    state: State<'_, AppState>,
    profile: prefs::UserProfile,
) -> Result<PrefsView, String> {
    let mut p = prefs::load();
    p.profile = profile;
    let saved = prefs::save(&p)?;
    Ok(prefs_view(&state, saved))
}

#[derive(serde::Serialize)]
struct AttachOutcome {
    name: String,
    attachment: Option<attachments::Attachment>,
    error: Option<String>,
}

/// Adjunta una imagen/archivo pegado o arrastrado (contenido en base64).
#[tauri::command]
fn attach_bytes(name: String, b64: String) -> AttachOutcome {
    match attachments::attach_bytes(&name, &b64) {
        Ok(a) => AttachOutcome { name, attachment: Some(a), error: None },
        Err(e) => AttachOutcome { name, attachment: None, error: Some(e) },
    }
}

/// Captura de pantalla de macOS: `mode` = "region" | "window" | "full". `None` si se cancela.
#[tauri::command]
async fn capture_screenshot(mode: String) -> Result<Option<AttachOutcome>, String> {
    let m = attachments::parse_capture_mode(&mode)?;
    let res = tauri::async_runtime::spawn_blocking(move || attachments::capture_screenshot(m))
        .await
        .map_err(|e| e.to_string())??;
    Ok(res.map(|a| AttachOutcome { name: a.name.clone(), attachment: Some(a), error: None }))
}

/// Abre el selector nativo y procesa los archivos elegidos (PDF → Markdown).
#[tauri::command]
async fn pick_attachments(start_dir: Option<String>) -> Result<Vec<AttachOutcome>, String> {
    let mut dialog = rfd::AsyncFileDialog::new().set_title("Adjuntar al chat");
    if let Some(dir) = start_dir.filter(|d| std::path::Path::new(d).is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    let picked = dialog
        .add_filter(
            "PDF, Markdown e imágenes",
            &["pdf", "md", "markdown", "png", "jpg", "jpeg", "webp", "gif"],
        )
        .pick_files()
        .await;
    let Some(files) = picked else {
        return Ok(vec![]);
    };
    let paths: Vec<std::path::PathBuf> = files.iter().map(|f| f.path().to_path_buf()).collect();
    tokio::task::spawn_blocking(move || {
        paths
            .into_iter()
            .map(|p| {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                match attachments::process_file(&p) {
                    Ok(a) => AttachOutcome { name, attachment: Some(a), error: None },
                    Err(e) => AttachOutcome { name, attachment: None, error: Some(e) },
                }
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_connectors() -> Vec<connectors::ConnectorStatus> {
    connectors::CATALOG
        .iter()
        .map(|c| connectors::ConnectorStatus {
            id: c.id,
            label: c.label,
            description: c.description,
            docs_url: c.docs_url,
            key_help: c.key_help,
            connected: auth::keychain_get(&connectors::key_account(c.id)).is_some(),
        })
        .collect()
}

/// Guarda (o borra, si `key` está vacía) la API key en el almacén seguro.
#[tauri::command]
fn save_connector_key(id: String, key: String) -> Result<(), String> {
    connectors::find(&id).ok_or_else(|| format!("Conector desconocido: {id}"))?;
    auth::save_provider_key(&connectors::key_account(&id), &key)
}

/// Envía una tarea al conector y devuelve el enlace para seguirla.
#[tauri::command]
async fn connector_run(id: String, prompt: String) -> Result<connectors::TaskRef, String> {
    connectors::find(&id).ok_or_else(|| format!("Conector desconocido: {id}"))?;
    let key = auth::keychain_get(&connectors::key_account(&id))
        .ok_or_else(|| "Conecta primero tu API key en Ajustes → Conexiones.".to_string())?;
    match id.as_str() {
        "manus" => connectors::manus_create_task(&key, &prompt).await,
        _ => Err("Este conector aún no tiene cliente.".to_string()),
    }
}

#[tauri::command]
fn get_platform_os() -> String {
    platform::os_name().to_string()
}

#[tauri::command]
fn get_default_shell_name() -> String {
    platform::default_shell().2.to_string()
}

#[tauri::command]
async fn pick_folder() -> Option<String> {
    workspace::pick_folder().await
}

#[tauri::command]
fn list_recent_projects() -> Vec<String> {
    workspace::list_recent_projects()
}

#[tauri::command]
fn add_recent_project(path: String) -> Vec<String> {
    workspace::add_recent_project(&path)
}

#[tauri::command]
fn list_dir(path: String) -> Result<Vec<FsEntry>, String> {
    workspace::list_dir(&path)
}

#[tauri::command]
fn read_text_file(path: String) -> Result<String, String> {
    workspace::read_text_file(&path)
}

#[tauri::command]
fn write_text_file(path: String, content: String) -> Result<(), String> {
    workspace::write_text_file(&path, &content)
}

#[tauri::command]
fn create_entry(path: String, is_dir: bool) -> Result<(), String> {
    workspace::create_entry(&path, is_dir)
}

#[tauri::command]
fn delete_entry(path: String) -> Result<(), String> {
    workspace::delete_entry(&path)
}

#[tauri::command]
fn rename_entry(old_path: String, new_path: String) -> Result<(), String> {
    workspace::rename_entry(&old_path, &new_path)
}

#[tauri::command]
fn search_workspace(root: String, query: String) -> Vec<SearchMatch> {
    workspace::search_workspace(&root, &query)
}

#[tauri::command]
fn git_info(root: String) -> GitInfo {
    workspace::git_info(&root)
}

#[tauri::command]
fn git_status_files(root: String) -> Vec<GitChangedFile> {
    workspace::git_status_files(&root)
}

#[tauri::command]
fn git_diff_file(root: String, rel_path: String) -> Result<String, String> {
    workspace::git_diff_file(&root, &rel_path)
}

#[tauri::command]
fn git_commit_all(root: String, message: String) -> Result<String, String> {
    workspace::git_commit_all(&root, &message)
}

#[tauri::command]
fn list_workspace_files(root: String) -> Vec<WorkspaceFileItem> {
    workspace::list_workspace_files(&root)
}

#[tauri::command]
fn list_ssh_hosts() -> Vec<SshHostEntry> {
    ssh::list_ssh_hosts()
}

#[tauri::command]
fn save_custom_ssh_host(host: SshHostEntry) -> Result<Vec<SshHostEntry>, String> {
    ssh::save_custom_ssh_host(host)
}

#[tauri::command]
fn delete_custom_ssh_host(alias: String) -> Result<Vec<SshHostEntry>, String> {
    ssh::delete_custom_ssh_host(&alias)
}

#[tauri::command]
fn ssh_test_connection(app: AppHandle, target: String) -> SshTestResult {
    ssh::ssh_test_connection(&app, &target)
}

#[tauri::command]
fn ssh_list_dir(target: String, remote_path: String) -> Result<Vec<RemoteFsEntry>, String> {
    ssh::ssh_list_dir(&target, &remote_path)
}

#[tauri::command]
fn ssh_read_file(target: String, remote_path: String) -> Result<String, String> {
    ssh::ssh_read_file(&target, &remote_path)
}

#[tauri::command]
fn ssh_write_file(
    app: AppHandle,
    target: String,
    remote_path: String,
    content: String,
) -> Result<(), String> {
    ssh::ssh_write_file(&app, &target, &remote_path, &content)
}

#[tauri::command]
fn ssh_exec(app: AppHandle, target: String, command: String) -> Result<SshExecResult, String> {
    ssh::ssh_exec(&app, &target, &command)
}

#[tauri::command]
fn pty_spawn(
    app: AppHandle,
    state: State<'_, AppState>,
    cwd: Option<String>,
    ssh_target: Option<String>,
    cols: u16,
    rows: u16,
) -> Result<String, String> {
    state.pty.spawn(&app, cwd, ssh_target, cols, rows)
}

#[tauri::command]
fn pty_write(state: State<'_, AppState>, id: String, data: String) -> Result<(), String> {
    state.pty.write(&id, &data)
}

#[tauri::command]
fn pty_resize(state: State<'_, AppState>, id: String, cols: u16, rows: u16) -> Result<(), String> {
    state.pty.resize(&id, cols, rows)
}

#[tauri::command]
fn pty_kill(state: State<'_, AppState>, id: String) {
    state.pty.kill(&id)
}

#[tauri::command]
async fn discover_models() -> DiscoveryReport {
    discovery::discover_models().await
}

#[tauri::command]
fn list_lan_hosts() -> Vec<String> {
    discovery::list_lan_hosts()
}

#[tauri::command]
fn add_lan_host(host: String) -> Result<Vec<String>, String> {
    discovery::add_lan_host(&host)
}

#[tauri::command]
fn remove_lan_host(host: String) -> Result<Vec<String>, String> {
    discovery::remove_lan_host(&host)
}

#[tauri::command]
async fn get_auth_status() -> AuthStatus {
    auth::get_auth_status().await
}

#[tauri::command]
fn save_provider_key(provider: String, key: String) -> Result<(), String> {
    auth::save_provider_key(&provider, &key)
}

#[tauri::command]
async fn provider_browser_login(
    app: AppHandle,
    provider: String,
) -> Result<BrowserLoginResult, String> {
    auth::provider_browser_login(app, &provider).await
}

#[tauri::command]
fn provider_login_cancel(provider: String) -> bool {
    auth::cancel_provider_login(&provider)
}

#[tauri::command]
fn provider_login_input(provider: String, text: String) -> Result<(), String> {
    auth::send_provider_login_input(&provider, &text)
}

#[tauri::command]
fn provider_logout(app: AppHandle, provider: String) -> Result<(), String> {
    auth::provider_logout(&app, &provider)
}

#[tauri::command]
fn open_provider_web(app: AppHandle, provider: String) -> Result<(), String> {
    auth::open_provider_web(&app, &provider)
}

#[tauri::command]
async fn github_token_login(token: String) -> Result<GitHubProfile, String> {
    auth::github_token_login(&token).await
}

#[tauri::command]
fn github_logout() {
    auth::github_logout();
}

#[tauri::command]
async fn ai_chat_stream(
    app: AppHandle,
    state: State<'_, AppState>,
    run_id: String,
    target: ModelTarget,
    messages: Vec<ChatMessage>,
    system_context: String,
    project_root: Option<String>,
    lite: Option<bool>,
    fallbacks: Option<Vec<ModelTarget>>,
) -> Result<String, String> {
    state
        .ai
        .chat_stream(
            app,
            run_id,
            target,
            messages,
            system_context,
            project_root,
            lite.unwrap_or(false),
            fallbacks.unwrap_or_default(),
        )
        .await
}

#[tauri::command]
async fn ai_orchestrate(
    app: AppHandle,
    state: State<'_, AppState>,
    run_id: String,
    prompt: String,
    planner: ModelTarget,
    executor: ModelTarget,
    reviewer: Option<ModelTarget>,
    system_context: String,
    project_root: Option<String>,
    fallbacks: Option<Vec<ModelTarget>>,
    images: Option<Vec<ai::ImagePart>>,
) -> Result<(), String> {
    state
        .ai
        .orchestrate(
            app,
            run_id,
            prompt,
            planner,
            executor,
            reviewer,
            system_context,
            project_root,
            fallbacks.unwrap_or_default(),
            images.unwrap_or_default(),
        )
        .await
}

#[tauri::command]
fn get_usage() -> Vec<usage::UsageView> {
    usage::snapshot()
}

#[tauri::command]
fn set_usage_budget(
    app: AppHandle,
    key: String,
    budget_tokens: u64,
    window_hours: u32,
) -> Vec<usage::UsageView> {
    usage::with_store(
        |s, now| s.set_budget(&key, budget_tokens, window_hours, now),
        true,
    );
    ai::emit_usage(&app);
    usage::snapshot()
}

#[tauri::command]
fn reset_usage(app: AppHandle, key: String) -> Vec<usage::UsageView> {
    usage::with_store(|s, now| s.reset(&key, now), true);
    ai::emit_usage(&app);
    usage::snapshot()
}

/// Bucle de IA (0.5.1). Solo con carpeta de proyecto abierta; reutiliza el modo de acceso actual.
#[tauri::command]
async fn ai_loop(
    app: AppHandle,
    state: State<'_, AppState>,
    run_id: String,
    goal: String,
    target: ModelTarget,
    system_context: String,
    project_root: Option<String>,
    fallbacks: Option<Vec<ModelTarget>>,
    max_iters: Option<u32>,
) -> Result<ai::LoopOutcome, String> {
    let root = project_root
        .filter(|r| !r.trim().is_empty())
        .ok_or_else(|| "El bucle necesita una carpeta de proyecto abierta.".to_string())?;
    let max = max_iters.unwrap_or(odx_core::loop_ctrl::DEFAULT_MAX_ITERS);
    state
        .ai
        .run_loop(
            app,
            run_id,
            goal,
            target,
            system_context,
            root,
            fallbacks.unwrap_or_default(),
            max,
        )
        .await
}

/// Guarda el máximo de vueltas del bucle y si el usuario aceptó el aviso de riesgo.
#[tauri::command]
fn save_loop_prefs(
    state: State<'_, AppState>,
    max_iters: u32,
    confirmed: bool,
) -> Result<PrefsView, String> {
    let mut p = prefs::load();
    p.loop_max_iters = odx_core::loop_ctrl::clamp_iters(max_iters);
    p.loop_confirmed = p.loop_confirmed || confirmed;
    let saved = prefs::save(&p)?;
    Ok(prefs_view(&state, saved))
}

#[tauri::command]
fn ai_cancel(state: State<'_, AppState>, run_id: String) {
    state.ai.cancel(&run_id);
}

#[tauri::command]
async fn search_github_skills(query: String) -> Result<Vec<GitHubSkillResult>, String> {
    skills_plugins::search_github_skills(&query).await
}

#[tauri::command]
async fn preview_github_skill(full_name: String, branch: String) -> Result<String, String> {
    skills_plugins::preview_github_skill(&full_name, &branch).await
}

#[tauri::command]
fn install_skill(
    name: String,
    source_repo: String,
    content: String,
) -> Result<Vec<InstalledSkill>, String> {
    skills_plugins::install_skill(&name, &source_repo, &content)
}

#[tauri::command]
fn list_skills() -> Vec<InstalledSkill> {
    skills_plugins::list_skills()
}

#[tauri::command]
fn toggle_skill(name: String, enabled: bool) -> Result<Vec<InstalledSkill>, String> {
    skills_plugins::toggle_skill(&name, enabled)
}

#[tauri::command]
fn remove_skill(name: String) -> Result<Vec<InstalledSkill>, String> {
    skills_plugins::remove_skill(&name)
}

#[tauri::command]
fn list_plugins() -> Vec<PluginEntry> {
    skills_plugins::list_plugins()
}

#[tauri::command]
fn toggle_plugin(id: String, installed: bool, enabled: bool) -> Result<Vec<PluginEntry>, String> {
    skills_plugins::toggle_plugin(&id, installed, enabled)
}

#[tauri::command]
fn install_custom_plugin(name: String, repo_url: String) -> Result<Vec<PluginEntry>, String> {
    skills_plugins::install_custom_plugin(&name, &repo_url)
}

#[tauri::command]
fn remove_plugin(id: String) -> Result<Vec<PluginEntry>, String> {
    skills_plugins::remove_plugin(&id)
}

#[tauri::command]
fn get_gentle_state() -> gentle::GentleStatePayload {
    gentle::get_gentle_state()
}

#[tauri::command]
fn save_gentle_config(config: gentle::GentleConfig) -> Result<gentle::GentleStatePayload, String> {
    gentle::save_gentle_config(config)
}

#[tauri::command]
fn scan_migration_sources() -> migration::MigrationScanReport {
    migration::scan_migration_sources()
}

#[tauri::command]
fn load_external_conversation(
    source: String,
    conversation_id: String,
) -> Result<migration::LoadedConversation, String> {
    migration::load_external_conversation(&source, &conversation_id)
}

#[tauri::command]
fn migrate_from_source(
    app: AppHandle,
    source: String,
    conversation_id: Option<String>,
    import_projects: bool,
    import_skills: bool,
    import_config: bool,
) -> Result<migration::MigrationResult, String> {
    migration::migrate_from_source(
        &app,
        &source,
        conversation_id,
        import_projects,
        import_skills,
        import_config,
    )
}

#[tauri::command]
async fn export_migration_bundle(
    app: AppHandle,
    source: String,
    format: String,
    conversation_id: Option<String>,
    description: String,
) -> Result<Option<String>, String> {
    migration::export_migration_bundle(&app, &source, &format, conversation_id, description).await
}

#[tauri::command]
async fn import_migration_bundle(
    app: AppHandle,
) -> Result<Option<migration::MigrationResult>, String> {
    migration::import_migration_bundle(&app).await
}

#[tauri::command]
fn get_project_config(project_path: String) -> project_config::ProjectStatePayload {
    project_config::get_project_config(&project_path)
}

#[tauri::command]
fn save_project_config(
    config: project_config::ProjectConfig,
) -> Result<project_config::ProjectStatePayload, String> {
    project_config::save_project_config(config)
}

#[tauri::command]
fn save_project_skill(
    project_path: String,
    name: String,
    content: String,
) -> Result<project_config::ProjectStatePayload, String> {
    project_config::save_project_skill(&project_path, &name, &content)
}

#[tauri::command]
fn delete_project_skill(
    project_path: String,
    name: String,
) -> Result<project_config::ProjectStatePayload, String> {
    project_config::delete_project_skill(&project_path, &name)
}

#[tauri::command]
fn list_conversations(project_path: Option<String>) -> Vec<ConversationSummary> {
    conversations::list_conversations(project_path.as_deref())
}

#[tauri::command]
fn load_conversation(id: String) -> Result<SavedConversation, String> {
    conversations::load_conversation(&id)
}

#[tauri::command]
fn save_conversation(conversation: SavedConversation) -> Result<ConversationSummary, String> {
    conversations::save_conversation(conversation)
}

#[tauri::command]
fn rename_conversation(id: String, title: String) -> Result<ConversationSummary, String> {
    conversations::rename_conversation(&id, &title)
}

#[tauri::command]
fn delete_conversation(id: String) -> Result<(), String> {
    conversations::delete_conversation(&id)
}

#[tauri::command]
async fn check_github_update() -> Result<UpdateCheckResult, String> {
    updater::check_github_update().await
}

#[tauri::command]
async fn install_update(app: AppHandle, url: String) -> Result<String, String> {
    updater::install_update(app, url).await
}

#[tauri::command]
fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    updater::open_external_url(&url)
}

#[tauri::command]
fn open_antigravity_window(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("antigravity") {
        let _ = win.unminimize();
        let _ = win.set_focus();
        return Ok(());
    }

    let mut builder = tauri::WebviewWindowBuilder::new(
        &app,
        "antigravity",
        tauri::WebviewUrl::App("index.html?screen=antigravity".into()),
    )
    .title("OrchestaDex — Antigravity")
    .inner_size(1360.0, 860.0)
    .min_inner_size(960.0, 620.0)
    .resizable(true)
    .center();

    #[cfg(target_os = "macos")]
    {
        builder = builder
            .transparent(true)
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true)
            .traffic_light_position(tauri::LogicalPosition::new(16.0, 18.0));
    }

    #[cfg(target_os = "windows")]
    {
        builder = builder.decorations(false).transparent(true).shadow(true);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        builder = builder.decorations(false);
    }

    let win = builder
        .build()
        .map_err(|e| format!("Error abriendo ventana Antigravity: {e}"))?;

    platform::configure_secondary_window(&win);
    Ok(())
}

#[tauri::command]
fn focus_main_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

#[tauri::command]
fn win_minimize(window: tauri::Window) {
    let _ = window.minimize();
}

#[tauri::command]
fn win_toggle_maximize(window: tauri::Window) -> bool {
    let was_max = window.is_maximized().unwrap_or(false);
    if was_max {
        let _ = window.unmaximize();
    } else {
        let _ = window.maximize();
    }
    window.is_maximized().unwrap_or(!was_max)
}

#[tauri::command]
fn win_is_maximized(window: tauri::Window) -> bool {
    window.is_maximized().unwrap_or(false)
}

#[tauri::command]
fn win_close(window: tauri::Window) {
    let _ = window.close();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .manage(AppState::default())
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                platform::configure_main_window(&window);
            }
            discord::start(!prefs::load().discord_off);
            // Restaura «mantener despierto» si el usuario lo dejó activado.
            if prefs::load().keep_awake {
                if let Some(state) = app.try_state::<AppState>() {
                    if let Err(e) = state.keep_awake.enable() {
                        eprintln!("[prefs] {e}");
                    }
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_platform_os,
            get_default_shell_name,
            get_prefs,
            set_keep_awake,
            set_discord_presence,
            set_window_theme,
            set_language,
            save_profile,
            pick_attachments,
            attach_bytes,
            capture_screenshot,
            list_connectors,
            save_connector_key,
            connector_run,
            get_usage,
            set_usage_budget,
            reset_usage,
            pick_folder,
            list_recent_projects,
            add_recent_project,
            list_dir,
            read_text_file,
            write_text_file,
            create_entry,
            delete_entry,
            rename_entry,
            search_workspace,
            git_info,
            git_status_files,
            git_diff_file,
            git_commit_all,
            list_workspace_files,
            list_ssh_hosts,
            save_custom_ssh_host,
            delete_custom_ssh_host,
            ssh_test_connection,
            ssh_list_dir,
            ssh_read_file,
            ssh_write_file,
            ssh_exec,
            pty_spawn,
            pty_write,
            pty_resize,
            pty_kill,
            discover_models,
            list_lan_hosts,
            add_lan_host,
            remove_lan_host,
            get_auth_status,
            save_provider_key,
            provider_browser_login,
            provider_login_cancel,
            provider_login_input,
            provider_logout,
            open_provider_web,
            github_token_login,
            github_logout,
            ai_chat_stream,
            ai_orchestrate,
            ai_cancel,
            ai_loop,
            save_loop_prefs,
            search_github_skills,
            preview_github_skill,
            install_skill,
            list_skills,
            toggle_skill,
            remove_skill,
            list_plugins,
            toggle_plugin,
            install_custom_plugin,
            remove_plugin,
            get_gentle_state,
            save_gentle_config,
            scan_migration_sources,
            load_external_conversation,
            migrate_from_source,
            export_migration_bundle,
            import_migration_bundle,
            get_project_config,
            save_project_config,
            save_project_skill,
            delete_project_skill,
            list_conversations,
            load_conversation,
            save_conversation,
            rename_conversation,
            delete_conversation,
            check_github_update,
            install_update,
            app_version,
            open_external_url,
            open_antigravity_window,
            focus_main_window,
            win_minimize,
            win_toggle_maximize,
            win_is_maximized,
            win_close,
            access::access_mode_get,
            access::access_mode_set,
            access::xtool_status,
            access::xtool_install,
            access::xtool_command,
        ])
        .build(tauri::generate_context!())
        .expect("error building OrchestaDex");

    app.run(|app_handle, event| {
        if let RunEvent::WindowEvent {
            event: WindowEvent::CloseRequested { .. },
            ..
        }
        | RunEvent::Exit = event
        {
            if let Some(state) = app_handle.try_state::<AppState>() {
                state.pty.kill_all();
            }
        }
        if let RunEvent::Exit = event {
            discord::stop();
        }
        // Libera el bloqueo de reposo al salir (caffeinate -w es la red de seguridad si se cierra de golpe).
        if let RunEvent::Exit = event {
            if let Some(state) = app_handle.try_state::<AppState>() {
                state.keep_awake.disable();
            }
        }
    });
}
