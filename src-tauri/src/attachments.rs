//! OrchestaDex 0.4.2: archivos adjuntos en el chat.
//!
//! Regla: los documentos (PDF, Word no, solo texto) se convierten primero a
//! Markdown y la IA consulta ese Markdown. Las imágenes se envían como imagen
//! a las APIs que las aceptan y, a las CLIs, como ruta de archivo.

use base64::Engine;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Tamaño máximo de un archivo adjunto.
const MAX_FILE_BYTES: u64 = 40 * 1024 * 1024;
/// Tamaño máximo de una imagen que se manda a la IA.
const MAX_IMAGE_BYTES: u64 = 15 * 1024 * 1024;
/// Caracteres de Markdown que se mandan por documento y en total por mensaje.
const MAX_DOC_CHARS: usize = 60_000;
const MAX_TOTAL_DOC_CHARS: usize = 150_000;

const TEXT_EXTS: &[&str] = &[
    "md", "markdown", "txt", "csv", "tsv", "json", "yaml", "yml", "toml", "xml", "html", "htm",
    "css", "js", "mjs", "ts", "tsx", "jsx", "py", "rs", "go", "java", "kt", "swift", "c", "h",
    "cpp", "hpp", "cs", "rb", "php", "lua", "sh", "sql", "ini", "cfg", "log",
];
const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp"];

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Attachment {
    pub id: String,
    /// document | image
    pub kind: String,
    pub name: String,
    pub mime: String,
    /// Archivo original copiado a ~/.orchestadex/attachments/<id>/
    pub path: String,
    /// Markdown generado (solo documentos).
    #[serde(default)]
    pub md_path: Option<String>,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub chars: usize,
    #[serde(default)]
    pub pages: Option<usize>,
    /// Aviso para la persona (PDF escaneado, recortado…).
    #[serde(default)]
    pub note: Option<String>,
}

pub fn attachments_dir() -> PathBuf {
    odx_core::paths::data_dir().join("attachments")
}

fn ext_of(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase()
}

pub fn kind_for(name: &str) -> Option<&'static str> {
    let ext = ext_of(name);
    if ext == "pdf" || TEXT_EXTS.contains(&ext.as_str()) {
        Some("document")
    } else if IMAGE_EXTS.contains(&ext.as_str()) {
        Some("image")
    } else {
        None
    }
}

fn mime_for(name: &str) -> &'static str {
    match ext_of(name).as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "md" | "markdown" => "text/markdown",
        _ => "text/plain",
    }
}

fn safe_name(name: &str) -> String {
    let base = Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("archivo");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || ".-_ ".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_start_matches('.');
    if trimmed.is_empty() {
        "archivo".into()
    } else {
        trimmed.chars().take(120).collect()
    }
}

// ───────────────────────── PDF → Markdown ─────────────────────────

/// Convierte el texto de cada página en Markdown legible:
/// une líneas cortadas, separa párrafos, detecta viñetas y títulos.
pub fn pages_to_markdown(title: &str, pages: &[String]) -> String {
    let mut out = format!("# {title}\n");
    for (i, page) in pages.iter().enumerate() {
        let body = text_to_markdown(page);
        if body.trim().is_empty() {
            continue;
        }
        if pages.len() > 1 {
            out.push_str(&format!("\n## Página {}\n\n", i + 1));
        } else {
            out.push('\n');
        }
        out.push_str(body.trim());
        out.push('\n');
    }
    out
}

fn is_bullet(line: &str) -> Option<&str> {
    for b in ["•", "●", "▪", "◦", "–", "- ", "* ", "·"] {
        if let Some(rest) = line.strip_prefix(b) {
            return Some(rest.trim());
        }
    }
    None
}

fn looks_like_heading(line: &str) -> bool {
    let letters: Vec<char> = line.chars().filter(|c| c.is_alphabetic()).collect();
    letters.len() >= 3
        && line.chars().count() <= 70
        && letters.iter().all(|c| c.is_uppercase())
        && !line.ends_with(['.', ',', ';'])
}

