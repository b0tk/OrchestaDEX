//! Código de enlace + cifrado autenticado.
//!
//! El código (`ODX-XXXX-XXXX-XXXX-XXXX`, 80 bits aleatorios) nunca viaja por la
//! red: ambos lados derivan de él la misma clave y solo se intercambian
//! mensajes cifrados con XSalsa20-Poly1305. Al enlazar, el equipo anfitrión
//! entrega una clave propia de 256 bits para ese equipo, así que el código
//! queda inservible después de usarlo.

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use crypto_secretbox::aead::{Aead, KeyInit};
use crypto_secretbox::{Nonce, XSalsa20Poly1305};
use rand::RngCore;
use sha2::{Digest, Sha512};

const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789"; // sin 0/O/1/I
const KDF_LABEL: &str = "odx-link-v1:";

pub type Key = [u8; 32];

/// Genera un código de enlace legible: ODX-XXXX-XXXX-XXXX-XXXX.
pub fn new_link_code() -> String {
    let mut raw = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut raw);
    let chars: Vec<char> = raw
        .iter()
        .map(|b| CODE_ALPHABET[(*b as usize) % CODE_ALPHABET.len()] as char)
        .collect();
    let groups: Vec<String> = chars.chunks(4).map(|c| c.iter().collect()).collect();
    format!("ODX-{}", groups.join("-"))
}

/// Normaliza lo que escribió la persona: mayúsculas, sin guiones ni espacios
/// y sin el prefijo ODX.
pub fn normalize_code(code: &str) -> String {
    let up: String = code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    up.strip_prefix("ODX").unwrap_or(&up).to_string()
}

/// Clave derivada del código: SHA-512(label || código)[0..32].
/// El control remoto web hace exactamente lo mismo con tweetnacl.
pub fn key_from_code(code: &str) -> Key {
    let norm = normalize_code(code);
    let digest = Sha512::digest(format!("{KDF_LABEL}{norm}").as_bytes());
    let mut key = [0u8; 32];
    key.copy_from_slice(&digest[..32]);
    key
}

pub fn random_key() -> Key {
    let mut key = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut key);
    key
}

pub fn key_to_b64(key: &Key) -> String {
    B64.encode(key)
}

pub fn key_from_b64(s: &str) -> Option<Key> {
    let raw = B64.decode(s.trim()).ok()?;
    if raw.len() != 32 {
        return None;
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&raw);
    Some(key)
}

/// Cifra y devuelve (nonce_b64, ciphertext_b64). Formato NaCl secretbox:
/// el tag Poly1305 va delante del texto cifrado, igual que tweetnacl.
pub fn seal(key: &Key, plaintext: &[u8]) -> (String, String) {
    let cipher = XSalsa20Poly1305::new(key.into());
    let mut nonce = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut nonce);
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce), plaintext)
        .expect("cifrado en memoria no falla");
    (B64.encode(nonce), B64.encode(ct))
}

pub fn open(key: &Key, nonce_b64: &str, ct_b64: &str) -> Result<Vec<u8>, String> {
    let nonce = B64
        .decode(nonce_b64)
        .map_err(|_| "nonce inválido".to_string())?;
    if nonce.len() != 24 {
        return Err("nonce inválido".into());
    }
    let ct = B64
        .decode(ct_b64)
        .map_err(|_| "mensaje inválido".to_string())?;
    let cipher = XSalsa20Poly1305::new(key.into());
    cipher
        .decrypt(Nonce::from_slice(&nonce), ct.as_ref())
        .map_err(|_| "No se pudo descifrar: código o clave incorrectos.".to_string())
}

pub fn random_id(bytes: usize) -> String {
    let mut raw = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut raw);
    raw.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_format_and_normalization() {
        let code = new_link_code();
        assert!(code.starts_with("ODX-"));
        assert_eq!(code.len(), 4 + 16 + 3);
        let lower = code.to_lowercase().replace('-', " ");
        assert_eq!(key_from_code(&code), key_from_code(&lower));
        assert_eq!(normalize_code("odx-abcd-efgh"), "ABCDEFGH");
    }

    #[test]
    fn seal_open_roundtrip_and_tamper() {
        let key = key_from_code("ODX-AAAA-BBBB-CCCC-DDDD");
        let (n, c) = seal(&key, b"hola");
        assert_eq!(open(&key, &n, &c).unwrap(), b"hola");
        let other = key_from_code("ODX-AAAA-BBBB-CCCC-DDDE");
        assert!(open(&other, &n, &c).is_err());
    }

    /// Vector compartido con tweetnacl (generado con tweetnacl 1.0.3).
    #[test]
    fn compatible_with_tweetnacl_vector() {
        let key = key_from_code("ODX-TEST-TEST-TEST-TEST");
        let nonce = B64.encode([7u8; 24]);
        let ct = "5LVEsxN+przxoM/oaLyxSI2dxpeB2iwOm/lC";
        let plain = open(&key, &nonce, ct);
        assert_eq!(plain.as_deref().ok(), Some(&b"orchestadex"[..]));
    }
}
