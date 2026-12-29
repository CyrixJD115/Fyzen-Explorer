//! What differs between Linux, macOS and Windows. The rest of Fyzen asks here
//! and does not know which system it runs on.
//!
//! Paths cross to QML with forward slashes on every system. Windows accepts
//! them, so only what goes out needs a change, and `outgoing` makes it.
use serde_json::Value;
use std::{
    env,
    fs::{File, Metadata},
    io,
    path::{Path, PathBuf},
    process::Command,
    time::UNIX_EPOCH,
};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as native;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as native;
#[cfg(unix)]
pub mod unix;
#[cfg(windows)]
pub mod windows;
#[cfg(windows)]
use windows as native;

#[cfg(not(target_os = "macos"))]
pub use native::detach;
pub use native::{
    attr, attrs, copy_attrs, exchange, executable, free_space, hidden, id_of, id_of_file,
    mode, mounts, open_dir, open_link, open_plain, owner, read_at, readable, rename_new, rights,
    same_drive, set_attr, set_mode, symlink, writable,
};

/// The name QML knows this system by.
pub const NAME: &str = if cfg!(target_os = "macos") {
    "macos"
} else if cfg!(windows) {
    "windows"
} else {
    "linux"
};

/// A drive or folder that is mounted.
pub struct Mount {
    pub path: PathBuf,
    /// Reading it can wait for a network.
    pub remote: bool,
    /// Whether deleted files can wait in a trash there.
    pub local_disk: bool,
}

fn chosen(folder: &str) -> Option<PathBuf> {
    let base = env::var_os("FYZEN_PROFILE").filter(|v| !v.is_empty())?;
    Some(PathBuf::from(base).join(folder)).filter(|p| p.is_absolute())
}
fn or_root(path: Option<PathBuf>) -> PathBuf {
    path.unwrap_or_else(root)
}
pub fn root() -> PathBuf {
    PathBuf::from(if cfg!(windows) { "C:/" } else { "/" })
}
/// The user's own folder. HOME always decides, so that a test, or a program
/// that starts Fyzen, can choose another one.
pub fn home() -> PathBuf {
    let home = env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from);
    let home = home.filter(|h| h.is_absolute() && (!cfg!(windows) || h.is_dir()));
    or_root(home.or_else(dirs::home_dir))
}
/// Where settings are kept. FYZEN_PROFILE holds everything in one folder, for
/// a copy of Fyzen that travels on a drive.
pub fn config_dir() -> PathBuf {
    or_root(chosen("config").or_else(dirs::config_dir))
}
pub fn data_dir() -> PathBuf {
    or_root(chosen("data").or_else(dirs::data_dir))
}
pub fn trash_is_private() -> bool {
    env::var("FYZEN_TRASH").as_deref() == Ok("home")
}

/// A path the way QML and the rest of the program write it.
pub fn slashes(path: &str) -> String {
    if cfg!(windows) {
        plain(path).replace('\\', "/")
    } else {
        path.to_owned()
    }
}
/// Without the mark Windows puts in front of a path that it has resolved.
fn plain(path: &str) -> std::borrow::Cow<'_, str> {
    match path.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}").into(),
        None => path.strip_prefix(r"\\?\").unwrap_or(path).into(),
    }
}
/// Where a path really is, with every link followed.
pub fn real(path: &Path) -> io::Result<PathBuf> {
    let real = path.canonicalize()?;
    if !cfg!(windows) {
        return Ok(real);
    }
    Ok(real.to_str().map(|s| PathBuf::from(&*plain(s))).unwrap_or(real))
}
/// A folder for a test, under the name it really has. macOS keeps these behind
/// a link, and Windows may shorten the name of the account.
#[cfg(test)]
pub fn scratch() -> tempfile::TempDir {
    tempfile::tempdir_in(real(&env::temp_dir()).unwrap()).unwrap()
}
fn looks_like_a_path(s: &str) -> bool {
    let b = s.as_bytes();
    s.starts_with(r"\\") || b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
}
/// Give every path in a reply forward slashes. Text that came out of a file is
/// left as it is.
pub fn outgoing(value: Value) -> Value {
    if !cfg!(windows) {
        return value;
    }
    match value {
        Value::String(s) if s.contains('\\') && looks_like_a_path(&s) => Value::String(slashes(&s)),
        Value::Array(list) => Value::Array(list.into_iter().map(outgoing).collect()),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| {
                    let v = if matches!(k.as_str(), "texto" | "hex" | "nome" | "valor") { v } else { outgoing(v) };
                    (if looks_like_a_path(&k) { slashes(&k) } else { k }, v)
                })
                .collect(),
        ),
        other => other,
    }
}

