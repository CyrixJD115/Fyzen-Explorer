//! The Recycle Bin of Windows, in its own format: what is deleted becomes
//! `$R` and six characters, and `$I` with the same six says where it was.
use super::*;
use crate::admin;
use chrono::{DateTime, Local, Utc};
use std::os::windows::fs::OpenOptionsExt;
use windows::Win32::UI::Shell::{SHCNE_UPDATEDIR, SHCNF_FLUSHNOWAIT, SHCNF_PATHW, SHChangeNotify};

/// From 1601, where Windows starts to count, to 1970 in tenths of microseconds.
const EPOCH: i64 = 116_444_736_000_000_000;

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
            let drive = sys::home().ancestors().last().map(PathBuf::from);
            of_drive(&drive.unwrap_or_else(sys::root))
        };
        Self { home, local_only }
    }
}
pub(super) struct Bin {
    base: PathBuf,
}
fn of_drive(root: &Path) -> PathBuf {
    root.join("$Recycle.Bin").join(admin::sid())
}
fn mounts() -> Vec<PathBuf> {
    let all = sys::mounts().into_iter();
    all.filter(|m| m.local_disk).map(|m| m.path).collect()
}
fn folder(p: &Path) -> bool {
    p.symlink_metadata().is_ok_and(|m| m.is_dir())
}

impl Trash {
    pub fn bins(&self) -> Vec<Bin> {
        let mut bases = vec![self.home.clone()];
        if !self.local_only {
            for root in mounts() {
                let base = of_drive(&root);
                if base != self.home {
                    bases.push(base)
                }
            }
        }
        bases.retain(|b| folder(b));
        bases.into_iter().map(|base| Bin { base }).collect()
    }
    pub fn paths(&self) -> Vec<PathBuf> {
        self.bins().into_iter().flat_map(|b| b.entries()).collect()
    }
    pub fn send(&self, path: &Path) -> io::Result<PathBuf> {
        let real = path
            .parent()
            .ok_or_else(|| err("Invalid path"))?
            .canonicalize()?
            .join(path.file_name().ok_or_else(|| err("Invalid path"))?);
        let path = PathBuf::from(sys::slashes(
            real.to_str().ok_or_else(|| err("Non-UTF8 trash path"))?,
        ));
        if !valid_path(&path) || self.home.starts_with(&path) || path.starts_with(&self.home) {
            return Err(err("Invalid trash location"));
        }
        let base = if self.local_only {
            self.home.clone()
        } else {
            let mount = sys::mount_of(&path).filter(|m| m.local_disk);
            of_drive(&mount.ok_or_else(|| err(tr("erro.semLixeira")))?.path)
        };
        if path.starts_with(&base) || base.starts_with(&path) {
            return Err(err("Invalid trash location"));
        }
        let bin = Bin { base };
        bin.ensure(!self.local_only)?;
        let gone = bin.send(&path)?;
        if !self.local_only {
            bin.tell();
        }
        Ok(gone)
    }
    pub fn restore(&self, path: &Path) -> io::Result<PathBuf> {
        let bin = self
            .bins()
            .into_iter()
            .find(|b| b.contains(path))
            .ok_or_else(|| err(tr("erro.semInfoLixeira")))?;
        let origin = bin.info(path).map(|(origin, _)| origin).unwrap_or_default();
        let Some(parent) = origin.parent().filter(|_| valid_path(&origin)) else {
            return Err(err(tr("erro.semInfoLixeira")));
        };
        make_dirs(parent)?;
        let dst = free(&origin);
        rename_new(path, &dst)?;
        bin.forget(path);
        Ok(dst)
    }
}

