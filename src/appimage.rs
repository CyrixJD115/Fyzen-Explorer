//! What an AppImage says about itself: its icon, its name and its version.
//!
//! An AppImage is a program with a compressed disk image behind it. Fyzen reads
//! that image itself, so it works on every system with nothing installed, and it
//! never runs the file. Only the few blocks that are needed are read.
//!
//! What cannot be read here, such as the old kind with a CD image inside, is left
//! to libappimage if that is installed. It runs in a process of its own, so a
//! damaged file cannot take the window with it.
use std::path::Path;

mod squash;

/// Larger icons and entries than these are not taken from a file.
const ICON: usize = 16 << 20;
const ENTRY: usize = 256 << 10;
/// An icon at least this wide is good enough to stop looking for a better one.
const SHARP: u32 = 128;

/// The files inside an AppImage. Names have no slash in front, and links are followed.
trait Files {
    fn root(&mut self) -> Vec<String>;
    fn read(&mut self, path: &str, limit: usize) -> Option<Vec<u8>>;
}

/// Which kind of AppImage a file is, 1 or 2, from its first bytes.
pub fn kind(path: &Path) -> Option<u8> {
    use std::io::Read;
    let mut head = [0; 11];
    std::fs::File::open(path).ok()?.read_exact(&mut head).ok()?;
    match head {
        [0x7f, b'E', b'L', b'F', _, _, _, _, b'A', b'I', kind @ 1..=2] => Some(kind),
        _ => None,
    }
}
pub fn is_mime(mime: &str) -> bool {
    matches!(mime, "application/vnd.appimage" | "application/x-appimage" | "application/x-iso9660-appimage")
}

/// The application's own icon, as the bytes of a picture.
pub fn icon(path: &Path) -> Option<Vec<u8>> {
    ask(path, "icon", find_icon)
}
/// The application's own desktop entry.
pub fn entry(path: &Path) -> Option<String> {
    let bytes = ask(path, "entry", |files| find_entry(files).map(String::into_bytes))?;
    String::from_utf8(bytes).ok()
}

fn ask(path: &Path, what: &str, find: impl Fn(&mut dyn Files) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    // Files of others have no business being taken apart as root.
    if crate::admin::elevated() {
        return None;
    }
    kind(path)?;
    match squash::Image::open(path) {
        Some(mut image) => find(&mut image),
        None => library::ask(path, what),
    }
}

/// A value from the main group of a desktop entry, in English if it has several.
pub fn value<'a>(entry: &'a str, key: &str) -> Option<&'a str> {
    let mut group = false;
    let mut best = None;
    for line in entry.lines().map(str::trim) {
        if line.starts_with('[') {
            group = line == "[Desktop Entry]";
            continue;
        }
        let Some((name, value)) = line.split_once('=').filter(|_| group) else { continue };
        let rank = match name.trim().strip_prefix(key) {
            Some("") => 1,
            Some("[en]") => 2,
            Some("[en_US]") => 3,
            _ => continue,
        };
        if best.is_none_or(|(known, _)| known < rank) {
            best = Some((rank, value.trim()));
        }
    }
    best.map(|(_, value)| value).filter(|v| !v.is_empty())
}

fn find_entry(files: &mut dyn Files) -> Option<String> {
    let mut names = files.root();
    names.retain(|n| n.ends_with(".desktop"));
    names.sort();
    names.iter().find_map(|n| {
        let text = String::from_utf8_lossy(&files.read(n, ENTRY)?).into_owned();
        text.contains("[Desktop Entry]").then_some(text)
    })
}

/// How wide a picture is, with 0 for one that does not say. Drawings are sharp at
/// every size. None if this is no picture at all.
fn width(bytes: &[u8]) -> Option<u32> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?));
    }
    let head = &bytes[..bytes.len().min(4096)];
    if head.windows(4).any(|w| w == b"<svg") {
        return Some(u32::MAX);
    }
    let known: [&[u8]; 5] = [b"\xff\xd8\xff", b"/* XPM", b"RIFF", b"GIF8", b"\0\0\x01\0"];
    known.iter().any(|k| bytes.starts_with(k)).then_some(0)
}