pub fn text_to_markdown(text: &str) -> String {
    let mut blocks: Vec<String> = Vec::new();
    let mut para = String::new();
    let flush = |para: &mut String, blocks: &mut Vec<String>| {
        let p = para.split_whitespace().collect::<Vec<_>>().join(" ");
        if !p.is_empty() {
            blocks.push(p);
        }
        para.clear();
    };
    for raw in text.replace('\r', "").replace('\u{c}', "\n").lines() {
        let line = raw.trim();
        if line.is_empty() {
            flush(&mut para, &mut blocks);
            continue;
        }
        if let Some(item) = is_bullet(line) {
            flush(&mut para, &mut blocks);
            blocks.push(format!("- {item}"));
            continue;
        }
        if looks_like_heading(line) {
            flush(&mut para, &mut blocks);
            blocks.push(format!("### {line}"));
            continue;
        }
        if para.ends_with('-') && !para.ends_with(" -") {
            // Palabra cortada con guion al final de la línea.
            para.pop();
            para.push_str(line);
        } else {
            if !para.is_empty() {
                para.push(' ');
            }
            para.push_str(line);
        }
    }
    flush(&mut para, &mut blocks);
    // Las viñetas consecutivas van juntas; el resto, separado por línea en blanco.
    let mut out = String::new();
    for (i, b) in blocks.iter().enumerate() {
        if i > 0 {
            let prev_bullet = blocks[i - 1].starts_with("- ");
            out.push_str(if prev_bullet && b.starts_with("- ") {
                "\n"
            } else {
                "\n\n"
            });
        }
        out.push_str(b);
    }
    out
}

fn pdf_pages(bytes: &[u8]) -> Result<Vec<String>, String> {
    // pdf-extract puede entrar en pánico con PDFs raros: lo aislamos.
    let data = bytes.to_vec();
    std::panic::catch_unwind(move || pdf_extract::extract_text_from_mem_by_pages(&data))
        .map_err(|_| "El PDF tiene un formato que no se pudo leer.".to_string())?
        .map_err(|e| format!("No se pudo leer el PDF: {e}"))
}

// ───────────────────────── Guardar adjuntos ─────────────────────────

pub fn prepare_from_bytes(name: &str, bytes: &[u8]) -> Result<Attachment, String> {
    let kind = kind_for(name).ok_or_else(|| {
        format!("«{name}»: formato no admitido. Usa PDF, Markdown, texto o imágenes (PNG, JPG, GIF, WEBP).")
    })?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(format!("«{name}» supera los 40 MB."));
    }
    if kind == "image" && bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(format!("La imagen «{name}» supera los 15 MB."));
    }
    let id = uuid::Uuid::new_v4().simple().to_string();
    let dir = attachments_dir().join(&id);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let fname = safe_name(name);
    let path = dir.join(&fname);
    fs::write(&path, bytes).map_err(|e| e.to_string())?;

    let mut att = Attachment {
        id,
        kind: kind.into(),
        name: fname.clone(),
        mime: mime_for(&fname).into(),
        path: path.display().to_string(),
        size: bytes.len() as u64,
        ..Default::default()
    };

    if kind == "document" {
        let stem = Path::new(&fname)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("documento")
            .to_string();
        let ext = ext_of(&fname);
        let md = if ext == "pdf" {
            let pages = pdf_pages(bytes)?;
            att.pages = Some(pages.len());
            let md = pages_to_markdown(&stem, &pages);
            let text_chars = md.chars().filter(|c| c.is_alphanumeric()).count();
            if text_chars < 20 * pages.len().max(1) {
                att.note = Some(
                    "El PDF casi no tiene texto (¿es escaneado?). La IA solo verá lo que se pudo extraer."
                        .into(),
                );
            }
            md
        } else if ext == "md" || ext == "markdown" {
            String::from_utf8_lossy(bytes).to_string()
        } else {
            let lang = if ext == "txt" { "" } else { ext.as_str() };
            format!(
                "# {fname}\n\n```{lang}\n{}\n```\n",
                String::from_utf8_lossy(bytes).trim_end()
            )
        };
        att.chars = md.chars().count();
        if att.chars > MAX_DOC_CHARS && att.note.is_none() {
            att.note = Some(format!(
                "Documento largo: la IA recibirá los primeros {} caracteres.",
                MAX_DOC_CHARS
            ));
        }
        let md_path = dir.join(format!("{stem}.md"));
        fs::write(&md_path, &md).map_err(|e| e.to_string())?;
        att.md_path = Some(md_path.display().to_string());
    }
    Ok(att)
}

