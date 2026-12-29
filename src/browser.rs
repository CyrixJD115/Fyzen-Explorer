//! Native side of a Fyzen Explorer tab. All scans run on the worker pool.
//! Results carry the job token at the Qt boundary so a closed tab or a
//! navigation in flight can discard stale batches without touching the model.

mod folders;
mod picker;
mod racks;
mod search;

use crate::{cancelled, items, sys, tr};
use chrono::Local;
use serde_json::{Value, json};
use std::{
    cmp::Reverse,
    fs,
    path::{Component, Path, PathBuf},
};
use url::Url;

pub use folders::{concealed, remote};

const TRASH: &str = "trash:";
const RECENT: &str = "recent:";

use sys::home;

/// Above the drives of Windows is a place that only lists them.
fn above_drives(path: &Path) -> bool {
    cfg!(windows) && path == Path::new("/")
}

// Normalize dot components without canonicalizing symlinks. A breadcrumb
// should preserve the user's path even if it points through a directory link.
fn resolve(input: &str, base: &str) -> Option<PathBuf> {
    // Spaces are legal bytes in a Linux path, including its last component.
    let path = match input {
        "" => return None,
        TRASH | "trash:/" => return Some(TRASH.into()),
        RECENT | "recent:/" | "recentdocuments:/" => {
            return Some(RECENT.into());
        }
        "~" => home(),
        name if name.starts_with("~/") => home().join(name[2..].trim_start_matches('/')),
        uri if uri.starts_with("file:") => Url::parse(uri).ok()?.to_file_path().ok()?,
        name => PathBuf::from(name),
    };
    if cfg!(windows) {
        // Up from a drive are all the drives.
        let up = path == Path::new("..") && Path::new(base).parent().is_none();
        if above_drives(&path) || (up && Path::new(base).has_root()) {
            return Some("/".into());
        }
        // "D:" on its own means the drive, not a folder on it.
        if let [letter, b':'] = path.as_os_str().as_encoded_bytes()
            && letter.is_ascii_alphabetic()
        {
            return Some(format!("{}:/", char::from(letter.to_ascii_uppercase())).into());
        }
    }
    let base = if Path::new(base).is_absolute() {
        PathBuf::from(base)
    } else {
        home()
    };
    let mut target = PathBuf::new();
    for part in base.join(path).components() {
        match part {
            Component::CurDir => (),
            Component::ParentDir => {
                target.pop();
            }
            _ => target.push(part),
        }
    }
    if cfg!(windows) {
        let text = sys::slashes(target.to_str()?);
        let mut letters = text.chars();
        let drive = letters.next().map(|c| c.to_ascii_uppercase());
        return Some(PathBuf::from_iter(drive.map(String::from).map(|d| d + letters.as_str())));
    }
    Some(target)
}

fn path_code(path: &Path) -> String {
    path.metadata()
        .map(|m| {
            let (dev, ino) = sys::id_of(path, &m);
            items::code(ino, dev)
        })
        .unwrap_or_else(|_| "0x000000".into())
}

fn breadcrumb(path: &Path, name: &str) -> Value {
    json!({"nome": name, "caminho": path, "codigo": &path_code(path)[6..]})
}

fn locked(path: &Path) -> Value {
    json!({"erro":tr("erro.semPermissao"),"negado":true,"pedido":path})
}
fn location(input: &str, base: &str, check: bool) -> Value {
    let Some(mut path) = resolve(input, base) else {
        return json!({"erro":tr("erro.naoExiste")});
    };
    let home = home();
    let mut focus = Vec::new();
    if matches!(path.to_str(), Some(TRASH | RECENT)) {
        let trash = path == Path::new(TRASH);
        let title = tr(if trash {
            "locais.lixeira"
        } else {
            "locais.recentes"
        });
        let watched = if trash {
            crate::ops::trash_dirs()
        } else {
            crate::desktop::recent_sources()
        };
        return json!({
            "caminho": path, "titulo": title, "codigo": if trash {"0x7RA5H0"} else {"0xREC000"},
            "migalhas": [{"caminho": path, "nome": title, "codigo": "00"}], "watch": watched,
        });
    }
    if above_drives(&path) {
        let title = tr("locais.computador");
        return json!({
            "caminho": "/", "titulo": title, "codigo": "0xDR1VE5",
            "migalhas": [{"caminho": "/", "nome": title, "codigo": "00"}], "watch": [],
        });
    }
    if check {
        match path.metadata() {
            Ok(info) if info.is_dir() => {
                if !sys::readable(&path, true) {
                    return locked(&path);
                }
            }
            Ok(_) => {
                focus.push(path.clone());
                path.pop();
            }
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                return locked(&path);
            }
            Err(_) => return json!({"erro":tr("erro.naoExiste")}),
        }
    }
    let (mut current, mut crumbs) = if path.starts_with(&home) {
        (home.clone(), vec![breadcrumb(&home, "HOME")])
    } else if cfg!(windows) {
        let root = path.ancestors().last().unwrap_or(&path).to_path_buf();
        let shown = sys::slashes(&root.to_string_lossy());
        let all = json!({"nome": tr("locais.computador"), "caminho": "/", "codigo": "00"});
        let name = shown.trim_end_matches('/');
        let crumb = breadcrumb(&root, name);
        (root, vec![all, crumb])
    } else {
        ("/".into(), vec![breadcrumb(Path::new("/"), "/")])
    };
    if let Ok(relative) = path.strip_prefix(&current) {
        for part in relative {
            current.push(part);
            crumbs.push(breadcrumb(&current, &part.to_string_lossy()));
        }
    }
    json!({
        "caminho":path, "titulo":crumbs.last().map(|c| &c["nome"]),
        "migalhas":crumbs, "codigo":path_code(&path), "watch":[path], "focus": focus
    })
}