fn find_icon(files: &mut dyn Files) -> Option<Vec<u8>> {
    let mut best: Option<(u32, Vec<u8>)> = None;
    // Whether the search is over. The first of two that are as wide is kept.
    let mut offer = |bytes: Option<Vec<u8>>| {
        let Some((wide, bytes)) = bytes.and_then(|b| Some((width(&b)?, b))) else { return false };
        if best.as_ref().is_none_or(|(known, _)| *known < wide) {
            best = Some((wide, bytes));
        }
        wide >= SHARP
    };
    let done = offer(files.read(".DirIcon", ICON)) || {
        let entry = find_entry(files);
        let name = entry.as_deref().and_then(|e| value(e, "Icon")).unwrap_or_default();
        let name = name.rsplit('/').next().unwrap_or_default();
        let stem = [".png", ".svg", ".xpm"].iter().find_map(|x| name.strip_suffix(x)).unwrap_or(name);
        let themed = ["scalable", "512x512", "256x256", "128x128", "1024x1024"].map(|size| {
            let ext = if size == "scalable" { "svg" } else { "png" };
            format!("usr/share/icons/hicolor/{size}/apps/{stem}.{ext}")
        });
        let plain = ["svg", "png", "xpm"].map(|ext| format!("{stem}.{ext}"));
        let mut names: Vec<String> = plain.into_iter().chain(themed).collect();
        names.push(format!("usr/share/pixmaps/{stem}.png"));
        !stem.is_empty() && names.iter().any(|n| offer(files.read(n, ICON)))
    };
    if !done && best.is_none() {
        let mut names = files.root();
        names.retain(|n| n.ends_with(".svg") || n.ends_with(".png"));
        names.sort();
        best = names.iter().take(8).find_map(|n| files.read(n, ICON).and_then(|b| Some((width(&b)?, b))));
    }
    best.map(|(_, bytes)| bytes)
}

/// The flag Fyzen starts itself with to ask libappimage.
#[cfg(target_os = "linux")]
pub const FLAG: &str = "--read-appimage";
#[cfg(target_os = "linux")]
pub use library::helper;

#[cfg(not(target_os = "linux"))]
mod library {
    pub fn ask(_path: &std::path::Path, _what: &str) -> Option<Vec<u8>> {
        None
    }
}
#[cfg(target_os = "linux")]
mod library {
    use super::{ENTRY, FLAG, Files, ICON, find_entry, find_icon};
    use libloading::{Library, Symbol};
    use std::{
        ffi::{CStr, CString, c_char, c_ulong, c_void},
        io::{Read, Write},
        path::Path,
        process::{ExitCode, Stdio},
        time::Duration,
    };

    const NAMES: [&str; 2] = ["libappimage.so.1.0", "libappimage.so"];
    /// Reading a few files takes milliseconds. Something is wrong after this.
    const PATIENCE: Duration = Duration::from_secs(8);

    pub fn ask(path: &Path, what: &str) -> Option<Vec<u8>> {
        let mut child = crate::sys::command(crate::sys::program().ok()?)
            .args([FLAG, what])
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut bytes = Vec::new();
        let read = child.stdout.take()?.take(ICON as u64 + 1).read_to_end(&mut bytes);
        let fine = child.wait().is_ok_and(|s| s.success());
        (fine && read.is_ok() && !bytes.is_empty() && bytes.len() <= ICON).then_some(bytes)
    }

