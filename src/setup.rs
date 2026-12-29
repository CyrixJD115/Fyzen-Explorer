//! Put Fyzen on this computer, or take it off again. Setup is Fyzen itself:
//! what runs is what gets copied. New files are written beside the old ones, and
//! only change places once all of them are there.
use crate::{cancelled, partial, settings, sys};
use serde_json::{Value, json};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[cfg(target_os = "macos")]
#[path = "setup/macos.rs"]
mod native;
#[cfg(windows)]
#[path = "setup/windows.rs"]
mod native;
#[cfg(target_os = "macos")]
pub use native::offered;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What the user may choose.
#[derive(Clone, Default)]
pub struct Choice {
    folder: PathBuf,
    /// An icon on the desktop, and an entry in the menu of folders.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    desktop: bool,
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    menu: bool,
}
impl Choice {
    pub fn of(value: &Value) -> Self {
        let folder = value["pasta"].as_str().filter(|p| !p.is_empty());
        Self {
            folder: folder.map_or_else(native::usual, PathBuf::from),
            desktop: value["area"] == true,
            menu: value["menu"] == true,
        }
    }
}

/// Tells the window how far the work is, but not more often than it can draw.
struct Teller {
    files: usize,
    bytes: u64,
    done: usize,
    written: u64,
    last: Option<Instant>,
}
impl Teller {
    fn new(list: &[(PathBuf, u64)]) -> Self {
        Self { files: list.len(), bytes: list.iter().map(|f| f.1).sum(), done: 0, written: 0, last: None }
    }
    fn next(&mut self, name: &Path, size: u64) {
        self.done += 1;
        self.written += size;
        let now = Instant::now();
        let due = self.last.is_none_or(|t| now - t > Duration::from_millis(12));
        if due || self.done == self.files {
            self.last = Some(now);
            partial(json!({
                "feitos": self.done, "total": self.files, "bytes": self.written, "todos": self.bytes,
                "nome": sys::slashes(&name.to_string_lossy()),
            }));
        }
    }
}

/// Every file below a folder with its size, links included, by name.
fn files(root: &Path) -> io::Result<Vec<(PathBuf, u64)>> {
    let mut list = Vec::new();
    for entry in walkdir::WalkDir::new(root).sort_by_file_name() {
        let entry = entry?;
        if !entry.file_type().is_dir() {
            let name = entry.path().strip_prefix(root).map_err(io::Error::other)?;
            list.push((name.to_owned(), entry.metadata()?.len()));
        }
    }
    Ok(list)
}
/// Copy the files of a program into a new folder. Nothing stays of a copy that
/// did not work.
fn write_all(from: &Path, to: &Path, list: &[(PathBuf, u64)]) -> io::Result<()> {
    let result = (|| {
        let mut tell = Teller::new(list);
        fs::create_dir(to)?;
        for (name, size) in list {
            if cancelled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let (source, target) = (from.join(name), to.join(name));
            fs::create_dir_all(target.parent().unwrap_or(to))?;
            if source.is_symlink() {
                sys::symlink(&fs::read_link(&source)?, &target)?;
            } else {
                fs::copy(&source, &target)?;
                // Whoever runs setup has let macOS open these very files. The
                // copy is a new file, and not one from the internet.
                #[cfg(target_os = "macos")]
                let _ = xattr::remove(&target, "com.apple.quarantine");
            }
            tell.next(name, *size);
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(to);
    }
    result
}
fn aside(folder: &Path, what: &str) -> io::Result<PathBuf> {
    Ok(folder.join(format!(".fyzen-{what}-{}", &sys::random_id()?[..8])))
}

pub fn info() -> Value {
    let there = native::installed();
    let folder = there.as_ref().map_or_else(native::usual, |(folder, _)| folder.clone());
    let list = native::source().and_then(|dir| files(&dir)).unwrap_or_default();
    json!({
        "versao": VERSION,
        "pasta": sys::slashes(&folder.to_string_lossy()),
        "instalada": there.map(|(_, version)| version),
        "arquivos": list.len(),
        "bytes": list.iter().map(|f| f.1).sum::<u64>(),
    })
}
fn explain(e: io::Error) -> String {
    match e.kind() {
        io::ErrorKind::PermissionDenied => settings::tr("setup.semPermissao").into(),
        io::ErrorKind::StorageFull => settings::tr("setup.semEspaco").into(),
        _ => e.to_string(),
    }
}
pub fn call(method: &str, args: &Value) -> Option<Result<Value, String>> {
    Some(match method {
        "setup.info" => Ok(info()),
        "setup.install" => native::install(&Choice::of(&args[0])).map(|p| json!(sys::slashes(&p.to_string_lossy()))).map_err(explain),
        "setup.remove" => remove(args[0] == true).map(|()| Value::Null).map_err(explain),
        "setup.open" => native::open(Path::new(args[0].as_str().unwrap_or_default())).map(|()| Value::Null).map_err(explain),
        // Without setup, for someone who only wants to look.
        "setup.justOpen" => sys::program()
            .and_then(|p| sys::command(p).env("FYZEN_JUST_OPEN", "1").spawn())
            .map(|_| Value::Null)
            .map_err(explain),
        _ => return None,
    })
}
fn remove(settings_too: bool) -> io::Result<()> {
    native::remove()?;
    if settings_too {
        let dir = settings::config();
        if dir.ends_with("Fyzen Explorer") && dir.is_dir() {
            fs::remove_dir_all(dir)?;
        }
    }
    Ok(())
}

/// Without a window, for scripts and for managers of packages.
pub fn quietly(what: &str, choice: &Value) -> Result<String, String> {
    if what == "remove" {
        remove(false).map_err(explain)?;
        return Ok("Removed Fyzen Explorer".into());
    }
    let folder = native::install(&Choice::of(choice)).map_err(explain)?;
    Ok(format!("Installed Fyzen Explorer {VERSION} in {}", folder.display()))
}
