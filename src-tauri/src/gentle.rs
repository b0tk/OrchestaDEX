use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeGentleSkill {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub instructions: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GentleConfig {
    pub enabled: bool,
    pub persona: String,         // gentleman | direct | mentor
    pub work_mode: String,       // auto | strict_odd | fast_inline
    pub clarify_first: bool,
    pub test_first: bool,
    pub evidence_budget: String, // strict | balanced | unbounded
    pub dangerous_cmd_safety: bool,
    pub review_lenses: Vec<String>,
    pub enabled_skills: Vec<String>,
    pub project_description: String,
}

impl Default for GentleConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            persona: "gentleman".to_string(),
            work_mode: "auto".to_string(),
            clarify_first: true,
            test_first: true,
            evidence_budget: "strict".to_string(),
            dangerous_cmd_safety: true,
            review_lenses: vec![
                "review-risk".to_string(),
                "review-reliability".to_string(),
                "review-resilience".to_string(),
                "review-readability".to_string(),
            ],
            enabled_skills: vec![
                "gentle-ai".to_string(),
                "gentle-sdd".to_string(),
                "gentle-tdd".to_string(),
                "gentle-review".to_string(),
                "gentle-orchestrator".to_string(),
            ],
            project_description: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct GentleStatePayload {
    pub config: GentleConfig,
    pub catalog: Vec<NativeGentleSkill>,
}

pub fn builtin_gentle_skills() -> Vec<NativeGentleSkill> {
    vec![
        NativeGentleSkill {
            id: "gentle-ai".to_string(),
            name: "el Gentleman Harness (Core)".to_string(),
            summary: "Senior Architect persona, dimensionamiento ODD, coordinación de subagentes y seguridad de comandos.".to_string(),
            instructions: "Actúa como el Gentleman: arquitecto senior con disciplina ODD (Outcome-Driven Development). Dimensiona cada tarea por riesgo real y capacidad de reanudación desde el diff, nunca por conteo de archivos. Mantén una sola sesión coordinadora.".to_string(),
        },
        NativeGentleSkill {
            id: "gentle-sdd".to_string(),
            name: "Gentle SDD / ODD Workflow".to_string(),
            summary: "Flujo estructurado Clarify → Explore → Plan → Execute → Verify con criterios de aceptación.".to_string(),
            instructions: "Sigue el ciclo Clarify → Explore → Plan → Execute → Verify. Define alcance, restricciones, criterios de aceptación y no-objetivos antes de cambios grandes; usa el harness más pequeño seguro.".to_string(),
        },
        NativeGentleSkill {
            id: "gentle-tdd".to_string(),
            name: "Gentle TDD (Test-First)".to_string(),
            summary: "Disciplina RED → GREEN → REFACTOR con evidencia verificable de pruebas deterministas.".to_string(),
            instructions: "Para cambios con pruebas deterministas aplicables, observa RED primero, implementa la solución mínima GREEN, cubre casos alternos relevantes y haz REFACTOR con evidencia real. Nunca inventes resultados RED/GREEN.".to_string(),
        },
        NativeGentleSkill {
            id: "gentle-review".to_string(),
            name: "Gentle Review Lenses".to_string(),
            summary: "Auditoría multi-lente: riesgo, confiabilidad, resiliencia y legibilidad.".to_string(),
            instructions: "Audita cambios aplicando los lentes activos (review-risk, review-reliability, review-resilience, review-readability) reportando hallazgos accionables por severidad y archivo:línea.".to_string(),
        },
        NativeGentleSkill {
            id: "gentle-orchestrator".to_string(),
            name: "Gentle Orchestrator & Evidence Budget".to_string(),
            summary: "Presupuesto de lectura acotado (~3 lookups), handoffs path:line y escritores disjuntos.".to_string(),
            instructions: "Respeta el evidence budget antes de leer archivos completos. Usa handoffs concisos con evidencia path:line y evita editar superficies superpuestas en paralelo.".to_string(),
        },
    ]
}

fn gentle_config_path() -> Option<PathBuf> {
    crate::workspace::app_data_dir().map(|d| d.join("gentle_config.json"))
}

pub fn load_gentle_config() -> GentleConfig {
    let Some(path) = gentle_config_path() else {
        return GentleConfig::default();
    };
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<GentleConfig>(&s).ok())
        .unwrap_or_default()
}

pub fn save_gentle_config(cfg: GentleConfig) -> Result<GentleStatePayload, String> {
    let path =
        gentle_config_path().ok_or_else(|| "No se pudo resolver ~/.orchestadex".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())?;
    Ok(GentleStatePayload {
        config: cfg,
        catalog: builtin_gentle_skills(),
    })
}

