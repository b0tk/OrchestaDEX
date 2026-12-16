//! Contador de tokens por IA.
//!
//! Las sesiones de suscripción (Claude, ChatGPT/Codex, Google) no exponen
//! cuántos tokens quedan, así que se lleva un estimado local (≈4 caracteres
//! por token) contra un presupuesto por ventana configurable. Cuando una API
//! devuelve cabeceras de rate-limit (Anthropic / OpenAI) se usa ese valor real.
//! Si un proveedor responde "límite alcanzado" se marca agotado hasta que se
//! reinicie su ventana, y el orquestador salta a otra IA.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UsageEntry {
    pub used_tokens: u64,
    pub budget_tokens: u64,
    pub window_hours: u32,
    pub window_start: i64,
    pub exhausted_until: Option<i64>,
    pub api_remaining: Option<u64>,
    pub api_limit: Option<u64>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UsageView {
    pub key: String,
    pub label: String,
    pub used_tokens: u64,
    pub budget_tokens: u64,
    pub remaining_tokens: u64,
    pub remaining_ratio: f64,
    pub window_hours: u32,
    pub resets_at: i64,
    pub exhausted: bool,
    pub exhausted_until: Option<i64>,
    pub unlimited: bool,
    pub source: String, // estimado | api | local
    pub last_error: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct UsageStore {
    pub entries: BTreeMap<String, UsageEntry>,
}

/// Agrupa proveedores que comparten cuota.
pub fn usage_key(provider: &str) -> &'static str {
    match provider {
        "claude_cli" => "claude",
        "codex_cli" => "chatgpt",
        "gemini_cli" | "agy_cli" => "google",
        "anthropic" => "anthropic_api",
        "openai" => "openai_api",
        "gemini" => "gemini_api",
        "ollama" | "local_openai" => "local",
        _ => "otros",
    }
}

pub fn key_label(key: &str) -> &'static str {
    match key {
        "claude" => "Claude (sesión)",
        "chatgpt" => "ChatGPT / Codex",
        "google" => "Gemini / Antigravity",
        "anthropic_api" => "Claude API",
        "openai_api" => "OpenAI API",
        "gemini_api" => "Gemini API",
        "local" => "Local (Ollama / LAN)",
        _ => "Otros",
    }
}

/// Presupuesto por defecto (tokens, horas de ventana). Editable desde la UI.
fn default_budget(key: &str) -> (u64, u32) {
    match key {
        "claude" | "chatgpt" => (300_000, 5),
        "google" => (1_000_000, 24),
        _ => (1_000_000, 24),
    }
}

pub fn estimate_tokens(text: &str) -> u64 {
    let chars = text.chars().count() as u64;
    chars.div_ceil(4)
}

/// Detecta errores de cuota / rate limit. Devuelve `Some(reset_epoch)` (o
/// `Some(None)` si no trae hora de reinicio) cuando es un error de cuota.
pub fn detect_quota_error(text: &str) -> Option<Option<i64>> {
    let lower = text.to_lowercase();
    const PATTERNS: [&str; 14] = [
        "usage limit",
        "rate limit",
        "rate_limit",
        "ratelimit",
        "quota",
        "resource_exhausted",
        "resource exhausted",
        "limit reached",
        "too many requests",
        "insufficient_quota",
        "out of credits",
        "credit balance is too low",
        "límite de uso",
        " 429",
    ];
    if !PATTERNS.iter().any(|p| lower.contains(p)) {
        return None;
    }
    // Claude CLI: "Claude AI usage limit reached|1734567890"
    let reset = text.split('|').nth(1).and_then(|rest| {
        let digits: String = rest
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        digits.parse::<i64>().ok().filter(|n| *n > 1_000_000_000)
    });
    Some(reset)
}

/// Una respuesta "exitosa" de un CLI que en realidad es solo el aviso de
/// límite (sale por stdout con código 0) también cuenta como cuota agotada.
pub fn output_is_quota_notice(text: &str) -> Option<Option<i64>> {
    if text.trim().chars().count() > 400 {
        return None;
    }
    detect_quota_error(text)
}

