//! Give files to the person at the window. On Windows that is an entry with the
//! account, and a list of who may do what. Every folder stays open while it is
//! gone through, so that nobody can put a link in its place.
use super::*;
use std::{
    collections::HashMap,
    os::windows::fs::OpenOptionsExt,
};
use sys::windows::{account, failed, handle, sid_text, wide_text};
use windows::{
    Win32::{
        Foundation::{GENERIC_ALL, HLOCAL, LocalFree},
        Security::{
            ACL,
            Authorization::{
                ConvertSecurityDescriptorToStringSecurityDescriptorW,
                ConvertStringSecurityDescriptorToSecurityDescriptorW, ConvertStringSidToSidW,
                EXPLICIT_ACCESS_W, GRANT_ACCESS, GetSecurityInfo, NO_MULTIPLE_TRUSTEE,
                SDDL_REVISION_1, SE_FILE_OBJECT, SetEntriesInAclW, SetSecurityInfo, TRUSTEE_IS_SID,
                TRUSTEE_IS_USER, TRUSTEE_W,
            },
            CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl,
            GetSecurityDescriptorOwner, NO_INHERITANCE, OBJECT_INHERIT_ACE,
            OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
        },
        Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ, FILE_SHARE_WRITE, READ_CONTROL, WRITE_DAC, WRITE_OWNER,
        },
    },
    core::{BOOL, PCWSTR, PWSTR},
};
use worker::Worker;

const DEPTH: usize = 400;

/// Owner and rights as they were, in the notation of Windows.
#[derive(Clone, Debug)]
pub struct Before(String);

/// What LocalFree has to release.
struct Local(*mut core::ffi::c_void);
impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: only what Windows allocated for the caller is put in here.
        unsafe { LocalFree(Some(HLOCAL(self.0))) };
    }
}

fn folder(var: &str, fallback: &str) -> PathBuf {
    PathBuf::from(sys::slashes(&std::env::var(var).unwrap_or_else(|_| fallback.into())))
}
/// Whether a path has to keep its owner: the system's, or another account's.
pub(super) fn protected(path: &Path) -> bool {
    let real = path.parent().and_then(|p| Some(sys::real(p).ok()?.join(path.file_name()?)));
    let real = real.unwrap_or_else(|| path.into());
    let real = sys::slashes(&real.to_string_lossy()).to_lowercase();
    let real = Path::new(&real);
    // A whole drive, and what the system keeps at its top.
    let parts = real.components().count();
    if parts < 3 {
        return true;
    }
    let top = real.iter().nth(2).unwrap_or_default().to_string_lossy();
    if matches!(&*top, "$recycle.bin" | "system volume information" | "recovery" | "boot")
        || parts == 3 && matches!(&*top, "pagefile.sys" | "swapfile.sys" | "hiberfil.sys" | "bootmgr")
    {
        return true;
    }
    let lower = |p: PathBuf| PathBuf::from(p.to_string_lossy().to_lowercase());
    let system = [
        folder("SystemRoot", "C:/Windows"),
        folder("ProgramFiles", "C:/Program Files"),
        folder("ProgramW6432", "C:/Program Files"),
        folder("ProgramFiles(x86)", "C:/Program Files (x86)"),
        folder("ProgramData", "C:/ProgramData"),
    ];
    if system.into_iter().map(lower).any(|p| real.starts_with(&p)) {
        return true;
    }
    let home = lower(PathBuf::from(sys::slashes(&sys::home().to_string_lossy())));
    let Some(users) = home.parent().filter(|p| p.components().count() == 3) else {
        return false;
    };
    // "Public" is for everyone.
    real == users
        || real.starts_with(users) && !real.starts_with(&home) && !real.starts_with(users.join("public"))
}

fn open_as(path: &Path, access: u32) -> io::Result<File> {
    File::options()
        .access_mode(access)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
        .open(path)
}
const BOTH: windows::Win32::Security::OBJECT_SECURITY_INFORMATION =
    windows::Win32::Security::OBJECT_SECURITY_INFORMATION(
        OWNER_SECURITY_INFORMATION.0 | DACL_SECURITY_INFORMATION.0,
    );
