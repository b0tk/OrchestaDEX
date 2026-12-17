#[allow(dead_code)]
pub fn hide_console_window(_cmd: &mut std::process::Command) {}

#[allow(dead_code)]
pub fn hide_async_console_window(_cmd: &mut tokio::process::Command) {}

#[allow(dead_code)]
pub fn sync_command(bin: &str, args: &[&str]) -> std::process::Command {
    let mut cmd = std::process::Command::new(bin);
    cmd.args(args);
    cmd
}

pub fn async_command(bin: &str, args: &[&str]) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(bin);
    cmd.args(args);
    cmd
}

/// Configura la ventana principal en macOS conservando NSVisualEffectMaterial::Sidebar.
pub fn configure_main_window(window: &tauri::WebviewWindow) {
    use window_vibrancy::{apply_vibrancy, NSVisualEffectMaterial};
    let _ = apply_vibrancy(window, NSVisualEffectMaterial::Sidebar, None, None);
}

/// Configura ventanas secundarias en macOS con la misma vibrancia nativa.
pub fn configure_secondary_window(window: &tauri::WebviewWindow) {
    configure_main_window(window);
}

/// Usuario activo en macOS (`USER`).
pub fn default_user_env() -> Option<String> {
    std::env::var("USER")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Shell interactivo por defecto en macOS (`$SHELL` o `/bin/zsh -l`).
pub fn default_shell() -> (String, Vec<String>, &'static str) {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_string());
    let label = if shell.ends_with("bash") {
        "bash"
    } else if shell.ends_with("fish") {
        "fish"
    } else {
        "zsh"
    };
    (shell, vec!["-l".to_string()], label)
}
