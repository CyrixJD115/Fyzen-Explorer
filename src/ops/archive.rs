//! libarchive via the system bsdtar. All outputs are staged on the destination
//! filesystem, so cancelling or rejecting an unsafe archive leaves no partial
//! files in the user's folder.
use super::*;
use std::{
    io::{BufRead, BufReader, Seek},
    process::{Command, Stdio},
    sync::mpsc,
};
use worker::Worker;

/// Releases carry one of their own. macOS and Windows bring bsdtar along, but
/// that of Windows cannot handle every name.
pub(super) fn bsdtar() -> PathBuf {
    #[cfg(test)]
    if let Some(named) = std::env::var_os("FYZEN_BSDTAR") {
        return named.into();
    }
    let own = std::env::current_exe().map(|p| p.with_file_name(if cfg!(windows) { "bsdtar.exe" } else { "bsdtar" }));
    if let Ok(own) = own
        && own.is_file()
    {
        return own;
    }
    if cfg!(windows) {
        let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        return Path::new(&system).join("System32").join("tar.exe");
    }
    if cfg!(target_os = "macos") {
        return "/usr/bin/bsdtar".into();
    }
    "bsdtar".into()
}
fn there(program: &Path) -> bool {
    let found = |p: &Path| p.metadata().is_ok_and(|m| sys::executable(p, &m));
    if program.is_absolute() {
        return found(program);
    }
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .any(|d| found(&d.join(program)))
}
pub fn compactadores() -> Value {
    static AVAILABLE: LazyLock<(bool, Vec<&str>)> = LazyLock::new(|| {
        if !there(&bsdtar()) {
            return (false, vec![]);
        }
        // Not every bsdtar was built with every filter. Ask it to pack nothing.
        let works = |switch: &str| {
            let mut cmd = sys::command(bsdtar());
            cmd.args(["-cf", "-", switch, "-T", "-"]).stdin(Stdio::null());
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
            cmd.status().is_ok_and(|s| s.success())
        };
        let usable = FORMATS.iter().filter(|f| cfg!(target_os = "linux") || works(f.2));
        (true, usable.map(|f| f.0).collect())
    });
    let (extract, formats) = &*AVAILABLE;
    let mut result = json!({"extrair":extract, "extensions":EXTENSIONS});
    for (key, ..) in FORMATS {
        result[*key] = json!(formats.contains(key));
    }
    result
}
// Public option, suffix, bsdtar switch and compression module (if applicable).
const FORMATS: &[(&str, &str, &str, &str)] = &[
    ("zip", ".zip", "--format=zip", "zip"),
    ("7z", ".7z", "--format=7zip", "7zip"),
    ("targz", ".tar.gz", "-z", "gzip"),
    ("tarxz", ".tar.xz", "-J", "xz"),
    ("tarzst", ".tar.zst", "--zstd", "zstd"),
    ("tar", ".tar", "--format=pax", ""),
];
pub(super) fn format(key: &str) -> Option<(&'static str, &'static str, &'static str)> {
    FORMATS.iter().find(|f| f.0 == key).map(|f| (f.1, f.2, f.3))
}
const EXTENSIONS: &[&str] = &[
    ".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst", ".tgz", ".tbz2", ".txz", ".tzst", ".tar", ".zip",
    ".7z", ".rar", ".gz", ".bz2", ".xz", ".zst", ".iso", ".jar", ".cpio",
];
pub(super) fn extension(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    EXTENSIONS.iter().copied().find(|s| lower.ends_with(s))
}
/// The program that unpacks a file which is only compressed. Where there is
/// none, bsdtar reads it as an archive of one file.
fn single(ext: &str) -> Option<&'static str> {
    match ext {
        ".gz" => Some("gzip"),
        ".bz2" => Some("bzip2"),
        ".xz" => Some("xz"),
        ".zst" => Some("zstd"),
        _ => None,
    }
}
fn input(path: &Path) -> io::Result<File> {
    // Supplying an open descriptor also pins the input across path replacements.
    if !valid_path(path) {
        return Err(err("Expected an absolute archive path"));
    }
    let file = sys::open_plain(path)?;
    if !file.metadata()?.is_file() {
        return Err(err("Archive must be a regular file"));
    }
    Ok(file)
}
fn diagnostic(mut errors: File, status: std::process::ExitStatus) -> io::Result<io::Error> {
    errors.rewind()?;
    let mut message = Vec::new();
    errors.take(1024).read_to_end(&mut message)?;
    let message = String::from_utf8_lossy(&message);
    let kind = match message.contains("Permission denied") {
        true => io::ErrorKind::PermissionDenied,
        false => io::ErrorKind::Other,
    };
    Ok(io::Error::new(
        kind,
        format!("{status}: {}", message.trim()),
    ))
}
/// A bounded, read-only listing for the preview worker. bsdtar escapes control
/// characters in names. Never feed these display strings back to an extractor.
pub(super) fn contents(path: &Path) -> io::Result<Value> {
    let file = input(path)?;
    let packed = size_text(file.metadata()?.len());
    let filename = name(path);
    let ext = extension(filename).ok_or_else(|| err("Unknown archive type"))?;
    if single(ext).is_some() {
        let member = &filename[..filename.len() - ext.len()];
        return Ok(
            json!({"entries":[{"path":member, "kind":"file","size":"—"}],
            "packed":packed,"unpacked":"—","truncated":false}),
        );
    }
    let errors = tempfile::tempfile()?;
    let mut child = sys::command(bsdtar())
        .args(["--numeric-owner", "-tvf", "-"])
        .env("LC_ALL", "C.UTF-8")
        .stdin(file)
        .stderr(errors.try_clone()?)
        .stdout(Stdio::piped())
        .spawn()?;
    let stdout = child.stdout.take().unwrap();
    let result = (|| -> io::Result<_> {
        let (tx, rx) = mpsc::sync_channel(4);
        thread::spawn(move || {
            let mut stream = stdout;
            loop {
                let mut buffer = vec![0; 16384];
                let part = stream.read(&mut buffer).map(|n| {
                    buffer.truncate(n);
                    buffer
                });
                let last = !matches!(&part, Ok(b) if !b.is_empty());
                if tx.send(part).is_err() || last {
                    break;
                }
            }
        });
        let mut bytes = Vec::new();
        let start = Instant::now();
        let truncated = loop {
            if crate::cancelled() || start.elapsed() > Duration::from_secs(20) {
                return Err(err("Archive preview cancelled or timed out"));
            }
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(Ok(part)) if part.is_empty() => break false,
                Ok(Ok(part)) => {
                    bytes.extend_from_slice(&part);
                    if bytes.len() >= 2 * 1024 * 1024 {
                        break true;
                    }
                }
                Ok(Err(e)) if e.kind() == io::ErrorKind::Interrupted => (),
                Ok(Err(e)) => return Err(e),
                Err(mpsc::RecvTimeoutError::Timeout) => (),
                Err(mpsc::RecvTimeoutError::Disconnected) => break false,
            }
        };
        Ok((bytes, truncated))
    })();
    if !matches!(result, Ok((_, false))) {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let (bytes, mut truncated) = result?;
    if !truncated && !status.success() {
        return Err(diagnostic(errors, status)?);
    }
    let fields =
        regex::Regex::new(r"^(\S)\S*\s+\d+\s+\S+\s+\S+\s+(\d+)\s+\S+\s+\S+\s+\S+ (.*)$").unwrap();
    let mut entries = Vec::new();
    let mut total: u64 = 0;
    for raw in BufReader::new(bytes.as_slice()).split(b'\n') {
        if entries.len() >= 2000 {
            truncated = true;
            break;
        }
        let raw = raw?;
        let line = String::from_utf8_lossy(&raw);
        let line = line.trim_end_matches('\r');
        let Some(parts) = fields.captures(line) else {
            if truncated {
                break;
            }
            return Err(err("Unable to read archive listing"));
        };
        let path = parts[3].strip_prefix("./").unwrap_or(&parts[3]);
        if path.is_empty() {
            continue;
        }
        let size = parts[2].parse().unwrap_or(0);
        total = total.saturating_add(size);
        let kind = match &parts[1] {
            "d" => "folder",
            "l" | "h" => "link",
            "-" => "file",
            _ => "special",
        };
        let unsafe_path = Path::new(path)
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::RootDir));
        entries.push(json!({"path":path,"kind":kind,"size":size_text(size),"unsafe":unsafe_path}));
    }
    Ok(json!({"entries":entries,"packed":packed,"unpacked":size_text(total),"truncated":truncated}))
}
fn parent_of(path: &Path) -> io::Result<&Path> {
    path.parent().ok_or_else(|| err("Missing output directory"))
}
fn execute(w: &Worker, cmd: &mut Command) -> io::Result<()> {
    let errors = tempfile::tempfile()?;
    let mut child = cmd
        .env("LC_ALL", "C.UTF-8")
        .stderr(errors.try_clone()?)
        .spawn()?;
    loop {
        if let Err(e) = w.check() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        if let Some(status) = child.try_wait()? {
            if !status.success() {
                return Err(diagnostic(errors, status)?);
            }
            return Ok(());
        }
        thread::sleep(Duration::from_millis(35))
    }
}
// bsdtar already protects against parent traversal and links encountered
// during extraction. Before publishing, reject special files and links that
// would point outside the newly extracted tree when it is moved into place.
fn validate_tree(w: &Worker, root: &Path, separate_roots: bool) -> io::Result<()> {
    let resolved = sys::real(root)?;
    for entry in walkdir::WalkDir::new(root).min_depth(1).follow_links(false) {
        w.check()?;
        let entry = entry?;
        let kind = entry.file_type();
        if kind.is_file() || kind.is_dir() {
            continue;
        }
        if !kind.is_symlink() {
            return Err(err("Archive contains a special file"));
        }
        let path = entry.path();
        let link = fs::read_link(path)?;
        let bound = if separate_roots {
            // Each top-level name can independently be renamed on conflict.
            resolved.join(path.strip_prefix(root).map_err(err)?.iter().next().unwrap())
        } else {
            resolved.clone()
        };
        if link.is_absolute() || !sys::real(path).is_ok_and(|p| p.starts_with(&bound)) {
            return Err(err("Archive contains an unsafe or broken symbolic link"));
        }
    }
    Ok(())
}
pub(super) fn run(w: &mut Worker, j: &Job) -> io::Result<()> {
    w.status["progresso"] = json!(-1);
    let first = &j.paths[0];
    let parent = first
        .parent()
        .ok_or_else(|| err("Missing parent directory"))?;
    let mut target = PathBuf::from(strval(&j.args[1]));
    if !target.as_os_str().is_empty() && !valid_path(&target) && target.parent().is_some() {
        return Err(err("Expected an absolute path"));
    }
    let mut cmd = sys::command(bsdtar());
    cmd.stdin(Stdio::null()).stdout(Stdio::null());
    if j.kind == "compactar" {
        let (suffix, switch, module) =
            format(strval(&j.args[2])).ok_or_else(|| err("Unknown format"))?;
        cmd.arg(switch);
        let mut options = Vec::new();
        if cfg!(windows) && module == "zip" {
            // Otherwise names are written in the old alphabet of DOS.
            options.push("zip:hdrcharset=UTF-8".to_owned());
        }
        if !module.is_empty() {
            let level = match strval(&j.args[3]) {
                "" | "normal" => None,
                "fast" => Some(1),
                "small" => Some(9),
                _ => return Err(err("Unknown compression level")),
            };
            if let Some(l) = level {
                options.push(format!("{module}:compression-level={l}"));
            }
        }
        if !options.is_empty() {
            cmd.arg("--options").arg(options.join(","));
        }
        if target.as_os_str().is_empty() {
            let base = if j.paths.len() == 1 {
                name(first)
            } else {
                tr("op.arquivoPadrao")
            };
            target = parent.join(format!("{base}{suffix}"));
        }
        if !valid_path(&target) {
            return Err(err("Invalid archive path"));
        }
        target = free(&target);
        w.current(&target);
        let dir = sys::real(&parent_of(&target)?)?;
        let mut base = parent;
        for src in &j.paths {
            if src.is_dir() && dir.starts_with(sys::real(src)?) {
                return Err(err(tr("erro.dentroDeSi")));
            }
            while !src.starts_with(base) {
                base = base.parent().ok_or_else(|| err("No common parent"))?
            }
        }
        let stage = tempfile::tempdir_in(dir)?;
        let output = stage.path().join("archive");
        cmd.current_dir(base).arg("-cf").arg(&output).arg("--");
        for p in &j.paths {
            // Prefix "./" to keep @filename, -C and similar names literal.
            cmd.arg(Path::new(".").join(p.strip_prefix(base).map_err(err)?));
        }
        w.publish(true);
        execute(w, &mut cmd)?;
        w.check()?;
        owner::hand_over(w, &output, parent_of(&target)?)?;
        rename_new(&output, &target)?;
        w.record(&target, None)?;
    } else {
        w.current(first);
        let filename = name(first);
        let ext = extension(filename).ok_or_else(|| err("Unknown archive type"))?;
        let mut base = filename[..filename.len() - ext.len()].to_string();
        if !valid_name(&base) {
            base = format!("{filename}.d")
        }
        let file = input(first)?;
        let new_folder = target.as_os_str().is_empty() || j.args[2] == "named";
        if target.as_os_str().is_empty() {
            target = free(&parent.join(&base))
        } else if j.args[2] == "named" {
            if !valid_path(&target) {
                return Err(err("Choose a name for the new folder"));
            }
            target = free(&target);
        }
        // A new directory appearing after free() must never turn a named
        // extraction into a merge. rename_new still checks for collisions.
        let existing = !new_folder && (j.args[2] == "direct" || target.is_dir());
        let dir = if existing {
            target.as_path()
        } else {
            target.parent().ok_or_else(|| err("Missing destination"))?
        };
        if j.args[2] == "direct" || j.args[2] == "named" {
            if !dir.is_dir() {
                return Err(err("Choose an existing destination folder"));
            }
        } else {
            make_dirs(dir)?;
        }
        let stage = tempfile::tempdir_in(dir)?;
        if let Some(program) = single(ext) {
            let output = File::create_new(stage.path().join(base))?;
            if there(Path::new(program)) {
                cmd = sys::command(program);
                cmd.arg("-dc").stdout(output);
            } else {
                cmd.args(["--format=raw", "-xOf", "-"]).stdout(output);
            }
        } else {
            cmd.current_dir(stage.path()).args([
                "-kx",
                "--no-same-owner",
                "--no-same-permissions",
                "--no-acls",
                "--no-xattrs",
                "--no-fflags",
                "-f",
                "-",
            ]);
        }
        cmd.stdin(file);
        w.publish(true);
        execute(w, &mut cmd)?;
        validate_tree(w, stage.path(), existing)?;
        owner::hand_over(w, stage.path(), dir)?;
        w.check()?;
        if existing {
            for entry in fs::read_dir(stage.path())? {
                let e = entry?;
                w.check()?;
                let dst = free(&target.join(e.file_name()));
                rename_new(&e.path(), &dst)?;
                if dst.to_str().is_some() {
                    w.record(&dst, None)?
                }
            }
        } else {
            rename_new(stage.path(), &target)?;
            w.record(&target, None)?;
        }
    }
    w.advance(j.paths.len() as u64, 0);
    Ok(())
}
