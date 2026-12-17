use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use crate::ssh::list_ssh_hosts;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredModel {
    pub id: String,
    pub label: String,
    pub provider: String, // claude_cli | ollama | local_openai
    pub model: String,
    pub endpoint: String,
    pub host: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiscoveryReport {
    pub claude_cli_path: Option<String>,
    pub gemini_cli_path: Option<String>,
    pub codex_cli_path: Option<String>,
    pub agy_cli_path: Option<String>,
    pub gh_cli_path: Option<String>,
    pub models: Vec<DiscoveredModel>,
    pub scanned_hosts: Vec<String>,
}

pub fn tools_dir() -> Option<PathBuf> {
    crate::workspace::app_data_dir().map(|d| d.join("tools"))
}

fn lan_hosts_path() -> Option<PathBuf> {
    crate::workspace::app_data_dir().map(|d| d.join("lan_hosts.json"))
}

pub fn list_lan_hosts() -> Vec<String> {
    let Some(path) = lan_hosts_path() else {
        return Vec::new();
    };
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default()
}

pub fn add_lan_host(host: &str) -> Result<Vec<String>, String> {
    let clean = host.trim().to_string();
    if clean.is_empty() {
        return Err("Host vacío".to_string());
    }
    let mut hosts = list_lan_hosts();
    if !hosts.contains(&clean) {
        hosts.push(clean);
    }
    if let Some(path) = lan_hosts_path() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&path, serde_json::to_string_pretty(&hosts).unwrap_or_default())
            .map_err(|e| e.to_string())?;
    }
    Ok(hosts)
}

pub fn remove_lan_host(host: &str) -> Result<Vec<String>, String> {
    let mut hosts = list_lan_hosts();
    hosts.retain(|h| h != host);
    if let Some(path) = lan_hosts_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&path, serde_json::to_string_pretty(&hosts).unwrap_or_default())
            .map_err(|e| e.to_string())?;
    }
    Ok(hosts)
}

#[allow(dead_code)]
pub fn windows_cli_extensions() -> &'static [&'static str] {
    crate::platform::windows_cli_extensions()
}

pub fn needs_cmd_wrapper(bin_path: &str) -> bool {
    crate::platform::needs_cmd_wrapper(bin_path)
}

pub fn build_async_cli_command(bin: &str, args: &[&str]) -> tokio::process::Command {
    let mut cmd = crate::platform::async_command(bin, args);
    cmd.env("PATH", enriched_path());
    cmd
}

