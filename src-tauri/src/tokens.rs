//! Ahorro nativo de tokens: reduce lo que se envía a la IA sin instalar skills
//! ni plugins. Todo son funciones puras para poder probarlas.
//!
//! - Skills: índice compacto (nombre + una línea); el contenido completo solo
//!   entra cuando la consulta lo menciona, con tope por skill y total.
//! - Contexto del proyecto: tope de caracteres y sin duplicar texto.
//! - Historial: ventana por presupuesto; los mensajes viejos se recortan.

/// Máximo de caracteres de una skill cuando sí es relevante.
pub const SKILL_BODY_MAX: usize = 1200;
/// Máximo total de caracteres de skills en un prompt.
pub const SKILLS_TOTAL_MAX: usize = 3600;
/// Máximo de caracteres de la descripción del proyecto.
pub const PROJECT_DESC_MAX: usize = 900;
/// Presupuesto de caracteres del historial enviado (~4 caracteres por token).
pub const HISTORY_BUDGET: usize = 24_000;
/// Un mensaje que no es de los 2 últimos se recorta a esto.
pub const OLD_MESSAGE_MAX: usize = 1_500;

/// Primera línea útil de una skill: usa `description:` del frontmatter o el primer texto.
pub fn skill_summary(content: &str) -> String {
    let mut in_front = false;
    let mut first_text = None;
    for (i, raw) in content.lines().enumerate() {
        let line = raw.trim();
        if i == 0 && line == "---" {
            in_front = true;
            continue;
        }
        if in_front {
            if line == "---" {
                in_front = false;
                continue;
            }
            if let Some(d) = line.strip_prefix("description:") {
                return clip(d.trim().trim_matches(|c| c == '"' || c == '\''), 140);
            }
            continue;
        }
        if first_text.is_none() && !line.is_empty() && !line.starts_with('#') && !line.starts_with('<') {
            first_text = Some(line.to_string());
        }
    }
    clip(&first_text.unwrap_or_default(), 140)
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 4)
        .map(str::to_string)
        .collect()
}

/// ¿La consulta menciona la skill? Coincide el nombre o una palabra distintiva de su resumen.
pub fn skill_is_relevant(name: &str, summary: &str, query: &str) -> bool {
    let q = query.to_lowercase();
    if q.trim().is_empty() {
        return false;
    }
    let n = name.to_lowercase();
    if q.contains(&n) || q.contains(&n.replace('-', " ")) || q.contains(&n.replace('-', "_")) {
        return true;
    }
    let qw = words(&q);
    // Palabras del nombre (p. ej. "fivem-nui" → "fivem") y del resumen.
    let hay = words(&n).into_iter().chain(words(summary).into_iter().take(12));
    let mut hits = 0;
    for w in hay {
        if qw.contains(&w) {
            hits += 1;
        }
    }
    hits >= 2 || words(&n).iter().any(|w| w.len() >= 5 && qw.contains(w))
}

/// Construye el bloque de skills: índice compacto + cuerpo solo de las relevantes.
/// `skills` = (nombre, origen, contenido).
pub fn skills_block(title: &str, skills: &[(String, String, String)], query: &str) -> String {
    if skills.is_empty() {
        return String::new();
    }
    let mut out = format!("{title} (índice; el detalle se adjunta solo si la consulta lo pide):\n");
    let mut body = String::new();
    let mut used = 0usize;
    for (name, source, content) in skills {
        let summary = skill_summary(content);
        out.push_str(&format!("- {name}: {summary}\n"));
        if used < SKILLS_TOTAL_MAX && skill_is_relevant(name, &summary, query) {
            let room = SKILL_BODY_MAX.min(SKILLS_TOTAL_MAX - used);
            let excerpt: String = content.chars().take(room).collect();
            used += excerpt.chars().count();
            body.push_str(&format!("\n### Skill: {name} ({source})\n{excerpt}\n"));
        }
    }
    out.push_str(&body);
    out
}