impl Bin {
    fn ensure(&self, system: bool) -> io::Result<()> {
        if folder(&self.base) {
            return Ok(());
        }
        fs::create_dir_all(&self.base)?;
        // A link to somewhere else is not a bin.
        if !folder(&self.base) {
            return Err(err("Invalid trash location"));
        }
        if system {
            const HIDDEN_SYSTEM: u32 = 0x6;
            // Explorer knows the folder by this, and shows all bins as one.
            let mark = "[.ShellClassInfo]\r\nCLSID={645FF040-5081-101B-9F08-00AA002F954E}\r\nLocalizedResourceName=@%SystemRoot%\\system32\\shell32.dll,-8964\r\n";
            let mut file = File::options()
                .write(true)
                .create(true)
                .truncate(true)
                .attributes(HIDDEN_SYSTEM)
                .open(self.base.join("desktop.ini"))?;
            file.write_all(mark.as_bytes())?;
            sys::windows::set_attributes(&self.base, HIDDEN_SYSTEM)?;
        }
        Ok(())
    }
    /// Let Explorer show the bin as it is now.
    fn tell(&self) {
        let path = sys::windows::wide(&self.base);
        // SAFETY: the path ends with a zero and is only read during the call.
        unsafe {
            SHChangeNotify(
                SHCNE_UPDATEDIR,
                SHCNF_PATHW | SHCNF_FLUSHNOWAIT,
                Some(path.as_ptr().cast()),
                None,
            )
        }
    }
    pub fn contains(&self, p: &Path) -> bool {
        p.parent() == Some(&self.base) && name(p).starts_with("$R")
    }
    fn entries(&self) -> Vec<PathBuf> {
        let base = PathBuf::from(sys::slashes(&self.base.to_string_lossy()));
        fs::read_dir(&base)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.starts_with("$R"))
            .map(|n| base.join(n))
            .filter(|p| exists(&self.ticket(p)))
            .collect()
    }
    pub fn ticket(&self, p: &Path) -> PathBuf {
        self.base.join(name(p).replacen("$R", "$I", 1))
    }
    /// Drop what is noted about something that has left the trash.
    pub fn forget(&self, p: &Path) {
        let _ = fs::remove_file(self.ticket(p));
        self.tell();
    }
    fn info(&self, p: &Path) -> Option<(PathBuf, String)> {
        let (origin, time) = read_note(&fs::read(self.ticket(p)).ok()?)?;
        let time = DateTime::<Utc>::from_timestamp_micros((time - EPOCH) / 10)?;
        let date = time.with_timezone(&Local).format("%Y-%m-%d %H:%M");
        Some((sys::slashes(&origin).into(), date.to_string()))
    }
    fn send(&self, path: &Path) -> io::Result<PathBuf> {
        let size = path
            .symlink_metadata()
            .map(|m| if m.is_dir() { weight(path) } else { m.len() })?;
        let now = Utc::now().timestamp_micros() * 10 + EPOCH;
        let note = write_note(&path.to_string_lossy().replace('/', "\\"), size, now);
        let ext = path.extension().and_then(|e| e.to_str());
        loop {
            let id = random_id()?[..6].to_uppercase();
            let end = ext.map(|e| format!("{id}.{e}")).unwrap_or(id);
            let ticket = self.base.join(format!("$I{end}"));
            let dst = self.base.join(format!("$R{end}"));
            let mut f = match File::create_new(&ticket) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                other => other?,
            };
            if let Err(e) = f.write_all(&note).and_then(|()| f.sync_data()) {
                drop(f);
                let _ = fs::remove_file(&ticket);
                return Err(e);
            }
            drop(f);
            match rename_new(path, &dst) {
                Ok(()) => return Ok(PathBuf::from(sys::slashes(&dst.to_string_lossy()))),
                Err(e) => {
                    let _ = fs::remove_file(&ticket);
                    if e.kind() != io::ErrorKind::AlreadyExists || !exists(&dst) {
                        return Err(e);
                    }
                }
            }
        }
    }
}
/// What Explorer shows as the size of a folder. Large ones are not worth a wait.
fn weight(path: &Path) -> u64 {
    let start = Instant::now();
    walkdir::WalkDir::new(path)
        .into_iter()
        .take_while(|_| start.elapsed() < Duration::from_millis(400))
        .flatten()
        .filter_map(|e| e.metadata().ok().filter(|m| m.is_file()))
        .map(|m| m.len())
        .sum()
}
fn write_note(origin: &str, size: u64, time: i64) -> Vec<u8> {
    let path: Vec<u16> = origin.encode_utf16().chain([0]).collect();
    let mut note = 2u64.to_le_bytes().to_vec();
    note.extend(size.to_le_bytes());
    note.extend(time.to_le_bytes());
    note.extend((path.len() as u32).to_le_bytes());
    note.extend(path.iter().flat_map(|c| c.to_le_bytes()));
    note
}
fn read_note(note: &[u8]) -> Option<(String, i64)> {
    let number = |at: usize| Some(i64::from_le_bytes(note.get(at..at + 8)?.try_into().ok()?));
    // Before Windows 10 the path always had room for 260 characters.
    let path = match number(0)? {
        1 => note.get(24..)?,
        2 => note.get(28..)?,
        _ => return None,
    };
    let units = path.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let units: Vec<_> = units.take_while(|c| *c != 0).collect();
    Some((String::from_utf16(&units).ok()?, number(16)?))
}

pub fn trash_items() -> Vec<Value> {
    let mut list = vec![];
    for bin in Trash::default().bins() {
        for p in bin.entries() {
            let Some(s) = p.to_str() else { continue };
            let Ok(mut item) = crate::items::read(s) else {
                continue;
            };
            let (origin, date) = bin.info(&p).unwrap_or_default();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_are_those_of_the_recycle_bin() {
        let note = write_note("C:\\Users\\me\\é.txt", 7, EPOCH + 10);
        assert_eq!(note[..16], [2, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(note[24..28], 18u32.to_le_bytes());
        assert_eq!(note.len(), 28 + 18 * 2);
        assert_eq!(
            read_note(&note),
            Some(("C:\\Users\\me\\é.txt".into(), EPOCH + 10))
        );
        let mut old = 1u64.to_le_bytes().to_vec();
        old.extend([0; 16]);
        old.extend("D:\\a\0\0\0".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(read_note(&old), Some(("D:\\a".into(), 0)));
        assert_eq!(read_note(b"\x02"), None);
    }
}
