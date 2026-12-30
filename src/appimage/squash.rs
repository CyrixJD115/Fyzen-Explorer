//! Just enough of squashfs 4 to read single files, with zlib or zstd inside.
//! Every number comes from a file that somebody else made, so each one is checked
//! before it is used, and nothing is ever larger than its limit.
use super::Files;
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
    rc::Rc,
};

const MAGIC: &[u8] = b"hsqs";
/// Tables are kept in blocks of this many bytes.
const META: usize = 8192;
/// No folder that matters here has a longer list.
const FOLDER: usize = 4 << 20;
const LINKS: usize = 16;
const NONE: u32 = u32::MAX;

fn short(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}
fn word(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}
fn long(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

#[derive(Clone, Copy)]
enum Packing {
    Zlib,
    Zstd,
}

pub struct Image {
    file: File,
    /// Where the disk image begins in the file.
    start: u64,
    block: usize,
    packing: Packing,
    root: u64,
    inodes: u64,
    folders: u64,
    fragments: u64,
    /// Blocks of the tables that were read, each with where the next one begins.
    tables: HashMap<u64, (Rc<Vec<u8>>, u64)>,
}

enum Node {
    Folder { block: u64, offset: usize, size: usize },
    File { start: u64, size: u64, fragment: u32, offset: usize, blocks: Vec<u32> },
    Link(String),
}

/// A place in one of the tables.
struct Cursor {
    block: u64,
    offset: usize,
}

/// Where the program ends and its image begins.
fn behind(file: &mut File) -> Option<u64> {
    let mut head = [0; 64];
    file.seek(SeekFrom::Start(0)).ok()?;
    file.read_exact(&mut head).ok()?;
    let (table, size, count) = match (head[4], head[5]) {
        (2, 1) => (long(&head, 0x28)?, short(&head, 0x3a)?, short(&head, 0x3c)?),
        (1, 1) => (word(&head, 0x20)?.into(), short(&head, 0x2e)?, short(&head, 0x30)?),
        _ => return None,
    };
    table.checked_add(u64::from(size) * u64::from(count))
}

impl Image {
    pub fn open(path: &Path) -> Option<Self> {
        let mut file = File::open(path).ok()?;
        let start = behind(&mut file)?;
        Self::at(&mut file, start).or_else(|| {
            // Some programs have more behind their table of sections.
            let mut bytes = Vec::new();
            file.seek(SeekFrom::Start(start)).ok()?;
            (&mut file).take(4 << 20).read_to_end(&mut bytes).ok()?;
            let places = bytes.windows(4).enumerate().filter(|(_, w)| *w == MAGIC).take(16);
            let places: Vec<u64> = places.map(|(i, _)| start + i as u64).collect();
            places.into_iter().find_map(|at| Self::at(&mut file, at))
        })
    }
    fn at(file: &mut File, start: u64) -> Option<Self> {
        let mut head = [0; 96];
        file.seek(SeekFrom::Start(start)).ok()?;
        file.read_exact(&mut head).ok()?;
        let block = word(&head, 12)? as usize;
        if !head.starts_with(MAGIC) || short(&head, 28)? != 4 || !block.is_power_of_two() || !(4096..=1 << 20).contains(&block) {
            return None;
        }
        Some(Self {
            file: file.try_clone().ok()?,
            start,
            block,
            packing: match short(&head, 20)? {
                1 => Packing::Zlib,
                6 => Packing::Zstd,
                _ => return None,
            },
            root: long(&head, 32)?,
            inodes: long(&head, 64)?,
            folders: long(&head, 72)?,
            fragments: long(&head, 80)?,
            tables: HashMap::new(),
        })
    }

    fn raw(&mut self, at: u64, size: usize) -> Option<Vec<u8>> {
        self.file.seek(SeekFrom::Start(self.start.checked_add(at)?)).ok()?;
        let mut bytes = vec![0; size];
        self.file.read_exact(&mut bytes).ok()?;
        Some(bytes)
    }
    fn unpack(&self, bytes: &[u8], limit: usize) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        // One byte more than allowed tells a block that is too long.
        let room = limit as u64 + 1;
        match self.packing {
            Packing::Zlib => flate2::read::ZlibDecoder::new(bytes).take(room).read_to_end(&mut out).ok()?,
            Packing::Zstd => ruzstd::decoding::StreamingDecoder::new(bytes).ok()?.take(room).read_to_end(&mut out).ok()?,
        };
        (out.len() <= limit).then_some(out)
    }

    /// A block of a table, and where the next one begins.
    fn table(&mut self, at: u64) -> Option<(Rc<Vec<u8>>, u64)> {
        if let Some((bytes, next)) = self.tables.get(&at) {
            return Some((bytes.clone(), *next));
        }
        let head = short(&self.raw(at, 2)?, 0)?;
        let size = usize::from(head & 0x7fff);
        let mut bytes = self.raw(at.checked_add(2)?, size)?;
        if head & 0x8000 == 0 {
            bytes = self.unpack(&bytes, META)?;
        }
        if bytes.is_empty() || bytes.len() > META {
            return None;
        }
        let found = (Rc::new(bytes), at + 2 + size as u64);
        if self.tables.len() >= 256 {
            self.tables.clear();
        }
        self.tables.insert(at, found.clone());
        Some(found)
    }
    fn take(&mut self, from: &mut Cursor, size: usize) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        while out.len() < size {
            let (bytes, next) = self.table(from.block)?;
            let part = bytes.get(from.offset..)?;
            let part = &part[..part.len().min(size - out.len())];
            out.extend(part);
            from.offset += part.len();
            if from.offset == bytes.len() {
                *from = Cursor { block: next, offset: 0 };
            }
        }
        Some(out)
    }

    fn node(&mut self, id: u64) -> Option<Node> {
        let mut at = Cursor { block: self.inodes.checked_add(id >> 16)?, offset: (id & 0xffff) as usize };
        let head = self.take(&mut at, 16)?;
        let kind = short(&head, 0)?;
        Some(match kind {
            1 => {
                let b = self.take(&mut at, 16)?;
                // An empty folder still counts three bytes.
                Node::Folder {
                    block: word(&b, 0)?.into(),
                    offset: short(&b, 10)?.into(),
                    size: usize::from(short(&b, 8)?).saturating_sub(3),
                }
            }
            8 => {
                let b = self.take(&mut at, 24)?;
                Node::Folder {
                    block: word(&b, 8)?.into(),
                    offset: short(&b, 18)?.into(),
                    size: (word(&b, 4)? as usize).saturating_sub(3),
                }
            }
            2 | 9 => {
                let (start, size, fragment, offset) = if kind == 2 {
                    let b = self.take(&mut at, 16)?;
                    (word(&b, 0)?.into(), word(&b, 12)?.into(), word(&b, 4)?, word(&b, 8)?)
                } else {
                    let b = self.take(&mut at, 40)?;
                    (long(&b, 0)?, long(&b, 8)?, word(&b, 28)?, word(&b, 32)?)
                };
                if size > super::ICON as u64 {
                    return None;
                }
                let block = self.block as u64;
                let count = if fragment == NONE { size.div_ceil(block) } else { size / block };
                let list = self.take(&mut at, count as usize * 4)?;
                let blocks = (0..count as usize).filter_map(|i| word(&list, i * 4)).collect();
                Node::File { start, size, fragment, offset: offset as usize, blocks }
            }
            3 | 10 => {
                let size = word(&self.take(&mut at, 8)?, 4)? as usize;
                if size > 4096 {
                    return None;
                }
                Node::Link(String::from_utf8(self.take(&mut at, size)?).ok()?)
            }
            _ => return None,
        })
    }

    fn list(&mut self, folder: &Node) -> Option<Vec<(String, u64)>> {
        let Node::Folder { block, offset, size } = *folder else { return None };
        if size > FOLDER {
            return None;
        }
        let mut at = Cursor { block: self.folders.checked_add(block)?, offset };
        let bytes = self.take(&mut at, size)?;
        let (mut names, mut i) = (Vec::new(), 0);
        while i < bytes.len() {
            let count = word(&bytes, i)?;
            let block = u64::from(word(&bytes, i + 4)?);
            i += 12;
            if count >= 256 {
                return None;
            }
            for _ in 0..=count {
                let size = usize::from(short(&bytes, i + 6)?) + 1;
                let name = bytes.get(i + 8..i + 8 + size)?;
                let id = block << 16 | u64::from(short(&bytes, i)?);
                names.push((String::from_utf8_lossy(name).into_owned(), id));
                i += 8 + size;
            }
        }
        Some(names)
    }

    fn contents(&mut self, node: Node, limit: usize) -> Option<Vec<u8>> {
        let Node::File { start, size, fragment, offset, blocks } = node else { return None };
        let size = usize::try_from(size).ok().filter(|s| *s <= limit)?;
        let mut out = Vec::new();
        let mut at = start;
        for packed in blocks {
            let want = self.block.min(size - out.len());
            let part = self.data(at, packed, want)?;
            at = at.checked_add(u64::from(packed & 0xff_ffff))?;
            out.extend(part.get(..want)?);
        }
        if out.len() < size {
            if fragment == NONE {
                return None;
            }
            // The ends of small files share blocks. Two tables lead to each block.
            let row = u64::from(fragment);
            let place = long(&self.raw(self.fragments.checked_add(row / 512 * 8)?, 8)?, 0)?;
            let mut place = Cursor { block: place, offset: (row % 512) as usize * 16 };
            let row = self.take(&mut place, 16)?;
            let shared = self.data(long(&row, 0)?, word(&row, 8)?, self.block)?;
            out.extend(shared.get(offset..offset.checked_add(size - out.len())?)?);
        }
        Some(out)
    }
    fn data(&mut self, at: u64, packed: u32, want: usize) -> Option<Vec<u8>> {
        let size = (packed & 0xff_ffff) as usize;
        if size == 0 {
            return Some(vec![0; want]);
        }
        if size > self.block {
            return None;
        }
        let bytes = self.raw(at, size)?;
        if packed & 1 << 24 != 0 { Some(bytes) } else { self.unpack(&bytes, self.block) }
    }

    /// Walk to a file. Links are followed inside the image and never out of it.
    fn find(&mut self, path: &str) -> Option<Node> {
        let mut todo: Vec<String> = path.split('/').rev().map(str::to_owned).collect();
        let mut trail = vec![self.root];
        let mut links = 0;
        while let Some(part) = todo.pop() {
            match &part[..] {
                "" | "." => continue,
                ".." => {
                    trail.pop();
                    if trail.is_empty() {
                        return None;
                    }
                    continue;
                }
                _ => {}
            }
            let folder = self.node(*trail.last()?)?;
            let (_, id) = self.list(&folder)?.into_iter().find(|(name, _)| *name == part)?;
            if let Node::Link(target) = self.node(id)? {
                links += 1;
                // An absolute link means a file of the computer, not of the image.
                if links > LINKS || target.starts_with('/') {
                    return None;
                }
                todo.extend(target.split('/').rev().map(str::to_owned));
            } else {
                trail.push(id);
            }
        }
        self.node(*trail.last()?)
    }
}

impl Files for Image {
    fn root(&mut self) -> Vec<String> {
        let list = self.node(self.root).and_then(|root| self.list(&root));
        list.unwrap_or_default().into_iter().map(|(name, _)| name).collect()
    }
    fn read(&mut self, path: &str, limit: usize) -> Option<Vec<u8>> {
        let node = self.find(path)?;
        self.contents(node, limit)
    }
}
