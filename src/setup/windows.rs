//! On Windows Fyzen goes into a folder of the user's own, so nobody has to ask
//! an administrator. The Start menu and the list of programs learn about it.
use super::*;
use std::{collections::HashSet, os::windows::process::CommandExt, path::Component, process::{Command, Stdio}};
use sys::windows::{failed, wide_text};
use windows::{
    Win32::{
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile},
            Registry::{HKEY_CURRENT_USER, REG_DWORD, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_SZ, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW},
        },
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
            SHChangeNotify, SHGetKnownFolderPath, ShellLink,
        },
    },
    core::{GUID, Interface, PCWSTR},
};

const NAME: &str = "Fyzen Explorer";
const PROGRAM: &str = "fyzen-explorer.exe";
/// What was written, so that nothing else is ever deleted.
const LIST: &str = "installed.json";
const ENTRY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\FyzenExplorer";
const APP_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths\fyzen-explorer.exe";
const MENUS: [&str; 3] = [
    r"Software\Classes\Directory\shell\FyzenExplorer",
    r"Software\Classes\Directory\Background\shell\FyzenExplorer",
    r"Software\Classes\Drive\shell\FyzenExplorer",
];

pub fn usual() -> PathBuf {
    let own = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    own.unwrap_or_else(|| sys::home().join(r"AppData\Local")).join("Programs").join(NAME)
}
pub fn source() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    exe.parent().map(PathBuf::from).ok_or_else(|| io::ErrorKind::NotFound.into())
}
pub fn installed() -> Option<(PathBuf, String)> {
    let folder = PathBuf::from(value(ENTRY, "InstallLocation")?);
    folder.join(PROGRAM).is_file().then(|| (folder, value(ENTRY, "DisplayVersion").unwrap_or_default()))
}
/// The names a list of files holds, if they are names below its folder.
fn listed(folder: &Path) -> Vec<PathBuf> {
    let list = fs::read(folder.join(LIST)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let names = list.as_ref().and_then(|l| l["files"].as_array()).into_iter().flatten().filter_map(Value::as_str);
    names
        .map(PathBuf::from)
        .filter(|p| p.components().next().is_some() && p.components().all(|c| matches!(c, Component::Normal(_))))
        .collect()
}

pub fn install(choice: &Choice) -> io::Result<PathBuf> {
    let from = source()?;
    let mut folder = std::path::absolute(&choice.folder)?;
    let used = |p: &Path| fs::read_dir(p).is_ok_and(|mut d| d.next().is_some());
    // Never mix with the files of something else.
    if used(&folder) && !folder.join(LIST).is_file() {
        folder.push(NAME);
        if used(&folder) && !folder.join(LIST).is_file() {
            return Err(io::Error::other(settings::tr("setup.ocupada")));
        }
    }
    let mut list = files(&from)?;
    list.retain(|(name, _)| name != Path::new(LIST) && !name.to_string_lossy().starts_with(".fyzen-"));
    let same = sys::real(&from).ok() == sys::real(&folder).ok();
    if !same {
        fs::create_dir_all(&folder)?;
        let (new, old) = (aside(&folder, "new")?, aside(&folder, "old")?);
        write_all(&from, &new, &list).inspect_err(|_| {
            // It goes if nothing is in it.
            let _ = fs::remove_dir(&folder);
        })?;
        let before = listed(&folder);
        let result = swap(&folder, &new, &old, &before, &list);
        let _ = fs::remove_dir_all(&new);
        clear(&folder, false);
        result?;
        let names: Vec<_> = list.iter().map(|f| sys::slashes(&f.0.to_string_lossy())).collect();
        fs::write(folder.join(LIST), json!({"version": VERSION, "files": names}).to_string())?;
    }
    let size = list.iter().map(|f| f.1).sum::<u64>() / 1024;
    announce(&folder, choice, size as u32)?;
    Ok(folder)
}
/// Put the new files in the place of the old ones. A file in use cannot be
/// deleted, but it can be moved out of the way. Everything goes back if one of
/// them cannot.
fn swap(folder: &Path, new: &Path, old: &Path, before: &[PathBuf], list: &[(PathBuf, u64)]) -> io::Result<()> {
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let result = (|| {
        let mut go = |a: PathBuf, b: PathBuf| {
            fs::create_dir_all(b.parent().unwrap_or(folder))?;
            sys::patiently(|| fs::rename(&a, &b))?;
            moved.push((a, b));
            io::Result::Ok(())
        };
        let names: HashSet<&PathBuf> = before.iter().chain(list.iter().map(|f| &f.0)).collect();
        for name in names {
            let there = folder.join(name);
            if there.symlink_metadata().is_ok() {
                go(there, old.join(name))?;
            }
        }
        for (name, _) in list {
            go(new.join(name), folder.join(name))?;
        }
        Ok(())
    })();
    if result.is_err() {
        for (a, b) in moved.iter().rev() {
            let _ = fs::rename(b, a);
        }
    }
    result
}
/// Delete the old files. Some may still run, so let the system's own shell try
/// again until they have ended. If it was all, the empty folder goes as well.
fn clear(folder: &Path, all: bool) {
    let mut left = false;
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(".fyzen-old-") {
            left |= fs::remove_dir_all(entry.path()).is_err();
        }
    }
    if !left {
        if all {
            let _ = fs::remove_dir(folder);
        }
        return;
    }
    // The path goes in by a variable, so none of its characters means anything.
    const SCRIPT: &str = "@echo off\r\n\
        for /l %%i in (1,1,600) do if exist \"%FYZEN_AT%\\.fyzen-old-*\" (\r\n\
        ping -n 2 127.0.0.1 >nul\r\n\
        for /d %%d in (\"%FYZEN_AT%\\.fyzen-old-*\") do rd /s /q \"%%d\" 2>nul\r\n\
        )\r\n\
        if %FYZEN_ALL%==1 rd \"%FYZEN_AT%\" 2>nul\r\n\
        (goto) 2>nul & del \"%~f0\"\r\n";
    const NO_WINDOW: u32 = 0x0800_0000;
    let temp = std::env::temp_dir();
    let Ok(id) = sys::random_id() else { return };
    let script = temp.join(format!("fyzen-{id}.cmd"));
    if fs::write(&script, SCRIPT).is_ok() {
        let _ = Command::new(&script)
            .env("FYZEN_AT", folder.to_string_lossy().replace('/', "\\"))
            .env("FYZEN_ALL", if all { "1" } else { "0" })
            .current_dir(temp)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(NO_WINDOW)
            .spawn();
    }
}