fn section(row: &Value, order: &str) -> String {
    if row["ehPasta"] == true {
        return tr("grupo.pastas").to_owned();
    }
    let key = match order {
        "tamanho" => match row["tamanho"].as_i64().unwrap_or_default() {
            ..=0 => "secao.vazio",
            1..1_048_576 => "secao.pequeno",
            1_048_576..104_857_600 => "secao.medio",
            104_857_600..1_073_741_824 => "secao.grande",
            _ => "secao.enorme",
        },
        "data" => {
            let now = Local::now();
            let midnight = now
                .date_naive()
                .and_time(chrono::NaiveTime::MIN)
                .and_local_timezone(Local)
                .earliest()
                .unwrap_or(now)
                .timestamp();
            let ts = row["modificado"].as_i64().unwrap_or_default() / 1_000;
            let age = now.timestamp() - ts;
            if ts >= midnight {
                "secao.hoje"
            } else if ts >= midnight - 86400 {
                "secao.ontem"
            } else if age < 7 * 86400 {
                "secao.semana"
            } else if age < 31 * 86400 {
                "secao.mes"
            } else if age < 365 * 86400 {
                "secao.ano"
            } else {
                "secao.antigos"
            }
        }
        "tipo" => return text(&row["tipo"]).to_owned(),
        _ => {
            return match items::fold(text(&row["nome"]).trim_start_matches('.'))
                .chars()
                .next()
            {
                Some(ch) if ch.is_alphabetic() => ch.to_uppercase().collect(),
                Some(ch) if ch.is_numeric() => "0–9".into(),
                _ => "#".into(),
            };
        }
    };
    tr(key).to_owned()
}

fn sort_key(row: &Value, order: &str) -> impl Ord + use<> {
    let value = match order {
        "tamanho" if row["ehPasta"] == true => &row["filhos"],
        "tamanho" => &row["tamanho"],
        "data" => &row["modificado"],
        _ => &Value::Null,
    };
    let kind = if order == "tipo" {
        text(&row["tipo"]).to_lowercase()
    } else {
        String::new()
    };
    (
        value.as_i64().unwrap_or_default(),
        kind,
        items::natural(text(&row["nome"])),
    )
}

fn arrange(rows: &mut [Value], opts: &Value) {
    let order = text(&opts["ordem"]);
    if opts["recentes"] != true {
        let file = |row: &Value| row["ehPasta"] != true;
        if opts["decrescente"] == true {
            rows.sort_by_cached_key(|r| (file(r), Reverse(sort_key(r, order))));
        } else {
            rows.sort_by_cached_key(|r| (file(r), sort_key(r, order)));
        }
    }
    for row in rows {
        row["secao"] = if opts["agrupar"] == true {
            Value::String(section(row, order))
        } else {
            json!("")
        };
    }
}