impl UsageStore {
    fn entry_mut(&mut self, key: &str, now: i64) -> &mut UsageEntry {
        let (budget, hours) = default_budget(key);
        let e = self.entries.entry(key.to_string()).or_insert(UsageEntry {
            used_tokens: 0,
            budget_tokens: budget,
            window_hours: hours,
            window_start: now,
            exhausted_until: None,
            api_remaining: None,
            api_limit: None,
            last_error: None,
        });
        let window = i64::from(e.window_hours.max(1)) * 3600;
        if now >= e.window_start + window {
            e.window_start = now;
            e.used_tokens = 0;
            e.api_remaining = None;
        }
        if e.exhausted_until.is_some_and(|t| now >= t) {
            e.exhausted_until = None;
            e.last_error = None;
        }
        e
    }

    pub fn record(&mut self, provider: &str, tokens: u64, now: i64) {
        let key = usage_key(provider);
        if key == "local" {
            return;
        }
        let e = self.entry_mut(key, now);
        e.used_tokens = e.used_tokens.saturating_add(tokens);
        if let Some(rem) = e.api_remaining.as_mut() {
            *rem = rem.saturating_sub(tokens);
        }
    }

    pub fn set_api_limits(
        &mut self,
        provider: &str,
        remaining: Option<u64>,
        limit: Option<u64>,
        now: i64,
    ) {
        let e = self.entry_mut(usage_key(provider), now);
        if remaining.is_some() {
            e.api_remaining = remaining;
        }
        if limit.is_some() {
            e.api_limit = limit;
        }
    }

    pub fn mark_exhausted(&mut self, provider: &str, until: Option<i64>, err: &str, now: i64) {
        let e = self.entry_mut(usage_key(provider), now);
        let window_end = e.window_start + i64::from(e.window_hours.max(1)) * 3600;
        e.exhausted_until = Some(
            until
                .filter(|t| *t > now)
                .unwrap_or(window_end.max(now + 15 * 60)),
        );
        e.last_error = Some(err.chars().take(200).collect());
    }

    pub fn set_budget(&mut self, key: &str, budget_tokens: u64, window_hours: u32, now: i64) {
        let e = self.entry_mut(key, now);
        e.budget_tokens = budget_tokens.max(1_000);
        e.window_hours = window_hours.clamp(1, 24 * 31);
    }

    pub fn reset(&mut self, key: &str, now: i64) {
        let e = self.entry_mut(key, now);
        e.used_tokens = 0;
        e.window_start = now;
        e.exhausted_until = None;
        e.api_remaining = None;
        e.last_error = None;
    }

    pub fn is_exhausted(&mut self, provider: &str, now: i64) -> bool {
        let key = usage_key(provider);
        if key == "local" {
            return false;
        }
        let e = self.entry_mut(key, now);
        e.exhausted_until.is_some() || e.api_remaining == Some(0)
    }

    pub fn view(&mut self, keys: &[&str], now: i64) -> Vec<UsageView> {
        keys.iter()
            .map(|key| {
                if *key == "local" {
                    return UsageView {
                        key: key.to_string(),
                        label: key_label(key).to_string(),
                        used_tokens: 0,
                        budget_tokens: 0,
                        remaining_tokens: 0,
                        remaining_ratio: 1.0,
                        window_hours: 0,
                        resets_at: 0,
                        exhausted: false,
                        exhausted_until: None,
                        unlimited: true,
                        source: "local".into(),
                        last_error: None,
                    };
                }
                let e = self.entry_mut(key, now).clone();
                let (remaining, total, source) = match (e.api_remaining, e.api_limit) {
                    (Some(rem), Some(lim)) if lim > 0 => (rem, lim, "api"),
                    _ => (
                        e.budget_tokens.saturating_sub(e.used_tokens),
                        e.budget_tokens,
                        "estimado",
                    ),
                };
                let exhausted = e.exhausted_until.is_some() || remaining == 0;
                UsageView {
                    key: key.to_string(),
                    label: key_label(key).to_string(),
                    used_tokens: e.used_tokens,
                    budget_tokens: total,
                    remaining_tokens: if exhausted { 0 } else { remaining },
                    remaining_ratio: if exhausted || total == 0 {
                        0.0
                    } else {
                        remaining as f64 / total as f64
                    },
                    window_hours: e.window_hours,
                    resets_at: e.window_start + i64::from(e.window_hours.max(1)) * 3600,
                    exhausted,
                    exhausted_until: e.exhausted_until,
                    unlimited: false,
                    source: source.into(),
                    last_error: e.last_error.clone(),
                }
            })
            .collect()
    }
}

