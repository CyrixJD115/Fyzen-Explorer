pub use super::unix::*;
use super::Mount;
use rustix::fs::{CWD, RenameFlags, renameat_with};
use std::{
    ffi::CStr,
    fs::{File, Metadata},
    io,
    os::macos::fs::MetadataExt as _,
    os::unix::{ffi::OsStrExt, fs::MetadataExt as _},
    path::{Path, PathBuf},
};

/// SMB shares and exFAT drives have neither a safe rename nor a swap.
fn unsupported(e: &rustix::io::Errno) -> bool {
    use rustix::io::Errno;
    [Errno::NOTSUP, Errno::OPNOTSUPP, Errno::NOSYS, Errno::INVAL].contains(e)
}
/// Rename unless the new name is taken. Changing only the case of a name leads
/// to the same file on most Macs, and is not a name that is taken.
pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        Err(rustix::io::Errno::EXIST) if same(from, to) => std::fs::rename(from, to),
        Err(e) if unsupported(&e) => match to.symlink_metadata() {
            Err(gone) if gone.kind() == io::ErrorKind::NotFound => std::fs::rename(from, to),
            Ok(_) if !same(from, to) => Err(io::ErrorKind::AlreadyExists.into()),
            Ok(_) => std::fs::rename(from, to),
            Err(other) => Err(other),
        },
        Err(e) => Err(e.into()),
    }
}
fn same(a: &Path, b: &Path) -> bool {
    let id = |p: &Path| p.symlink_metadata().map(|m| (m.dev(), m.ino(), m.nlink())).ok();
    // A second hard link is another name for the file, not another case.
    a.parent() == b.parent()
        && id(a).is_some_and(|(dev, ino, _)| id(b).is_some_and(|(d, i, _)| (d, i) == (dev, ino)))
        && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}
pub fn exchange(a: &Path, b: &Path) -> io::Result<()> {
    match renameat_with(CWD, a, CWD, b, RenameFlags::EXCHANGE) {
        Err(e) if unsupported(&e) => super::swap_in_steps(a, b),
        other => Ok(other?),
    }
}
/// Finder hides what has a dot in front, and what carries a flag that says so.
pub fn hidden(name: &str, meta: Option<&Metadata>) -> bool {
    const UF_HIDDEN: u32 = 0x8000;
    name.starts_with('.') || meta.is_some_and(|m| m.st_flags() & UF_HIDDEN != 0)
}
/// Tags, the Finder's own information, where a download came from: all of it.
pub fn copy_attrs(from: &Path, to: &File) {
    copy_attrs_if(from, to, |_| true)
}

/// Set the permissions of a file that `known` recognizes, never of what a link
/// leads to.
pub fn set_mode(path: &Path, mode: u32, known: impl Fn((u64, u64)) -> bool) -> io::Result<()> {
    use rustix::fs::{AtFlags, Mode, chmodat};
    use std::os::unix::fs::PermissionsExt;
    let changed = || io::Error::other("Target changed");
    if let Ok(file) = open_link(path) {
        let (id, _) = super::stat(&file)?;
        return if known(id) {
            file.set_permissions(std::fs::Permissions::from_mode(mode))
        } else {
            Err(changed())
        };
    }
    // Its owner may change what nobody may read.
    let meta = path.symlink_metadata()?;
    if meta.is_symlink() || !known((meta.dev(), meta.ino())) {
        return Err(changed());
    }
    Ok(chmodat(CWD, path, Mode::from_raw_mode(mode as _), AtFlags::SYMLINK_NOFOLLOW)?)
}

pub fn mounts() -> Vec<Mount> {
    use nix::libc;
    let mut list: *mut libc::statfs = std::ptr::null_mut();
    // SAFETY: getmntinfo_r_np hands over an array of the length it returns,
    // which is released below. Its strings end with a zero.
    unsafe extern "C" {
        #[cfg_attr(target_arch = "x86_64", link_name = "getmntinfo_r_np$INODE64")]
        fn getmntinfo_r_np(list: *mut *mut libc::statfs, flags: libc::c_int) -> libc::c_int;
    }
    unsafe {
        let count = getmntinfo_r_np(&mut list, libc::MNT_NOWAIT);
        if count <= 0 || list.is_null() {
            return vec![];
        }
        let result = std::slice::from_raw_parts(list, count as usize)
            .iter()
            .map(|m| {
                let path = CStr::from_ptr(m.f_mntonname.as_ptr()).to_bytes();
                let local = m.f_flags & libc::MNT_LOCAL as u32 != 0;
                let read_only = m.f_flags & libc::MNT_RDONLY as u32 != 0;
                Mount {
                    path: PathBuf::from(std::ffi::OsStr::from_bytes(path)),
                    remote: !local,
                    local_disk: local && !read_only,
                }
            })
            .collect();
        libc::free(list.cast());
        result
    }
}
