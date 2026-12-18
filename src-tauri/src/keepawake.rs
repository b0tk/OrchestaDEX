//! Mantener el Mac despierto mientras OrchestaDex esté abierto.
//!
//! En macOS se lanza `/usr/bin/caffeinate -i -w <pid>`: `-i` evita el reposo
//! del sistema por inactividad y `-w` hace que caffeinate termine solo cuando
//! OrchestaDex muere (incluso si la app se cierra de golpe), así que el
//! bloqueo nunca queda huérfano. Al desactivar la opción o salir de la app se
//! termina el proceso explícitamente.

use std::process::Child;
use std::sync::Mutex;

#[derive(Default)]
pub struct KeepAwake {
    child: Mutex<Option<Child>>,
}

impl KeepAwake {
    /// `true` si el bloqueo de reposo está realmente activo.
    pub fn is_active(&self) -> bool {
        let mut guard = self.child.lock().unwrap_or_else(|e| e.into_inner());
        match guard.as_mut() {
            Some(c) => match c.try_wait() {
                Ok(None) => true,
                _ => {
                    *guard = None;
                    false
                }
            },
            None => false,
        }
    }

    #[cfg(target_os = "macos")]
    pub fn enable(&self) -> Result<(), String> {
        if self.is_active() {
            return Ok(());
        }
        let pid = std::process::id().to_string();
        let child = std::process::Command::new("/usr/bin/caffeinate")
            .args(["-i", "-w", &pid])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("No se pudo activar «mantener despierto»: {e}"))?;
        *self.child.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    pub fn enable(&self) -> Result<(), String> {
        Err("«Mantener despierto» solo está disponible en macOS por ahora.".to_string())
    }

    pub fn disable(&self) {
        let mut guard = self.child.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut c) = guard.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// Alinea el estado real con lo que pide el usuario.
    pub fn apply(&self, wanted: bool) -> Result<(), String> {
        if wanted {
            self.enable()
        } else {
            self.disable();
            Ok(())
        }
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        self.disable();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empieza_inactivo() {
        assert!(!KeepAwake::default().is_active());
    }

    #[test]
    fn desactivar_sin_activar_no_falla() {
        let k = KeepAwake::default();
        k.disable();
        assert!(!k.is_active());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn activar_y_liberar_en_macos() {
        let k = KeepAwake::default();
        k.enable().unwrap();
        assert!(k.is_active());
        // Idempotente: no lanza un segundo proceso.
        k.enable().unwrap();
        assert!(k.is_active());
        k.disable();
        assert!(!k.is_active());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn apply_alterna_el_estado() {
        let k = KeepAwake::default();
        k.apply(true).unwrap();
        assert!(k.is_active());
        k.apply(false).unwrap();
        assert!(!k.is_active());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn el_proceso_caffeinate_se_termina_de_verdad() {
        let k = KeepAwake::default();
        k.enable().unwrap();
        let pid = k.child.lock().unwrap().as_ref().unwrap().id();
        assert!(std::process::Command::new("/bin/kill").args(["-0", &pid.to_string()]).status().unwrap().success());
        k.disable();
        assert!(!std::process::Command::new("/bin/kill").args(["-0", &pid.to_string()]).status().unwrap().success());
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn fuera_de_macos_informa_que_no_esta_disponible() {
        assert!(KeepAwake::default().enable().unwrap_err().contains("macOS"));
    }
}