pub fn remove() -> io::Result<()> {
    let (folder, _) = installed().ok_or_else(|| io::Error::other(settings::tr("setup.naoInstalada")))?;
    let mut names = listed(&folder);
    names.push(LIST.into());
    let list: Vec<_> = names.into_iter().filter_map(|n| Some((folder.join(&n).symlink_metadata().ok()?.len(), n))).map(|(size, n)| (n, size)).collect();
    // Not from inside of the folder that has to go.
    let _ = std::env::set_current_dir(std::env::temp_dir());
    for menu in MENUS.into_iter().chain([APP_PATH]) {
        drop_key(menu);
    }
    for place in [&FOLDERID_Desktop, &FOLDERID_Programs] {
        if let Ok(link) = known(place).map(|p| p.join(format!("{NAME}.lnk")))
            && link.is_file()
        {
            let _ = fs::remove_file(link);
        }
    }
    let old = aside(&folder, "old")?;
    let mut tell = Teller::new(&list);
    for (name, size) in &list {
        let path = folder.join(name);
        if fs::remove_file(&path).is_err() {
            let to = old.join(name);
            fs::create_dir_all(to.parent().unwrap_or(&old))?;
            fs::rename(&path, to)?;
        }
        tell.next(name, *size);
    }
    // Then the folders, from the inside out, as long as nothing is in them.
    let mut dirs: Vec<PathBuf> = list.iter().flat_map(|(n, _)| n.ancestors().skip(1).map(PathBuf::from)).filter(|p| p.components().next().is_some()).collect();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
    dirs.dedup();
    for dir in dirs {
        let _ = fs::remove_dir(folder.join(dir));
    }
    drop_key(ENTRY);
    changed();
    clear(&folder, true);
    Ok(())
}
pub fn open(folder: &Path) -> io::Result<()> {
    Command::new(folder.join(PROGRAM)).current_dir(sys::home()).spawn().map(drop)
}

