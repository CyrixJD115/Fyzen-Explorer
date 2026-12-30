//! What the desktop knows: programs, places, drives and contents. QML passes local paths, not shell command strings.
//! The Qt worker pool handles properties, device discovery and device actions.
#[cfg(target_os = "linux")]
mod appimage;
#[cfg_attr(target_os = "macos", path = "desktop/apps_mac.rs")]
#[cfg_attr(windows, path = "desktop/apps_windows.rs")]
mod apps;
mod content;
mod places;

use crate::{items, sys, tr};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub use apps::templates;
pub use places::{drives, recent, recent_sources, xdg_icon};

type Reply = Result<Value, String>;

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|s| !s.is_empty())
        .collect()
}
fn string(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}
fn name(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
}
use sys::{data_dir as data, home};

#[cfg(target_os = "linux")]
fn search_paths(first: PathBuf, env_name: &str, fallback: &str) -> Vec<PathBuf> {
    let rest = std::env::var_os(env_name)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback.into());
    std::iter::once(first)
        .chain(std::env::split_paths(&rest).filter(|p| p.is_absolute()))
        .collect()
}
#[cfg(target_os = "linux")]
fn data_dirs() -> Vec<PathBuf> {
    search_paths(data(), "XDG_DATA_DIRS", "/usr/local/share:/usr/share")
}
#[cfg(not(target_os = "macos"))]
fn exists(program: &str) -> bool {
    let executable = |p: &Path| p.metadata().is_ok_and(|m| sys::executable(p, &m));
    if program.contains(['/', '\\']) {
        return Path::new(program).is_absolute() && executable(Path::new(program));
    }
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .any(|p| executable(&p.join(program)))
}

// Keep the same five-second deadline as the original lsblk and xdg-mime
// calls on systems with GNU coreutils. UDisks may require a polkit prompt.
#[cfg(target_os = "linux")]
fn bounded_command(program: &str) -> std::process::Command {
    if exists("timeout") {
        let mut cmd = std::process::Command::new("timeout");
        cmd.args(["-k", "1s", "5s", program]);
        cmd
    } else {
        std::process::Command::new(program)
    }
}

/// Start a program that has nothing more to do with this window.
#[cfg(not(target_os = "macos"))]
fn detached(cmd: &mut std::process::Command) -> Reply {
    // These are about Fyzen's own file, not about the program that starts.
    if cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_some() {
        for name in ["APPIMAGE", "APPDIR", "ARGV0", "OWD"] {
            cmd.env_remove(name);
        }
    }
    let mut child = sys::detach(cmd)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::Builder::new()
        .name("fyzen-explorer-launch".into())
        .spawn(move || {
            let _ = child.wait();
        })
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

/// The files in the user's folder of templates.
#[cfg(not(target_os = "linux"))]
fn own_templates(folder: &Path) -> Vec<Value> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut files: Vec<_> = files.map(|e| e.path()).filter(|p| p.is_file()).collect();
    files.sort();
    let entry = |file: PathBuf| {
        let shown = file.file_name()?.to_str().filter(|n| !n.starts_with('.') && *n != "desktop.ini")?;
        let path = sys::slashes(file.to_str()?);
        let ext = Path::new(shown).extension().map(|e| format!(".{}", e.to_string_lossy()));
        let title = file.file_stem()?.to_str()?;
        Some(json!({"id":path,"nome":title,"icone":crate::mime(&path).2,"extensao":ext.unwrap_or_default(),"origem":path}))
    };
    files.into_iter().filter_map(entry).collect()
}

fn usage(path: &str) -> Option<(u64, u64, f64)> {
    let (total, free) = sys::free_space(Path::new(path))?;
    let used = if total > 0 {
        ((1.0 - free as f64 / total as f64) * 1000.0).round() / 1000.0
    } else {
        0.0
    };
    Some((total, free, used))
}

pub fn call(method: &str, args: &Value) -> Option<Reply> {
    let a = string(&args[0]);
    let b = string(&args[1]);
    let t = |key| tr(key).to_owned();
    Some(match method {
        "detalhes" => Ok(content::details(a, &args[1])),
        "detalhesSelecao" => Ok(content::selection(&strings(&args[0]))),
        "propriedades" => content::properties(a),
        "propriedadesVarias" => content::multiple(&strings(&args[0])),
        "previa" => Ok(content::preview(a, &args[1])),
        "completarCaminho" => Ok(Value::Array(places::complete(a, b))),
        "prefixoComum" => Ok(json!(places::prefix(a, b))),
        "tagsConhecidas" => {
            let mut tags = strings(&args[0]);
            tags.sort_by_cached_key(|tag| items::natural(tag));
            Ok(json!(tags))
        }
        "locais" => Ok(places::sidebar(&strings(&args[0]))),
        "prepararDesmontar" | "prepararEjetar" => {
            Ok(places::confirm(a, method == "prepararEjetar"))
        }
        "montar" | "desmontar" | "ejetar" => places::operate(method, a),
        "modelos" => Ok(Value::Array(templates())),
        "terminal" => Ok(json!(apps::terminal().unwrap_or_default().join(" "))),
        "abrirTerminal" => apps::open_terminal(a).map_err(|_| t("erro.terminal")),
        #[cfg(target_os = "linux")]
        "abrir" if let Some(reply) = appimage::open(a) => reply,
        #[cfg(target_os = "linux")]
        "permitirAbrir" => appimage::allow(a),
        #[cfg(target_os = "linux")]
        "noLancador" => Ok(json!(appimage::state(a))),
        #[cfg(target_os = "linux")]
        "adicionarLancador" => appimage::add(a),
        #[cfg(target_os = "linux")]
        "removerLancador" => appimage::remove(a),
        "abrir" => apps::open(a, None).map_err(|_| t("erro.abrir")),
        "abrirCom" => apps::open(a, Some(b)).map_err(|_| t("erro.abrir")),
        "appsPara" => Ok(Value::Array(apps::for_path(a))),
        "todosApps" => Ok(Value::Array(apps::all())),
        "definirAppPadrao" => Ok(json!(if a == "inode/directory" {
            tr("erro.padraoPastas")
        } else if apps::set_default(a, b) {
            ""
        } else {
            tr("erro.abrir")
        })),
        "enviarEmail" => apps::email(&strings(&args[0])).map_err(|_| t("erro.email")),
        "servicosPara" => Ok(Value::Array(apps::services(&strings(&args[0])))),
        "executarServico" => {
            apps::run_service(a, &strings(&args[1])).map_err(|_| t("erro.servico"))
        }
        "recarregarServicos" => {
            apps::reload();
            Ok(Value::Null)
        }
        _ => return None,
    })
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