pub fn enriched_path() -> String {
    let mut dirs_vec: Vec<PathBuf> = Vec::new();
    // Node administrado primero: gemini y demás CLI (#!/usr/bin/env node) lo usan.
    if let Some(n) = crate::node_runtime::managed_node_bin_dir() {
        dirs_vec.push(n);
    }
    if let Some(t) = tools_dir() {
        dirs_vec.push(t.join("node_modules").join(".bin"));
    }
    if let Some(home) = dirs::home_dir() {
        dirs_vec.push(home.join(".gemini").join("bin"));
        dirs_vec.push(home.join(".local").join("bin"));
        dirs_vec.push(home.join(".npm-global").join("bin"));
        dirs_vec.push(home.join(".volta").join("bin"));
        dirs_vec.push(home.join(".fnm"));
        dirs_vec.push(home.join(".local").join("share").join("fnm"));
        dirs_vec.push(home.join(".asdf").join("shims"));
        dirs_vec.push(home.join(".local").join("share").join("mise").join("shims"));
        dirs_vec.push(home.join(".bun").join("bin"));
        dirs_vec.push(home.join(".cargo").join("bin"));

        #[cfg(target_os = "macos")]
        {
            dirs_vec.push(PathBuf::from("/opt/homebrew/bin"));
            dirs_vec.push(PathBuf::from("/usr/local/bin"));
            dirs_vec.push(PathBuf::from("/opt/homebrew/opt/node/bin"));
            dirs_vec.push(PathBuf::from("/usr/local/opt/node/bin"));
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            dirs_vec.push(PathBuf::from("/usr/local/bin"));
            dirs_vec.push(PathBuf::from("/usr/bin"));
        }
        #[cfg(target_os = "windows")]
        {
            dirs_vec.push(PathBuf::from(r"C:\Program Files\nodejs"));
            dirs_vec.push(PathBuf::from(r"C:\Program Files\GitHub CLI"));
            dirs_vec.push(PathBuf::from(r"C:\Program Files\Git\cmd"));
            dirs_vec.push(PathBuf::from(r"C:\Program Files\PowerShell\7"));
            let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
            dirs_vec.push(PathBuf::from(&sys_root).join("System32").join("OpenSSH"));
            dirs_vec.push(PathBuf::from(&sys_root).join("System32").join("WindowsPowerShell").join("v1.0"));
            if let Ok(nvm_sym) = std::env::var("NVM_SYMLINK") {
                if !nvm_sym.trim().is_empty() {
                    dirs_vec.push(PathBuf::from(nvm_sym));
                }
            }
            if let Ok(nvm_home) = std::env::var("NVM_HOME") {
                if !nvm_home.trim().is_empty() {
                    dirs_vec.push(PathBuf::from(nvm_home));
                }
            }
            if let Ok(appdata) = std::env::var("APPDATA") {
                dirs_vec.push(PathBuf::from(appdata).join("npm"));
            }
            if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
                let la = PathBuf::from(local_app);
                dirs_vec.push(la.join("agy").join("bin"));
                dirs_vec.push(la.join("Microsoft").join("WindowsApps"));
                dirs_vec.push(la.join("Programs"));
                dirs_vec.push(la.join("Programs").join("Git").join("cmd"));
                dirs_vec.push(la.join("Programs").join("Microsoft VS Code").join("bin"));
                dirs_vec.push(la.join("Volta").join("bin"));
                dirs_vec.push(la.join("agy").join("bin"));
                dirs_vec.push(la.join("pnpm").join("bin"));
                dirs_vec.push(la.join("pnpm"));
            }
            dirs_vec.push(home.join("scoop").join("shims"));
        }

        let nvm_dir = home.join(".nvm").join("versions").join("node");
        if let Ok(entries) = fs::read_dir(&nvm_dir) {
            let mut versions: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path().join("bin"))
                .filter(|p| p.is_dir())
                .collect();
            versions.sort_by(|a, b| b.cmp(a));
            dirs_vec.extend(versions);
        }
    }

    let mut unique: Vec<PathBuf> = Vec::new();
    for d in dirs_vec {
        if !unique.contains(&d) {
            unique.push(d);
        }
    }

    if let Some(existing) = std::env::var_os("PATH") {
        for seg in std::env::split_paths(&existing) {
            if !seg.as_os_str().is_empty() && !unique.contains(&seg) {
                unique.push(seg);
            }
        }
    } else {
        #[cfg(unix)]
        for p in ["/usr/bin", "/bin", "/usr/sbin", "/sbin"] {
            unique.push(PathBuf::from(p));
        }
    }

    std::env::join_paths(unique)
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default()
}

pub fn which_cli(bin: &str) -> Option<String> {
    let path_str = enriched_path();
    #[cfg(target_os = "windows")]
    {
        let dirs: Vec<PathBuf> = std::env::split_paths(&path_str).collect();
        if let Some(found) = crate::platform::resolve_windows_cli_in_dirs(bin, &dirs) {
            return Some(found.to_string_lossy().to_string());
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        for dir in std::env::split_paths(&path_str) {
            let cand = dir.join(bin);
            if cand.is_file() {
                return Some(cand.to_string_lossy().to_string());
            }
        }
    }
    #[cfg(target_os = "windows")]
    let locator = "where";
    #[cfg(not(target_os = "windows"))]
    let locator = "which";

    crate::platform::sync_command(locator, &[bin])
        .env("PATH", &path_str)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            let stdout = String::from_utf8_lossy(&o.stdout);
            #[cfg(target_os = "windows")]
            {
                stdout
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty() && crate::platform::has_windows_executable_ext(l))
                    .map(ToString::to_string)
            }
            #[cfg(not(target_os = "windows"))]
            {
                stdout.lines().next().map(|s| s.trim().to_string())
            }
        })
        .filter(|s| !s.is_empty())
}

pub fn parse_ollama_tags_json(json: &serde_json::Value, host: &str, port: u16) -> Vec<DiscoveredModel> {
    let Some(arr) = json.get("models").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.to_string();
            Some(DiscoveredModel {
                id: format!("ollama:{host}:{port}:{name}"),
                label: format!("Ollama · {name} ({host})"),
                provider: "ollama".to_string(),
                model: name,
                endpoint: format!("http://{host}:{port}"),
                host: host.to_string(),
            })
        })
        .collect()
}

pub fn parse_openai_models_json(
    json: &serde_json::Value,
    host: &str,
    port: u16,
) -> Vec<DiscoveredModel> {
    let Some(arr) = json.get("data").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let name = item.get("id")?.as_str()?.to_string();
            Some(DiscoveredModel {
                id: format!("local_openai:{host}:{port}:{name}"),
                label: format!("Local · {name} ({host}:{port})"),
                provider: "local_openai".to_string(),
                model: name,
                endpoint: format!("http://{host}:{port}"),
                host: host.to_string(),
            })
        })
        .collect()
}