fn announce(folder: &Path, choice: &Choice, size: u32) -> io::Result<()> {
    let show = |p: &Path| p.to_string_lossy().replace('/', "\\");
    let exe = show(&folder.join(PROGRAM));
    let link = format!("{NAME}.lnk");
    shortcut(&known(&FOLDERID_Programs)?.join(&link), &exe)?;
    if choice.desktop {
        shortcut(&known(&FOLDERID_Desktop)?.join(&link), &exe)?;
    }
    for menu in MENUS {
        drop_key(menu);
        if choice.menu {
            set(menu, "", &format!("Open in {NAME}"))?;
            set(menu, "Icon", &exe)?;
            // "%V" is the folder. A drive's ends with a backslash, which would
            // escape the quote: the dot after it changes nothing else.
            set(&format!(r"{menu}\command"), "", &format!(r#""{exe}" -- "%V.""#))?;
        }
    }
    set(APP_PATH, "", &exe)?;
    for (name, text) in [
        ("DisplayName", NAME.to_owned()),
        ("DisplayVersion", VERSION.into()),
        ("DisplayIcon", exe.clone()),
        ("Publisher", "CyrixJD115".into()),
        ("URLInfoAbout", env!("CARGO_PKG_HOMEPAGE").into()),
        ("InstallLocation", show(folder)),
        ("UninstallString", format!(r#""{exe}" --setup remove"#)),
        ("QuietUninstallString", format!(r#""{exe}" --setup remove --quiet"#)),
    ] {
        set(ENTRY, name, &text)?;
    }
    for (name, number) in [("EstimatedSize", size), ("NoModify", 1), ("NoRepair", 1)] {
        put(ENTRY, name, REG_DWORD, &number.to_le_bytes())?;
    }
    changed();
    Ok(())
}
fn changed() {
    // SAFETY: this event carries no data.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}
fn known(id: &GUID) -> io::Result<PathBuf> {
    // SAFETY: the text is copied and then released, as the call demands.
    unsafe {
        let text = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map_err(failed)?;
        let path = text.to_string();
        windows::Win32::System::Com::CoTaskMemFree(Some(text.0.cast()));
        Ok(path.map_err(io::Error::other)?.into())
    }
}
fn shortcut(link: &Path, exe: &str) -> io::Result<()> {
    let (target, file) = (wide_text(exe), sys::windows::wide(link));
    let about = wide_text("Holographic file manager");
    // SAFETY: every text ends with a zero and outlives the call that reads it.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(failed)?;
        shell.SetPath(PCWSTR(target.as_ptr())).map_err(failed)?;
        shell.SetIconLocation(PCWSTR(target.as_ptr()), 0).map_err(failed)?;
        shell.SetDescription(PCWSTR(about.as_ptr())).map_err(failed)?;
        shell.cast::<IPersistFile>().and_then(|f| f.Save(PCWSTR(file.as_ptr()), true)).map_err(failed)
    }
}

fn put(key: &str, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> io::Result<()> {
    let (key, name) = (wide_text(key), wide_text(name));
    // SAFETY: the data is as long as it says.
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), kind.0, Some(data.as_ptr().cast()), data.len() as u32) }
        .ok()
        .map_err(failed)
}
fn set(key: &str, name: &str, text: &str) -> io::Result<()> {
    let bytes: Vec<u8> = wide_text(text).into_iter().flat_map(u16::to_le_bytes).collect();
    put(key, name, REG_SZ, &bytes)
}
fn value(key: &str, name: &str) -> Option<String> {
    let (key, name) = (wide_text(key), wide_text(name));
    let mut text = vec![0u16; 4096];
    let mut size = (text.len() * 2) as u32;
    // SAFETY: size says how much fits.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)) }
        .ok()
        .ok()?;
    Some(sys::windows::narrow(&text)).filter(|t| !t.is_empty())
}
fn drop_key(key: &str) {
    let key = wide_text(key);
    // SAFETY: the name ends with a zero.
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr())) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_names_only_files_below_its_folder() {
        let tmp = sys::scratch();
        fs::write(tmp.path().join(LIST), r#"{"files":["a/b.dll","../up","C:/Windows/x","","fyzen-explorer.exe"]}"#).unwrap();
        assert_eq!(listed(tmp.path()), [PathBuf::from("a/b.dll"), "fyzen-explorer.exe".into()]);
    }
    #[test]
    fn files_change_places_or_stay() {
        let tmp = sys::scratch();
        let (at, new, old) = (tmp.path().join("app"), tmp.path().join("new"), tmp.path().join("old"));
        for (dir, name, text) in [(&at, "a", "old"), (&at, "gone", "old"), (&at, "mine.txt", "mine"), (&new, "a", "new"), (&new, "sub/b", "new")] {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let before = ["a".into(), "gone".into()];
        let missing = [("a".into(), 3), ("sub/b".into(), 3), ("lost".into(), 3)];
        assert!(swap(&at, &new, &old, &before, &missing).is_err());
        assert_eq!(fs::read_to_string(at.join("a")).unwrap(), "old");
        assert!(at.join("gone").is_file() && new.join("sub/b").is_file());
        swap(&at, &new, &old, &before, &missing[..2]).unwrap();
        assert_eq!(fs::read_to_string(at.join("a")).unwrap(), "new");
        assert!(at.join("sub/b").is_file() && at.join("mine.txt").is_file() && !at.join("gone").exists());
    }
}
