//! macOS asks for the password and starts the helper. It finds the window
//! through a socket in a folder that only this user can enter.
use super::*;
use nix::unistd::Uid;
use std::{
    io::Read,
    os::unix::net::UnixListener,
    process::{Child, Command, Stdio},
};

pub use std::os::unix::net::UnixStream as Stream;

const SCRIPT: [&str; 3] = [
    "on run argv",
    "do shell script (quoted form of item 1 of argv) & \" --admin-helper \" & (quoted form of item 2 of argv) with prompt (item 3 of argv) with administrator privileges",
    "end run",
];

pub struct Helper(Child);
impl Helper {
    pub fn end(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
    /// Why it never answered.
    pub fn refused(&mut self) -> &'static str {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let mut said = String::new();
        if let Some(mut errors) = self.0.stderr.take() {
            let _ = errors.read_to_string(&mut said);
        }
        // userCanceledErr
        if said.contains("-128") {
            return "admin.recusado";
        }
        eprint!("{said}");
        "admin.falhou"
    }
    pub fn problem(&mut self) -> Option<String> {
        let status = self.0.wait().ok().filter(|s| !s.success())?;
        Some(status.to_string())
    }
}

pub fn start(program: &Path, given_up: &dyn Fn() -> bool) -> Result<(Stream, Helper), &'static str> {
    let failed = |_| "admin.falhou";
    let dir = tempfile::Builder::new().prefix("fyzen").tempdir().map_err(failed)?;
    let door = dir.path().join("s");
    let listener = UnixListener::bind(&door).map_err(failed)?;
    listener.set_nonblocking(true).map_err(failed)?;
    let mut cmd = Command::new("osascript");
    for line in SCRIPT {
        cmd.arg("-e").arg(line);
    }
    let child = cmd
        .arg(program)
        .arg(&door)
        .arg(tr("admin.pedido"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn();
    let mut helper = Helper(child.map_err(|_| "admin.semPolkit")?);
    loop {
        if let Ok((stream, _)) = listener.accept() {
            stream.set_nonblocking(false).map_err(failed)?;
            let root = nix::unistd::getpeereid(&stream).is_ok_and(|(uid, _)| uid.is_root());
            if root {
                return Ok((stream, helper));
            }
        }
        if given_up() || !matches!(helper.0.try_wait(), Ok(None)) {
            return Err(helper.refused());
        }
        thread::sleep(Duration::from_millis(40));
    }
}

/// In the helper: the socket, and who is on the other end. That much comes from
/// the system rather than from the window.
pub fn accept(args: &[String]) -> Result<(Stream, Who), String> {
    let [door] = args else {
        return Err("it needs a socket".into());
    };
    if !Uid::effective().is_root() {
        return Err("it needs an administrator".into());
    }
    let stream = Stream::connect(door).map_err(|e| e.to_string())?;
    let (uid, gid) = nix::unistd::getpeereid(&stream).map_err(|e| e.to_string())?;
    Ok((stream, (uid.as_raw(), gid.as_raw())))
}
