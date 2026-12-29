//! What Linux and macOS have in common.
use std::{
    ffi::OsString,
    fs::{File, Metadata},
    io,
    os::unix::{
        fs::{FileExt, MetadataExt, OpenOptionsExt},
    },
    path::Path,
};

use nix::unistd::{Gid, Group, Uid, User};
use rustix::fs::{Access, Dir, OFlags, access, statvfs};

/// What makes two paths the same file: its drive and its number there.
pub fn id_of(_path: &Path, meta: &Metadata) -> (u64, u64) {
    (meta.dev(), meta.ino())
}
pub fn id_of_file(_file: &File, meta: &Metadata) -> io::Result<(u64, u64)> {
    Ok((meta.dev(), meta.ino()))
}
pub fn same_drive(from: &Path, to: &Path) -> bool {
    let from = from.symlink_metadata().map(|m| m.dev());
    let to = to.metadata().map(|m| m.dev());
    matches!((from, to), (Ok(a), Ok(b)) if a == b)
}
pub fn mode(meta: &Metadata) -> u32 {
    meta.mode()
}
pub fn executable(_path: &Path, meta: &Metadata) -> bool {
    meta.is_file() && meta.mode() & 0o111 != 0
}
pub fn readable(path: &Path, folder: bool) -> bool {
    let wanted = if folder { Access::READ_OK | Access::EXEC_OK } else { Access::READ_OK };
    access(path, wanted).is_ok()
}
pub fn writable(path: &Path, _meta: &Metadata) -> bool {
    access(path, Access::WRITE_OK).is_ok()
}
pub fn owner(_path: &Path, meta: &Metadata) -> (String, String) {
    let user = User::from_uid(Uid::from_raw(meta.uid())).ok().flatten();
    let group = Group::from_gid(Gid::from_raw(meta.gid())).ok().flatten();
    (
        user.map_or_else(|| meta.uid().to_string(), |u| u.name),
        group.map_or_else(|| meta.gid().to_string(), |g| g.name),
    )
}

/// Total and available bytes of the drive a path is on.
pub fn free_space(path: &Path) -> Option<(u64, u64)> {
    let s = statvfs(path).ok()?;
    Some((s.f_blocks.saturating_mul(s.f_frsize), s.f_bavail.saturating_mul(s.f_frsize)))
}

/// Open for reading, without waiting for the other end of a pipe.
pub fn open_plain(path: &Path) -> io::Result<File> {
    let flags = OFlags::NONBLOCK | OFlags::NOCTTY;
    File::options().read(true).custom_flags(flags.bits() as i32).open(path)
}
/// The same, but a link is refused instead of followed.
pub fn open_link(path: &Path) -> io::Result<File> {
    let flags = OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::NOFOLLOW;
    File::options().read(true).custom_flags(flags.bits() as i32).open(path)
}
pub fn open_dir(path: &Path) -> io::Result<File> {
    let flags = OFlags::NOFOLLOW | OFlags::DIRECTORY;
    File::options().read(true).custom_flags(flags.bits() as i32).open(path)
}
pub fn read_at(file: &File, buf: &mut [u8], at: u64) -> io::Result<usize> {
    file.read_at(buf, at)
}
/// The names in an open folder, whatever its path means by now.
pub fn names(dir: &File) -> io::Result<Vec<OsString>> {
    use std::os::unix::ffi::OsStrExt;
    let mut names = vec![];
    for entry in Dir::read_from(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_bytes();
        if name != b"." && name != b".." {
            names.push(std::ffi::OsStr::from_bytes(name).to_owned());
        }
    }
    Ok(names)
}

pub fn symlink(target: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(target_os = "linux")]
/// Start something that outlives this window.
pub fn detach(cmd: &mut std::process::Command) -> &mut std::process::Command {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0)
}

pub fn attr(path: &Path, key: &str) -> io::Result<Option<Vec<u8>>> {
    xattr::get(path, key)
}
/// Several of them at once, following links.
pub fn attrs<const N: usize>(path: &Path, keys: [&str; N]) -> [Vec<u8>; N] {
    keys.map(|key| xattr::get_deref(path, key).ok().flatten().unwrap_or_default())
}
pub fn set_attr(path: &Path, key: &str, value: Option<&[u8]>) -> io::Result<()> {
    if let Some(value) = value {
        return xattr::set(path, key, value);
    }
    match xattr::remove(path, key) {
        // It was not there, or this drive has none at all.
        Err(e) if matches!(e.raw_os_error(), Some(nix::libc::ENODATA | nix::libc::EOPNOTSUPP)) => Ok(()),
        #[cfg(target_os = "macos")]
        Err(e) if e.raw_os_error() == Some(nix::libc::ENOATTR) => Ok(()),
        other => other,
    }
}
/// Copy what a system keeps beside the contents of a file: `keep` says which.
pub fn copy_attrs_if(from: &Path, to: &File, keep: impl Fn(&[u8]) -> bool) {
    use xattr::FileExt;
    for key in xattr::list(from).into_iter().flatten() {
        if keep(key.as_encoded_bytes())
            && let Ok(Some(value)) = xattr::get(from, &key)
        {
            let _ = to.set_xattr(&key, &value);
        }
    }
}
/// What the owner, the group and everyone may do, as ls shows it.
pub fn rights(meta: &Metadata) -> String {
    crate::items::permissions(meta.mode())
}
/// The groups the user belongs to, by number.
pub fn groups() -> Vec<u32> {
    use nix::libc;
    let mut ids = vec![0; 1024];
    // SAFETY: no more than the length of the list is written.
    let count = unsafe { libc::getgroups(ids.len() as i32, ids.as_mut_ptr()) };
    ids.truncate(count.max(0) as usize);
    ids.push(nix::unistd::getgid().as_raw());
    ids
}
