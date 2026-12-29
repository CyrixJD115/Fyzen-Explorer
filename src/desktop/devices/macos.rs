//! Drives as diskutil and the list of mounts show them.
use super::*;
use plist::{Dictionary, Value as Plist};
use std::{process::Command, time::Duration};

/// The answer of diskutil as a dictionary.
fn ask(args: &[&str]) -> Option<Dictionary> {
    let out = Command::new("/usr/sbin/diskutil").args(args).output().ok()?;
    plist::from_bytes(&out.stdout).ok()
}
fn text<'a>(d: &'a Dictionary, key: &str) -> &'a str {
    d.get(key).and_then(Plist::as_string).unwrap_or_default()
}
fn flag(d: &Dictionary, key: &str) -> bool {
    d.get(key).and_then(Plist::as_boolean).unwrap_or(false)
}
/// Every partition and volume that has a name of its own.
fn volumes(list: &Dictionary) -> Vec<String> {
    let mut found = vec![];
    let disks = list.get("AllDisksAndPartitions").and_then(Plist::as_array);
    for disk in disks.into_iter().flatten().filter_map(Plist::as_dictionary) {
        let inner = ["Partitions", "APFSVolumes"].map(|key| disk.get(key).and_then(Plist::as_array));
        let inner = inner.into_iter().flatten().flatten().filter_map(Plist::as_dictionary);
        for volume in inner.chain([disk]) {
            let kind = text(volume, "Content");
            let hidden = ["EFI", "Apple_APFS", "Apple_APFS_ISC", "Apple_APFS_Recovery", "Apple_Boot"];
            let id = text(volume, "DeviceIdentifier");
            if !text(volume, "VolumeName").is_empty() && !id.is_empty() && !hidden.contains(&kind) {
                found.push(id.to_owned());
            }
        }
    }
    found
}
fn entry(d: &Dictionary) -> Option<Value> {
    let mnt = text(d, "MountPoint");
    // What macOS is made of is not a place for the user's files.
    if mnt.starts_with("/System/") || mnt.starts_with("/private/") {
        return None;
    }
    let name = text(d, "VolumeName");
    let roles = d.get("APFSVolumeGroupID").is_some() && mnt.is_empty();
    if roles || (mnt.is_empty() && ["Preboot", "Recovery", "VM", "Update"].contains(&name)) {
        return None;
    }
    let root = mnt == "/";
    let removable = !root
        && (flag(d, "Ejectable")
            || flag(d, "RemovableMedia")
            || d.get("Internal").and_then(Plist::as_boolean) == Some(false));
    let bytes = |key| d.get(key).and_then(Plist::as_unsigned_integer).filter(|n| *n > 0);
    let size = bytes("APFSContainerSize").or(bytes("TotalSize")).or(bytes("Size"));
    let (free, used) = usage(mnt).filter(|_| !mnt.is_empty()).map_or((-1, -1.), |(_, free, used)| (free as i64, used));
    let id = text(d, "DeviceIdentifier");
    Some(json!({
        "nome":name,"caminho":mnt,"dispositivo":format!("/dev/{id}"),"montado":!mnt.is_empty(),
        "removivel":removable,"sistema":text(d, "FilesystemName"),"tamanho":size.unwrap_or_default(),
        "livre":free,"uso":used,"raiz":root,"codigo":format!("DEV_{}", id.to_uppercase()),
        "icone":if root {"drive-harddisk-root"} else if removable {"drive-removable-media-usb"} else {"drive-harddisk"},
        "modelo":text(d, "MediaName")
    }))
}
pub fn probe() -> Vec<Value> {
    let ids = ask(&["list", "-plist"]).map(|l| volumes(&l)).unwrap_or_default();
    // "/" is a snapshot, which the list knows by another name.
    let ids = std::iter::once("/".to_owned()).chain(ids);
    let mut result: Vec<Value> = vec![];
    for id in ids {
        if let Some(found) = ask(&["info", "-plist", &id]).as_ref().and_then(entry)
            && !result.iter().any(|d| d["dispositivo"] == found["dispositivo"])
        {
            result.push(found);
        }
    }
    for share in sys::mounts().into_iter().filter(|m| m.remote && m.path.starts_with("/Volumes")) {
        let path = share.path.to_string_lossy().into_owned();
        result.push(json!({
            "nome":name(&path),"caminho":path,"dispositivo":path,"montado":true,"removivel":false,
            "sistema":"network","tamanho":0,"livre":-1,"uso":-1.,"raiz":false,"codigo":"DEV_NET",
            "icone":"folder-remote","modelo":""
        }));
    }
    result.sort_by_cached_key(|d| {
        (d["raiz"] != true, d["removivel"] == true, items::natural(string(&d["nome"])))
    });
    result
}
/// Changes whenever drives come, go or are mounted.
pub fn signature() -> String {
    let mut all: Vec<_> = sys::mounts().into_iter().map(|m| m.path.to_string_lossy().into_owned()).collect();
    let disks = fs::read_dir("/dev").into_iter().flatten().flatten();
    all.extend(disks.filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.starts_with("disk")));
    all.sort();
    all.join("\n")
}
pub fn act(method: &str, d: &Value) -> Result<String, String> {
    let device = string(&d["dispositivo"]);
    let verb = match method {
        "montar" => "mount",
        "desmontar" => "unmount",
        _ => "eject",
    };
    output(Command::new("/usr/sbin/diskutil").args([verb, device])).map(|_| String::new())
}

/// What Spotlight has seen opened in the last month, newest first.
pub fn recent(limit: usize) -> Vec<String> {
    static LAST: Mutex<Option<(std::time::Instant, Vec<String>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|p| p.into_inner());
    if last.as_ref().is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(20)) {
        let query = "kMDItemLastUsedDate >= $time.now(-2592000) && kMDItemContentTypeTree != 'com.apple.application' && kMDItemContentType != 'public.folder'";
        let out = Command::new("/usr/bin/mdfind")
            .args(["-attr", "kMDItemLastUsedDate", "-onlyin"])
            .arg(home())
            .arg(query)
            .output();
        let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        *last = Some((std::time::Instant::now(), by_date(&text)));
    }
    let paths = last.iter().flat_map(|(_, list)| list);
    paths.filter(|p| Path::new(p).exists()).take(limit).cloned().collect()
}
fn by_date(found: &str) -> Vec<String> {
    let split = |line: &str| {
        let (path, date) = line.split_once("   kMDItemLastUsedDate = ")?;
        Some((date.to_owned(), path.to_owned()))
    };
    let mut list: Vec<_> = found.lines().filter_map(split).collect();
    list.sort_unstable_by(|a, b| b.cmp(a));
    let library = home().join("Library");
    let paths = list.into_iter().map(|(_, p)| p);
    paths.filter(|p| !Path::new(p).starts_with(&library)).collect()
}
/// Files or folders to watch for new recent files. Spotlight has none.
pub fn recent_sources() -> Vec<PathBuf> {
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spotlight_answers_are_sorted() {
        let text = "/a b   kMDItemLastUsedDate = 2024-01-01 10:00:00 +0000\n/c   kMDItemLastUsedDate = 2025-01-01 10:00:00 +0000\nnoise\n";
        assert_eq!(by_date(text), ["/c", "/a b"]);
    }
    #[test]
    fn the_system_drive_is_there_once() {
        let list = probe();
        assert_eq!(list.iter().filter(|d| d["raiz"] == true).count(), 1, "{list:?}");
        assert!(list.iter().all(|d| !string(&d["caminho"]).starts_with("/System/")));
    }
}