pub fn prepare_from_path(path: &Path) -> Result<Attachment, String> {
    let meta = fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(format!("«{}» supera los 40 MB.", path.display()));
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("archivo")
        .to_string();
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    prepare_from_bytes(&name, &bytes)
}

/// Solo se leen archivos de la carpeta de adjuntos (la UI no puede pedir
/// rutas arbitrarias a través de un adjunto).
fn inside_attachments(p: &str) -> Option<PathBuf> {
    let root = fs::canonicalize(attachments_dir()).ok()?;
    let path = fs::canonicalize(p).ok()?;
    path.starts_with(&root).then_some(path)
}

pub fn read_markdown(att: &Attachment) -> Option<String> {
    let p = inside_attachments(att.md_path.as_deref()?)?;
    fs::read_to_string(p).ok()
}

pub fn image_base64(att: &Attachment) -> Option<String> {
    if att.kind != "image" {
        return None;
    }
    let p = inside_attachments(&att.path)?;
    let bytes = fs::read(p).ok()?;
    Some(base64::engine::general_purpose::STANDARD.encode(bytes))
}

pub fn image_path(att: &Attachment) -> Option<String> {
    if att.kind != "image" {
        return None;
    }
    inside_attachments(&att.path).map(|p| p.display().to_string())
}

fn truncate_chars(s: &str, max: usize) -> (String, bool) {
    match s.char_indices().nth(max) {
        Some((i, _)) => (s[..i].to_string(), true),
        None => (s.to_string(), false),
    }
}

/// Texto del mensaje con los documentos (ya en Markdown) añadidos.
/// `budget` es el número de caracteres de documentos que aún caben.
pub fn content_with_documents(content: &str, atts: &[Attachment], budget: &mut usize) -> String {
    let mut out = content.to_string();
    for a in atts.iter().filter(|a| a.kind == "document") {
        let Some(md) = read_markdown(a) else {
            out.push_str(&format!(
                "\n\n[Documento adjunto «{}» no disponible]",
                a.name
            ));
            continue;
        };
        let limit = MAX_DOC_CHARS.min(*budget);
        if limit == 0 {
            out.push_str(&format!(
                "\n\n[Documento adjunto «{}» omitido: se superó el límite de texto]",
                a.name
            ));
            continue;
        }
        let (text, cut) = truncate_chars(&md, limit);
        *budget = budget.saturating_sub(text.chars().count());
        out.push_str(&format!(
            "\n\n<documento nombre=\"{}\" formato=\"markdown\"{}>\n{}\n</documento>",
            a.name,
            if cut { " recortado=\"si\"" } else { "" },
            text.trim()
        ));
    }
    out
}

pub fn new_budget() -> usize {
    MAX_TOTAL_DOC_CHARS
}

// ───────────────────────── Comandos ─────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct PickResult {
    pub attachments: Vec<Attachment>,
    pub errors: Vec<String>,
}

