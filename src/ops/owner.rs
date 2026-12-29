//! Give files to the person at the window. Each folder is read and changed
//! through its open descriptor, so that a folder swapped for a link meanwhile
//! can never lead root to a file somewhere else.
use super::*;
use nix::unistd::{Uid, User};
use std::{collections::HashMap, os::unix::fs::MetadataExt};
use worker::Worker;

#[cfg_attr(target_os = "macos", path = "owner/mac.rs")]
#[cfg_attr(target_os = "linux", path = "owner/linux.rs")]
mod walk;
use walk::pin;
pub(super) use walk::restore;

/// Owner, group and permissions as they were.
#[derive(Clone, Debug)]
pub struct Before {
    uid: u32,
    gid: u32,
    mode: u32,
}

/// Changing the owner of these, or of anything in them, breaks the system.
/// sudo, for one, refuses to work with files that are not root's.
#[cfg(target_os = "macos")]
const SYSTEM: &[&str] = &[
    "/bin", "/cores", "/dev", "/etc", "/Library", "/Network", "/opt/local", "/private", "/sbin",
    "/System", "/tmp", "/usr", "/var",
];
#[cfg(target_os = "macos")]
const SHARED: &[&str] = &[
    "/", "/Applications", "/opt", "/usr/local", "/Users", "/Users/Shared", "/Volumes",
];
#[cfg(target_os = "linux")]
const SYSTEM: &[&str] = &[
    "/bin", "/boot", "/dev", "/efi", "/etc", "/lib", "/lib64", "/nix", "/proc", "/root", "/run",
    "/sbin", "/sys", "/usr", "/var",
];
/// These only hold what may be given away.
#[cfg(target_os = "linux")]
const SHARED: &[&str] = &["/", "/home", "/media", "/mnt", "/opt", "/run/media", "/srv"];
const DEPTH: usize = 400;

/// The folder that holds a path, with every link on the way resolved once.
fn folder_of(path: &Path) -> Option<PathBuf> {
    path.parent()?.canonicalize().ok()
}
#[cfg(target_os = "macos")]
fn homes() -> Vec<(u32, PathBuf)> {
    fs::read_dir("/Users")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name() != "Shared")
        .filter_map(|e| Some((e.metadata().ok().filter(|m| m.is_dir())?.uid(), e.path())))
        .collect()
}
#[cfg(target_os = "linux")]
fn homes() -> Vec<(u32, PathBuf)> {
    fs::read_to_string("/etc/passwd")
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let fields: Vec<_> = line.split(':').collect();
            Some((fields.get(2)?.parse().ok()?, PathBuf::from(fields.get(5)?)))
        })
        .filter(|(uid, home)| (1000..60000).contains(uid) && home.components().count() > 2)
        .collect()
}
/// Whether a path has to keep its owner: the system's, or another account's.
pub(super) fn protected(path: &Path) -> bool {
    let real = folder_of(path)
        .and_then(|p| Some(p.join(path.file_name()?)))
        .unwrap_or_else(|| path.into());
    if SHARED.iter().any(|p| real == Path::new(p)) {
        return true;
    }
    // Removable drives are mounted at /run/media/USER/NAME.
    if real.starts_with("/run/media") {
        return real.components().count() < 5;
    }
    let me = crate::admin::user().0;
    SYSTEM.iter().any(|p| real.starts_with(p))
        || homes()
            .iter()
            .any(|(uid, home)| *uid != me && (real.starts_with(home) || home.starts_with(&real)))
}

struct Rule {
    uid: u32,
    gid: u32,
    dev: u64,
    recursive: bool,
    /// Also let the new owner read, write and enter.
    open: bool,
    /// Not part of an operation of its own: no progress and no undo.
    quiet: bool,
}
/// What a file may be used for once it has a new owner.
impl Rule {
    fn mode(&self, old: u32, folder: bool) -> u32 {
        let runs = folder || old & 0o111 != 0;
        // Never hand on a program that runs with its owner's rights.
        let kept = if folder { old } else { old & 0o1777 };
        match self.open {
            true => kept | 0o600 | if runs { 0o100 } else { 0 },
            false => kept,
        }
    }
}

pub(super) fn take(
    w: &mut Worker,
    paths: &[PathBuf],
    recursive: bool,
    open: bool,
) -> io::Result<()> {
    let (uid, gid) = crate::admin::user();
    let mut total = 0;
    for p in paths {
        for entry in walkdir::WalkDir::new(p)
            .follow_root_links(false)
            .same_file_system(true)
            .max_depth(if recursive { DEPTH } else { 0 })
        {
            w.check()?;
            total += usize::from(entry.is_ok());
        }
    }
    w.total(total);
    for p in paths {
        w.check()?;
        let result = pin(p).and_then(|(folder, real)| {
            let rule = Rule {
                uid,
                gid,
                dev: p.symlink_metadata()?.dev(),
                recursive,
                open,
                quiet: false,
            };
            rule.start(w, &folder, &real, p)
        });
        if let Err(e) = result {
            w.check()?;
            w.failed(p, e)
        }
    }
    Ok(())
}
/// Hand a tree that root has just made to the owner of the folder it is for.
pub(super) fn hand_over(w: &mut Worker, tree: &Path, parent: &Path) -> io::Result<()> {
    if !crate::admin::elevated() {
        return Ok(());
    }
    let to = parent.metadata()?;
    let rule = Rule {
        uid: to.uid(),
        gid: to.gid(),
        dev: tree.symlink_metadata()?.dev(),
        recursive: true,
        open: false,
        quiet: true,
    };
    rule.tree(w, tree)
}

/// Whose files these are, for the question before the change. Large trees are
/// counted for a moment only, and what cannot be read is not counted.
pub fn describe(paths: &[PathBuf]) -> Value {
    let (me, _) = crate::admin::user();
    let user = |uid: u32| {
        User::from_uid(Uid::from_raw(uid))
            .ok()
            .flatten()
            .map_or_else(|| uid.to_string(), |u| u.name)
    };
    let start = Instant::now();
    let mut owners: HashMap<u32, u64> = HashMap::new();
    let mut complete = true;
    'all: for p in paths {
        for entry in walkdir::WalkDir::new(p)
            .follow_root_links(false)
            .same_file_system(true)
        {
            if crate::cancelled() || start.elapsed() > Duration::from_secs(4) {
                complete = false;
                break 'all;
            }
            match entry.and_then(|e| e.metadata()) {
                Ok(m) => *owners.entry(m.uid()).or_default() += 1,
                Err(_) => complete = false,
            }
        }
    }
    let total: u64 = owners.values().sum();
    let others = total - owners.get(&me).copied().unwrap_or(0);
    let mut owners: Vec<_> = owners.into_iter().filter(|(uid, _)| *uid != me).collect();
    owners.sort_by_key(|(uid, n)| (std::cmp::Reverse(*n), *uid));
    let owners: Vec<_> = owners.iter().take(3).map(|(uid, _)| user(*uid)).collect();
    let system = paths.iter().find(|p| protected(p)).map(|p| name(p));
    json!({
        "usuario":user(me),"total":total,"outros":others,"donos":owners,"completo":complete,
        "nomes":paths.iter().take(4).map(|p| name(p)).collect::<Vec<_>>(),
        "temPasta":paths.iter().any(|p| p.symlink_metadata().is_ok_and(|m| m.is_dir())),
        "protegido":system.unwrap_or_default()
    })
}
