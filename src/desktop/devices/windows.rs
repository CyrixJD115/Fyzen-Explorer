//! Drives by letter.
use super::*;
use std::time::Duration;
use windows::Win32::{
    Storage::FileSystem::{FILE_GENERIC_READ, FILE_GENERIC_WRITE},
    System::{
        IO::DeviceIoControl,
        Ioctl::{FSCTL_DISMOUNT_VOLUME, FSCTL_LOCK_VOLUME, IOCTL_STORAGE_EJECT_MEDIA},
        WindowsProgramming::{DRIVE_CDROM, DRIVE_REMOTE, DRIVE_REMOVABLE},
    },
};

pub fn probe() -> Vec<Value> {
    let system = sys::slashes(&std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()));
    let mut result = vec![];
    for (path, kind) in sys::windows::drives() {
        let shown = path.to_string_lossy().into_owned();
        let letter = shown.trim_end_matches('/').to_owned();
        let volume = sys::windows::volume(&path);
        // A card reader or CD drive with nothing in it.
        if volume.is_none() && kind != DRIVE_REMOTE {
            continue;
        }
        let (label, format) = volume.unwrap_or_default();
        let root = letter.eq_ignore_ascii_case(&system);
        let removable = matches!(kind, DRIVE_REMOVABLE | DRIVE_CDROM);
        let title = match (label.is_empty(), kind) {
            (false, _) => format!("{label} ({letter})"),
            (_, DRIVE_REMOTE) => format!("{} ({letter})", tr("locais.rede")),
            _ => format!("{} ({letter})", tr("locais.disco")),
        };
        let (total, free, used) = usage(&shown).unwrap_or((0, 0, -1.));
        result.push(json!({
            "nome":title,"caminho":shown,"dispositivo":letter,"montado":true,"removivel":removable,
            "sistema":format,"tamanho":total,"livre":if used < 0. {-1} else {free as i64},"uso":used,
            "raiz":root,"codigo":format!("DEV_{}", letter.trim_end_matches(':')),
            "icone":match kind {
                DRIVE_REMOTE => "folder-remote",
                DRIVE_CDROM => "media-optical",
                DRIVE_REMOVABLE => "drive-removable-media-usb",
                _ if root => "drive-harddisk-root",
                _ => "drive-harddisk",
            },"modelo":""
        }));
    }
    result.sort_by_key(|d| (d["raiz"] != true, d["removivel"] == true));
    result
}
/// Changes whenever drives come or go.
pub fn signature() -> String {
    let drives = sys::windows::drives().into_iter();
    drives
        .map(|(p, kind)| format!("{}{kind}{:?}", p.display(), sys::windows::volume(&p).map(|v| v.0)))
        .collect()
}
pub fn act(method: &str, d: &Value) -> Result<String, String> {
    if method != "ejetar" {
        return Err(tr("erro.dispositivo").into());
    }
    let busy = || tr("erro.emUso").to_owned();
    let name = format!(r"\\.\{}", string(&d["dispositivo"]));
    let drive = sys::windows::open_device(&name, (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0)
        .map_err(|e| e.to_string())?;
    let control = |code| {
        // SAFETY: none of these three takes or gives any data.
        unsafe { DeviceIoControl(sys::windows::handle(&drive), code, None, 0, None, 0, Some(&mut 0), None) }.is_ok()
    };
    // Programs close their files a moment late. Never throw them off.
    let locked = (0..20).any(|i| {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(100));
        }
        control(FSCTL_LOCK_VOLUME)
    });
    if !locked || !control(FSCTL_DISMOUNT_VOLUME) || !control(IOCTL_STORAGE_EJECT_MEDIA) {
        return Err(busy());
    }
    Ok(String::new())
}

fn folder() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("Microsoft").join("Windows").join("Recent"))
}
/// Windows leaves a shortcut for everything that is opened.
pub fn recent(limit: usize) -> Vec<String> {
    let links = folder().and_then(|f| fs::read_dir(f).ok()).into_iter().flatten().flatten();
    let mut links: Vec<_> = links
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p)))
        .collect();
    links.sort_unstable_by(|a, b| b.cmp(a));
    let mut seen = HashSet::new();
    let targets = links.iter().take(200).filter_map(|(_, p)| super::super::apps::target(p));
    targets
        .filter(|p| p.get(1..3) == Some(":/") && Path::new(p).exists() && seen.insert(p.to_lowercase()))
        .take(limit)
        .collect()
}
/// Files or folders to watch for new recent files.
pub fn recent_sources() -> Vec<PathBuf> {
    folder().into_iter().collect()
}