/// Abre el selector de archivos. `kind`: "document", "image" o vacío (todo).
#[tauri::command]
pub async fn attachments_pick(kind: Option<String>) -> Result<PickResult, String> {
    let docs: Vec<&str> = std::iter::once("pdf")
        .chain(TEXT_EXTS.iter().copied())
        .collect();
    let mut dialog = rfd::AsyncFileDialog::new().set_title("Adjuntar archivos");
    dialog = match kind.as_deref() {
        Some("image") => dialog.add_filter("Imágenes", IMAGE_EXTS),
        Some("document") => dialog.add_filter("Documentos (PDF, Markdown, texto)", &docs),
        _ => {
            let all: Vec<&str> = docs.iter().chain(IMAGE_EXTS.iter()).copied().collect();
            dialog
                .add_filter("PDF, Markdown, texto e imágenes", &all)
                .add_filter("Imágenes", IMAGE_EXTS)
        }
    };
    let Some(files) = dialog.pick_files().await else {
        return Ok(PickResult {
            attachments: vec![],
            errors: vec![],
        });
    };
    let paths: Vec<PathBuf> = files.iter().map(|f| f.path().to_path_buf()).collect();
    tokio::task::spawn_blocking(move || {
        let mut res = PickResult {
            attachments: vec![],
            errors: vec![],
        };
        for p in paths {
            match prepare_from_path(&p) {
                Ok(a) => res.attachments.push(a),
                Err(e) => res.errors.push(e),
            }
        }
        res
    })
    .await
    .map_err(|e| e.to_string())
}

/// Archivos arrastrados sobre la ventana.
#[tauri::command]
pub async fn attachments_from_paths(paths: Vec<String>) -> Result<PickResult, String> {
    tokio::task::spawn_blocking(move || {
        let mut res = PickResult {
            attachments: vec![],
            errors: vec![],
        };
        for p in paths.into_iter().take(20) {
            match prepare_from_path(Path::new(&p)) {
                Ok(a) => res.attachments.push(a),
                Err(e) => res.errors.push(e),
            }
        }
        res
    })
    .await
    .map_err(|e| e.to_string())
}