    /// The other end of `ask`: one answer on the standard output.
    pub fn helper(args: &[String]) -> ExitCode {
        std::thread::spawn(|| {
            std::thread::sleep(PATIENCE);
            std::process::exit(1);
        });
        let answer = || {
            let [what, path] = args else { return None };
            let mut image = Image::open(path)?;
            match &what[..] {
                "icon" => find_icon(&mut image),
                "entry" => find_entry(&mut image).map(String::into_bytes),
                _ => None,
            }
        };
        match answer().map(|bytes| std::io::stdout().write_all(&bytes)) {
            Some(Ok(())) => ExitCode::SUCCESS,
            _ => ExitCode::FAILURE,
        }
    }

    struct Image {
        library: Library,
        path: CString,
    }
    impl Image {
        fn open(path: &str) -> Option<Self> {
            // SAFETY: loading runs the library's own start code, which has no conditions.
            let library = NAMES.iter().find_map(|n| unsafe { Library::new(n) }.ok())?;
            Some(Self { library, path: CString::new(path).ok()? })
        }
    }
    impl Files for Image {
        fn root(&mut self) -> Vec<String> {
            type List = unsafe extern "C" fn(*const c_char) -> *mut *mut c_char;
            type Free = unsafe extern "C" fn(*mut *mut c_char);
            let mut names = Vec::new();
            // SAFETY: the signatures are those of appimage.h. The list ends with a null
            // pointer and is given back to the library that made it.
            unsafe {
                let list: Result<Symbol<List>, _> = self.library.get(b"appimage_list_files\0");
                let free: Result<Symbol<Free>, _> = self.library.get(b"appimage_string_list_free\0");
                let (Ok(list), Ok(free)) = (list, free) else { return names };
                let all = list(self.path.as_ptr());
                if all.is_null() {
                    return names;
                }
                let mut at = all;
                while !(*at).is_null() {
                    let name = CStr::from_ptr(*at).to_string_lossy();
                    let name = name.trim_start_matches("./");
                    if !name.contains('/') {
                        names.push(name.to_owned());
                    }
                    at = at.add(1);
                }
                free(all);
            }
            names
        }
        fn read(&mut self, path: &str, limit: usize) -> Option<Vec<u8>> {
            type Read = unsafe extern "C" fn(*const c_char, *const c_char, *mut *mut c_char, *mut c_ulong) -> bool;
            unsafe extern "C" {
                fn free(at: *mut c_void);
            }
            let name = CString::new(path).ok()?;
            let (mut buffer, mut size) = (std::ptr::null_mut(), 0);
            // SAFETY: the signature is that of appimage.h. The buffer holds `size` bytes
            // from malloc and belongs to the caller.
            unsafe {
                let read: Symbol<Read> = self.library.get(b"appimage_read_file_into_buffer_following_symlinks\0").ok()?;
                let found = read(self.path.as_ptr(), name.as_ptr(), &mut buffer, &mut size);
                if buffer.is_null() {
                    return None;
                }
                let bytes = std::slice::from_raw_parts(buffer.cast::<u8>(), if found { size as usize } else { 0 });
                let bytes = (found && bytes.len() <= limit).then(|| bytes.to_vec());
                free(buffer.cast());
                bytes
            }
        }
    }
    const _: () = assert!(ENTRY < ICON);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, fs, path::PathBuf};

    /// Both hold the same files. See tests/appimage.sh for how they are made.
    const ZSTD: &[u8] = include_bytes!("../tests/data/appimage-zstd.squashfs");
    const GZIP: &[u8] = include_bytes!("../tests/data/appimage-gzip.squashfs");

    /// The head of a program that ends right after it, with an image behind.
    fn made(dir: &Path, kind: u8, image: &[u8]) -> PathBuf {
        let mut head = vec![0; 64];
        head[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        head[8..11].copy_from_slice(&[b'A', b'I', kind]);
        head[0x28] = 64;
        head.extend(image);
        let path = dir.join("Test.AppImage");
        fs::write(&path, head).unwrap();
        path
    }

    #[test]
    fn reads_both_compressions_through_links() {
        let tmp = crate::sys::scratch();
        for image in [ZSTD, GZIP] {
            let path = made(tmp.path(), 2, image);
            assert_eq!(kind(&path), Some(2));
            let text = entry(&path).unwrap();
            assert_eq!(value(&text, "Name"), Some("Paper Fox"));
            assert_eq!(value(&text, "X-AppImage-Version"), Some("1.4.2"));
            assert_eq!(value(&text, "Comment"), Some("Folds paper in English"));
            // .DirIcon is a small picture here, and the theme folder has a large one.
            assert_eq!(width(&icon(&path).unwrap()), Some(256));
        }
    }

    #[test]
    fn links_stay_inside_and_end() {
        let tmp = crate::sys::scratch();
        let mut image = squash::Image::open(&made(tmp.path(), 2, ZSTD)).unwrap();
        assert!(image.read("loop", ENTRY).is_none());
        assert!(image.read("outside", ENTRY).is_none());
        assert!(image.read("usr", ENTRY).is_none());
        assert!(image.read("usr/missing", ENTRY).is_none());
        // Text over several blocks, with an end that shares a block with others.
        let long = image.read("usr/long.txt", ICON).unwrap();
        assert_eq!(long.len(), 300_000);
        assert!(long.chunks(10).all(|c| c == b"paper fox\n"));
        assert!(image.read("usr/long.txt", 299_999).is_none());
    }

    #[test]
    fn damaged_files_give_nothing_or_something_but_never_stop() {
        let tmp = crate::sys::scratch();
        for whole in [ZSTD, GZIP] {
            for cut in (0..whole.len()).step_by(97) {
                let path = made(tmp.path(), 2, &whole[..cut]);
                if let Some(mut image) = squash::Image::open(&path) {
                    let _ = (find_entry(&mut image), find_icon(&mut image));
                }
            }
            for at in 0..whole.len() {
                let mut bad = whole.to_vec();
                bad[at] ^= 0xff;
                if let Some(mut image) = squash::Image::open(&made(tmp.path(), 2, &bad)) {
                    let _ = (find_entry(&mut image), find_icon(&mut image));
                }
            }
        }
    }

    #[test]
    fn other_files_are_no_appimages() {
        let tmp = crate::sys::scratch();
        let file = tmp.path().join("Page.AppImage");
        for bytes in [&b""[..], b"<html>", b"\x7fELF\x02\x01\x01\0\0\0\0\0\0"] {
            fs::write(&file, bytes).unwrap();
            assert_eq!(kind(&file), None);
            assert!(icon(&file).is_none() && entry(&file).is_none());
        }
    }

    struct Fake(BTreeMap<&'static str, Vec<u8>>);
    impl Files for Fake {
        fn root(&mut self) -> Vec<String> {
            self.0.keys().filter(|k| !k.contains('/')).map(|k| k.to_string()).collect()
        }
        fn read(&mut self, path: &str, limit: usize) -> Option<Vec<u8>> {
            self.0.get(path).filter(|b| b.len() <= limit).cloned()
        }
    }
    fn png(wide: u32) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        bytes.extend(wide.to_be_bytes());
        bytes
    }

    #[test]
    fn the_best_icon_wins() {
        let entry = || b"[Desktop Entry]\nIcon=/opt/app/fox.png\n".to_vec();
        let found = |files: Vec<(&'static str, Vec<u8>)>| find_icon(&mut Fake(files.into_iter().collect()));
        assert_eq!(found(vec![(".DirIcon", png(256)), ("fox.png", png(512))]), Some(png(256)));
        assert_eq!(found(vec![(".DirIcon", png(48)), ("a.desktop", entry()), ("fox.png", png(512))]), Some(png(512)));
        assert_eq!(found(vec![(".DirIcon", png(48)), ("a.desktop", entry()), ("fox.png", png(32))]), Some(png(48)));
        assert_eq!(found(vec![(".DirIcon", b"text".to_vec()), ("other.png", png(64))]), Some(png(64)));
        assert_eq!(found(vec![("a.desktop", entry())]), None);
    }
}