// ---------- Estado global persistido en ~/.orchestadex/usage.json ----------

fn store_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".orchestadex").join("usage.json"))
}

fn global() -> &'static Mutex<UsageStore> {
    static STORE: OnceLock<Mutex<UsageStore>> = OnceLock::new();
    STORE.get_or_init(|| {
        let loaded = store_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<UsageStore>(&s).ok())
            .unwrap_or_default();
        Mutex::new(loaded)
    })
}

fn save(store: &UsageStore) {
    if let Some(p) = store_path() {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(store) {
            let _ = std::fs::write(p, json);
        }
    }
}

pub fn now_secs() -> i64 {
    chrono::Utc::now().timestamp()
}

pub fn with_store<R>(f: impl FnOnce(&mut UsageStore, i64) -> R, persist: bool) -> R {
    let mut guard = global().lock().unwrap_or_else(|e| e.into_inner());
    let out = f(&mut guard, now_secs());
    if persist {
        save(&guard);
    }
    out
}

pub const ALL_KEYS: [&str; 7] = [
    "claude",
    "chatgpt",
    "google",
    "anthropic_api",
    "openai_api",
    "gemini_api",
    "local",
];

pub fn snapshot() -> Vec<UsageView> {
    with_store(|s, now| s.view(&ALL_KEYS, now), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_providers_that_share_quota() {
        assert_eq!(usage_key("gemini_cli"), usage_key("agy_cli"));
        assert_eq!(usage_key("claude_cli"), "claude");
        assert_eq!(usage_key("ollama"), "local");
    }

    #[test]
    fn records_and_rolls_window() {
        let mut s = UsageStore::default();
        s.record("claude_cli", 1_000, 0);
        let v = s.view(&["claude"], 10);
        assert_eq!(v[0].used_tokens, 1_000);
        assert_eq!(v[0].remaining_tokens, 299_000);
        // 5 h después la ventana se reinicia
        let v = s.view(&["claude"], 5 * 3600 + 1);
        assert_eq!(v[0].used_tokens, 0);
    }

    #[test]
    fn local_is_unlimited_and_never_exhausted() {
        let mut s = UsageStore::default();
        s.record("ollama", 10_000_000, 0);
        assert!(!s.is_exhausted("ollama", 0));
        assert!(s.view(&["local"], 0)[0].unlimited);
    }

    #[test]
    fn exhaustion_expires_at_reset_time() {
        let mut s = UsageStore::default();
        s.mark_exhausted("codex_cli", Some(1_000), "usage limit", 0);
        assert!(s.is_exhausted("codex_cli", 500));
        assert!(!s.is_exhausted("codex_cli", 1_001));
    }

    #[test]
    fn api_headers_override_estimate() {
        let mut s = UsageStore::default();
        s.set_api_limits("anthropic", Some(40_000), Some(80_000), 0);
        let v = s.view(&["anthropic_api"], 0);
        assert_eq!(v[0].source, "api");
        assert_eq!(v[0].remaining_tokens, 40_000);
        assert!((v[0].remaining_ratio - 0.5).abs() < 1e-9);
    }

    #[test]
    fn detects_quota_errors() {
        assert_eq!(
            detect_quota_error("Claude AI usage limit reached|1734567890"),
            Some(Some(1_734_567_890))
        );
        assert_eq!(
            detect_quota_error("Anthropic 429 Too Many Requests: rate_limit_error"),
            Some(None)
        );
        assert!(detect_quota_error("RESOURCE_EXHAUSTED: Quota exceeded").is_some());
        assert!(detect_quota_error("error: file not found").is_none());
        assert!(output_is_quota_notice(&"x".repeat(1000)).is_none());
    }

    #[test]
    fn estimates_tokens() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcde"), 2);
    }
}