/// Descripción del proyecto con tope. Si ya está incluida en `already`, no se repite.
pub fn project_description(desc: &str, already: &str) -> String {
    let d = desc.trim();
    if d.is_empty() {
        return String::new();
    }
    let head: String = d.chars().take(80).collect();
    if !already.is_empty() && already.contains(head.trim()) {
        return String::new();
    }
    clip(d, PROJECT_DESC_MAX)
}

/// Recorta el historial: conserva siempre el último mensaje completo, recorta los
/// viejos y descarta los más antiguos al superar el presupuesto.
pub fn trim_history<T: Clone>(
    msgs: &[T],
    len: impl Fn(&T) -> usize,
    shrink: impl Fn(&T, usize) -> T,
) -> Vec<T> {
    let n = msgs.len();
    let mut kept: Vec<T> = Vec::new();
    let mut total = 0usize;
    for (i, m) in msgs.iter().enumerate().rev() {
        let recent = n - i <= 2;
        let m = if !recent && len(m) > OLD_MESSAGE_MAX { shrink(m, OLD_MESSAGE_MAX) } else { m.clone() };
        let l = len(&m);
        if !kept.is_empty() && total + l > HISTORY_BUDGET {
            break;
        }
        total += l;
        kept.push(m);
    }
    kept.reverse();
    kept
}

/// Recorta por la mitad conservando inicio y final (donde suele estar lo útil).
pub fn shrink_text(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max * 2 / 3).collect();
    let tail: String = s.chars().skip(n - max / 3).collect();
    format!("{head}\n[…recortado para ahorrar tokens…]\n{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_uses_frontmatter_description() {
        let c = "---\nname: x\ndescription: \"Hace cosas\"\n---\n# Titulo\ncuerpo";
        assert_eq!(skill_summary(c), "Hace cosas");
        assert_eq!(skill_summary("# T\n\nPrimera linea"), "Primera linea");
    }

    #[test]
    fn block_only_includes_relevant_bodies() {
        let skills = vec![
            ("fivem-nui".to_string(), "local".to_string(), "---\ndescription: Interfaces NUI\n---\nCUERPO-NUI".to_string()),
            ("oxmysql".to_string(), "local".to_string(), "---\ndescription: SQL\n---\nCUERPO-SQL".to_string()),
        ];
        let b = skills_block("SKILLS", &skills, "arregla mi fivem-nui del inventario");
        assert!(b.contains("- oxmysql: SQL"));
        assert!(b.contains("CUERPO-NUI"));
        assert!(!b.contains("CUERPO-SQL"));
        let none = skills_block("SKILLS", &skills, "hola");
        assert!(!none.contains("CUERPO"));
    }

    #[test]
    fn index_is_much_smaller_than_full_skills() {
        let big = "x".repeat(2400);
        let skills: Vec<_> = (0..30).map(|i| (format!("s{i}"), "r".into(), big.clone())).collect();
        let b = skills_block("S", &skills, "nada");
        assert!(b.chars().count() < 30 * 400);
    }

    #[test]
    fn project_description_caps_and_dedupes() {
        let d = "a".repeat(5000);
        assert!(project_description(&d, "").chars().count() <= PROJECT_DESC_MAX);
        assert_eq!(project_description("Proyecto uno largo descripcion", "xx Proyecto uno largo descripcion yy"), "");
    }

    #[test]
    fn history_keeps_last_and_drops_oldest() {
        let msgs: Vec<String> = (0..10).map(|i| format!("{i}{}", "z".repeat(9_000))).collect();
        let out = trim_history(&msgs, |m| m.chars().count(), |m, max| shrink_text(m, max));
        assert!(out.last().unwrap().starts_with('9'));
        assert!(out.len() < msgs.len());
        assert!(out.last().unwrap().chars().count() > 9_000, "el último va completo");
    }
}