fn scan(path: &str, opts: &Value) -> Result<Value, String> {
    let mut rows = match path {
        #[cfg(target_os = "macos")]
        TRASH if crate::ops::trash_denied() => return Err(tr("erro.lixeiraFechada").into()),
        TRASH => crate::ops::trash_items(),
        RECENT => crate::desktop::recent(200)
            .into_iter()
            .take_while(|_| !cancelled())
            .filter_map(|p| items::read(&p).ok())
            .collect(),
        "/" if cfg!(windows) => crate::desktop::drives(),
        _ => {
            let entries = fs::read_dir(path).map_err(|e| match e.kind() {
                std::io::ErrorKind::PermissionDenied => tr("erro.semPermissao").to_owned(),
                std::io::ErrorKind::NotFound => tr("erro.naoExiste").to_owned(),
                _ => e.to_string(),
            })?;
            // Never send a lossy path to a file operation. A replacement
            // character can be another existing file's literal name.
            entries
                .flatten()
                .take_while(|_| !cancelled())
                .filter_map(|entry| items::read(entry.path().to_str()?).ok())
                .collect()
        }
    };
    for row in &mut rows {
        row["_folded"] = Value::String(items::fold(text(&row["nome"])));
    }
    arrange(&mut rows, opts);
    let drive = if matches!(path, TRASH | RECENT) {
        home()
    } else {
        PathBuf::from(path)
    };
    let free = sys::free_space(&drive)
        .filter(|_| !above_drives(&drive))
        .map(|(_, free)| items::size(free))
        .unwrap_or_default();
    let mut result = json!({"free":free});
    result["rows"] = Value::Array(rows);
    Ok(result)
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

pub fn call(method: &str, args: &Value) -> Option<Result<Value, String>> {
    let path = text(&args[0]);
    Some(match method {
        "picker.scan" => picker::read(path, &args[1]),
        "picker.resolve" => picker::target(path, text(&args[1])),
        "picker.mkdir" => picker::create(path, text(&args[1])),
        "tab.location" => Ok(location(path, text(&args[1]), args[2] == true)),
        "tab.scan" => scan(path, &args[1]),
        "tab.search" => search::run(path, text(&args[1]), &args[2]),
        "tab.pattern" => search::pattern(path, list(&args[1])),
        "tab.sort" => {
            let mut descriptors = list(&args[0]).to_vec();
            arrange(&mut descriptors, &args[1]);
            Ok(Value::Array(
                descriptors
                    .iter()
                    .map(|v| json!([v["i"], v["secao"]]))
                    .collect(),
            ))
        }
        "tab.count" => Ok(folders::count_all(list(&args[0]), args[1] == true)),
        "tab.children" => Ok(folders::preview_all(list(&args[0]), args[1] == true)),
        "tab.fronts" => Ok(racks::read_all(list(&args[0]), args[1] == true)),
        "tab.fold" => Ok(items::fold(path).into()),
        "tab.size" => Ok(items::size(args[0].as_f64().unwrap_or_default() as u64).into()),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn drives_are_below_the_top() {
        let to = |input: &str, base: &str| resolve(input, base).map(|p| crate::sys::slashes(&p.to_string_lossy()));
        assert_eq!(to("../d", "C:/tmp/a").unwrap(), "C:/tmp/d");
        assert_eq!(to("file:///C:/tmp/a%23b", RECENT).unwrap(), "C:/tmp/a#b");
        assert_eq!(to(r"C:\Users\x", RECENT).unwrap(), "C:/Users/x");
        assert_eq!(to("d:", "C:/tmp").unwrap(), "D:/");
        assert_eq!(to("..", "C:/").unwrap(), "/");
        assert_eq!(to("/", "C:/tmp").unwrap(), "/");
        assert_eq!(to(r"\\server\share\a", "/").unwrap(), "//server/share/a");
        assert_eq!(to("trash:/", "/").unwrap(), TRASH);
    }
    #[cfg(unix)]
    #[test]
    fn local_navigation_keeps_virtual_locations_separate() {
        assert_eq!(resolve("../d", "/tmp/a"), Some("/tmp/d".into()));
        assert_eq!(
            resolve("file:///tmp/a%23b", RECENT),
            Some("/tmp/a#b".into())
        );
        assert_eq!(resolve("file://bad-host/d", RECENT), None);
        assert_eq!(resolve("trash:/", "/tmp"), Some(TRASH.into()));
        assert_eq!(resolve("recentdocuments:/", "/tmp"), Some(RECENT.into()));
        assert_eq!(resolve("../../..", "/tmp"), Some("/".into()));
    }

    #[test]
    fn folders_stay_first_descending() {
        let mut rows = [
            json!({"nome":"a10","ehPasta":false}),
            json!({"nome":"a22","ehPasta":false}),
            json!({"nome":"a5","ehPasta":true}),
            json!({"nome":"a2","ehPasta":false}),
        ];
        arrange(&mut rows, &json!({"decrescente":true,"agrupar":true}));
        assert_eq!(rows[0]["nome"], "a5");
        assert_eq!(rows[1]["nome"], "a22");
        assert_eq!(rows[2]["nome"], "a10");
        assert_eq!(rows[3]["nome"], "a2");
        assert_eq!(rows[3]["secao"], "A");
    }
}
