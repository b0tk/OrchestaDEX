//! Bucles de IA (0.5.1): política de parada y construcción del prompt de cada vuelta.
//!
//! Lógica pura, sin E/S, para poder probarla sin red ni proveedores. La orquestación
//! real (llamadas a la IA, eventos a la UI) vive en `src-tauri/src/ai.rs`.

/// Marcador que la IA escribe en una línea propia cuando da la tarea por terminada.
pub const LOOP_DONE_MARKER: &str = "LOOP_DONE";
pub const DEFAULT_MAX_ITERS: u32 = 5;
pub const MIN_MAX_ITERS: u32 = 1;
pub const MAX_MAX_ITERS: u32 = 20;
/// Máximo de caracteres de la vuelta anterior que se reenvían en el prompt.
const PREV_OUTPUT_LIMIT: usize = 6000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    /// La IA escribió `LOOP_DONE`.
    Done,
    /// Se alcanzó el número máximo de vueltas.
    MaxIters,
    /// La salida de dos vueltas seguidas es idéntica: el bucle no avanza.
    NoChange,
    /// El proveedor se quedó sin presupuesto de tokens.
    Budget,
    /// El usuario pulsó Detener.
    Cancelled,
    /// Error de la IA dentro de una vuelta.
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Continue,
    Stop(StopReason),
}

impl StopReason {
    /// Identificador estable que consume la UI.
    pub fn as_str(&self) -> &'static str {
        match self {
            StopReason::Done => "done",
            StopReason::MaxIters => "max_iters",
            StopReason::NoChange => "no_change",
            StopReason::Budget => "budget",
            StopReason::Cancelled => "cancelled",
            StopReason::Error(_) => "error",
        }
    }
}

/// Limita el número de vueltas al rango admitido (1..=20).
pub fn clamp_iters(n: u32) -> u32 {
    n.clamp(MIN_MAX_ITERS, MAX_MAX_ITERS)
}

/// `true` si alguna línea de la salida es exactamente el marcador (ignora espacios,
/// comillas invertidas y asteriscos de formato alrededor).
pub fn contains_done_marker(output: &str) -> bool {
    output.lines().any(|line| {
        line.trim()
            .trim_matches(|c: char| c == '*' || c == '`' || c == '_')
            .trim()
            == LOOP_DONE_MARKER
    })
}

/// Decide si la vuelta `iter` (1-based) debe dar paso a otra.
///
/// Orden de prioridad: marcador de fin, presupuesto, tope de vueltas, salida repetida.
pub fn decide(
    iter: u32,
    max_iters: u32,
    output: &str,
    prev_output: Option<&str>,
    budget_ok: bool,
) -> Step {
    if contains_done_marker(output) {
        return Step::Stop(StopReason::Done);
    }
    if !budget_ok {
        return Step::Stop(StopReason::Budget);
    }
    if iter >= max_iters {
        return Step::Stop(StopReason::MaxIters);
    }
    if let Some(prev) = prev_output {
        if normalize(prev) == normalize(output) {
            return Step::Stop(StopReason::NoChange);
        }
    }
    Step::Continue
}

/// Prompt de la vuelta `iter` (1-based): objetivo, resumen de la vuelta anterior
/// y la instrucción para terminar con `LOOP_DONE`.
pub fn build_iteration_prompt(goal: &str, iter: u32, max_iters: u32, prev: Option<&str>) -> String {
    let mut out = format!("Objetivo del bucle:\n{goal}\n\n");
    match prev {
        None => out.push_str(&format!(
            "Esta es la vuelta {iter} de {max_iters}. Trabaja en el objetivo.\n"
        )),
        Some(p) => {
            out.push_str(&format!(
                "Esta es la vuelta {iter} de {max_iters}. Resultado de la vuelta anterior:\n<<<PREV\n{}\nPREV>>>\n\nRevisa lo hecho y corrige lo pendiente. Continúa sin repetir trabajo ya terminado.\n",
                truncate_chars(p, PREV_OUTPUT_LIMIT)
            ));
        }
    }
    out.push_str(&format!(
        "Si el objetivo ya está completamente cumplido, escribe una última línea con exactamente {LOOP_DONE_MARKER}."
    ));
    out
}

