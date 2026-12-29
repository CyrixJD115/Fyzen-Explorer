//! Through /proc/self/fd, which leads to an open file whatever it is called.
use super::*;
use nix::unistd::{Gid, fchownat};
use rustix::fs::{CWD, Mode, OFlags, ResolveFlags, open, openat2};
use std::os::{
    fd::AsRawFd,
    unix::fs::{PermissionsExt, chown},
};

fn open_path(path: &Path) -> io::Result<File> {
    let flags = OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    Ok(File::from(open(path, flags, Mode::empty())?))
}
/// Hold on to the folder of a path that may be given away. The path is good for
/// as long as the folder is open, even if a link takes its place.
pub fn pin(path: &Path) -> io::Result<(File, PathBuf)> {
    let (Some(folder), Some(name)) = (folder_of(path), path.file_name()) else {
        return Err(io::ErrorKind::NotFound.into());
    };
    if protected(&folder.join(name)) {
        return Err(err(tr("erro.sistema")));
    }
    let folder = File::from(openat2(
        CWD,
        &folder,
        OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS,
    )?);
    let real = proc_path(&folder).join(name);
    Ok((folder, real))
}
fn proc_path(file: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()))
}
/// Change what is open, whatever its path means by now. The mode comes second,
/// since a new owner clears the bits that lend out the old one's rights.
fn set(file: &File, m: &Metadata, uid: u32, gid: u32, mode: Option<u32>) -> io::Result<()> {
    if (m.uid(), m.gid()) != (uid, gid) {
        if m.is_symlink() {
            fchownat(
                file,
                "",
                Some(Uid::from_raw(uid)),
                Some(Gid::from_raw(gid)),
                nix::fcntl::AtFlags::AT_EMPTY_PATH | nix::fcntl::AtFlags::AT_SYMLINK_NOFOLLOW,
            )?
        } else {
            chown(proc_path(file), Some(uid), Some(gid))?
        }
    }
    match mode.filter(|_| !m.is_symlink()) {
        Some(mode) => fs::set_permissions(proc_path(file), fs::Permissions::from_mode(mode)),
        None => Ok(()),
    }
}
pub fn restore(path: &Path, stamp: &Stamp, before: &Before) -> io::Result<()> {
    let file = open_path(path)?;
    let m = file.metadata()?;
    if !stamp.same(&Stamp::open(&file)?) {
        return Err(err(tr("erro.desfazerModificado")));
    }
    set(&file, &m, before.uid, before.gid, Some(before.mode))
}

impl Rule {
    /// `real` leads through open folders, `shown` is what the user calls it.
    pub fn apply(&self, w: &mut Worker, real: &Path, shown: &Path, depth: usize) -> io::Result<()> {
        w.check()?;
        if !self.quiet {
            w.current(shown)
        }
        let file = open_path(real)?;
        let m = file.metadata()?;
        // Another drive may be mounted inside. It was not asked for.
        if m.dev() != self.dev {
            return Ok(());
        }
        if m.is_dir() && self.recursive {
            if depth == DEPTH {
                return Err(err("Too many folders inside each other"));
            }
            let dir = sys::open_dir(real)?;
            if !Stamp::open(&file)?.same(&Stamp::open(&dir)?) {
                return Err(err("Folder changed"));
            }
            let here = proc_path(&dir);
            for entry in fs::read_dir(&here)?.collect::<io::Result<Vec<_>>>()? {
                let name = entry.file_name();
                let inside = shown.join(&name);
                if let Err(e) = self.apply(w, &here.join(&name), &inside, depth + 1) {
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
        let old = m.mode() & 0o7777;
        let mode = self.mode(old, m.is_dir());
        if (m.uid(), m.gid()) != (self.uid, self.gid) || (mode != old && !m.is_symlink()) {
            set(&file, &m, self.uid, self.gid, Some(mode))?;
            if !self.quiet {
                let before = Before {
                    uid: m.uid(),
                    gid: m.gid(),
                    mode: old,
                };
                let stamp = Stamp::with((m.dev(), m.ino()), &m);
                w.changes.push(Change::Owner(shown.into(), stamp, before))
            }
        }
        if !self.quiet {
            w.advance(1, 0)
        }
        Ok(())
    }
    pub fn start(&self, w: &mut Worker, _folder: &File, real: &Path, shown: &Path) -> io::Result<()> {
        self.apply(w, real, shown, 0)
    }
    pub fn tree(&self, w: &mut Worker, tree: &Path) -> io::Result<()> {
        self.apply(w, tree, tree, 0)
    }
}
