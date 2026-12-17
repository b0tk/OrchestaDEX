use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_SEARCH_MATCHES: usize = 150;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FsEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub ext: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchMatch {
    pub path: String,
    pub rel_path: String,
    pub line: usize,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GitInfo {
    pub is_repo: bool,
    pub branch: String,
    pub changed_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct GitChangedFile {
    pub status: String,
    pub rel_path: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceFileItem {
    pub name: String,
    pub rel_path: String,
    pub path: String,
}

fn copy_dir_recursive(src: &Path, dst: &Path) {
    if fs::create_dir_all(dst).is_err() {
        return;
    }
    let Ok(entries) = fs::read_dir(src) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir_recursive(&p, &target);
        } else if !target.exists() {
            let _ = fs::copy(&p, &target);
        }
    }
}

pub fn app_data_dir() -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    let new_dir = home.join(".orchestadex");
    if !new_dir.exists() {
        let legacy_dir = home.join(".nvcodex");
        if legacy_dir.is_dir() && fs::create_dir_all(&new_dir).is_ok() {
            for file in ["projects.json", "ssh_hosts.json", "lan_hosts.json", "plugins.json"] {
                let src = legacy_dir.join(file);
                if src.is_file() {
                    let _ = fs::copy(&src, new_dir.join(file));
                }
            }
            let legacy_skills = legacy_dir.join("skills");
            if legacy_skills.is_dir() {
                copy_dir_recursive(&legacy_skills, &new_dir.join("skills"));
            }
        }
    }
    Some(new_dir)
}

fn recent_projects_path() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("projects.json"))
}

pub fn list_recent_projects() -> Vec<String> {
    let Some(path) = recent_projects_path() else {
        return Vec::new();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<String>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| Path::new(p).is_dir())
        .collect()
}

pub fn add_recent_project(project_path: &str) -> Vec<String> {
    let mut list = list_recent_projects();
    list.retain(|p| p != project_path);
    list.insert(0, project_path.to_string());
    list.truncate(12);

    if let Some(path) = recent_projects_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&list) {
            let _ = fs::write(path, json);
        }
    }
    list
}

pub async fn pick_folder() -> Option<String> {
    let handle = rfd::AsyncFileDialog::new()
        .set_title("Abrir proyecto en OrchestaDex")
        .pick_folder()
        .await?;
    let path_str = handle.path().to_string_lossy().to_string();
    add_recent_project(&path_str);
    Some(path_str)
}

pub fn list_dir(dir_path: &str) -> Result<Vec<FsEntry>, String> {
    let path = Path::new(dir_path);
    if !path.is_dir() {
        return Err(format!("No es un directorio válido: {dir_path}"));
    }

    let mut dirs = Vec::new();
    let mut files = Vec::new();

    let entries = fs::read_dir(path).map_err(|e| format!("Error leyendo directorio: {e}"))?;
    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".DS_Store" {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let is_dir = meta.is_dir();
        let ext = if is_dir {
            String::new()
        } else {
            p.extension()
                .map(|e| e.to_string_lossy().to_string())
                .unwrap_or_default()
        };
        let item = FsEntry {
            name,
            path: p.to_string_lossy().to_string(),
            is_dir,
            size: if is_dir { 0 } else { meta.len() },
            ext,
        };
        if is_dir {
            dirs.push(item);
        } else {
            files.push(item);
        }
    }

    dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    dirs.extend(files);
    Ok(dirs)
}

pub fn read_text_file(file_path: &str) -> Result<String, String> {
    let path = Path::new(file_path);
    let meta = fs::metadata(path).map_err(|e| format!("No se pudo leer archivo: {e}"))?;
    if meta.len() > MAX_FILE_BYTES {
        return Err("El archivo supera el límite de 4 MB para edición en memoria.".to_string());
    }
    let bytes = fs::read(path).map_err(|e| format!("Error leyendo archivo: {e}"))?;
    String::from_utf8(bytes).map_err(|_| "Archivo binario no editable como texto.".to_string())
}

pub fn write_text_file(file_path: &str, content: &str) -> Result<(), String> {
    let path = Path::new(file_path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Error creando carpeta padre: {e}"))?;
    }
    fs::write(path, content).map_err(|e| format!("Error guardando archivo: {e}"))
}

pub fn create_entry(entry_path: &str, is_dir: bool) -> Result<(), String> {
    let path = Path::new(entry_path);
    if path.exists() {
        return Err("Ya existe un elemento en esa ruta.".to_string());
    }
    if is_dir {
        fs::create_dir_all(path).map_err(|e| format!("Error creando carpeta: {e}"))
    } else {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Error creando carpeta padre: {e}"))?;
        }
        fs::write(path, "").map_err(|e| format!("Error creando archivo: {e}"))
    }
}

pub fn delete_entry(entry_path: &str) -> Result<(), String> {
    let path = Path::new(entry_path);
    if !path.exists() {
        return Err("La ruta no existe.".to_string());
    }
    if path.is_dir() {
        fs::remove_dir_all(path).map_err(|e| format!("Error eliminando carpeta: {e}"))
    } else {
        fs::remove_file(path).map_err(|e| format!("Error eliminando archivo: {e}"))
    }
}

pub fn rename_entry(old_path: &str, new_path: &str) -> Result<(), String> {
    fs::rename(old_path, new_path).map_err(|e| format!("Error renombrando: {e}"))
}