fn normalize(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    s.chars().take(max).collect::<String>() + "…"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_limita_al_rango_admitido() {
        assert_eq!(clamp_iters(0), 1);
        assert_eq!(clamp_iters(5), 5);
        assert_eq!(clamp_iters(20), 20);
        assert_eq!(clamp_iters(99), 20);
    }

    #[test]
    fn detecta_marcador_en_linea_propia() {
        assert!(contains_done_marker("hecho\nLOOP_DONE"));
        assert!(contains_done_marker("  `LOOP_DONE`  "));
        assert!(contains_done_marker("**LOOP_DONE**"));
        assert!(!contains_done_marker("aún no, falta LOOP_DONE en el texto"));
        assert!(!contains_done_marker("sin marcador"));
    }

    #[test]
    fn para_al_recibir_loop_done() {
        assert_eq!(
            decide(1, 5, "todo listo\nLOOP_DONE", None, true),
            Step::Stop(StopReason::Done)
        );
    }

    #[test]
    fn para_al_agotar_presupuesto() {
        assert_eq!(
            decide(1, 5, "trabajando", None, false),
            Step::Stop(StopReason::Budget)
        );
    }

    #[test]
    fn para_al_llegar_al_maximo_de_vueltas() {
        assert_eq!(
            decide(5, 5, "avance", Some("otro avance"), true),
            Step::Stop(StopReason::MaxIters)
        );
    }

    #[test]
    fn para_si_la_salida_no_cambia_entre_vueltas() {
        assert_eq!(
            decide(2, 5, "mismo  texto", Some("mismo texto"), true),
            Step::Stop(StopReason::NoChange)
        );
    }

    #[test]
    fn continua_cuando_hay_avance() {
        assert_eq!(decide(1, 5, "primer avance", None, true), Step::Continue);
        assert_eq!(
            decide(2, 5, "segundo avance", Some("primer avance"), true),
            Step::Continue
        );
    }

    #[test]
    fn prioriza_loop_done_sobre_el_tope() {
        assert_eq!(
            decide(5, 5, "LOOP_DONE", Some("x"), true),
            Step::Stop(StopReason::Done)
        );
    }

    #[test]
    fn prompt_primera_vuelta_incluye_objetivo_y_marcador() {
        let p = build_iteration_prompt("arregla el login", 1, 5, None);
        assert!(p.contains("arregla el login"));
        assert!(p.contains("vuelta 1 de 5"));
        assert!(p.contains(LOOP_DONE_MARKER));
        assert!(!p.contains("PREV"));
    }

    #[test]
    fn prompt_siguientes_vueltas_reenvia_la_anterior_acotada() {
        let long = "a".repeat(PREV_OUTPUT_LIMIT + 50);
        let p = build_iteration_prompt("objetivo", 2, 5, Some(&long));
        assert!(p.contains("vuelta 2 de 5"));
        assert!(p.contains("<<<PREV"));
        assert!(p.contains('…'));
        assert!(p.chars().count() < PREV_OUTPUT_LIMIT + 800);
    }

    #[test]
    fn stop_reason_tiene_identificadores_estables() {
        assert_eq!(StopReason::Done.as_str(), "done");
        assert_eq!(StopReason::MaxIters.as_str(), "max_iters");
        assert_eq!(StopReason::NoChange.as_str(), "no_change");
        assert_eq!(StopReason::Budget.as_str(), "budget");
        assert_eq!(StopReason::Cancelled.as_str(), "cancelled");
        assert_eq!(StopReason::Error("x".into()).as_str(), "error");
    }
}
