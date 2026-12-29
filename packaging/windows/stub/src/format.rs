//! What is behind the end of the program: a compressed stream of files, and a
//! footer that says where it begins. Each file is the length of its name, its
//! name, its size and its bytes. A name of length zero ends the stream.
#![allow(dead_code)]
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
};

const MAGIC: &[u8; 8] = b"FYZENPK1";
pub const FOOTER: usize = 56;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Setup = 1,
    Portable = 2,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footer {
    pub start: u64,
    pub length: u64,
    /// Bytes of all files together.
    pub total: u64,
    pub files: u64,
    /// Changes with the content, so two versions never share a folder.
    pub id: u64,
    pub mode: Mode,
}
impl Footer {
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(FOOTER);
        for n in [self.start, self.length, self.total, self.files, self.id, self.mode as u64] {
            out.extend(n.to_le_bytes());
        }
        out.extend(MAGIC);
        out
    }
    pub fn read(file: &mut File) -> io::Result<Self> {
        let size = file.seek(SeekFrom::End(0))?;
        let at = size.checked_sub(FOOTER as u64).ok_or_else(broken)?;
        file.seek(SeekFrom::Start(at))?;
        let mut bytes = [0; FOOTER];
        file.read_exact(&mut bytes)?;
        let n = |i: usize| u64::from_le_bytes(bytes[i * 8..i * 8 + 8].try_into().unwrap());
        let mode = match n(5) {
            1 => Mode::Setup,
            2 => Mode::Portable,
            _ => return Err(broken()),
        };
        let footer = Self { start: n(0), length: n(1), total: n(2), files: n(3), id: n(4), mode };
        // A download that broke off has no footer, or one that does not fit.
        if &bytes[48..] != MAGIC || footer.start.checked_add(footer.length) != Some(at) {
            return Err(broken());
        }
        Ok(footer)
    }
}
fn broken() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "This file is damaged. Please download it again.")
}

/// Only names below the folder: no drive, no root and no way up.
fn safe(name: &str) -> Option<PathBuf> {
    let path = PathBuf::from(name);
    let fine = !name.contains([':', '\\', '\0']) && path.components().all(|c| matches!(c, Component::Normal(_)));
    (fine && path.components().next().is_some()).then_some(path)
}

pub fn write(files: &[(String, PathBuf)], out: impl Write, level: i32) -> io::Result<(u64, u64)> {
    let mut out = zstd::Encoder::new(out, level)?;
    out.include_checksum(true)?;
    out.long_distance_matching(true)?;
    out.window_log(27)?;
    let mut total = 0;
    for (name, path) in files {
        let size = path.metadata()?.len();
        out.write_all(&(name.len() as u16).to_le_bytes())?;
        out.write_all(name.as_bytes())?;
        out.write_all(&size.to_le_bytes())?;
        if io::copy(&mut File::open(path)?, &mut out)? != size {
            return Err(io::Error::other(format!("{name} changed")));
        }
        total += size;
    }
    out.write_all(&0u16.to_le_bytes())?;
    out.finish()?;
    Ok((files.len() as u64, total))
}
/// Unpack into a folder, and tell how many bytes are written after every piece.
pub fn unpack(stream: impl Read, footer: &Footer, to: &Path, mut tell: impl FnMut(u64)) -> io::Result<()> {
    let mut stream = zstd::Decoder::new(stream)?;
    stream.window_log_max(27)?;
    let mut buffer = vec![0; 1 << 18];
    let (mut done, mut files) = (0u64, 0u64);
    loop {
        let mut length = [0; 2];
        stream.read_exact(&mut length)?;
        let length = u16::from_le_bytes(length);
        if length == 0 {
            break;
        }
        let mut name = vec![0; length.into()];
        stream.read_exact(&mut name)?;
        let name = String::from_utf8(name).ok().and_then(|n| safe(&n)).ok_or_else(broken)?;
        let mut size = [0; 8];
        stream.read_exact(&mut size)?;
        let mut left = u64::from_le_bytes(size);
        let path = to.join(name);
        fs::create_dir_all(path.parent().unwrap_or(to))?;
        let mut file = File::create_new(path)?;
        while left > 0 {
            let part = buffer.len().min(left.try_into().unwrap_or(usize::MAX));
            stream.read_exact(&mut buffer[..part])?;
            file.write_all(&buffer[..part])?;
            left -= part as u64;
            done += part as u64;
            tell(done);
        }
        files += 1;
    }
    // Reading to the end also compares the checksum.
    if io::copy(&mut stream, &mut io::sink())? != 0 || (files, done) != (footer.files, footer.total) {
        return Err(broken());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_comes_back_as_it_was() {
        let tmp = std::env::temp_dir().join(format!("fyzen-stub-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("from/sub")).unwrap();
        let big: Vec<u8> = (0..700_000u32).map(|n| (n.wrapping_mul(n) >> 7) as u8).collect();
        fs::write(tmp.join("from/a"), &big).unwrap();
        fs::write(tmp.join("from/sub/empty"), "").unwrap();
        let files = [("a".to_owned(), tmp.join("from/a")), ("sub/empty".into(), tmp.join("from/sub/empty"))];
        let mut packed = Vec::new();
        let (count, total) = write(&files, &mut packed, 3).unwrap();
        let footer = Footer { start: 0, length: packed.len() as u64, total, files: count, id: 1, mode: Mode::Portable };
        let mut told = 0;
        unpack(&packed[..], &footer, &tmp.join("to"), |n| told = n).unwrap();
        assert_eq!((told, fs::read(tmp.join("to/a")).unwrap()), (total, big));
        assert!(tmp.join("to/sub/empty").is_file());
        let middle = packed.len() / 2;
        packed[middle] ^= 1;
        assert!(unpack(&packed[..], &footer, &tmp.join("bad"), |_| ()).is_err());

        let whole = tmp.join("whole");
        packed.extend(footer.bytes());
        fs::write(&whole, &packed).unwrap();
        assert_eq!(Footer::read(&mut File::open(&whole).unwrap()).unwrap(), footer);
        fs::write(&whole, &packed[..packed.len() - 9]).unwrap();
        assert!(Footer::read(&mut File::open(&whole).unwrap()).is_err());
        fs::remove_dir_all(tmp).unwrap();
    }
    #[test]
    fn names_stay_inside() {
        for bad in ["", "/a", "../a", "a/../../b", "C:/a", r"a\b", "a:stream"] {
            assert_eq!(safe(bad), None, "{bad}");
        }
        assert_eq!(safe("qml/QtQuick/qmldir"), Some("qml/QtQuick/qmldir".into()));
    }
}
