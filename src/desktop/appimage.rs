//! Start AppImages, and give them a place in the launcher.
//!
//! An entry is an ordinary desktop file made from the one inside the AppImage, so
//! every launcher and package tool can read it. A key of its own marks it, and only
//! entries with that key are ever changed or removed here.
use super::*;
use crate::appimage;
use std::{
    io::Write,
    os::unix::fs::PermissionsExt,
    process::Command,
};

const MARK: &str = "X-Fyzen-AppImage";

fn applications() -> PathBuf {
    data().join("applications")
}
fn icons() -> PathBuf {
    data().join("fyzen-explorer/appimages")
}

pub(super) fn open(path: &str) -> Option<Reply> {
    let file = Path::new(path);
    if !file.is_absolute() {
        return None;
    }
    appimage::kind(file)?;
    if !file.metadata().is_ok_and(|m| sys::executable(file, &m)) {
        return Some(Ok(json!({"pedir": "executar", "nome": title(file)})));
    }
    Some(start(file))
}
/// The answer to the question that `open` asks: allow the file to run, and start it.
pub(super) fn allow(path: &str) -> Reply {
    let file = Path::new(path);
    if !file.is_absolute() || appimage::kind(file).is_none() {
        return Err(tr("erro.abrir").into());
    }
    make_executable(file)?;
    start(file)
}
fn start(file: &Path) -> Reply {
    let mut cmd = Command::new(file);
    detached(cmd.current_dir(sys::home())).map_err(|e| format!("{} {e}", tr("erro.abrir")))
}
fn make_executable(path: &Path) -> Result<(), String> {
    let change = || {
        let file = fs::File::open(path)?;
        let mut rights = file.metadata()?.permissions();
        if rights.mode() & 0o100 == 0 {
            // Whoever may read it may run it, as with chmod +x.
            let mode = rights.mode();
            rights.set_mode(mode | 0o100 | (mode & 0o044) >> 2);
            file.set_permissions(rights)?;
        }
        std::io::Result::Ok(())
    };
    change().map_err(|e| tr("appimage.semPermissao").replace("{e}", &e.to_string()))
}
fn title(path: &Path) -> String {
    let named = appimage::entry(path).and_then(|e| appimage::value(&e, "Name").map(plain));
    named.unwrap_or_else(|| stem(path))
}
/// The name of a file without its ending.
fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// Undo the escapes of a value in a desktop entry.
fn plain(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, false) => out.push(c),
            _ => match chars.next() {
                Some('s') => out.push(' '),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some(c) => out.push(c),
                None => {}
            },
        }
    }
    out
}
fn escaped(value: &str) -> String {
    value.replace('\\', "\\\\")
}
/// A path as the program of an Exec line.
fn program(path: &str) -> String {
    let mut out = String::from("\"");
    for c in path.chars() {
        match c {
            '"' | '`' | '$' | '\\' => out.extend(['\\', c]),
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    escaped(&(out + "\""))
}
/// An Exec line in its parts. The program can have `env` and variables before it.
fn command(exec: &str) -> Vec<String> {
    let mut parts = shlex::split(&plain(exec)).unwrap_or_default();
    let set = |p: &String| p == "env" || p.split_once('=').is_some_and(|(k, _)| !k.is_empty() && !k.contains('/'));
    let from = parts.iter().position(|p| !set(p)).unwrap_or(parts.len());
    parts.split_off(from)
}

/// Every entry of the user that starts this file. Other tools make some too.
fn entries(path: &str) -> Vec<(PathBuf, bool)> {
    let files = fs::read_dir(applications()).into_iter().flatten().flatten().map(|e| e.path());
    let ours = |file: PathBuf| {
        if file.extension().is_none_or(|e| e != "desktop") {
            return None;
        }
        let text = fs::read_to_string(&file).ok()?;
        let mark = appimage::value(&text, MARK).map(plain);
        if mark.as_deref() == Some(path) {
            return Some((file, true));
        }
        let hidden = ["NoDisplay", "Hidden"].iter().any(|k| appimage::value(&text, k) == Some("true"));
        let runs = command(appimage::value(&text, "Exec")?).first()?.replace("%%", "%");
        (runs == path && !hidden).then_some((file, false))
    };
    files.filter_map(ours).collect()
}
/// "fyzen" if Fyzen put it in the launcher, "outro" if something else did, or "".
pub(super) fn state(path: &str) -> &'static str {
    let found = entries(path);
    match found.iter().any(|(_, ours)| *ours) {
        true => "fyzen",
        false if found.is_empty() => "",
        false => "outro",
    }
}

/// The entry from inside, changed so that it starts the file where it is now.
fn adapted(inside: &str, path: &str, icon: &str, name: &str) -> String {
    let mut out = String::from("[Desktop Entry]\n");
    let (mut main, mut action) = (false, false);
    let mut extra = String::new();
    let exec = |old: &str| {
        let rest = command(old);
        let rest = rest.iter().skip(1).filter(|a| !a.contains(['\n', '\r']));
        // Field codes such as %F keep their meaning, so only quote what needs it.
        let quoted = rest.map(|a| {
            let safe = a.chars().all(|c| c.is_alphanumeric() || "-_=./:,+@%".contains(c));
            if safe && !a.is_empty() { a.clone() } else { program(a).replace("%%", "%") }
        });
        std::iter::once(program(path)).chain(quoted).collect::<Vec<_>>().join(" ")
    };
    let (mut named, mut ran) = (false, false);
    for line in inside.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        if line.starts_with('[') {
            main = line == "[Desktop Entry]";
            action = line.starts_with("[Desktop Action ") && line.ends_with(']');
            if action {
                extra += &format!("\n{line}\n");
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=').map(|(k, v)| (k.trim(), v.trim())) else { continue };
        let target = if main { &mut out } else if action { &mut extra } else { continue };
        match key.split('[').next().unwrap_or(key) {
            "Exec" => {
                *target += &format!("Exec={}\n", exec(value));
                ran |= main;
            }
            // These are about the program inside, or would keep the entry from showing.
            "Icon" | "TryExec" | "Path" | "Type" | "NoDisplay" | "Hidden" | "OnlyShowIn" | "NotShowIn"
            | "DBusActivatable" | "X-AppImage-Integrate" | MARK => {}
            _ => {
                named |= main && key == "Name";
                *target += &format!("{key}={value}\n");
            }
        }
    }
    out += "Type=Application\n";
    if !named {
        out += &format!("Name={}\n", escaped(name));
    }
    if !ran {
        out += &format!("Exec={}\n", program(path));
    }
    // A full path shows at once, also in launchers that keep a list of all icons.
    let icon = if icon.is_empty() { "application-x-executable".into() } else { escaped(icon) };
    out += &format!("Icon={icon}\nTryExec={0}\n{MARK}={0}\n", escaped(path));
    out + &extra
}

/// Write a whole file or nothing, under a name that nothing has yet.
fn fresh(folder: &Path, name: &str, ext: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let write = || {
        fs::create_dir_all(folder)?;
        let mut file = tempfile::Builder::new().prefix(".fyzen-").tempfile_in(folder)?;
        file.write_all(bytes)?;
        file.as_file().set_permissions(fs::Permissions::from_mode(0o644))?;
        for n in 1.. {
            let number = if n > 1 { format!("-{n}") } else { String::new() };
            let path = folder.join(format!("{name}{number}.{ext}"));
            match file.persist_noclobber(&path) {
                Ok(_) => return Ok(path),
                Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => file = e.file,
                Err(e) => return Err(e.error),
            }
        }
        unreachable!()
    };
    write().map_err(|e| tr("appimage.semLancador").replace("{e}", &e.to_string()))
}

pub(super) fn add(path: &str) -> Reply {
    let file = Path::new(path);
    if !file.is_absolute() || path.contains(['\n', '\r']) || appimage::kind(file).is_none() {
        return Err(tr("appimage.semLancador").replace("{e}", ""));
    }
    let inside = appimage::entry(file).unwrap_or_default();
    let name = appimage::value(&inside, "Name").map_or_else(|| stem(file), plain);
    if !state(path).is_empty() {
        return Ok(json!(tr("appimage.noLancador").replace("{nome}", &name)));
    }
    make_executable(file)?;
    forget_older(&name);
    let id: String = stem(file).chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '-' }).collect();
    let id = format!("fyzen-{id}");
    let picture = appimage::icon(file);
    let icon = match &picture {
        Some(bytes) => {
            let ext = if bytes.starts_with(b"\x89PNG") { "png" } else if bytes.starts_with(b"/* XPM") { "xpm" } else { "svg" };
            fresh(&icons(), &id, ext, bytes)?.to_string_lossy().into_owned()
        }
        None => String::new(),
    };
    if let Err(e) = fresh(&applications(), &id, "desktop", adapted(&inside, path, &icon, &name).as_bytes()) {
        if !icon.is_empty() {
            let _ = fs::remove_file(icon);
        }
        return Err(e);
    }
    refresh();
    Ok(json!(tr("appimage.adicionado").replace("{nome}", &name)))
}