fn before(file: &File) -> io::Result<Before> {
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    let mut text = PWSTR::null();
    // SAFETY: both results are released once they are copied.
    unsafe {
        GetSecurityInfo(handle(file), SE_FILE_OBJECT, BOTH, None, None, None, None, Some(&mut descriptor))
            .ok()
            .map_err(failed)?;
        let _descriptor = Local(descriptor.0);
        ConvertSecurityDescriptorToStringSecurityDescriptorW(descriptor, SDDL_REVISION_1, BOTH, &mut text, None)
            .map_err(failed)?;
        let _text = Local(text.0.cast());
        Ok(Before(text.to_string().map_err(err)?))
    }
}
struct Account(Local);
impl Account {
    fn new(sid: &str) -> io::Result<Self> {
        let text = wide_text(sid);
        let mut result = PSID::default();
        // SAFETY: the text ends with a zero.
        unsafe { ConvertStringSidToSidW(PCWSTR(text.as_ptr()), &mut result) }.map_err(failed)?;
        Ok(Self(Local(result.0)))
    }
    fn sid(&self) -> PSID {
        PSID(self.0.0)
    }
}
fn set_owner(file: &File, sid: PSID) -> io::Result<()> {
    // SAFETY: the SID is valid for as long as its owner is borrowed.
    unsafe { SetSecurityInfo(handle(file), SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION, Some(sid), None, None, None) }
        .ok()
        .map_err(failed)
}
/// Add an entry that allows this account everything.
fn allow(file: &File, sid: PSID, is_folder: bool) -> io::Result<()> {
    let mut old: *mut ACL = std::ptr::null_mut();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    let entry = EXPLICIT_ACCESS_W {
        grfAccessPermissions: GENERIC_ALL.0,
        grfAccessMode: GRANT_ACCESS,
        grfInheritance: if is_folder { CONTAINER_INHERIT_ACE | OBJECT_INHERIT_ACE } else { NO_INHERITANCE },
        Trustee: TRUSTEE_W {
            pMultipleTrustee: std::ptr::null_mut(),
            MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_USER,
            ptstrName: PWSTR(sid.0.cast()),
        },
    };
    let mut new: *mut ACL = std::ptr::null_mut();
    // SAFETY: the old list is part of the descriptor, which outlives its use.
    unsafe {
        GetSecurityInfo(handle(file), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, None, None, Some(&mut old), None, Some(&mut descriptor))
            .ok()
            .map_err(failed)?;
        let _descriptor = Local(descriptor.0);
        SetEntriesInAclW(Some(&[entry]), Some(old), &mut new).ok().map_err(failed)?;
        let _new = Local(new.cast());
        SetSecurityInfo(handle(file), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, None, None, Some(new), None)
            .ok()
            .map_err(failed)
    }
}
pub(super) fn restore(path: &Path, stamp: &Stamp, before: &Before) -> io::Result<()> {
    let file = open_as(path, (FILE_READ_ATTRIBUTES | READ_CONTROL | WRITE_OWNER | WRITE_DAC).0)?;
    if !stamp.same(&Stamp::open(&file)?) {
        return Err(err(tr("erro.desfazerModificado")));
    }
    let text = wide_text(&before.0);
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    let (mut owner, mut list) = (PSID::default(), std::ptr::null_mut());
    let (mut there, mut default) = (BOOL(0), BOOL(0));
    // SAFETY: owner and list are parts of the descriptor, which outlives them.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(PCWSTR(text.as_ptr()), SDDL_REVISION_1, &mut descriptor, None)
            .map_err(failed)?;
        let _descriptor = Local(descriptor.0);
        GetSecurityDescriptorOwner(descriptor, &mut owner, &mut default).map_err(failed)?;
        GetSecurityDescriptorDacl(descriptor, &mut there, &mut list, &mut default).map_err(failed)?;
        // The rights first: afterwards they may no longer be ours to change.
        SetSecurityInfo(handle(&file), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, None, None, Some(list), None)
            .ok()
            .map_err(failed)?;
        set_owner(&file, owner)
    }
}

struct Rule {
    to: String,
    account: Account,
    recursive: bool,
    /// Also let the new owner read, write and enter.
    open: bool,
}
impl Rule {
    fn apply(&self, w: &mut Worker, path: &Path, depth: usize) -> io::Result<()> {
        w.check()?;
        w.current(path);
        // Read what was there first. Its owner may have kept that to himself,
        // and then only the right to take it over is left.
        let was = open_as(path, (FILE_READ_ATTRIBUTES | READ_CONTROL).0).and_then(|f| before(&f)).ok();
        let file = open_as(path, (FILE_READ_ATTRIBUTES | WRITE_OWNER).0)?;
        let (id, meta) = sys::stat(&file)?;
        let mine = was.as_ref().is_some_and(|b| b.0.starts_with(&format!("O:{}", self.to)))
            || owner_of(path).as_deref() == Some(&self.to);
        let link = meta.is_symlink();
        let mut changed = false;
        if !mine {
            set_owner(&file, self.account.sid())?;
            changed = true;
        }
        drop(file);
        if self.open && !link {
            let file = open_as(path, (FILE_READ_ATTRIBUTES | READ_CONTROL | WRITE_DAC).0)?;
            if sys::stat(&file)?.0 != id {
                return Err(err("Target changed"));
            }
            allow(&file, self.account.sid(), meta.is_dir())?;
            changed = true;
        }
        if let (true, Some(was)) = (changed, was) {
            let stamp = Stamp::with(id, &meta);
            w.changes.push(Change::Owner(path.into(), stamp, was));
        }
        if meta.is_dir() && !link && self.recursive {
            if depth == DEPTH {
                return Err(err("Too many folders inside each other"));
            }
            let held = sys::open_dir(path)?;
            if sys::stat(&held)?.0 != id {
                return Err(err("Folder changed"));
            }
            for entry in fs::read_dir(path)?.collect::<io::Result<Vec<_>>>()? {
                let inside = path.join(entry.file_name());
                if let Err(e) = self.apply(w, &inside, depth + 1) {
                    w.check()?;
                    if e.kind() != io::ErrorKind::NotFound {
                        w.failed(&inside, e)
                    }
                }
            }
        }
        w.advance(1, 0);
        Ok(())
    }
}