/// Seconds and nanoseconds since 1970 of the last change.
pub fn modified(meta: &Metadata) -> (i64, i64) {
    time(meta.modified())
}
/// When anything about a file changed last, its name and rights included.
pub fn changed(meta: &Metadata) -> i64 {
    #[cfg(unix)]
    return std::os::unix::fs::MetadataExt::ctime(meta);
    #[cfg(windows)]
    modified(meta).0
}
pub fn time(at: io::Result<std::time::SystemTime>) -> (i64, i64) {
    let Ok(at) = at else { return (0, 0) };
    match at.duration_since(UNIX_EPOCH) {
        Ok(t) => (t.as_secs() as i64, i64::from(t.subsec_nanos())),
        Err(e) => {
            let t = e.duration();
            let whole = t.subsec_nanos() == 0;
            let nanos = if whole { 0 } else { 1_000_000_000 - i64::from(t.subsec_nanos()) };
            (-(t.as_secs() as i64) - i64::from(!whole), nanos)
        }
    }
}

/// This program, as something else can start it again. An AppImage has to be
/// started through its own file: what is inside is only there while it runs.
/// After an update the file of the running program is gone, and its successor
/// has the same name.
pub fn program() -> io::Result<PathBuf> {
    if cfg!(target_os = "linux")
        && let Some(image) = env::var_os("APPIMAGE").map(PathBuf::from)
        && image.is_absolute()
        && image.is_file()
        && env::var_os("APPDIR").is_some_and(|dir| env::current_exe().is_ok_and(|exe| exe.starts_with(dir)))
    {
        return Ok(image);
    }
    let exe = env::current_exe()?;
    match exe.to_str().and_then(|s| s.strip_suffix(" (deleted)")) {
        Some(name) if !exe.exists() => Ok(PathBuf::from(name)),
        _ => Ok(exe),
    }
}

/// A command that never opens a console window of its own.
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    cmd
}

/// On Windows a file that was just written may be held by a scanner or an index
/// for a moment, and cannot be moved then. Ask again before giving up.
pub fn patiently<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    // Access is denied, sharing violation, lock violation
    const HELD: [Option<i32>; 3] = [Some(5), Some(32), Some(33)];
    let mut tries = if cfg!(windows) { 12 } else { 0 };
    loop {
        match attempt() {
            Err(e) if tries > 0 && HELD.contains(&e.raw_os_error()) => {
                tries -= 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            done => return done,
        }
    }
}

/// Sixteen bytes that nobody can guess, in hex.
pub fn random_id() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(format!("{:032x}", u128::from_ne_bytes(bytes)))
}

/// The mount a path is on: the longest one that leads to it.
pub fn mount_of(path: &Path) -> Option<Mount> {
    mounts()
        .into_iter()
        .filter(|m| path.starts_with(&m.path))
        .max_by_key(|m| m.path.components().count())
}

/// Remove a file or a link. Windows has links that only remove_dir takes.
pub fn remove_file(path: &Path) -> io::Result<()> {
    let done = std::fs::remove_file(path);
    if cfg!(windows) && done.is_err() && path.is_symlink() {
        return std::fs::remove_dir(path);
    }
    done
}

/// What an open file is, for comparing it with what a path led to before.
pub fn stat(file: &File) -> io::Result<((u64, u64), Metadata)> {
    let meta = file.metadata()?;
    Ok((id_of_file(file, &meta)?, meta))
}

/// Swap in two steps where a drive cannot do it in one.
#[cfg(not(target_os = "linux"))]
fn swap_in_steps(a: &Path, b: &Path) -> io::Result<()> {
    let aside = a.with_file_name(format!(".fyzen-explorer-{}", random_id()?));
    rename_new(a, &aside)?;
    if let Err(e) = rename_new(b, a) {
        let _ = rename_new(&aside, a);
        return Err(e);
    }
    rename_new(&aside, b).inspect_err(|_| {
        let _ = rename_new(a, b);
        let _ = rename_new(&aside, a);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_paths_get_forward_slashes() {
        let v = json!({"caminho":"C:\\a b\\c","nome":"C:\\x","lista":["\\\\server\\share\\d","x\\y"],"C:\\k":1});
        let out = outgoing(v.clone());
        if cfg!(windows) {
            assert_eq!(out, json!({"caminho":"C:/a b/c","nome":"C:\\x","lista":["//server/share/d","x\\y"],"C:/k":1}));
        } else {
            assert_eq!(out, v);
        }
    }

    #[test]
    fn times_before_1970_keep_their_order() {
        let at = |secs: u64, nanos| time(Ok(UNIX_EPOCH - std::time::Duration::new(secs, nanos)));
        assert_eq!(at(1, 0), (-1, 0));
        // Windows counts in steps of 100.
        assert_eq!(at(0, 100), (-1, 999_999_900));
        assert_eq!(at(1, 500_000_000), (-2, 500_000_000));
    }
}
