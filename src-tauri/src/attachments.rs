//! Adjuntos del chat: PDF, Markdown e imágenes.
//!
//! Regla de diseño: los documentos (PDF) se convierten SIEMPRE a Markdown
//! antes de que cualquier IA los consulte. Las imágenes viajan como base64 al
//! proveedor seleccionado. Nada de esto se escribe en logs ni telemetría.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;
use std::path::Path;

/// Tamaño máximo de un PDF o Markdown.
pub const MAX_DOC_BYTES: u64 = 20 * 1024 * 1024;
/// Tamaño máximo de una imagen (límite de la API de Anthropic: 5 MiB).
pub const MAX_IMAGE_BYTES: u64 = 5 * 1024 * 1024;
/// Máximo de caracteres de Markdown que se ponen a disposición de la IA.
pub const MAX_DOC_CHARS: usize = 120_000;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Pdf,
    Markdown,
    Image,
}

#[derive(Debug, Clone, Serialize)]
pub struct Attachment {
    pub name: String,
    pub kind: Kind,
    pub mime: String,
    pub size: u64,
    /// Contenido en Markdown (PDF convertido o .md). `None` en imágenes.
    pub markdown: Option<String>,
    /// Imagen en base64 (sin prefijo `data:`). `None` en documentos.
    pub image_b64: Option<String>,
    pub pages: Option<usize>,
    pub truncated: bool,
}

/// Formatos aceptados según la extensión.
pub fn classify(name: &str) -> Result<(Kind, &'static str), String> {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => Ok((Kind::Pdf, "application/pdf")),
        "md" | "markdown" => Ok((Kind::Markdown, "text/markdown")),
        "png" => Ok((Kind::Image, "image/png")),
        "jpg" | "jpeg" => Ok((Kind::Image, "image/jpeg")),
        "webp" => Ok((Kind::Image, "image/webp")),
        "gif" => Ok((Kind::Image, "image/gif")),
        other => Err(format!(
            "Formato no admitido (.{other}). Usa PDF, Markdown (.md) o imágenes PNG, JPG, WEBP o GIF."
        )),
    }
}

/// Comprueba que los primeros bytes coinciden con el formato declarado.
fn magic_matches(kind: &Kind, mime: &str, bytes: &[u8]) -> bool {
    match kind {
        Kind::Pdf => bytes.starts_with(b"%PDF-"),
        Kind::Markdown => true,
        Kind::Image => match mime {
            "image/png" => bytes.starts_with(&[0x89, b'P', b'N', b'G']),
            "image/jpeg" => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
            "image/gif" => bytes.starts_with(b"GIF8"),
            "image/webp" => bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
            _ => false,
        },
    }
}

/// Recorta a `max` caracteres (no bytes) y avisa si hubo recorte.
pub fn truncate_chars(text: &str, max: usize) -> (String, bool) {
    if text.chars().count() <= max {
        return (text.to_string(), false);
    }
    (text.chars().take(max).collect(), true)
}

/// Convierte un PDF a Markdown: un `## Página N` por página con texto.
/// Devuelve error claro si no hay texto extraíble (PDF escaneado) o está protegido.
pub fn pdf_to_markdown(bytes: &[u8]) -> Result<(String, usize), String> {
    let data = bytes.to_vec();
    // pdf-extract puede entrar en pánico con PDFs malformados.
    let pages = std::panic::catch_unwind(move || pdf_extract::extract_text_from_mem_by_pages(&data))
        .map_err(|_| "No se pudo leer el PDF (archivo dañado o con estructura no admitida).".to_string())?
        .map_err(|e| {
            let msg = e.to_string();
            if msg.to_lowercase().contains("encrypt") || msg.to_lowercase().contains("password") {
                "El PDF está protegido con contraseña. Quita la protección y vuelve a adjuntarlo.".to_string()
            } else {
                format!("No se pudo leer el PDF: {msg}")
            }
        })?;

    let total = pages.len();
    let mut out = String::new();
    for (i, page) in pages.iter().enumerate() {
        let cleaned = normalize_page_text(page);
        if cleaned.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(&format!("## Página {}\n\n{}", i + 1, cleaned));
    }
    if out.is_empty() {
        return Err(
            "Este PDF no contiene texto extraíble (probablemente es un escaneo o solo tiene imágenes). \
Adjunta las páginas como imágenes o usa un PDF con texto seleccionable."
                .to_string(),
        );
    }
    Ok((out, total))
}