/// Take away an entry of ours with its picture.
fn discard(file: &Path) -> std::io::Result<()> {
    let text = fs::read_to_string(file)?;
    fs::remove_file(file)?;
    // The entry is only text, and somebody may have pointed it at another picture.
    let icon = appimage::value(&text, "Icon").map(plain).map(PathBuf::from);
    if let Some(icon) = icon.filter(|i| i.parent() == Some(&icons())) {
        let _ = fs::remove_file(icon);
    }
    Ok(())
}
/// A new version often replaces the file of the old one, whose entry starts nothing
/// any more. A folder that is gone too may only be a drive that is not connected.
fn forget_older(name: &str) {
    for file in fs::read_dir(applications()).into_iter().flatten().flatten().map(|e| e.path()) {
        let Ok(text) = fs::read_to_string(&file) else { continue };
        let Some(old) = appimage::value(&text, MARK).map(plain).map(PathBuf::from) else { continue };
        let gone = !old.exists() && old.parent().is_some_and(Path::is_dir);
        if gone && appimage::value(&text, "Name").map(plain).as_deref() == Some(name) {
            let _ = discard(&file);
        }
    }
}

pub(super) fn remove(path: &str) -> Reply {
    for (file, _) in entries(path).into_iter().filter(|(_, ours)| *ours) {
        discard(&file).map_err(|e| tr("appimage.semLancador").replace("{e}", &e.to_string()))?;
    }
    refresh();
    Ok(json!(tr("appimage.removido").replace("{nome}", &title(Path::new(path)))))
}