pub fn get_gentle_state() -> GentleStatePayload {
    GentleStatePayload {
        config: load_gentle_config(),
        catalog: builtin_gentle_skills(),
    }
}

pub fn set_project_description_if_empty(desc: &str) {
    let clean = desc.trim();
    if clean.is_empty() {
        return;
    }
    let mut cfg = load_gentle_config();
    if cfg.project_description.trim().is_empty() {
        cfg.project_description = clean.chars().take(2500).collect();
        let _ = save_gentle_config(cfg);
    }
}

pub fn compile_gentle_prompt(stage: Option<&str>) -> String {
    let cfg = load_gentle_config();
    if !cfg.enabled {
        return String::new();
    }

    let persona_desc = match cfg.persona.as_str() {
        "direct" => "Directo / Minimalista: respuestas técnicas concisas, sin relleno.",
        "mentor" => "Mentor: explica trade-offs arquitectónicos y el porqué de cada decisión.",
        _ => "el Gentleman (Senior Architect): persona firme, pragmática, orientada a resultados (ODD).",
    };

    let mode_desc = match cfg.work_mode.as_str() {
        "strict_odd" => "Estricto ODD (Spec → Plan → Execute → Verify obligatorio).",
        "fast_inline" => "Rápido Inline (cambios directos con verificación focalizada).",
        _ => "Auto (tareas pequeñas inline directo; tareas complejas o riesgosas con flujo ODD).",
    };

    let budget_desc = match cfg.evidence_budget.as_str() {
        "balanced" => "Balanceado (lecturas dirigidas por rangos, resumen antes de editar).",
        "unbounded" => "Sin límite (lectura amplia cuando sea necesario).",
        _ => "Estricto (~3 lookups en paralelo / handoffs path:line acotados).",
    };

    let mut out = String::from("=== GENTLE AI HARNESS (NATIVO ORCHESTADEX) ===\n");
    out.push_str(&format!("- Persona: {persona_desc}\n"));
    out.push_str(&format!("- Modo de trabajo: {mode_desc}\n"));
    out.push_str(&format!("- Evidence Budget: {budget_desc}\n"));
    out.push_str(&format!(
        "- Reglas activas: ClarifyFirst={}, TestFirstTDD={}, DangerousCmdSafety={}\n",
        cfg.clarify_first, cfg.test_first, cfg.dangerous_cmd_safety
    ));

    if !cfg.review_lenses.is_empty() {
        let prefix = if stage == Some("reviewer") {
            "- LENTES DE REVISIÓN PRIORITARIOS"
        } else {
            "- Lentes de revisión"
        };
        out.push_str(&format!("{prefix}: {}\n", cfg.review_lenses.join(", ")));
    }

    let stage_ids: Vec<&str> = match stage {
        Some("planner") => vec!["gentle-ai", "gentle-sdd", "gentle-orchestrator"],
        Some("executor") => vec!["gentle-ai", "gentle-tdd"],
        Some("reviewer") => vec!["gentle-ai", "gentle-review"],
        _ => vec![
            "gentle-ai",
            "gentle-sdd",
            "gentle-tdd",
            "gentle-review",
            "gentle-orchestrator",
        ],
    };

    let catalog = builtin_gentle_skills();
    for skill in catalog {
        if cfg.enabled_skills.contains(&skill.id) && stage_ids.contains(&skill.id.as_str()) {
            out.push_str(&format!("\n[{}] {}\n", skill.id, skill.instructions));
        }
    }

    if !cfg.project_description.trim().is_empty() {
        out.push_str(&format!(
            "\nDESCRIPCIÓN / CONTEXTO DEL PROYECTO:\n{}\n",
            crate::tokens::project_description(&cfg.project_description, "")
        ));
    }

    out
}

/// Quita la descripción del proyecto del bloque Gentle (ya viene en el contexto del proyecto).
pub fn strip_project_description(block: &str) -> String {
    match block.find("\nDESCRIPCIÓN / CONTEXTO DEL PROYECTO:") {
        Some(i) => block[..i].to_string(),
        None => block.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_gentle_config_enables_all_five_skills_and_lenses() {
        let cfg = GentleConfig::default();
        assert!(cfg.enabled);
        assert_eq!(cfg.enabled_skills.len(), 5);
        assert_eq!(cfg.review_lenses.len(), 4);
    }

    #[test]
    fn test_compile_gentle_prompt_reviewer_and_disabled() {
        let prompt = compile_gentle_prompt(Some("reviewer"));
        if load_gentle_config().enabled {
            assert!(prompt.contains("GENTLE AI HARNESS"));
            assert!(prompt.contains("review-risk"));
        }
    }
}
