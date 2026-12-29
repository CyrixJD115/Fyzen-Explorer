//! Windows asks and starts the helper. It finds the window through a socket in
//! the user's own folder for temporary files.
use super::*;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use sys::windows::{failed, wide, wide_text};
use uds_windows::UnixListener;
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, HANDLE, WAIT_OBJECT_0},
        System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
        UI::{
            Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
            WindowsAndMessaging::SW_HIDE,
        },
    },
    core::{PCWSTR, w},
};

pub use uds_windows::UnixStream as Stream;

pub struct Helper(OwnedHandle);
impl Helper {
    fn over(&self, wait: u32) -> bool {
        // SAFETY: the process stays open for as long as this does.
        unsafe { WaitForSingleObject(HANDLE(self.0.as_raw_handle()), wait) == WAIT_OBJECT_0 }
    }
    // It has more rights than the window, which cannot end it. It ends by
    // itself with the socket.
    pub fn end(&mut self) {}
    pub fn refused(&mut self) -> &'static str {
        "admin.falhou"
    }
    pub fn problem(&mut self) -> Option<String> {
        self.over(INFINITE);
        let mut code = 0;
        // SAFETY: as above.
        let known = unsafe { GetExitCodeProcess(HANDLE(self.0.as_raw_handle()), &mut code) };
        (known.is_ok() && code != 0).then(|| format!("code {code}"))
    }
}

pub fn start(program: &Path, given_up: &dyn Fn() -> bool) -> Result<(Stream, Helper), &'static str> {
    let broken = |_| "admin.falhou";
    let dir = tempfile::Builder::new().prefix("fy").tempdir().map_err(broken)?;
    let door = dir.path().join("s");
    let listener = UnixListener::bind(&door).map_err(broken)?;
    listener.set_nonblocking(true).map_err(broken)?;
    let file = wide(program);
    let args = wide_text(&format!("{FLAG} \"{}\"", door.display()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: all texts end with a zero and outlive the call.
    if let Err(e) = unsafe { ShellExecuteExW(&mut info) } {
        let refused = failed(e).raw_os_error() == Some(ERROR_CANCELLED.0 as i32);
        return Err(if refused { "admin.recusado" } else { "admin.falhou" });
    }
    if info.hProcess.is_invalid() {
        return Err("admin.falhou");
    }
    // SAFETY: the handle was asked for, and nobody else closes it.
    let helper = Helper(unsafe { OwnedHandle::from_raw_handle(info.hProcess.0) });
    loop {
        if let Ok((stream, _)) = listener.accept() {
            stream.set_nonblocking(false).map_err(broken)?;
            return Ok((stream, helper));
        }
        if given_up() || helper.over(0) {
            return Err("admin.falhou");
        }
        thread::sleep(Duration::from_millis(40));
    }
}

/// In the helper: the socket. Whose files these are follows in the greeting.
pub fn accept(args: &[String]) -> Result<(Stream, ()), String> {
    let [door] = args else {
        return Err("it needs a socket".into());
    };
    if !sys::windows::is_elevated() {
        return Err("it needs an administrator".into());
    }
    sys::windows::use_privileges();
    let stream = Stream::connect(door).map_err(|e| e.to_string())?;
    Ok((stream, ()))
}