pub fn search_workspace(root: &str, query: &str) -> Vec<SearchMatch> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let root_path = Path::new(root);
    let mut results = Vec::new();

    for entry in WalkDir::new(root_path)
        .max_depth(8)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !matches!(
                name.as_ref(),
                ".git" | "node_modules" | "target" | "dist" | ".next" | "cache"
            )
        })
        .flatten()
    {
        if results.len() >= MAX_SEARCH_MATCHES {
            break;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.len() > 512 * 1024 {
            continue;
        }
        let Ok(text) = fs::read_to_string(entry.path()) else {
            continue;
        };
        let rel = entry
            .path()
            .strip_prefix(root_path)
            .unwrap_or(entry.path())
            .to_string_lossy()
            .to_string();

        for (idx, line) in text.lines().enumerate() {
            if line.to_lowercase().contains(&q) {
                results.push(SearchMatch {
                    path: entry.path().to_string_lossy().to_string(),
                    rel_path: rel.clone(),
                    line: idx + 1,
                    preview: line.trim().chars().take(140).collect(),
                });
                if results.len() >= MAX_SEARCH_MATCHES {
                    break;
                }
            }
        }
    }

    results
}

fn git_command(args: &[&str]) -> std::process::Command {
    let bin = crate::discovery::which_cli("git").unwrap_or_else(|| "git".to_string());
    let mut cmd = crate::platform::sync_command(&bin, args);
    cmd.env("PATH", crate::discovery::enriched_path());
    cmd
}

pub fn git_info(root: &str) -> GitInfo {
    let branch_out = git_command(&["-C", root, "rev-parse", "--abbrev-ref", "HEAD"]).output();

    let Ok(branch_out) = branch_out else {
        return GitInfo {
            is_repo: false,
            branch: String::new(),
            changed_count: 0,
        };
    };
    if !branch_out.status.success() {
        return GitInfo {
            is_repo: false,
            branch: String::new(),
            changed_count: 0,
        };
    }

    let branch = String::from_utf8_lossy(&branch_out.stdout)
        .trim()
        .to_string();
    let changed_count = git_command(&["-C", root, "status", "--porcelain"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .count()
        })
        .unwrap_or(0);

    GitInfo {
        is_repo: true,
        branch,
        changed_count,
    }
}

pub fn parse_git_porcelain(root: &str, text: &str) -> Vec<GitChangedFile> {
    let root_path = Path::new(root);
    text.lines()
        .filter_map(|line| {
            if line.len() < 4 {
                return None;
            }
            let status = line[..2].trim().to_string();
            let raw_rel = line[3..].trim();
            let rel_path = raw_rel
                .rsplit_once(" -> ")
                .map(|(_, new)| new.trim())
                .unwrap_or(raw_rel)
                .trim_matches('"')
                .to_string();
            if rel_path.is_empty() {
                return None;
            }
            Some(GitChangedFile {
                status: if status.is_empty() { "M".to_string() } else { status },
                path: root_path.join(&rel_path).to_string_lossy().to_string(),
                rel_path,
            })
        })
        .collect()
}

pub fn git_status_files(root: &str) -> Vec<GitChangedFile> {
    let Ok(out) = git_command(&["-C", root, "status", "--porcelain"]).output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_git_porcelain(root, &String::from_utf8_lossy(&out.stdout))
}

pub fn git_diff_file(root: &str, rel_path: &str) -> Result<String, String> {
    let out = git_command(&["-C", root, "diff", "--", rel_path])
        .output()
        .map_err(|e| format!("Error ejecutando git diff: {e}"))?;
    let diff = String::from_utf8_lossy(&out.stdout).to_string();
    if !diff.trim().is_empty() {
        return Ok(diff);
    }
    let full = Path::new(root).join(rel_path);
    read_text_file(&full.to_string_lossy())
}

pub fn git_commit_all(root: &str, message: &str) -> Result<String, String> {
    let clean = message.trim();
    if clean.is_empty() {
        return Err("Escribe un mensaje de commit.".to_string());
    }
    let add_out = git_command(&["-C", root, "add", "-A"])
        .output()
        .map_err(|e| format!("Error en git add: {e}"))?;
    if !add_out.status.success() {
        return Err(String::from_utf8_lossy(&add_out.stderr).trim().to_string());
    }
    let commit_out = git_command(&["-C", root, "commit", "-m", clean])
        .output()
        .map_err(|e| format!("Error en git commit: {e}"))?;
    if !commit_out.status.success() {
        let err = String::from_utf8_lossy(&commit_out.stderr).trim().to_string();
        let out = String::from_utf8_lossy(&commit_out.stdout).trim().to_string();
        return Err(if err.is_empty() { out } else { err });
    }
    Ok(String::from_utf8_lossy(&commit_out.stdout).trim().to_string())
}

pub fn list_workspace_files(root: &str) -> Vec<WorkspaceFileItem> {
    let root_path = Path::new(root);
    let mut items = Vec::new();
    for entry in WalkDir::new(root_path)
        .max_depth(8)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !matches!(
                name.as_ref(),
                ".git" | "node_modules" | "target" | "dist" | ".next" | "cache"
            )
        })
        .flatten()
    {
        if items.len() >= 1000 {
            break;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".DS_Store" {
            continue;
        }
        let rel_path = entry
            .path()
            .strip_prefix(root_path)
            .unwrap_or(entry.path())
            .to_string_lossy()
            .replace('\\', "/");
        items.push(WorkspaceFileItem {
            name,
            rel_path,
            path: entry.path().to_string_lossy().to_string(),
        });
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_git_porcelain() {
        let sample = " M src/main.rs\n?? ui/new.js\nR  old.rs -> new.rs\n";
        let files = parse_git_porcelain("/tmp/proj", sample);
        assert_eq!(files.len(), 3);
        assert_eq!(files[0].status, "M");
        assert_eq!(files[0].rel_path, "src/main.rs");
        assert_eq!(files[1].status, "??");
        assert_eq!(files[2].rel_path, "new.rs");
    }
}