fn format_agy_model_label(model_id: &str, display_name: &str) -> String {
    match model_id {
        "gemini-4-neon-low" => "Gemini 4 Neon · Flash (Low)".to_string(),
        "gemini-4-neon-medium" => "Gemini 4 Neon · Mid".to_string(),
        "gemini-4-neon-high" => "Gemini 4 Neon · High".to_string(),
        "gemini-4-neon-xhigh" => "Gemini 4 Neon · XHigh".to_string(),
        "gemini-4-hydrogen-low" => "Gemini 4 Hydrogen · Flash (Low)".to_string(),
        "gemini-4-hydrogen-medium" => "Gemini 4 Hydrogen · Mid".to_string(),
        "gemini-4-hydrogen-high" => "Gemini 4 Hydrogen · High".to_string(),
        "gemini-4-hydrogen-xhigh" => "Gemini 4 Hydrogen · XHigh".to_string(),
        "gemini-4-carbon-low" => "Gemini 4 Carbon · Flash (Low)".to_string(),
        "gemini-4-carbon-medium" => "Gemini 4 Carbon · Mid".to_string(),
        "gemini-4-carbon-high" => "Gemini 4 Carbon · High".to_string(),
        _ => {
            if display_name.is_empty() {
                model_id.to_string()
            } else {
                display_name.to_string()
            }
        }
    }
}

fn agy_model_sort_key(model_id: &str) -> (u8, u8, String) {
    let family = if model_id.starts_with("gemini-4-neon") {
        0
    } else if model_id.starts_with("gemini-4-hydrogen") {
        1
    } else if model_id.starts_with("gemini-4-carbon") {
        2
    } else if model_id.starts_with("gemini-pro-orchestrator") {
        3
    } else if model_id.starts_with("gemini-") {
        4
    } else {
        5
    };
    let tier = if model_id.ends_with("-low") || model_id.ends_with("-flash") {
        0
    } else if model_id.ends_with("-medium") {
        1
    } else if model_id.ends_with("-high") {
        2
    } else if model_id.ends_with("-xhigh") {
        3
    } else {
        4
    };
    (family, tier, model_id.to_string())
}

pub fn parse_agy_models_output(text: &str) -> Vec<DiscoveredModel> {
    let mut list: Vec<DiscoveredModel> = text
        .lines()
        .filter_map(|raw| {
            let line = raw.trim();
            if line.is_empty() || line.starts_with("Fetching") {
                return None;
            }
            let (id_part, name_part) = if let Some((a, b)) = line.split_once('\t') {
                (a.trim(), b.trim())
            } else {
                let mut parts = line.splitn(2, char::is_whitespace);
                let a = parts.next()?.trim();
                let b = parts.next().unwrap_or("").trim();
                (a, b)
            };
            if id_part.is_empty() || id_part.contains(' ') {
                return None;
            }
            Some(DiscoveredModel {
                id: format!("agy_cli:{id_part}"),
                label: format_agy_model_label(id_part, name_part),
                provider: "agy_cli".to_string(),
                model: id_part.to_string(),
                endpoint: "cli://agy".to_string(),
                host: "google".to_string(),
            })
        })
        .collect();
    list.sort_by(|a, b| agy_model_sort_key(&a.model).cmp(&agy_model_sort_key(&b.model)));
    list
}

