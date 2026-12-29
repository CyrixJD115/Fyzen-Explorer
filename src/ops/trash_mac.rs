//! The trash of macOS. The system moves things there, so that the Finder can
//! put them back. Fyzen notes on the item itself where it came from, and reads
//! the Finder's own notes for what was deleted there.
use super::*;
use crate::admin;
use chrono::Local;
use std::{collections::HashMap, os::unix::fs::MetadataExt};

const ORIGIN: &str = "org.furarchy.fyzen.origin";

#[derive(Clone)]
pub(super) struct Trash {
    pub home: PathBuf,
    pub local_only: bool,
}
impl Default for Trash {
    fn default() -> Self {
        let local_only = sys::trash_is_private();
        let home = if local_only {
            sys::data_dir().join("Trash")
        } else {
            sys::home().join(".Trash")
        };
        Self { home, local_only }
    }
}
pub(super) struct Bin {
    base: PathBuf,
    /// The drive the Finder's notes are relative to.
    root: PathBuf,
}
fn mounts() -> Vec<PathBuf> {
    let all = sys::mounts().into_iter();
    all.filter(|m| m.local_disk && m.path.starts_with("/Volumes"))
        .map(|m| m.path)
        .collect()
}
fn of_drive(root: &Path) -> PathBuf {
    root.join(".Trashes").join(admin::user().0.to_string())
}

impl Trash {
    pub fn bins(&self) -> Vec<Bin> {
        let mut bins = vec![Bin {
            base: self.home.clone(),
            root: "/".into(),
        }];
        if !self.local_only {
            bins.extend(mounts().into_iter().map(|root| Bin {
                base: of_drive(&root),
                root,
            }));
        }
        let folder = |p: &Path| p.symlink_metadata().is_ok_and(|m| m.is_dir());
        bins.retain(|b| folder(&b.base));
        bins
    }
    pub fn paths(&self) -> Vec<PathBuf> {
        self.bins().into_iter().flat_map(|b| b.entries()).collect()
    }
    pub fn send(&self, path: &Path) -> io::Result<PathBuf> {
        let path = path
            .parent()
            .ok_or_else(|| err("Invalid path"))?
            .canonicalize()?
            .join(path.file_name().ok_or_else(|| err("Invalid path"))?);
        if !valid_path(&path) || self.home.starts_with(&path) || path.starts_with(&self.home) {
            return Err(err("Invalid trash location"));
        }
        let note = format!(
            "{}\n{}",
            Local::now().format("%Y-%m-%d %H:%M"),
            path.to_str().ok_or_else(|| err("Non-UTF8 trash path"))?
        );
        let gone = if self.local_only || admin::elevated() {
            self.move_there(&path)?
        } else {
            system(&path)?
        };
        // What belongs to someone else cannot be marked. The Finder still knows.
        let _ = sys::set_attr(&gone, ORIGIN, Some(note.as_bytes()));
        Ok(gone)
    }
    // The system would use the trash of root for an administrator.
    fn move_there(&self, path: &Path) -> io::Result<PathBuf> {
        let dev = path.symlink_metadata()?.dev();
        let mut bin = self.home.clone();
        fs::create_dir_all(&bin)?;
        if bin.metadata()?.dev() != dev && !self.local_only {
            let root = sys::mount_of(path).filter(|m| m.local_disk);
            bin = of_drive(&root.ok_or_else(no_trash)?.path);
            let missing = !exists(&bin);
            fs::create_dir_all(&bin)?;
            if missing && admin::elevated() {
                let (uid, gid) = admin::user();
                std::os::unix::fs::lchown(&bin, Some(uid), Some(gid))?
            }
        }
        // A link could lead what is thrown away to anywhere.
        let there = bin.symlink_metadata()?;
        if !there.is_dir() || there.dev() != dev {
            return Err(no_trash());
        }
        let mut dst = bin.join(name(path));
        loop {
            match rename_new(path, &dst) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    let now = Local::now().format("%H.%M.%S%.3f");
                    let (stem, ext) = split(name(path));
                    dst = bin.join(format!("{stem} {now}{ext}"))
                }
                other => return other.map(|()| dst),
            }
        }
    }
    pub fn restore(&self, path: &Path) -> io::Result<PathBuf> {
        let bin = self
            .bins()
            .into_iter()
            .find(|b| b.contains(path))
            .ok_or_else(|| err(tr("erro.semInfoLixeira")))?;
        let (origin, _) = bin.info(path, &bin.finder());
        let Some(parent) = origin.parent().filter(|_| valid_path(&origin)) else {
            return Err(err(tr("erro.semInfoLixeira")));
        };
        make_dirs(parent)?;
        let dst = free(&origin);
        rename_new(path, &dst)?;
        bin.forget(&dst);
        Ok(dst)
    }
}
fn no_trash() -> io::Error {
    err("No writable trash on this filesystem")
}
fn split(name: &str) -> (&str, &str) {
    match name.rfind('.').filter(|i| *i > 0) {
        Some(i) => name.split_at(i),
        None => (name, ""),
    }
}
fn system(path: &Path) -> io::Result<PathBuf> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let text = path.to_str().ok_or_else(|| err("Non-UTF8 trash path"))?;
    // A link would otherwise be taken for what it leads to.
    let folder = path.symlink_metadata()?.is_dir();
    let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(text), folder);
    let mut result = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut result))
        .map_err(|e| {
            // NSFileReadNoPermission, NSFileWriteNoPermission.
            let kind = match e.code() {
                257 | 513 => io::ErrorKind::PermissionDenied,
                4 | 260 => io::ErrorKind::NotFound,
                _ => io::ErrorKind::Other,
            };
            io::Error::new(kind, e.localizedDescription().to_string())
        })?;
    let gone = result.and_then(|url| url.path());
    gone.map(|p| PathBuf::from(p.to_string()))
        .ok_or_else(no_trash)
}

