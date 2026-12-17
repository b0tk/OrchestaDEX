use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::ptr;

const CREATE_NO_WINDOW: u32 = 0x08000000;
const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        p_data_in: *const DataBlob,
        sz_data_descr: *const u16,
        p_optional_entropy: *const DataBlob,
        pv_reserved: *mut c_void,
        p_prompt_struct: *mut c_void,
        dw_flags: u32,
        p_data_out: *mut DataBlob,
    ) -> i32;

    fn CryptUnprotectData(
        p_data_in: *const DataBlob,
        ppsz_data_descr: *mut *mut u16,
        p_optional_entropy: *const DataBlob,
        pv_reserved: *mut c_void,
        p_prompt_struct: *mut c_void,
        dw_flags: u32,
        p_data_out: *mut DataBlob,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
}

/// Cifra bytes sensibles usando Windows DPAPI vinculado al usuario actual.
pub fn dpapi_encrypt(plaintext: &[u8]) -> Result<Vec<u8>, String> {
    static EMPTY_BYTE: u8 = 0;
    let data_in = DataBlob {
        cb_data: u32::try_from(plaintext.len())
            .map_err(|_| "Datos demasiado grandes para cifrar con DPAPI".to_string())?,
        pb_data: if plaintext.is_empty() {
            (&EMPTY_BYTE as *const u8) as *mut u8
        } else {
            plaintext.as_ptr() as *mut u8
        },
    };
    let mut data_out = DataBlob {
        cb_data: 0,
        pb_data: ptr::null_mut(),
    };

    let ok = unsafe {
        CryptProtectData(
            &data_in,
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut data_out,
        )
    };
    if ok == 0 {
        return Err(format!(
            "Error cifrando credenciales con Windows DPAPI: {}",
            std::io::Error::last_os_error()
        ));
    }
    let out = if data_out.pb_data.is_null() || data_out.cb_data == 0 {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(data_out.pb_data, data_out.cb_data as usize) }.to_vec()
    };
    if !data_out.pb_data.is_null() {
        unsafe {
            LocalFree(data_out.pb_data as *mut c_void);
        }
    }
    Ok(out)
}

/// Descifra bytes protegidos con Windows DPAPI del usuario actual.
pub fn dpapi_decrypt(ciphertext: &[u8]) -> Result<Vec<u8>, String> {
    if ciphertext.is_empty() {
        return Err("Blob DPAPI vacío".to_string());
    }
    let data_in = DataBlob {
        cb_data: u32::try_from(ciphertext.len())
            .map_err(|_| "Blob DPAPI demasiado grande".to_string())?,
        pb_data: ciphertext.as_ptr() as *mut u8,
    };
    let mut data_out = DataBlob {
        cb_data: 0,
        pb_data: ptr::null_mut(),
    };

    let ok = unsafe {
        CryptUnprotectData(
            &data_in,
            ptr::null_mut(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut data_out,
        )
    };
    if ok == 0 {
        return Err(format!(
            "Error descifrando credenciales con Windows DPAPI: {}",
            std::io::Error::last_os_error()
        ));
    }
    let out = if data_out.pb_data.is_null() || data_out.cb_data == 0 {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(data_out.pb_data, data_out.cb_data as usize) }.to_vec()
    };
    if !data_out.pb_data.is_null() {
        unsafe {
            LocalFree(data_out.pb_data as *mut c_void);
        }
    }
    Ok(out)
}

/// Evita el parpadeo de una ventana de consola negra al lanzar subprocesos en Windows.
pub fn hide_console_window(cmd: &mut std::process::Command) {
    cmd.creation_flags(CREATE_NO_WINDOW);
}

/// Evita el parpadeo de una ventana de consola negra en subprocesos asíncronos de Tokio.
pub fn hide_async_console_window(cmd: &mut tokio::process::Command) {
    cmd.creation_flags(CREATE_NO_WINDOW);
}

/// Resuelve `node.exe` preferido (Node administrado o junto al shim) para ejecutar
/// shims `.cmd` de npm directamente sin pasar por `cmd.exe`.
fn resolve_node_executable(shim_path: &Path) -> PathBuf {
    if let Some(managed) = crate::node_runtime::managed_node_bin_dir() {
        let cand = managed.join("node.exe");
        if cand.is_file() {
            return cand;
        }
    }
    if let Some(parent) = shim_path.parent() {
        let local = parent.join("node.exe");
        if local.is_file() {
            return local;
        }
    }
    if let Some(found) = crate::discovery::which_cli("node") {
        let cand = PathBuf::from(&found);
        if cand.is_file() {
            return cand;
        }
    }
    PathBuf::from("node.exe")
}

