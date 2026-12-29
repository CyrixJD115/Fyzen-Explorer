//! polkit starts the helper. The socket is its standard input.
use super::*;
use nix::unistd::{Uid, User};
use std::{
    os::{
        fd::{AsFd, OwnedFd},
        unix::process::ExitStatusExt,
    },
    process::{Child, Command, Stdio},
};

pub use std::os::unix::net::UnixStream as Stream;

pub struct Helper(Child);
impl Helper {
    pub fn end(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
    /// Why it never answered.
    pub fn refused(&mut self) -> &'static str {
        let _ = self.0.kill();
        match self.0.wait().ok().and_then(|s| s.code()) {
            Some(126) => "admin.recusado",
            Some(127) => "admin.semAgente",
            _ => "admin.falhou",
        }
    }
    pub fn problem(&mut self) -> Option<String> {
        let status = self.0.wait().ok().filter(|s| !s.success())?;
        Some(format!("{:?}, signal {:?}", status.code(), status.signal()))
    }
}

pub fn start(program: &Path, _given_up: &dyn Fn() -> bool) -> Result<(Stream, Helper), &'static str> {
    // A pipe could be opened by any other program of this user through /proc.
    // A socket cannot.
    let (ours, theirs) = Stream::pair().map_err(|_| "admin.falhou")?;
    let child = Command::new("pkexec")
        .arg("--disable-internal-agent")
        .arg(program)
        .arg(FLAG)
        .stdin(OwnedFd::from(theirs))
        .stdout(Stdio::null())
        .spawn();
    Ok((ours, Helper(child.map_err(|_| "admin.semPolkit")?)))
}

/// In the helper: the socket, and who is on the other end.
pub fn accept(_args: &[String]) -> Result<(Stream, Who), String> {
    let asked_by = env::var("PKEXEC_UID")
        .ok()
        .and_then(|s| s.parse().ok())
        .and_then(|uid| User::from_uid(Uid::from_raw(uid)).ok().flatten());
    let (Some(user), true) = (asked_by, Uid::effective().is_root()) else {
        return Err("it needs pkexec".into());
    };
    let stdin = std::io::stdin().as_fd().try_clone_to_owned();
    let stream = stdin.map(Stream::from).map_err(|e| e.to_string())?;
    Ok((stream, (user.uid.as_raw(), user.gid.as_raw())))
}
