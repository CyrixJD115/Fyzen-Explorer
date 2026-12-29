//! User places, local XBEL history, storage and location-bar completion.
use super::*;
use std::{
    collections::HashSet,
    path::Component,
    sync::{LazyLock, Mutex, OnceLock},
};
use url::Url;

#[cfg_attr(target_os = "linux", path = "devices/linux.rs")]
#[cfg_attr(target_os = "macos", path = "devices/macos.rs")]
#[cfg_attr(windows, path = "devices/windows.rs")]
mod disks;

/// What a tool says, or its own complaint.
#[cfg(unix)]
fn output(cmd: &mut std::process::Command) -> Result<String, String> {
    let out = cmd.output().map_err(|e| e.to_string())?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
    match text(&out.stderr) {
        _ if out.status.success() => Ok(text(&out.stdout)),
        message if message.is_empty() => Err(tr("erro.dispositivo").into()),
        message => Err(message),
    }
}

type Folder = (PathBuf, &'static str);
fn folders() -> &'static [Folder] {
    static DIRS: OnceLock<Vec<Folder>> = OnceLock::new();
    DIRS.get_or_init(|| {
        let mut result = vec![(home(), "user-home")];
        // An app's own folders of a Mac are for everyone, and at the top.
        #[cfg(target_os = "macos")]
        result.push(("/Applications".into(), "folder-applications"));
        for (dir, fallback, icon) in [
            (dirs::desktop_dir(), "Desktop", "user-desktop"),
            (dirs::document_dir(), "Documents", "folder-documents"),
            (dirs::download_dir(), "Downloads", "folder-download"),
            (dirs::audio_dir(), "Music", "folder-music"),
            (dirs::picture_dir(), "Pictures", "folder-pictures"),
            (dirs::video_dir(), "Videos", "folder-videos"),
        ] {
            let path = dir.unwrap_or_else(|| home().join(fallback));
            let path = PathBuf::from(crate::sys::slashes(&path.to_string_lossy()));
            if !result.iter().any(|(p, _)| *p == path) {
                result.push((path, icon));
            }
        }
        result
    })
}

pub fn xdg_icon(path: &str) -> &'static str {
    folders()
        .iter()
        .find(|(p, _)| p == Path::new(path))
        .map_or("folder", |(_, icon)| *icon)
}

fn local_file(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    if url.scheme() != "file" || (url.host_str().is_some() && url.host_str() != Some("localhost")) {
        return None;
    }
    let path = url
        .to_file_path()
        .ok()?
        .into_os_string()
        .into_string()
        .ok()?;
    (!path.contains('\0')).then(|| crate::sys::slashes(&path))
}