/// Adjunto desde el portapapeles (contenido en base64).
#[tauri::command]
pub async fn attachment_from_bytes(
    name: String,
    data_base64: String,
) -> Result<Attachment, String> {
    let raw = data_base64
        .split_once("base64,")
        .map(|(_, d)| d)
        .unwrap_or(&data_base64)
        .to_string();
    tokio::task::spawn_blocking(move || {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(raw.trim())
            .map_err(|e| format!("Datos no válidos: {e}"))?;
        prepare_from_bytes(&name, &bytes)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Markdown de un documento adjunto (para previsualizarlo).
#[tauri::command]
pub fn attachment_markdown(attachment: Attachment) -> Result<String, String> {
    read_markdown(&attachment).ok_or_else(|| "El adjunto ya no está disponible.".into())
}

/// Miniatura (data URL) de una imagen adjunta.
#[tauri::command]
pub fn attachment_preview(attachment: Attachment) -> Result<String, String> {
    let b64 = image_base64(&attachment).ok_or("La imagen ya no está disponible.")?;
    Ok(format!("data:{};base64,{b64}", attachment.mime))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Los tests que cambian ORCHESTADEX_HOME no pueden correr a la vez.
    static HOME_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn kinds_by_extension() {
        assert_eq!(kind_for("Informe.PDF"), Some("document"));
        assert_eq!(kind_for("notas.md"), Some("document"));
        assert_eq!(kind_for("foto.JPG"), Some("image"));
        assert_eq!(kind_for("video.mp4"), None);
        assert_eq!(kind_for("sin_extension"), None);
    }

    #[test]
    fn text_to_markdown_joins_lines_bullets_and_headings() {
        let txt = "INTRODUCCIÓN\nEste es un párrafo que se\ncortó en varias líneas y una pala-\nbra partida.\n\n• primero\n• segundo\nFinal.";
        let md = text_to_markdown(txt);
        assert!(md.starts_with("### INTRODUCCIÓN\n\n"), "{md}");
        assert!(
            md.contains("Este es un párrafo que se cortó en varias líneas y una palabra partida."),
            "{md}"
        );
        assert!(md.contains("- primero\n- segundo"), "{md}");
        assert!(md.ends_with("Final."), "{md}");
    }

    #[test]
    fn pages_to_markdown_adds_page_headers() {
        let md = pages_to_markdown("doc", &["Hola".into(), "".into(), "Adiós".into()]);
        assert!(md.starts_with("# doc\n"));
        assert!(md.contains("## Página 1\n\nHola"));
        assert!(!md.contains("## Página 2"));
        assert!(md.contains("## Página 3\n\nAdiós"));
    }

    /// PDF mínimo y válido con una línea de texto por página.
    fn tiny_pdf(pages: &[&str]) -> Vec<u8> {
        let n = pages.len();
        let mut objs: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            format!(
                "<< /Type /Pages /Kids [{}] /Count {n} >>",
                (0..n)
                    .map(|i| format!("{} 0 R", 4 + i * 2))
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
                .into(),
        ];
        for (i, text) in pages.iter().enumerate() {
            let stream = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
            objs.push(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                5 + i * 2
            ));
            objs.push(format!(
                "<< /Length {} >>\nstream\n{stream}\nendstream",
                stream.len()
            ));
        }
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes(),
        );
        for off in offsets {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objs.len() + 1
            )
            .as_bytes(),
        );
        out
    }

    #[test]
    fn pdf_is_converted_to_markdown_first() {
        let _g = HOME_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!("odx-pdf-{}", uuid::Uuid::new_v4()));
        std::env::set_var("ORCHESTADEX_HOME", &tmp);
        let pdf = tiny_pdf(&["Hola desde la pagina uno", "Y esta es la pagina dos"]);
        let a = prepare_from_bytes("Informe Final.pdf", &pdf).unwrap();
        assert_eq!(a.kind, "document");
        assert_eq!(a.pages, Some(2));
        assert!(a.md_path.as_deref().unwrap().ends_with("Informe Final.md"));
        let md = read_markdown(&a).unwrap();
        assert!(md.starts_with("# Informe Final\n"), "{md}");
        assert!(
            md.contains("## Página 1\n\nHola desde la pagina uno"),
            "{md}"
        );
        assert!(
            md.contains("## Página 2\n\nY esta es la pagina dos"),
            "{md}"
        );
        assert!(prepare_from_bytes("roto.pdf", b"%PDF-1.4 basura").is_err());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn safe_name_strips_paths_and_dots() {
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name(".oculto"), "oculto");
        assert_eq!(safe_name("mi archivo (1).pdf"), "mi archivo _1_.pdf");
    }

    #[test]
    fn documents_are_converted_and_budgeted() {
        let _g = HOME_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!("odx-att-{}", uuid::Uuid::new_v4()));
        std::env::set_var("ORCHESTADEX_HOME", &tmp);
        let a = prepare_from_bytes("notas.txt", b"linea 1\nlinea 2").unwrap();
        assert_eq!(a.kind, "document");
        let md = read_markdown(&a).unwrap();
        assert!(md.starts_with("# notas.txt\n\n```\nlinea 1"));

        let mut budget = new_budget();
        let out = content_with_documents("Resume esto", std::slice::from_ref(&a), &mut budget);
        assert!(out.starts_with("Resume esto\n\n<documento nombre=\"notas.txt\""));
        assert!(budget < new_budget());

        let mut zero = 0;
        let out = content_with_documents("x", &[a.clone()], &mut zero);
        assert!(out.contains("omitido"));

        // Una ruta fuera de la carpeta de adjuntos no se lee.
        let evil = Attachment {
            md_path: Some("/etc/hosts".into()),
            ..a
        };
        assert!(read_markdown(&evil).is_none());

        let img = prepare_from_bytes("x.png", &[137, 80, 78, 71]).unwrap();
        assert_eq!(img.kind, "image");
        assert_eq!(image_base64(&img).as_deref(), Some("iVBORw=="));
        assert!(prepare_from_bytes("x.exe", b"MZ").is_err());
        let _ = fs::remove_dir_all(&tmp);
    }
}