pub(super) fn take(w: &mut Worker, paths: &[PathBuf], recursive: bool, open: bool) -> io::Result<()> {
    let to = crate::admin::sid().to_owned();
    let rule = Rule { account: Account::new(&to)?, to, recursive, open };
    let mut total = 0;
    for p in paths {
        let depth = if recursive { DEPTH } else { 0 };
        for entry in walkdir::WalkDir::new(p).follow_root_links(false).max_depth(depth) {
            w.check()?;
            total += usize::from(entry.is_ok());
        }
    }
    w.total(total);
    for p in paths {
        w.check()?;
        let result = match protected(p) {
            true => Err(err(tr("erro.sistema"))),
            false => rule.apply(w, p, 0),
        };
        if let Err(e) = result {
            w.check()?;
            w.failed(p, e)
        }
    }
    Ok(())
}
/// New files already take their rights from the folder they are in.
pub(super) fn hand_over(_w: &mut Worker, _tree: &Path, _parent: &Path) -> io::Result<()> {
    Ok(())
}

fn owner_of(path: &Path) -> Option<String> {
    let file = open_as(path, READ_CONTROL.0).ok()?;
    let (mut sid, mut descriptor) = (PSID::default(), PSECURITY_DESCRIPTOR::default());
    // SAFETY: the SID is part of the descriptor, which outlives its use.
    unsafe {
        GetSecurityInfo(handle(&file), SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION, Some(&mut sid), None, None, None, Some(&mut descriptor))
            .ok()
            .ok()?;
        let _descriptor = Local(descriptor.0);
        sid_text(sid).ok()
    }
}
/// Whose files these are, for the question before the change. Large trees are
/// counted for a moment only. Those that will not even say count as others'.
pub fn describe(paths: &[PathBuf]) -> Value {
    let me = crate::admin::sid();
    let user = |sid: &str| {
        let named = Account::new(sid).ok();
        // SAFETY: the account keeps its SID.
        named.and_then(|a| unsafe { account(a.sid()) }).map_or_else(|| sid.to_owned(), |(name, _)| name)
    };
    let start = Instant::now();
    let mut owners: HashMap<String, u64> = HashMap::new();
    let mut complete = true;
    'all: for p in paths {
        for entry in walkdir::WalkDir::new(p).follow_root_links(false) {
            if crate::cancelled() || start.elapsed() > Duration::from_secs(4) {
                complete = false;
                break 'all;
            }
            match entry {
                Ok(e) => *owners.entry(owner_of(e.path()).unwrap_or_else(|| "?".into())).or_default() += 1,
                Err(_) => complete = false,
            }
        }
    }
    let total: u64 = owners.values().sum();
    let others = total - owners.get(me).copied().unwrap_or(0);
    let mut owners: Vec<_> = owners.into_iter().filter(|(sid, _)| sid != me).collect();
    owners.sort_by_key(|(sid, n)| (std::cmp::Reverse(*n), sid.clone()));
    let owners: Vec<_> = owners.iter().take(3).map(|(sid, _)| user(sid)).collect();
    let system = paths.iter().find(|p| protected(p)).map(|p| name(p));
    json!({
        "usuario":user(me),"total":total,"outros":others,"donos":owners,"completo":complete,
        "nomes":paths.iter().take(4).map(|p| name(p)).collect::<Vec<_>>(),
        "temPasta":paths.iter().any(|p| p.symlink_metadata().is_ok_and(|m| m.is_dir())),
        "protegido":system.unwrap_or_default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_and_other_accounts_keep_their_files() {
        let home = sys::home();
        for path in ["C:/", "C:/Windows", "C:/Windows/System32/x.dll", "C:/Program Files/App", "D:/$Recycle.Bin/x"] {
            assert!(protected(Path::new(path)), "{path}");
        }
        assert!(protected(home.parent().unwrap()));
        assert!(protected(&home.with_file_name("someone-else").join("a.txt")));
        assert!(!protected(&home.join("a.txt")));
        assert!(!protected(Path::new("D:/files/a.txt")));
    }
    #[test]
    fn rights_go_there_and_back() {
        let tmp = sys::scratch();
        let path = tmp.path().join("a");
        fs::write(&path, "a").unwrap();
        let file = open_as(&path, (FILE_READ_ATTRIBUTES | READ_CONTROL | WRITE_DAC).0).unwrap();
        let was = before(&file).unwrap();
        let me = Account::new(crate::admin::sid()).unwrap();
        allow(&file, me.sid(), false).unwrap();
        drop(file);
        assert!(owner_of(&path).is_some());
        restore(&path, &Stamp::of(&path).unwrap(), &was).unwrap();
        let file = open_as(&path, READ_CONTROL.0).unwrap();
        // Windows notes that it has worked out what comes from the folder.
        assert_eq!(before(&file).unwrap().0.replace("D:AI", "D:"), was.0.replace("D:AI", "D:"));
    }
}