pub async fn discover_models() -> DiscoveryReport {
    let claude_cli_path = which_cli("claude");
    let gemini_cli_path = which_cli("gemini");
    let codex_cli_path = which_cli("codex");
    let agy_cli_path = which_cli("agy");
    let gh_cli_path = which_cli("gh");

    let mut host_set = BTreeSet::new();
    host_set.insert("127.0.0.1".to_string());
    for h in list_lan_hosts() {
        host_set.insert(h);
    }
    // Also probe IPv4 hosts from ~/.ssh/config in case user runs Ollama/vLLM on their LAN servers
    for ssh in list_ssh_hosts() {
        let hn = ssh.hostname.trim();
        if !hn.is_empty() && hn.chars().all(|c| c.is_ascii_digit() || c == '.') {
            host_set.insert(hn.to_string());
        }
    }

    let scanned_hosts: Vec<String> = host_set.into_iter().collect();
    let mut models = Vec::new();

    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_millis(1200))
        .build()
    else {
        return DiscoveryReport {
            claude_cli_path,
            gemini_cli_path,
            codex_cli_path,
            agy_cli_path,
            gh_cli_path,
            models,
            scanned_hosts,
        };
    };

    let agy_task = if let Some(ref bin) = agy_cli_path {
        let b = bin.clone();
        Some(tokio::spawn(async move {
            let fut = build_async_cli_command(&b, &["models"]).output();
            let Ok(Ok(out)) = tokio::time::timeout(Duration::from_secs(15), fut).await else {
                return Vec::new();
            };
            if !out.status.success() {
                return Vec::new();
            }
            let text = String::from_utf8_lossy(&out.stdout);
            parse_agy_models_output(&text)
        }))
    } else {
        None
    };

    let mut handles = Vec::new();
    for host in &scanned_hosts {
        // Ollama (11434)
        let c1 = client.clone();
        let h1 = host.clone();
        handles.push(tokio::spawn(async move {
            let url = format!("http://{h1}:11434/api/tags");
            let resp = c1.get(&url).send().await.ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let json = resp.json::<serde_json::Value>().await.ok()?;
            Some(parse_ollama_tags_json(&json, &h1, 11434))
        }));

        // OpenAI-compatible local servers (LM Studio 1234, llama.cpp/LocalAI 8080, vLLM 8000)
        for port in [1234u16, 8080u16, 8000u16] {
            let c2 = client.clone();
            let h2 = host.clone();
            handles.push(tokio::spawn(async move {
                let url = format!("http://{h2}:{port}/v1/models");
                let resp = c2.get(&url).send().await.ok()?;
                if !resp.status().is_success() {
                    return None;
                }
                let json = resp.json::<serde_json::Value>().await.ok()?;
                Some(parse_openai_models_json(&json, &h2, port))
            }));
        }
    }

    if let Some(t) = agy_task {
        if let Ok(agy_models) = t.await {
            models.extend(agy_models);
        }
    }

    for h in handles {
        if let Ok(Some(found)) = h.await {
            models.extend(found);
        }
    }

    DiscoveryReport {
        claude_cli_path,
        gemini_cli_path,
        codex_cli_path,
        agy_cli_path,
        gh_cli_path,
        models,
        scanned_hosts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_ollama_tags_json() {
        let json = serde_json::json!({
            "models": [
                { "name": "qwen2.5-coder:14b" },
                { "name": "llama3.2:latest" }
            ]
        });
        let models = parse_ollama_tags_json(&json, "172.25.100.151", 11434);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].provider, "ollama");
        assert_eq!(models[0].model, "qwen2.5-coder:14b");
    }

    #[test]
    fn test_parse_openai_models_json() {
        let json = serde_json::json!({
            "data": [{ "id": "deepseek-coder-v2" }]
        });
        let models = parse_openai_models_json(&json, "127.0.0.1", 1234);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].endpoint, "http://127.0.0.1:1234");
    }

    #[test]
    fn test_enriched_path_contains_standard_dirs() {
        let p = enriched_path();
        #[cfg(target_os = "macos")]
        {
            assert!(p.contains("/opt/homebrew/bin"));
            assert!(p.contains("/usr/local/bin"));
        }
        #[cfg(not(target_os = "macos"))]
        {
            assert!(!p.is_empty());
        }
    }

    #[test]
    fn test_windows_cli_extensions_prioritize_cmd_and_exe() {
        let exts = windows_cli_extensions();
        assert_eq!(exts[0], ".cmd");
        assert_eq!(exts[1], ".exe");
        assert!(!exts.contains(&""));
    }

    #[test]
    fn test_needs_cmd_wrapper() {
        assert!(needs_cmd_wrapper(r"C:\Users\me\AppData\Roaming\npm\gemini.cmd"));
        assert!(needs_cmd_wrapper(r"C:\tools\codex.BAT"));
        assert!(!needs_cmd_wrapper(r"C:\Program Files\GitHub CLI\gh.exe"));
        assert!(!needs_cmd_wrapper("/usr/local/bin/claude"));
    }

    #[test]
    fn test_enriched_path_contains_node_managers() {
        let p = enriched_path();
        assert!(p.contains(".volta"));
        assert!(p.contains(".bun"));
        assert!(p.contains("mise"));
    }

    #[test]
    fn test_parse_agy_models_output() {
        let sample = "\
gemini-4-carbon-high\tGemini 4 Carbon (High)
gemini-4-carbon-low\tGemini 4 Carbon (Low)
gemini-4-hydrogen-medium\tGemini 4 Hydrogen (Medium)
gemini-4-neon-xhigh\tGemini 4 Neon (XHigh)
";
        let parsed = parse_agy_models_output(sample);
        assert_eq!(parsed.len(), 4);
        assert_eq!(parsed[0].provider, "agy_cli");
        assert_eq!(parsed[0].model, "gemini-4-neon-xhigh");
        assert_eq!(parsed[0].label, "Gemini 4 Neon · XHigh");
        assert_eq!(parsed[2].model, "gemini-4-carbon-low");
        assert_eq!(parsed[2].label, "Gemini 4 Carbon · Flash (Low)");
    }
}