fn normalize_page_text(raw: &str) -> String {
    let mut lines: Vec<&str> = raw.lines().map(|l| l.trim_end()).collect();
    while lines.first().is_some_and(|l| l.trim().is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    let mut out = String::new();
    let mut blank = 0;
    for l in lines {
        if l.trim().is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(l);
        out.push('\n');
    }
    out.trim_end().to_string()
}

/// Procesa un archivo del disco: valida, convierte y devuelve el adjunto.
pub fn process_file(path: &Path) -> Result<Attachment, String> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("archivo")
        .to_string();
    let (kind, mime) = classify(&name)?;
    let size = std::fs::metadata(path)
        .map_err(|e| format!("No se pudo leer «{name}»: {e}"))?
        .len();
    let limit = if kind == Kind::Image { MAX_IMAGE_BYTES } else { MAX_DOC_BYTES };
    if size > limit {
        return Err(format!(
            "«{name}» pesa {:.1} MB y el máximo para este tipo es {} MB.",
            size as f64 / 1_048_576.0,
            limit / 1_048_576
        ));
    }
    if size == 0 {
        return Err(format!("«{name}» está vacío."));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("No se pudo leer «{name}»: {e}"))?;
    if !magic_matches(&kind, mime, &bytes) {
        return Err(format!(
            "«{name}» no parece ser un archivo {} válido (el contenido no coincide con la extensión).",
            mime
        ));
    }

    match kind {
        Kind::Image => Ok(Attachment {
            name,
            kind,
            mime: mime.to_string(),
            size,
            markdown: None,
            image_b64: Some(STANDARD.encode(&bytes)),
            pages: None,
            truncated: false,
        }),
        Kind::Markdown => {
            let text = String::from_utf8(bytes)
                .map_err(|_| format!("«{name}» no es texto UTF-8 válido."))?;
            let (md, truncated) = truncate_chars(&text, MAX_DOC_CHARS);
            Ok(Attachment {
                name,
                kind,
                mime: mime.to_string(),
                size,
                markdown: Some(md),
                image_b64: None,
                pages: None,
                truncated,
            })
        }
        Kind::Pdf => {
            let (md, pages) = pdf_to_markdown(&bytes).map_err(|e| format!("«{name}»: {e}"))?;
            let (md, truncated) = truncate_chars(&md, MAX_DOC_CHARS);
            Ok(Attachment {
                name,
                kind,
                mime: mime.to_string(),
                size,
                markdown: Some(md),
                image_b64: None,
                pages: Some(pages),
                truncated,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Document, Object, Stream};

    /// Construye un PDF real; `pages` = texto de cada página (cadena vacía = sin texto).
    fn build_pdf(pages: &[&str]) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });
        let mut kids = vec![];
        for text in pages {
            let mut ops = vec![];
            if !text.is_empty() {
                ops.push(Operation::new("BT", vec![]));
                ops.push(Operation::new("Tf", vec!["F1".into(), 14.into()]));
                ops.push(Operation::new("Td", vec![72.into(), 700.into()]));
                ops.push(Operation::new("Tj", vec![Object::string_literal(*text)]));
                ops.push(Operation::new("ET", vec![]));
            }
            let content = Content { operations: ops };
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
                "Resources" => resources_id,
            });
            kids.push(page_id.into());
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => kids, "Count" => pages.len() as i64,
            }),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        let mut buf = vec![];
        doc.save_to(&mut buf).unwrap();
        buf
    }

    #[test]
    fn classify_acepta_los_formatos_acordados() {
        assert_eq!(classify("a.PDF").unwrap().0, Kind::Pdf);
        assert_eq!(classify("n.md").unwrap().0, Kind::Markdown);
        assert_eq!(classify("n.markdown").unwrap().0, Kind::Markdown);
        for f in ["a.png", "a.jpg", "a.JPEG", "a.webp", "a.gif"] {
            assert_eq!(classify(f).unwrap().0, Kind::Image, "{f}");
        }
    }

    #[test]
    fn classify_rechaza_otros_formatos() {
        assert!(classify("virus.exe").is_err());
        assert!(classify("sin_extension").is_err());
        assert!(classify("doc.docx").is_err());
    }

    #[test]
    fn pdf_con_texto_se_convierte_a_markdown_por_paginas() {
        let pdf = build_pdf(&["Hola mundo", "Segunda pagina"]);
        let (md, pages) = pdf_to_markdown(&pdf).unwrap();
        assert_eq!(pages, 2);
        assert!(md.contains("## Página 1"), "{md}");
        assert!(md.contains("Hola mundo"), "{md}");
        assert!(md.contains("## Página 2"), "{md}");
        assert!(md.contains("Segunda pagina"), "{md}");
    }

    #[test]
    fn pdf_sin_texto_da_error_claro() {
        let pdf = build_pdf(&["", ""]);
        let err = pdf_to_markdown(&pdf).unwrap_err();
        assert!(err.contains("no contiene texto extraíble"), "{err}");
    }

    #[test]
    fn pdf_corrupto_no_provoca_panico() {
        let err = pdf_to_markdown(b"%PDF-1.4 basura que no es un pdf").unwrap_err();
        assert!(!err.is_empty());
    }

    #[test]
    fn truncate_cuenta_caracteres_no_bytes() {
        let (t, cut) = truncate_chars("ñññññ", 3);
        assert_eq!(t, "ñññ");
        assert!(cut);
        let (t, cut) = truncate_chars("abc", 3);
        assert_eq!(t, "abc");
        assert!(!cut);
    }

    fn tmp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("odx-att-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn process_pdf_devuelve_markdown_y_no_imagen() {
        let p = tmp("informe.pdf", &build_pdf(&["Contenido"]));
        let a = process_file(&p).unwrap();
        assert_eq!(a.kind, Kind::Pdf);
        assert!(a.markdown.unwrap().contains("Contenido"));
        assert!(a.image_b64.is_none());
    }

    #[test]
    fn process_markdown_conserva_el_texto() {
        let p = tmp("nota.md", "# Título\n\ntexto ñ".as_bytes());
        let a = process_file(&p).unwrap();
        assert_eq!(a.markdown.as_deref(), Some("# Título\n\ntexto ñ"));
    }

    #[test]
    fn process_imagen_devuelve_base64() {
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3];
        let p = tmp("x.png", &png);
        let a = process_file(&p).unwrap();
        assert_eq!(a.mime, "image/png");
        assert_eq!(STANDARD.decode(a.image_b64.unwrap()).unwrap(), png);
        assert!(a.markdown.is_none());
    }

    #[test]
    fn extension_falsa_se_rechaza() {
        let p = tmp("falso.png", b"esto es texto, no un png");
        assert!(process_file(&p).unwrap_err().contains("no parece ser"));
        let p = tmp("falso.pdf", b"tampoco");
        assert!(process_file(&p).unwrap_err().contains("no parece ser"));
    }

    #[test]
    fn archivo_vacio_o_enorme_se_rechaza() {
        let p = tmp("vacio.md", b"");
        assert!(process_file(&p).unwrap_err().contains("vacío"));
        let big = vec![0xFFu8; (MAX_IMAGE_BYTES + 1) as usize];
        let mut png = vec![0x89, b'P', b'N', b'G'];
        png.extend(big);
        let p = tmp("grande.png", &png);
        assert!(process_file(&p).unwrap_err().contains("máximo"));
    }

    #[test]
    fn markdown_largo_se_recorta_y_se_avisa() {
        let long = "a".repeat(MAX_DOC_CHARS + 10);
        let p = tmp("largo.md", long.as_bytes());
        let a = process_file(&p).unwrap();
        assert!(a.truncated);
        assert_eq!(a.markdown.unwrap().chars().count(), MAX_DOC_CHARS);
    }
}
