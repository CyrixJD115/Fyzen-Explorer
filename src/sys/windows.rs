use super::Mount;
use std::{
    ffi::OsString,
    fs::{File, Metadata, OpenOptions},
    io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{FileExt, MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::Command,
};
use windows::{
    Win32::{
        Foundation::{HANDLE, HLOCAL, LocalFree},
        Security::{
            AdjustTokenPrivileges,
            Authorization::{ConvertSidToStringSidW, GetNamedSecurityInfoW, SE_FILE_OBJECT},
            GetTokenInformation, LookupAccountSidW, LookupPrivilegeValueW,
            OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SE_BACKUP_NAME,
            SE_PRIVILEGE_ENABLED, SE_RESTORE_NAME, SE_TAKE_OWNERSHIP_NAME, SID_NAME_USE,
            TOKEN_ADJUST_PRIVILEGES, TOKEN_ELEVATION, TOKEN_PRIVILEGES, TOKEN_QUERY, TOKEN_USER,
            TokenElevation, TokenUser,
        },
        Storage::FileSystem::*,
        System::{
            IO::DeviceIoControl,
            Ioctl::FSCTL_SET_REPARSE_POINT,
            Threading::{GetCurrentProcess, OpenProcessToken},
            WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOTE},
        },
    },
    core::{PCWSTR, PWSTR},
};

const HIDDEN: u32 = FILE_ATTRIBUTE_HIDDEN.0;