impl Bin {
    pub fn contains(&self, p: &Path) -> bool {
        p.parent() == Some(&self.base)
    }
    fn entries(&self) -> Vec<PathBuf> {
        fs::read_dir(&self.base)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name() != ".DS_Store")
            .map(|e| e.path())
            .filter(|p| p.to_str().is_some())
            .collect()
    }
    /// Drop what is noted about something that has left the trash.
    pub fn forget(&self, p: &Path) {
        let _ = sys::set_attr(p, ORIGIN, None);
    }
    fn finder(&self) -> HashMap<String, PathBuf> {
        let store = fs::read(self.base.join(".DS_Store")).unwrap_or_default();
        origins(&store, &self.root)
    }
    fn info(&self, p: &Path, finder: &HashMap<String, PathBuf>) -> (PathBuf, String) {
        if let Ok(Some(note)) = sys::attr(p, ORIGIN)
            && let Ok(note) = String::from_utf8(note)
            && let Some((date, origin)) = note.split_once('\n')
        {
            return (origin.into(), date.into());
        }
        (
            finder.get(name(p)).cloned().unwrap_or_default(),
            String::new(),
        )
    }
}

/// Where the Finder found things: records of the form "name, what, text", all
/// texts with their length in front. "ptbL" is the folder and "ptbN" the name.
fn origins(store: &[u8], root: &Path) -> HashMap<String, PathBuf> {
    let number = |at: usize| Some(u32::from_be_bytes(store.get(at..at + 4)?.try_into().ok()?));
    let text = |at: usize, len: usize| {
        let units = store.get(at..at.checked_add(len.checked_mul(2)?)?)?;
        let units = units.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]]));
        String::from_utf16(&units.collect::<Vec<_>>()).ok()
    };
    let mut found: HashMap<String, [Option<String>; 2]> = HashMap::new();
    for at in 0..store.len().saturating_sub(12) {
        let which = match &store[at..at + 8] {
            b"ptbLustr" => 0,
            b"ptbNustr" => 1,
            _ => continue,
        };
        let value = number(at + 8).and_then(|len| text(at + 12, len as usize));
        // The name ends right here. Its length tells where it begins.
        let name = (1..=255usize).find_map(|len| {
            let start = at.checked_sub(len * 2)?;
            (number(start.checked_sub(4)?)? as usize == len).then(|| text(start, len))?
        });
        if let Some(name) = name {
            found.entry(name).or_default()[which] = value;
        }
    }
    let origin = |(name, [folder, old]): (String, [Option<String>; 2])| {
        let old = old.unwrap_or_else(|| name.clone());
        let folder = root.join(folder?.trim_start_matches('/'));
        (valid_name(&old)).then(|| (name, folder.join(old)))
    };
    found.into_iter().filter_map(origin).collect()
}

pub fn trash_items() -> Vec<Value> {
    let mut list = vec![];
    for bin in Trash::default().bins() {
        let finder = bin.finder();
        for p in bin.entries() {
            let Some(s) = p.to_str() else { continue };
            let Ok(mut item) = crate::items::read(s) else {
                continue;
            };
            let (origin, date) = bin.info(&p, &finder);
            if let Some(dir) = origin.parent().and_then(|dir| dir.to_str()) {
                item["nome"] = json!(name(&origin));
                item["origem"] = json!(origin);
                item["pastaPai"] = json!(dir);
                item["local"] = json!(brief(dir));
            }
            item["apagadoEm"] = json!(date);
            item["oculto"] = json!(false);
            list.push(item)
        }
    }
    list
}
pub fn trash_count() -> usize {
    Trash::default().paths().len()
}
pub fn trash_dirs() -> Vec<PathBuf> {
    let bins = Trash::default().bins().into_iter();
    bins.map(|b| b.base).collect()
}
/// macOS only shows the trash to programs with Full Disk Access.
pub fn trash_denied() -> bool {
    let home = Trash::default().home;
    exists(&home)
        && fs::read_dir(home).is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_finders_notes_tell_where_things_were() {
        let utf16 = |s: &str| -> Vec<u8> { s.encode_utf16().flat_map(u16::to_be_bytes).collect() };
        let text = |s: &str| {
            let mut out = (s.encode_utf16().count() as u32).to_be_bytes().to_vec();
            out.extend(utf16(s));
            out
        };
        let mut store = b"\0\0\0\x01Bud1 some header".to_vec();
        for (name, what, value) in [
            ("a 2.txt", b"ptbL", "Users/me/Desktop/"),
            ("a 2.txt", b"ptbN", "a.txt"),
            ("é", b"ptbL", "Users/me/"),
        ] {
            store.extend(text(name));
            store.extend(what);
            store.extend(b"ustr");
            store.extend(text(value));
        }
        let found = origins(&store, Path::new("/"));
        assert_eq!(found["a 2.txt"], Path::new("/Users/me/Desktop/a.txt"));
        assert_eq!(found["é"], Path::new("/Users/me/é"));
        assert_eq!(found.len(), 2);
        assert!(origins(b"ptbLustr\xff\xff\xff\xff", Path::new("/")).is_empty());
    }
}
