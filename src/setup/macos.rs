//! On macOS a program is one bundle. Started from a disk image, Fyzen offers to
//! put itself into the Applications folder.
use super::*;
use std::process::Command;

const BUNDLE: &str = "Fyzen Explorer.app";

pub fn source() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let bundle = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"));
    bundle.map(PathBuf::from).ok_or_else(|| io::ErrorKind::NotFound.into())
}
/// Whether Fyzen runs from a disk image. macOS may have moved it to a place of
/// its own first, to keep a downloaded program from looking around.
pub fn offered() -> bool {
    source().is_ok_and(|p| p.starts_with("/Volumes") || p.to_string_lossy().contains("/AppTranslocation/"))
}
/// The folder for all accounts, or that of this one if it is closed.
pub fn usual() -> PathBuf {
    let all = Path::new("/Applications");
    let open = nix::unistd::access(all, nix::unistd::AccessFlags::W_OK).is_ok();
    if open { all.into() } else { sys::home().join("Applications") }
}
fn version(bundle: &Path) -> Option<String> {
    let info = plist::Value::from_file(bundle.join("Contents/Info.plist")).ok()?;
    Some(info.as_dictionary()?.get("CFBundleShortVersionString")?.as_string()?.to_owned())
}
pub fn installed() -> Option<(PathBuf, String)> {
    [PathBuf::from("/Applications"), sys::home().join("Applications")]
        .into_iter()
        .find_map(|dir| version(&dir.join(BUNDLE)).map(|v| (dir, v)))
}
pub fn install(choice: &Choice) -> io::Result<PathBuf> {
    let from = source()?;
    let folder = &choice.folder;
    fs::create_dir_all(folder)?;
    let target = folder.join(BUNDLE);
    let (new, list) = (aside(folder, "new")?, files(&from)?);
    if sys::real(&from).ok() == sys::real(&target).ok() {
        return Ok(folder.clone());
    }
    write_all(&from, &new, &list)?;
    let result = if target.symlink_metadata().is_ok() {
        // Both change places at once, so there is always one.
        sys::exchange(&new, &target)
    } else {
        sys::rename_new(&new, &target)
    };
    let _ = fs::remove_dir_all(&new);
    result.map(|()| folder.clone())
}
pub fn remove() -> io::Result<()> {
    Err(io::Error::other(settings::tr("setup.lixo")))
}
pub fn open(folder: &Path) -> io::Result<()> {
    Command::new("/usr/bin/open").arg("-n").arg(folder.join(BUNDLE)).spawn().map(drop)
}