/// A path for a function of Windows: with a zero at the end, and in the form
/// that may be longer than 260 characters.
pub fn wide(path: &Path) -> Vec<u16> {
    let full = std::path::absolute(path).unwrap_or_else(|_| path.into());
    let mut text: Vec<u16> = full.as_os_str().encode_wide().map(|c| if c == u16::from(b'/') { u16::from(b'\\') } else { c }).collect();
    let starts = |t: &[u16], with: &str| with.encode_utf16().zip(t).filter(|(a, b)| a == *b).count() == with.len();
    if text.len() > 240 && !starts(&text, r"\\?\") {
        let (prefix, skip) = if starts(&text, r"\\") { (r"\\?\UNC\", 2) } else { (r"\\?\", 0) };
        text = prefix.encode_utf16().chain(text.into_iter().skip(skip)).collect();
    }
    text.push(0);
    text
}
pub fn wide_text(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
pub fn narrow(text: &[u16]) -> String {
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}
/// The error of Windows, with the kind that the rest of the program checks.
pub fn failed(e: windows::core::Error) -> io::Error {
    let code = e.code().0 as u32;
    if code >> 16 == 0x8007 { io::Error::from_raw_os_error((code & 0xFFFF) as i32) } else { io::Error::other(e) }
}
pub fn handle(file: &File) -> HANDLE {
    HANDLE(file.as_raw_handle())
}

fn open_as(path: &Path, access: u32, follow: bool) -> io::Result<File> {
    let mut flags = FILE_FLAG_BACKUP_SEMANTICS.0;
    if !follow {
        flags |= FILE_FLAG_OPEN_REPARSE_POINT.0;
    }
    OpenOptions::new().access_mode(access).custom_flags(flags).open(path)
}
fn number(file: &File) -> io::Result<(u64, u64)> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open for as long as the file is.
    unsafe { GetFileInformationByHandle(handle(file), &mut info) }.map_err(failed)?;
    Ok((
        u64::from(info.dwVolumeSerialNumber),
        u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow),
    ))
}
pub fn id_of(path: &Path, meta: &Metadata) -> (u64, u64) {
    open_as(path, FILE_READ_ATTRIBUTES.0, !meta.is_symlink())
        .and_then(|f| number(&f))
        .unwrap_or_default()
}
pub fn id_of_file(file: &File, _meta: &Metadata) -> io::Result<(u64, u64)> {
    number(file)
}
pub fn same_drive(from: &Path, to: &Path) -> bool {
    let drive = |p: &Path, follow| open_as(p, FILE_READ_ATTRIBUTES.0, follow).and_then(|f| number(&f)).map(|n| n.0);
    matches!((drive(from, false), drive(to, true)), (Ok(a), Ok(b)) if a == b)
}
/// Windows has no such bits. These say as much as its read-only mark does.
pub fn mode(meta: &Metadata) -> u32 {
    let write = if meta.permissions().readonly() && !meta.is_dir() { 0 } else { 0o222 };
    write | if meta.is_dir() { 0o555 } else { 0o444 }
}
/// The marks of a file, in the way PowerShell shows them.
pub fn rights(meta: &Metadata) -> String {
    let a = meta.file_attributes();
    [
        (FILE_ATTRIBUTE_DIRECTORY, 'd'),
        (FILE_ATTRIBUTE_ARCHIVE, 'a'),
        (FILE_ATTRIBUTE_READONLY, 'r'),
        (FILE_ATTRIBUTE_HIDDEN, 'h'),
        (FILE_ATTRIBUTE_SYSTEM, 's'),
        (FILE_ATTRIBUTE_REPARSE_POINT, 'l'),
    ]
    .map(|(bit, letter)| if a & bit.0 != 0 { letter } else { '-' })
    .iter()
    .collect()
}
pub fn executable(path: &Path, meta: &Metadata) -> bool {
    let known = ["exe", "com", "bat", "cmd", "msi", "ps1"];
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    meta.is_file() && known.iter().any(|k| k.eq_ignore_ascii_case(ext))
}
pub fn readable(path: &Path, folder: bool) -> bool {
    if folder { std::fs::read_dir(path).is_ok() } else { File::open(path).is_ok() }
}
pub fn writable(_path: &Path, meta: &Metadata) -> bool {
    meta.is_dir() || !meta.permissions().readonly()
}
pub fn hidden(name: &str, meta: Option<&Metadata>) -> bool {
    name.starts_with('.') || meta.is_some_and(|m| m.file_attributes() & HIDDEN != 0)
}

/// The account a file belongs to, and the computer or domain that has it.
pub fn owner(path: &Path, _meta: &Metadata) -> (String, String) {
    let name = wide(path);
    let (mut sid, mut descriptor) = (PSID::default(), PSECURITY_DESCRIPTOR::default());
    // SAFETY: the SID points into the descriptor, which is released after it.
    unsafe {
        let known = GetNamedSecurityInfoW(
            PCWSTR(name.as_ptr()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut sid),
            None,
            None,
            None,
            &mut descriptor,
        );
        let result = if known.is_ok() { account(sid) } else { None };
        LocalFree(Some(HLOCAL(descriptor.0)));
        result.unwrap_or_else(|| ("?".into(), String::new()))
    }
}
/// # Safety
/// `sid` has to point to a valid SID.
pub unsafe fn account(sid: PSID) -> Option<(String, String)> {
    let (mut name, mut domain) = ([0u16; 256], [0u16; 256]);
    let (mut a, mut b) = (name.len() as u32, domain.len() as u32);
    let mut kind = SID_NAME_USE::default();
    // SAFETY: both lengths are those of the arrays.
    unsafe {
        LookupAccountSidW(None, sid, Some(PWSTR(name.as_mut_ptr())), &mut a, Some(PWSTR(domain.as_mut_ptr())), &mut b, &mut kind)
    }
    .ok()?;
    Some((narrow(&name), narrow(&domain)))
}

pub fn free_space(path: &Path) -> Option<(u64, u64)> {
    let name = wide(path);
    let (mut free, mut total) = (0, 0);
    // SAFETY: the name ends with a zero.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(name.as_ptr()), Some(&mut free), Some(&mut total), None) }.ok()?;
    Some((total, free))
}

pub fn open_plain(path: &Path) -> io::Result<File> {
    File::open(path)
}
pub fn open_link(path: &Path) -> io::Result<File> {
    OpenOptions::new().read(true).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0).open(path)
}
/// Hold on to a folder: as long as it is open, nobody can move or replace it.
pub fn open_dir(path: &Path) -> io::Result<File> {
    let open = |access: u32| {
        OpenOptions::new()
            .access_mode(access)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
            .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
            .open(path)
    };
    open(FILE_READ_ATTRIBUTES.0 | FILE_WRITE_ATTRIBUTES.0).or_else(|_| open(FILE_READ_ATTRIBUTES.0))
}
pub fn set_attributes(path: &Path, marks: u32) -> io::Result<()> {
    let name = wide(path);
    // SAFETY: the name ends with a zero.
    unsafe { SetFileAttributesW(PCWSTR(name.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(marks)) }
        .map_err(failed)
}

fn token() -> io::Result<OwnedHandle> {
    let mut token = HANDLE::default();
    let access = TOKEN_QUERY | TOKEN_ADJUST_PRIVILEGES;
    // SAFETY: the token is closed by its owner.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), access, &mut token).map_err(failed)?;
        Ok(OwnedHandle::from_raw_handle(token.0))
    }
}
/// The account this program runs as, as "S-1-5-21-…".
pub fn own_sid() -> io::Result<String> {
    let token = token()?;
    let mut data = [0u64; 32];
    let mut len = 0;
    // SAFETY: the buffer is aligned for the structure at its start, and the SID
    // that one points to is inside the buffer too.
    unsafe {
        GetTokenInformation(HANDLE(token.as_raw_handle()), TokenUser, Some(data.as_mut_ptr().cast()), size_of_val(&data) as u32, &mut len)
            .map_err(failed)?;
        sid_text((*data.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}
/// # Safety
/// `sid` has to point to a valid SID.
pub unsafe fn sid_text(sid: PSID) -> io::Result<String> {
    let mut text = PWSTR::null();
    // SAFETY: the text is released after it is copied.
    unsafe {
        ConvertSidToStringSidW(sid, &mut text).map_err(failed)?;
        let result = text.to_string().map_err(io::Error::other);
        LocalFree(Some(HLOCAL(text.0.cast())));
        result
    }
}
pub fn is_elevated() -> bool {
    let (mut state, mut len) = (TOKEN_ELEVATION::default(), 0);
    let size = size_of::<TOKEN_ELEVATION>() as u32;
    // SAFETY: the size is that of the structure.
    token().is_ok_and(|token| unsafe {
        GetTokenInformation(HANDLE(token.as_raw_handle()), TokenElevation, Some((&raw mut state).cast()), size, &mut len).is_ok()
    }) && state.TokenIsElevated != 0
}
/// Switch on what an administrator may do but has to ask for: look into every
/// folder, and give files a new owner.
pub fn use_privileges() {
    let Ok(token) = token() else { return };
    for name in [SE_BACKUP_NAME, SE_RESTORE_NAME, SE_TAKE_OWNERSHIP_NAME] {
        let mut wanted = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
        wanted.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        // SAFETY: one privilege is announced, and one is there.
        unsafe {
            if LookupPrivilegeValueW(None, name, &mut wanted.Privileges[0].Luid).is_ok() {
                let _ = AdjustTokenPrivileges(HANDLE(token.as_raw_handle()), false, Some(&wanted), 0, None, None);
            }
        }
    }
}
pub fn read_at(file: &File, buf: &mut [u8], at: u64) -> io::Result<usize> {
    file.seek_read(buf, at)
}

/// Rename unless the new name is taken, and only on the same drive.
pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (wide(from), wide(to));
    // SAFETY: both names end with a zero.
    super::patiently(|| unsafe { MoveFileExW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr()), MOVE_FILE_FLAGS(0)) }.map_err(failed))
}
pub fn exchange(a: &Path, b: &Path) -> io::Result<()> {
    super::swap_in_steps(a, b)
}

