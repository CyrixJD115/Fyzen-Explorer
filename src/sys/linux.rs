pub use super::unix::*;
use super::Mount;
use rustix::fs::{CWD, RenameFlags, renameat_with};
use std::{
    fs::{self, File, Metadata},
    io,
    path::{Path, PathBuf},
};

const NETWORK: &[&str] = &[
    "nfs",
    "nfs4",
    "cifs",
    "smb3",
    "smbfs",
    "sshfs",
    "davfs",
    "fuse.davfs2",
    "fuse.rclone",
    "9p",
    "afs",
    "ceph",
    "glusterfs",
    "fuse.glusterfs",
    "fuse.gvfsd-fuse",
    "ncpfs",
    "fuse.s3fs",
    "fuse.curlftpfs",
    "fuse.smbnetfs",
    "fuse.onedriver",
    "fuse.gcsfuse",
    "lustre",
    "beegfs",
    "fuse.juicefs",
];

/// Rename unless the new name is taken.
pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    Ok(renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE)?)
}
/// Let two names trade places. Nothing is lost if the program ends right here.
pub fn exchange(a: &Path, b: &Path) -> io::Result<()> {
    Ok(renameat_with(CWD, a, CWD, b, RenameFlags::EXCHANGE)?)
}
pub fn hidden(name: &str, _meta: Option<&Metadata>) -> bool {
    name.starts_with('.')
}
pub fn copy_attrs(from: &Path, to: &File) {
    copy_attrs_if(from, to, |key| key.starts_with(b"user."))
}

/// Set the permissions of a file that `known` recognizes. It is pinned first,
/// even with none at all: a second look by name could follow a link that has
/// been put there meanwhile.
pub fn set_mode(path: &Path, mode: u32, known: impl Fn((u64, u64)) -> bool) -> io::Result<()> {
    use rustix::fs::{Mode, OFlags, open};
    use std::os::{fd::AsRawFd, unix::fs::PermissionsExt};
    let flags = OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let file = File::from(open(path, flags, Mode::empty())?);
    let (id, meta) = super::stat(&file)?;
    if meta.is_symlink() || !known(id) {
        return Err(io::Error::other("Target changed"));
    }
    let real = format!("/proc/self/fd/{}", file.as_raw_fd());
    fs::set_permissions(real, fs::Permissions::from_mode(mode))
}

pub fn mounts() -> Vec<Mount> {
    parse(&fs::read_to_string("/proc/mounts").unwrap_or_default())
}
pub fn parse(table: &str) -> Vec<Mount> {
    table
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let (dev, path, fs) = (fields.next()?, fields.next()?, fields.next()?);
            let plain = path
                .replace("\\040", " ")
                .replace("\\011", "\t")
                .replace("\\012", "\n")
                .replace("\\134", "\\");
            let temporary = dev == "tmpfs" && matches!(path, "/tmp" | "/dev/shm");
            Some(Mount {
                path: PathBuf::from(plain),
                remote: NETWORK.contains(&fs) || fs.starts_with("fuse.sshfs"),
                local_disk: temporary || dev.starts_with("/dev/") && !dev.starts_with("/dev/loop"),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mount_table() {
        let m = parse("/dev/a / ext4 rw\nb /net\\040share nfs4 rw\n/dev/loop1 /snap/x squashfs ro\ntmpfs /tmp tmpfs rw\n");
        assert_eq!(m[1].path, Path::new("/net share"));
        assert_eq!(
            m.iter().map(|m| (m.remote, m.local_disk)).collect::<Vec<_>>(),
            [(false, true), (true, false), (false, false), (false, true)]
        );
    }
}
