//! Conectores de IAs externas (vídeo, presentaciones, agentes).
//!
//! Regla: solo se registra un conector cuando el proveedor publica una API
//! oficial y documentada. Hoy: **Manus** (API v2, <https://open.manus.ai/docs/v2>).
//! Para añadir otro: una entrada en `CATALOG` + su cliente. Las claves se
//! guardan en el almacén seguro del sistema (`auth::keychain_*`), nunca en
//! texto plano ni en `preferences.json`.

use serde::Serialize;

pub struct ConnectorDef {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub docs_url: &'static str,
    pub key_help: &'static str,
}

pub const CATALOG: &[ConnectorDef] = &[ConnectorDef {
    id: "manus",
    label: "Manus",
    description: "Agente autónomo: presentaciones, vídeo, investigación y tareas largas. Las tareas se ejecutan en Manus y se abren en su web.",
    docs_url: "https://open.manus.ai/docs/v2",
    key_help: "Genera una API key en Manus → Ajustes → API.",
}];

pub fn find(id: &str) -> Option<&'static ConnectorDef> {
    CATALOG.iter().find(|c| c.id == id)
}

/// Nombre bajo el que se guarda la clave en el almacén seguro.
pub fn key_account(id: &str) -> String {
    format!("connector_{id}")
}

#[derive(Debug, Serialize)]
pub struct ConnectorStatus {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub docs_url: &'static str,
    pub key_help: &'static str,
    pub connected: bool,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct TaskRef {
    pub task_id: String,
    pub task_url: String,
    pub title: String,
}

// ───────────────────────── Manus v2 ─────────────────────────

pub const MANUS_CREATE_URL: &str = "https://api.manus.ai/v2/task.create";
/// El límite de Manus es ~5 000 tokens de texto de usuario; quedamos por debajo.
pub const MANUS_MAX_PROMPT_CHARS: usize = 15_000;

pub fn manus_body(prompt: &str) -> Result<serde_json::Value, String> {
    let p = prompt.trim();
    if p.is_empty() {
        return Err("Escribe qué quieres que haga Manus.".into());
    }
    if p.chars().count() > MANUS_MAX_PROMPT_CHARS {
        return Err(format!(
            "El texto es demasiado largo para Manus (máximo {MANUS_MAX_PROMPT_CHARS} caracteres)."
        ));
    }
    Ok(serde_json::json!({ "message": { "content": p } }))
}

/// Interpreta la respuesta de `task.create` (éxito o error documentado).
pub fn manus_parse(status: u16, body: &str) -> Result<TaskRef, String> {
    let v: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| format!("Respuesta inesperada de Manus (HTTP {status})."))?;
    if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
        let task_id = v["task_id"].as_str().unwrap_or_default().to_string();
        let task_url = v["task_url"].as_str().unwrap_or_default().to_string();
        if task_id.is_empty() || task_url.is_empty() {
            return Err("Manus respondió sin identificador de tarea.".into());
        }
        // Solo se abren URLs de Manus por https.
        if !task_url.starts_with("https://manus.im/") {
            return Err("Manus devolvió una URL de tarea no reconocida.".into());
        }
        return Ok(TaskRef {
            task_id,
            task_url,
            title: v["task_title"].as_str().unwrap_or_default().to_string(),
        });
    }
    let code = v.pointer("/error/code").and_then(|x| x.as_str()).unwrap_or("error");
    let msg = v.pointer("/error/message").and_then(|x| x.as_str()).unwrap_or("sin detalle");
    Err(match code {
        "unauthenticated" => {
            "Manus rechazó la API key (inválida, caducada o revocada). Vuelve a conectarla en Ajustes.".to_string()
        }
        "rate_limited" => "Manus indica demasiadas peticiones. Espera un momento y reintenta.".to_string(),
        _ => format!("Manus ({status}, {code}): {msg}"),
    })
}

pub async fn manus_create_task(key: &str, prompt: &str) -> Result<TaskRef, String> {
    let body = manus_body(prompt)?;
    let resp = reqwest::Client::new()
        .post(MANUS_CREATE_URL)
        .header("x-manus-api-key", key)
        .json(&body)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("No se pudo contactar con Manus: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp.text().await.unwrap_or_default();
    manus_parse(status, &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogo_solo_tiene_conectores_con_api_documentada() {
        assert!(!CATALOG.is_empty());
        for c in CATALOG {
            assert!(c.docs_url.starts_with("https://"), "{}", c.id);
        }
        assert!(find("manus").is_some());
        assert!(find("inexistente").is_none());
    }

    #[test]
    fn la_clave_usa_un_espacio_propio() {
        assert_eq!(key_account("manus"), "connector_manus");
    }

    #[test]
    fn body_sigue_el_formato_v2() {
        let b = manus_body("  haz una presentación  ").unwrap();
        assert_eq!(b["message"]["content"], "haz una presentación");
    }

    #[test]
    fn body_rechaza_vacio_y_exceso() {
        assert!(manus_body("   ").is_err());
        assert!(manus_body(&"a".repeat(MANUS_MAX_PROMPT_CHARS + 1)).is_err());
        assert!(manus_body(&"a".repeat(MANUS_MAX_PROMPT_CHARS)).is_ok());
    }

    #[test]
    fn parse_exito_devuelve_tarea() {
        let r = manus_parse(
            200,
            r#"{"ok":true,"request_id":"r","task_id":"abc","task_title":"generating title...","task_url":"https://manus.im/app/abc"}"#,
        )
        .unwrap();
        assert_eq!(r.task_id, "abc");
        assert_eq!(r.task_url, "https://manus.im/app/abc");
    }

    #[test]
    fn parse_rechaza_url_ajena() {
        let e = manus_parse(200, r#"{"ok":true,"task_id":"a","task_url":"http://evil.example/x"}"#).unwrap_err();
        assert!(e.contains("no reconocida"));
    }

    #[test]
    fn parse_401_da_mensaje_accionable() {
        let e = manus_parse(
            401,
            r#"{"ok":false,"request_id":"r","error":{"code":"unauthenticated","message":"missing authentication"}}"#,
        )
        .unwrap_err();
        assert!(e.contains("API key"));
    }

    #[test]
    fn parse_error_generico_incluye_codigo() {
        let e = manus_parse(400, r#"{"ok":false,"error":{"code":"invalid_argument","message":"bad"}}"#).unwrap_err();
        assert!(e.contains("invalid_argument") && e.contains("bad"));
    }

    #[test]
    fn parse_respuesta_no_json() {
        assert!(manus_parse(502, "<html>").unwrap_err().contains("502"));
    }
}