fn bookmarks<T>(
    file: &Path,
    mut convert: impl FnMut(roxmltree::Node<'_, '_>, String) -> Option<T>,
) -> Vec<T> {
    let Ok(xml) = fs::read_to_string(file) else {
        return vec![];
    };
    // KFilePlacesModel emits an empty document type declaration. Remove
    // that exact marker while leaving entity expansion disabled.
    let xml = xml.replacen("<!DOCTYPE xbel>", "", 1);
    let Ok(doc) = roxmltree::Document::parse(&xml) else {
        return vec![];
    };
    doc.descendants()
        .filter(|node| node.has_tag_name("bookmark"))
        .filter_map(|node| {
            let path = local_file(node.attribute("href")?)?;
            convert(node, path)
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn recent_from(file: &Path, limit: usize) -> Vec<String> {
    let mut list = bookmarks(file, |node, path| {
        let date = node
            .attribute("visited")
            .or_else(|| node.attribute("modified"))
            .unwrap_or_default();
        Some((date.to_string(), path))
    });
    list.sort_unstable_by(|a, b| b.cmp(a));
    let mut seen = HashSet::new();
    list.into_iter()
        .map(|(_, p)| p)
        .filter(|p| seen.insert(p.clone()) && Path::new(p).exists())
        .take(limit)
        .collect()
}

#[cfg(target_os = "linux")]
pub fn recent(limit: usize) -> Vec<String> {
    recent_from(&data().join("recently-used.xbel"), limit)
}
/// Files or folders to watch for new recent files.
#[cfg(target_os = "linux")]
pub fn recent_sources() -> Vec<PathBuf> {
    vec![data().join("recently-used.xbel")]
}
#[cfg(not(target_os = "linux"))]
pub use disks::{recent, recent_sources};

fn code(path: &str) -> String {
    fs::metadata(path)
        .map(|st| {
            let (dev, ino) = crate::sys::id_of(Path::new(path), &st);
            items::code(ino, dev)
        })
        .unwrap_or_else(|_| "0x000000".into())
}

fn place(path: &str, title: &str, icon: &str, kind: &str) -> Value {
    json!({"nome":title,"caminho":path,"icone":icon,"codigo":code(path),"tipo":kind})
}

fn places(additional: &[&str]) -> Vec<Value> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for (folder, icon) in folders() {
        if let Some(path) = folder.to_str().filter(|_| folder.is_dir()) {
            seen.insert(path.to_string());
            result.push(place(
                path,
                if *icon == "user-home" {
                    "HOME"
                } else {
                    name(path)
                },
                icon,
                "xdg",
            ));
        }
    }
    let mut fav = bookmarks(&data().join("user-places.xbel"), |node, path| {
        if !Path::new(&path).is_dir()
            || node.descendants().any(|n| {
                n.tag_name().name().ends_with("IsHidden")
                    && n.text().is_some_and(|s| s.trim() == "true")
            })
            || !seen.insert(path.clone())
        {
            return None;
        }
        let title = node
            .children()
            .find(|n| n.has_tag_name("title"))
            .and_then(|n| n.text())
            .unwrap_or_else(|| name(&path));
        let icon = node
            .descendants()
            .find(|n| n.tag_name().name() == "icon")
            .and_then(|n| n.attribute("name"))
            .unwrap_or("folder");
        Some(place(&path, title, icon, "dolphin"))
    });
    for &path in additional {
        if Path::new(path).is_dir() && seen.insert(path.to_string()) {
            fav.push(place(path, name(path), "folder-favorites", "favorito"));
        }
    }
    fav.sort_by_cached_key(|p| items::natural(string(&p["nome"])));
    result.extend(fav);
    result
}

pub(super) fn sidebar(additional: &[&str]) -> Value {
    let recents: Vec<_> = recent(12)
        .into_iter()
        .map(|path| {
            let folder = Path::new(&path).is_dir();
            json!({"nome":name(&path),"caminho":path,"ehPasta":folder,"codigo":code(&path),
            "icone":if folder {"folder".to_string()}else{crate::mime(&path).2}})
        })
        .collect();
    let count = crate::ops::trash_count();
    json!([
        {"secao":"locais","titulo":tr("locais.locais"),"itens":places(additional)},
        {"secao":"dispositivos","titulo":tr("locais.dispositivos"),"itens":devices(false)},
        {"secao":"recentes","titulo":tr("locais.recentes"),"caminho":"recent:","itens":recents},
        {"secao":"lixeira","titulo":tr("locais.lixeira"),"caminho":"trash:","itens":[],"quantidade":count,"cheia":count>0}
    ])
}

// Test fixture mode never runs lsblk or udisksctl, including on parse failure.
fn fake_from(file: &Path) -> Vec<Value> {
    let list: Vec<Value> = fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let mut result = Vec::new();
    for (i, value) in list.into_iter().enumerate() {
        let Some(obj) = value.as_object() else {
            continue;
        };
        let mut d = json!({"nome":"","caminho":"","dispositivo":"","removivel":false,"sistema":"",
            "tamanho":0,"livre":-1,"uso":-1,"raiz":false,"icone":"drive-harddisk","codigo":"","modelo":""});
        for (k, v) in obj {
            d[k] = v.clone();
        }
        if string(&d["dispositivo"]).is_empty() {
            d["dispositivo"] = json!(format!("/dev/falso{i}"));
        }
        if string(&d["codigo"]).is_empty() {
            d["codigo"] = json!(format!(
                "DEV_{}",
                name(string(&d["dispositivo"])).to_uppercase()
            ));
        }
        if !obj.contains_key("montado") {
            d["montado"] = json!(!string(&d["caminho"]).is_empty());
        }
        if !string(&d["caminho"]).is_empty() {
            d["pontoFalso"] = d["caminho"].clone();
        }
        result.push(d);
    }
    result
}
static FAKE: LazyLock<Option<Mutex<Vec<Value>>>> = LazyLock::new(|| {
    std::env::var_os("FYZEN_DEVICES")
        .filter(|v| !v.is_empty())
        .map(|p| Mutex::new(fake_from(Path::new(&p))))
});

fn raw_devices(refresh: bool) -> Vec<Value> {
    if let Some(fake) = &*FAKE {
        return fake.lock().unwrap_or_else(|p| p.into_inner()).clone();
    }
    static CACHE: Mutex<(String, Vec<Value>)> = Mutex::new((String::new(), Vec::new()));
    let signature = disks::signature();
    let mut cache = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    if refresh || signature.is_empty() || signature != cache.0 {
        *cache = (signature, disks::probe());
    }
    cache.1.clone()
}
fn devices(refresh: bool) -> Vec<Value> {
    let mut list = raw_devices(refresh);
    for d in &mut list {
        d["tamanhoTexto"] = json!(items::size(d["tamanho"].as_u64().unwrap_or_default()));
        d["livreTexto"] = json!(d["livre"].as_u64().map(items::size).unwrap_or_default());
        if d["raiz"] == true {
            d["nome"] = json!(tr("locais.sistema"));
        }
    }
    list
}
fn device(path: &str, refresh: bool) -> Option<Value> {
    devices(refresh)
        .into_iter()
        .find(|d| d["dispositivo"] == path && d["raiz"] != true && d["caminho"] != "/")
}
/// The drives as things to open, for the place above them.
pub fn drives() -> Vec<Value> {
    let drives = devices(false).into_iter();
    drives
        .filter(|d| d["montado"] == true)
        .filter_map(|d| {
            let mut item = items::read(string(&d["caminho"])).ok()?;
            for key in ["nome", "icone"] {
                item[key] = d[key].clone();
            }
            item["iconeUrl"] = json!(format!("image://icone/{}", string(&d["icone"])));
            item["filhos"] = Value::Null;
            Some(item)
        })
        .collect()
}
pub(super) fn confirm(path: &str, eject: bool) -> Value {
    let Some(d) = device(path, false) else {
        return json!({});
    };
    json!({"nome":d["nome"],"dispositivo":path,"montagem":d["caminho"],"abasAfetadas":[],
       "operacoes":[],"removivel":d["removivel"],"ejetar":eject})
}
fn simulate(list: &mut Vec<Value>, path: &str, method: &str) -> Option<()> {
    let i = list.iter().position(|d| d["dispositivo"] == path)?;
    match method {
        "montar" => {
            list[i]["caminho"] = json!(string(&list[i]["pontoFalso"]));
            list[i]["montado"] = json!(true);
        }
        "desmontar" => {
            list[i]["caminho"] = json!("");
            list[i]["montado"] = json!(false);
        }
        "ejetar" => {
            list.remove(i);
        }
        _ => return None,
    }
    Some(())
}
pub(super) fn operate(method: &str, path: &str) -> Reply {
    let invalid = || tr("erro.dispositivo").to_owned();
    let d = device(path, true).ok_or_else(invalid)?;
    if method == "ejetar" && d["removivel"] != true {
        return Err(invalid());
    }
    let action = match method {
        "montar" => "mount",
        "desmontar" => "unmount",
        "ejetar" => "power-off",
        _ => return Err(invalid()),
    };
    let status = tr(&format!("locais.{}Ok", action.replace('-', "")));
    if let Some(fake) = &*FAKE {
        simulate(
            &mut fake.lock().unwrap_or_else(|p| p.into_inner()),
            path,
            method,
        )
        .ok_or_else(invalid)?;
        return Ok(json!(status));
    }
    let result = disks::act(method, &d);
    raw_devices(true);
    let message = result?;
    Ok(json!(if message.is_empty() { status } else { &message }))
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        if part == Component::ParentDir {
            out.pop();
        } else {
            out.push(part);
        }
    }
    out
}
fn relative(path: &Path, base: &Path) -> PathBuf {
    let mut prefix = base;
    let mut result = PathBuf::new();
    while !path.starts_with(prefix) {
        let Some(parent) = prefix.parent() else {
            return path.to_owned();
        };
        result.push("..");
        prefix = parent;
    }
    result.push(path.strip_prefix(prefix).unwrap_or(path));
    if result.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        result
    }
}
pub(super) fn complete(text: &str, cwd: &str) -> Vec<Value> {
    let lower = text.to_lowercase();
    if !text.is_empty() {
        for special in ["trash:", "recent:"] {
            if special.starts_with(&lower) && lower != special {
                return vec![json!({"nome":special,"caminho":special,"texto":special})];
            }
        }
    }
    let raw = if text.starts_with("file://") {
        let Some(path) = local_file(text) else {
            return vec![];
        };
        path
    } else {
        crate::sys::slashes(text)
    };
    let base = if Path::new(cwd).is_absolute() {
        PathBuf::from(cwd)
    } else {
        home()
    };
    let tilde = raw == "~" || raw.starts_with("~/");
    let path = if tilde {
        home().join(raw.trim_start_matches('~').trim_start_matches('/'))
    } else {
        base.join(&raw)
    };
    let (folder, part) = if raw.ends_with('/') || matches!(raw.as_str(), "~" | "") {
        (normalize(&path), "")
    } else {
        // Path::file_name() discards a trailing ".". Preserve it so that
        // typing "." in the location bar completes hidden folders here.
        let part = raw.rsplit('/').next().unwrap_or_default();
        let prefix = &raw[..raw.len() - part.len()];
        let parent = if tilde {
            home().join(prefix.trim_start_matches('~').trim_start_matches('/'))
        } else {
            base.join(prefix)
        };
        (normalize(&parent), part)
    };
    if crate::browser::remote(&folder.to_string_lossy()) {
        return vec![];
    }
    let prefix = items::fold(part);
    let mut candidates: Vec<_> = fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .take(5001)
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().into_string().ok()?;
            if !part.starts_with('.') && crate::browser::concealed(&e, &n) {
                return None;
            }
            (items::fold(&n).starts_with(&prefix) && e.path().is_dir()).then_some(n)
        })
        .collect();
    candidates.sort_by_cached_key(|n| items::natural(n));
    candidates
        .into_iter()
        .take(8)
        .map(|n| {
            let full = folder.join(&n);
            let shown = if tilde {
                items::brief(&full.to_string_lossy())
            } else if !Path::new(&raw).is_absolute() {
                relative(&full, &base).to_string_lossy().into_owned()
            } else {
                full.to_string_lossy().into_owned()
            };
            let shown = crate::sys::slashes(&shown);
            json!({"nome":n,"caminho":full,"texto":format!("{shown}/")})
        })
        .collect()
}

pub(super) fn prefix(text: &str, cwd: &str) -> String {
    let suggestions = complete(text, cwd);
    let Some(first) = suggestions.first() else {
        return text.into();
    };
    let mut common = string(&first["texto"]);
    for suggestion in &suggestions[1..] {
        let len = common
            .chars()
            .zip(string(&suggestion["texto"]).chars())
            .take_while(|(a, b)| a == b)
            .map(|(c, _)| c.len_utf8())
            .sum::<usize>();
        common = &common[..len];
    }
    if suggestions.len() == 1 || common.chars().count() > text.chars().count() {
        common.into()
    } else {
        text.into()
    }
}