/// Links are for administrators and for Developer Mode. A junction to a folder
/// is open to everyone and does the same on one computer.
pub fn symlink(target: &Path, link: &Path) -> io::Result<()> {
    let whole = link.parent().unwrap_or(link).join(target);
    let folder = whole.is_dir();
    let target = PathBuf::from(target.to_string_lossy().replace('/', "\\"));
    let made = if folder {
        std::os::windows::fs::symlink_dir(&target, link)
    } else {
        std::os::windows::fs::symlink_file(&target, link)
    };
    const NOT_HELD: i32 = 1314;
    match made {
        Err(e) if e.raw_os_error() == Some(NOT_HELD) && folder => junction(&whole, link),
        Err(e) if e.raw_os_error() == Some(NOT_HELD) => {
            Err(io::Error::new(io::ErrorKind::PermissionDenied, crate::tr("erro.link")))
        }
        other => other,
    }
}
fn junction(target: &Path, link: &Path) -> io::Result<()> {
    std::fs::create_dir(link)?;
    let made = (|| {
        let shown: Vec<u16> = std::path::absolute(target)?.as_os_str().encode_wide().map(|c| if c == 47 { 92 } else { c }).collect();
        let real: Vec<u16> = r"\??\".encode_utf16().chain(shown.iter().copied()).collect();
        let (real_len, shown_len) = (real.len() as u16 * 2, shown.len() as u16 * 2);
        // The header, four lengths and offsets, then both names.
        let mut data: Vec<u16> = vec![
            0x0003,
            0xA000,
            8 + real_len + 2 + shown_len + 2,
            0,
            0,
            real_len,
            real_len + 2,
            shown_len,
        ];
        data.extend(real);
        data.push(0);
        data.extend(shown);
        data.push(0);
        let dir = open_as(link, FILE_GENERIC_WRITE.0, false)?;
        let mut returned = 0;
        // SAFETY: the buffer outlives the call, and its length is in bytes.
        unsafe {
            DeviceIoControl(handle(&dir), FSCTL_SET_REPARSE_POINT, Some(data.as_ptr().cast()), data.len() as u32 * 2, None, 0, Some(&mut returned), None)
        }
        .map_err(failed)
    })();
    if made.is_err() {
        let _ = std::fs::remove_dir(link);
    }
    made
}

pub fn detach(cmd: &mut Command) -> &mut Command {
    const NEW_GROUP: u32 = 0x200;
    const NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(NEW_GROUP | NO_WINDOW)
}