/// Let "Open with" of other programs know which files the application takes.
fn refresh() {
    if exists("update-desktop-database") {
        let _ = detached(Command::new("update-desktop-database").arg("-q").arg(applications()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_starts_the_file_where_it_is() {
        let inside = "# made by hand\n[Desktop Entry]\nName=Fox\nName[de]=Fuchs\nExec=env A=1 AppRun --fold %F \"two words\"\n\
            Icon=fox\nTryExec=AppRun\nNoDisplay=true\nDBusActivatable=true\nMimeType=a/b;\nActions=new;\n\n\
            [Desktop Action new]\nName=New\nIcon=new\nExec=AppRun --new\n\n[Other]\nExec=rm\n";
        let path = "/home/me/My $Apps/100% \"Fox\".AppImage";
        let made = adapted(inside, path, "/icons/fox.png", "x");
        assert_eq!(appimage::value(&made, "Name"), Some("Fox"));
        assert!(made.contains("Name[de]=Fuchs\n") && made.contains("MimeType=a/b;\n"));
        assert_eq!(appimage::value(&made, "Icon"), Some("/icons/fox.png"));
        assert_eq!(appimage::value(&made, "TryExec"), Some(path));
        for gone in ["NoDisplay", "DBusActivatable", "[Other]", "rm", "AppRun", "env"] {
            assert!(!made.contains(gone), "{gone}");
        }
        let run = command(appimage::value(&made, "Exec").unwrap());
        assert_eq!(run[0].replace("%%", "%"), path);
        assert_eq!(run[1..], ["--fold", "%F", "two words"]);
        let action = made.split("[Desktop Action new]").nth(1).unwrap();
        assert!(action.contains(" --new\n") && action.contains("Name=New\n"));
        // One group of each name, and the keys of the entry before its actions.
        assert_eq!(made.matches("[Desktop Entry]").count(), 1);
        assert!(made.find(MARK) < made.find("[Desktop Action"));
    }

    #[test]
    fn a_file_without_an_entry_gets_a_plain_one() {
        let made = adapted("", "/a/b.AppImage", "", "b");
        assert_eq!(appimage::value(&made, "Name"), Some("b"));
        assert_eq!(appimage::value(&made, "Exec"), Some("\"/a/b.AppImage\""));
        assert_eq!(appimage::value(&made, "Icon"), Some("application-x-executable"));
    }
}
