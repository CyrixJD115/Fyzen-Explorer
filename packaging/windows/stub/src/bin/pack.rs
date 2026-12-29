//! pack STUB FOLDER OUT setup|portable: put a folder behind the stub.
#[path = "../format.rs"]
mod format;
use format::{Footer, Mode, write};
use std::{env, fs, io::Write, path::Path};

fn files(dir: &Path, prefix: &str, list: &mut Vec<(String, std::path::PathBuf)>) -> std::io::Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = format!("{prefix}{}", entry.file_name().to_str().expect("name in UTF-8"));
        if entry.file_type()?.is_dir() {
            files(&entry.path(), &format!("{name}/"), list)?;
        } else {
            list.push((name, entry.path()));
        }
    }
    Ok(())
}
fn main() -> std::io::Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [stub, folder, out, mode] = &args[..] else {
        eprintln!("Usage: pack STUB FOLDER OUT setup|portable");
        std::process::exit(2);
    };
    let mode = if mode == "setup" { Mode::Setup } else { Mode::Portable };
    let mut list = Vec::new();
    files(Path::new(folder), "", &mut list)?;
    // The same kinds together: they have more in common.
    list.sort_by_key(|(name, _)| (name.rsplit_once('.').map(|n| n.1.to_owned()), name.clone()));
    let mut packed = Vec::new();
    let (count, total) = write(&list, &mut packed, 19)?;
    let id = packed.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3));
    let stub = fs::read(stub)?;
    let footer = Footer { start: stub.len() as u64, length: packed.len() as u64, total, files: count, id, mode };
    let mut file = fs::File::create(out)?;
    for part in [&stub, &packed, &footer.bytes()] {
        file.write_all(part)?;
    }
    println!("{out}: {count} files, {} MB in {} MB", total >> 20, (stub.len() + packed.len()) >> 20);
    Ok(())
}