// Tags, stars and notes are kept in named streams beside the contents. NTFS
// carries them along when the file is renamed, moved or copied.
fn stream(path: &Path, key: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(":{key}"));
    name.into()
}
fn streams(path: &Path) -> Vec<String> {
    let name = wide(path);
    let mut data = WIN32_FIND_STREAM_DATA::default();
    let mut result = vec![];
    // SAFETY: `data` is what the only information level fills in.
    unsafe {
        let Ok(find) = FindFirstStreamW(PCWSTR(name.as_ptr()), FindStreamInfoStandard, (&raw mut data).cast(), None) else {
            return result;
        };
        loop {
            // ":name:$DATA". The contents themselves have no name.
            let text = narrow(&data.cStreamName);
            if let Some(name) = text.strip_prefix(':').and_then(|t| t.split(':').next()).filter(|n| !n.is_empty()) {
                result.push(name.to_owned());
            }
            if FindNextStreamW(find, (&raw mut data).cast()).is_err() {
                break;
            }
        }
        let _ = FindClose(find);
    }
    result
}
pub fn attr(path: &Path, key: &str) -> io::Result<Option<Vec<u8>>> {
    match std::fs::read(stream(path, key)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        other => other.map(Some),
    }
}
pub fn attrs<const N: usize>(path: &Path, keys: [&str; N]) -> [Vec<u8>; N] {
    let there = streams(path);
    keys.map(|key| {
        let known = there.iter().any(|s| s.eq_ignore_ascii_case(key));
        known.then(|| attr(path, key).ok().flatten()).flatten().unwrap_or_default()
    })
}
pub fn set_attr(path: &Path, key: &str, value: Option<&[u8]>) -> io::Result<()> {
    // Writing a stream counts as a change of the file, which it is not.
    let time = path.metadata()?.modified();
    let done = match value {
        Some(value) => std::fs::write(stream(path, key), value),
        None => match std::fs::remove_file(stream(path, key)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        },
    };
    if let (Ok(time), Ok(file)) = (time, open_dir(path)) {
        let _ = file.set_modified(time);
    }
    done
}
pub fn copy_attrs(from: &Path, to: &File) {
    let mut name = vec![0u16; 1024];
    // SAFETY: the buffer's length is passed along with it.
    let len = unsafe { GetFinalPathNameByHandleW(handle(to), &mut name, GETFINALPATHNAMEBYHANDLE_FLAGS(0)) } as usize;
    if len == 0 || len > name.len() {
        return;
    }
    let to = PathBuf::from(OsString::from_wide(&name[..len]));
    for key in streams(from) {
        if let Ok(Some(value)) = attr(from, &key) {
            let _ = std::fs::write(stream(&to, &key), value);
        }
    }
}

pub fn drives() -> Vec<(PathBuf, u32)> {
    // SAFETY: neither call keeps what it is given.
    let bits = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| bits & (1 << i) != 0)
        .map(|i| {
            let root = format!("{}:/", char::from(b'A' + i));
            let name = wide_text(&root.replace('/', "\\"));
            (PathBuf::from(root), unsafe { GetDriveTypeW(PCWSTR(name.as_ptr())) })
        })
        .collect()
}
/// Windows knows only one of the permissions: whether a file may be changed.
pub fn set_mode(path: &Path, mode: u32, known: impl Fn((u64, u64)) -> bool) -> io::Result<()> {
    let file = open_as(path, FILE_READ_ATTRIBUTES.0 | FILE_WRITE_ATTRIBUTES.0, false)?;
    let (id, meta) = super::stat(&file)?;
    if meta.is_symlink() || !known(id) {
        return Err(io::Error::other("Target changed"));
    }
    let mut now = meta.permissions();
    now.set_readonly(mode & 0o222 == 0);
    file.set_permissions(now)
}

pub fn mounts() -> Vec<Mount> {
    drives()
        .into_iter()
        .map(|(path, kind)| Mount { path, remote: kind == DRIVE_REMOTE, local_disk: kind == DRIVE_FIXED })
        .collect()
}
/// The label and the file system of a drive.
pub fn volume(root: &Path) -> Option<(String, String)> {
    let name = wide_text(&root.to_string_lossy().replace('/', "\\"));
    let (mut label, mut system) = ([0u16; 256], [0u16; 64]);
    // SAFETY: the arrays carry their own lengths.
    unsafe { GetVolumeInformationW(PCWSTR(name.as_ptr()), Some(&mut label), None, None, None, Some(&mut system)) }.ok()?;
    Some((narrow(&label), narrow(&system)))
}
/// Ask for a drive or a pipe by its own name rather than as a path.
pub fn open_device(name: &str, access: u32) -> io::Result<File> {
    let name = wide_text(name);
    // SAFETY: the new handle has no other owner than this file.
    unsafe {
        let handle = CreateFileW(PCWSTR(name.as_ptr()), access, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None)
            .map_err(failed)?;
        Ok(File::from_raw_handle(handle.0))
    }
}
