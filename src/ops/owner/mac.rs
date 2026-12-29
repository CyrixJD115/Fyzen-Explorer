//! By name inside open folders. macOS has no way to hold on to any file
//! without the right to read it.
use super::*;
use rustix::fs::{
    AtFlags, CWD, FileType, Gid, Mode, OFlags, Stat, Uid, chmodat, chownat, open, openat, statat,
};
use std::ffi::OsStr;

/// O_NOFOLLOW_ANY: no part of the path may be a link.
const NO_LINKS: OFlags = OFlags::from_bits_retain(0x2000_0000);

pub struct Pinned {
    folder: File,
    name: std::ffi::OsString,
}
/// Hold on to the folder of a path that may be given away.
pub fn pin(path: &Path) -> io::Result<(File, PathBuf)> {
    let pinned = pinned(path)?;
    Ok((pinned.folder, pinned.name.into()))
}
fn pinned(path: &Path) -> io::Result<Pinned> {
    let (Some(folder), Some(name)) = (folder_of(path), path.file_name()) else {
        return Err(io::ErrorKind::NotFound.into());
    };
    if protected(&folder.join(name)) {
        return Err(err(tr("erro.sistema")));
    }
    let flags = NO_LINKS | OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
    Ok(Pinned {
        folder: open(&folder, flags, Mode::empty())?.into(),
        name: name.to_owned(),
    })
}
fn kind(m: &Stat) -> FileType {
    FileType::from_raw_mode(m.st_mode)
}
fn stamp(m: &Stat) -> Stamp {
    Stamp {
        id: (m.st_dev as u64, m.st_ino),
        len: m.st_size as u64,
        modified: (m.st_mtime, m.st_mtime_nsec),
    }
}
/// The mode comes second, since a new owner clears the bits that lend out the
/// old one's rights.
fn set(dir: &File, name: &OsStr, m: &Stat, to: &Before) -> io::Result<()> {
    let link = AtFlags::SYMLINK_NOFOLLOW;
    if (m.st_uid, m.st_gid) != (to.uid, to.gid) {
        let (uid, gid) = (Uid::from_raw(to.uid), Gid::from_raw(to.gid));
        chownat(dir, name, Some(uid), Some(gid), link)?
    }
    if kind(m) != FileType::Symlink {
        chmodat(dir, name, Mode::from_raw_mode(to.mode as _), link)?
    }
    Ok(())
}
pub fn restore(path: &Path, was: &Stamp, before: &Before) -> io::Result<()> {
    let at = pinned(path)?;
    let m = statat(&at.folder, &at.name, AtFlags::SYMLINK_NOFOLLOW)?;
    if !was.same(&stamp(&m)) {
        return Err(err(tr("erro.desfazerModificado")));
    }
    set(&at.folder, &at.name, &m, before)
}

impl Rule {
    /// `shown` is what the user calls what has this name in the open folder.
    pub fn apply(
        &self,
        w: &mut Worker,
        dir: &File,
        name: &OsStr,
        shown: &Path,
        depth: usize,
    ) -> io::Result<()> {
        w.check()?;
        if !self.quiet {
            w.current(shown)
        }
        let m = statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
        // Another drive may be mounted inside. It was not asked for.
        if m.st_dev as u64 != self.dev {
            return Ok(());
        }
        let folder = kind(&m) == FileType::Directory;
        if folder && self.recursive {
            if depth == DEPTH {
                return Err(err("Too many folders inside each other"));
            }
            let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::DIRECTORY | OFlags::CLOEXEC;
            let inner = File::from(openat(dir, name, flags, Mode::empty())?);
            if !stamp(&m).same(&Stamp::open(&inner)?) {
                return Err(err("Folder changed"));
            }
            for name in sys::unix::names(&inner)? {
                let inside = shown.join(&name);
                if let Err(e) = self.apply(w, &inner, &name, &inside, depth + 1) {
                    w.check()?;
                    if self.quiet {
                        return Err(e);
                    }
                    if e.kind() != io::ErrorKind::NotFound {
                        w.failed(&inside, e)
                    }
                }
            }
        }
        let before = Before {
            uid: m.st_uid,
            gid: m.st_gid,
            mode: u32::from(m.st_mode) & 0o7777,
        };
        let after = Before {
            uid: self.uid,
            gid: self.gid,
            mode: self.mode(before.mode, folder),
        };
        let link = kind(&m) == FileType::Symlink;
        if (before.uid, before.gid) != (after.uid, after.gid) || before.mode != after.mode && !link
        {
            set(dir, name, &m, &after)?;
            if !self.quiet {
                w.changes
                    .push(Change::Owner(shown.into(), stamp(&m), before))
            }
        }
        if !self.quiet {
            w.advance(1, 0)
        }
        Ok(())
    }
    pub fn start(&self, w: &mut Worker, dir: &File, name: &Path, shown: &Path) -> io::Result<()> {
        self.apply(w, dir, name.as_os_str(), shown, 0)
    }
    pub fn tree(&self, w: &mut Worker, tree: &Path) -> io::Result<()> {
        let folder = tree.parent().ok_or(io::ErrorKind::NotFound)?;
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
        let folder = File::from(rustix::fs::openat(CWD, folder, flags, Mode::empty())?);
        let name = tree.file_name().ok_or(io::ErrorKind::NotFound)?;
        self.apply(w, &folder, name, tree, 0)
    }
}