/// Construye un `std::process::Command` ocultando consola.
/// Si `bin` es un shim `.cmd` de npm, ejecuta `node.exe <script.js>` directamente
/// para evitar el límite de 8,191 chars y el escapado de metacaracteres de `cmd.exe`.
pub fn sync_command(bin: &str, args: &[&str]) -> std::process::Command {
    let mut cmd = if super::needs_cmd_wrapper(bin) {
        let path = Path::new(bin);
        if let Some(js_entry) = super::resolve_npm_cmd_shim(path) {
            let mut c = std::process::Command::new(resolve_node_executable(path));
            c.arg(js_entry).args(args);
            c
        } else {
            let mut c = std::process::Command::new("cmd.exe");
            c.arg("/C").arg(bin).args(args);
            c
        }
    } else {
        let mut c = std::process::Command::new(bin);
        c.args(args);
        c
    };
    hide_console_window(&mut cmd);
    cmd
}

/// Construye un `tokio::process::Command` ocultando consola y resolviendo shims `.cmd`.
pub fn async_command(bin: &str, args: &[&str]) -> tokio::process::Command {
    let mut cmd = if super::needs_cmd_wrapper(bin) {
        let path = Path::new(bin);
        if let Some(js_entry) = super::resolve_npm_cmd_shim(path) {
            let mut c = tokio::process::Command::new(resolve_node_executable(path));
            c.arg(js_entry).args(args);
            c
        } else {
            let mut c = tokio::process::Command::new("cmd.exe");
            c.arg("/C").arg(bin).args(args);
            c
        }
    } else {
        let mut c = tokio::process::Command::new(bin);
        c.args(args);
        c
    };
    hide_async_console_window(&mut cmd);
    cmd
}

fn apply_windows_backdrop(window: &tauri::WebviewWindow) {
    // Mica en Windows 11; respaldo a Acrylic oscuro en Windows 10.
    if window_vibrancy::apply_mica(window, Some(true)).is_err() {
        let _ = window_vibrancy::apply_acrylic(window, Some((8, 9, 10, 220)));
    }
}

/// Configura la ventana principal en Windows (sin barra nativa y con Mica/Acrylic).
pub fn configure_main_window(window: &tauri::WebviewWindow) {
    let _ = window.set_decorations(false);
    apply_windows_backdrop(window);
}

/// Configura ventanas secundarias en Windows con Mica/Acrylic.
pub fn configure_secondary_window(window: &tauri::WebviewWindow) {
    apply_windows_backdrop(window);
}

/// Usuario activo del sistema operativo (`USERNAME`, con respaldo a `USER`).
pub fn default_user_env() -> Option<String> {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Shell interactivo por defecto en Windows: prioriza PowerShell 7 (`pwsh`),
/// luego Windows PowerShell (`powershell.exe`) y finalmente `COMSPEC`/`cmd.exe`.
pub fn default_shell() -> (String, Vec<String>, &'static str) {
    if let Some(pwsh) = crate::discovery::which_cli("pwsh") {
        return (pwsh, vec!["-NoLogo".to_string()], "PowerShell 7");
    }
    if let Some(ps) = crate::discovery::which_cli("powershell") {
        return (ps, vec!["-NoLogo".to_string()], "PowerShell");
    }
    let comspec = std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".to_string());
    (comspec, Vec::new(), "CMD")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dpapi_roundtrip() {
        let secret = br#"{"anthropic":"sk-ant-test-12345"}"#;
        let enc = dpapi_encrypt(secret).expect("dpapi encrypt should succeed");
        assert_ne!(enc.as_slice(), secret);
        let dec = dpapi_decrypt(&enc).expect("dpapi decrypt should succeed");
        assert_eq!(dec.as_slice(), secret);
    }

    #[test]
    fn test_dpapi_empty_slice_handling() {
        let enc_empty = dpapi_encrypt(&[]).expect("dpapi encrypt empty slice should not pass dangling ptr");
        let dec_empty = dpapi_decrypt(&enc_empty).expect("dpapi decrypt empty payload should succeed");
        assert!(dec_empty.is_empty());
        assert!(dpapi_decrypt(&[]).is_err());
    }
}
