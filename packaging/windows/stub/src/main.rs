//! Holds the whole folder of Fyzen. As setup it unpacks to a temporary place and
//! starts setup from there. As the portable program it unpacks once for every
//! version and starts Fyzen from there each time.
#![windows_subsystem = "windows"]
mod format;
#[cfg(windows)]
mod splash;

#[cfg(not(windows))]
fn main() {
    eprintln!("This program is for Windows.");
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    windows::start()
}

#[cfg(windows)]
mod windows {
    use crate::{
        format::{Footer, Mode, unpack},
        splash::{Splash, complain},
    };
    use ::windows::{
        Win32::{
            Foundation::{HWND, LPARAM},
            System::{
                Console::{ATTACH_PARENT_PROCESS, AttachConsole},
                LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories},
            },
            UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible},
        },
        core::BOOL,
    };
    use std::{
        env, fs, io,
        io::{BufReader, Read, Seek, SeekFrom},
        path::{Path, PathBuf},
        process::{Command, ExitCode, ExitStatus},
        sync::{Arc, atomic::{AtomicU64, Ordering}},
        thread,
        time::{Duration, SystemTime, UNIX_EPOCH},
    };

    const PROGRAM: &str = "fyzen-explorer.exe";

    pub fn start() -> ExitCode {
        // SAFETY: no pointers. Downloads often lie next to files of others, so no
        // library may come from beside this program.
        unsafe {
            let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
        let quiet = env::args_os().any(|a| ["--quiet", "--version", "-V", "--help", "-h"].iter().any(|q| a == *q));
        match run(quiet) {
            Ok(status) => ExitCode::from(status.code().unwrap_or(1).clamp(0, 255) as u8),
            Err(e) => {
                eprintln!("Fyzen Explorer: {e}");
                if !quiet {
                    complain(&e.to_string());
                }
                ExitCode::FAILURE
            }
        }
    }
    fn run(quiet: bool) -> io::Result<ExitStatus> {
        let own = env::current_exe()?;
        let mut file = fs::File::open(&own)?;
        let footer = Footer::read(&mut file)?;
        file.seek(SeekFrom::Start(footer.start))?;
        let stream = BufReader::with_capacity(1 << 20, file.take(footer.length));
        match footer.mode {
            Mode::Setup => setup(stream, &footer, quiet),
            Mode::Portable => portable(stream, &footer, &own, quiet),
        }
    }
    fn number() -> u64 {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() as u64;
        now ^ u64::from(std::process::id()) << 40
    }
    /// Unpack with the picture on the screen, unless it is done before that.
    fn open_up(stream: impl Read + Send + 'static, footer: &Footer, to: &Path, patience: u64, quiet: bool) -> io::Result<Option<Splash>> {
        let done = Arc::new(AtomicU64::new(0));
        let (writer, folder, footer) = (done.clone(), to.to_owned(), *footer);
        let work = thread::spawn(move || unpack(stream, &footer, &folder, |n| writer.store(n, Ordering::Relaxed)));
        let begun = std::time::Instant::now();
        let mut splash = None;
        while !work.is_finished() {
            if splash.is_none() && !quiet && begun.elapsed() >= Duration::from_millis(patience) {
                splash = Splash::open();
            }
            if let Some(s) = &mut splash {
                s.show(done.load(Ordering::Relaxed) as f32 / footer.total.max(1) as f32);
            }
            thread::sleep(Duration::from_millis(12));
        }
        work.join().map_err(|_| io::Error::other("Unpacking stopped"))??;
        if let Some(s) = &mut splash {
            s.finish();
        }
        Ok(splash)
    }
    /// Whether a program has a window on the screen yet.
    fn has_window(process: u32) -> bool {
        unsafe extern "system" fn look(window: HWND, wanted: LPARAM) -> BOOL {
            let mut owner = 0;
            // SAFETY: owner outlives the call.
            unsafe { GetWindowThreadProcessId(window, Some(&mut owner)) };
            // SAFETY: only asks.
            let found = owner as isize == wanted.0 && unsafe { IsWindowVisible(window) }.as_bool();
            // Going on means it was not this one.
            BOOL::from(!found)
        }
        // SAFETY: the function above fits. Ending early is reported as an error.
        unsafe { EnumWindows(Some(look), LPARAM(process as isize)) }.is_err()
    }
    fn launch(mut cmd: Command, splash: Option<Splash>) -> io::Result<ExitStatus> {
        let mut child = cmd.spawn()?;
        if let Some(mut splash) = splash {
            // Stay until the window of Fyzen can take over.
            for _ in 0..400 {
                if has_window(child.id()) || child.try_wait()?.is_some() {
                    break;
                }
                splash.show(1.0);
                thread::sleep(Duration::from_millis(15));
            }
            splash.close();
        }
        child.wait()
    }

    fn setup(stream: impl Read + Send + 'static, footer: &Footer, quiet: bool) -> io::Result<ExitStatus> {
        let folder = env::temp_dir().join(format!("fyzen-setup-{:016x}", number()));
        fs::create_dir_all(&folder)?;
        let result = open_up(stream, footer, &folder, 0, quiet).and_then(|splash| {
            let mut cmd = Command::new(folder.join(PROGRAM));
            let args: Vec<_> = env::args_os().skip(1).collect();
            if !args.iter().any(|a| a == "--setup") {
                cmd.args(["--setup", "install"]);
            }
            // Not from inside of the folder, which is deleted afterwards.
            cmd.args(args).current_dir(env::temp_dir());
            launch(cmd, splash)
        });
        for _ in 0..20 {
            if fs::remove_dir_all(&folder).is_ok() || !folder.exists() {
                break;
            }
            thread::sleep(Duration::from_millis(150));
        }
        result
    }

    fn portable(stream: impl Read + Send + 'static, footer: &Footer, own: &Path, quiet: bool) -> io::Result<ExitStatus> {
        let base = env::var_os("LOCALAPPDATA").map_or_else(env::temp_dir, PathBuf::from);
        let base = base.join("Fyzen Explorer").join("portable");
        let folder = base.join(format!("{:016x}", footer.id));
        let mut splash = None;
        // The folder gets its name when everything is in it, so one that broke
        // off is never used.
        if !folder.join(PROGRAM).is_file() {
            fs::create_dir_all(&base)?;
            let new = base.join(format!("new-{:016x}", number()));
            let result = open_up(stream, footer, &new, 250, quiet);
            let result = result.and_then(|s| match fs::rename(&new, &folder) {
                // Another window did the same at the same time.
                Err(_) if folder.join(PROGRAM).is_file() => Ok(s),
                other => other.map(|()| s),
            });
            if new.exists() {
                let _ = fs::remove_dir_all(&new);
            }
            splash = result?;
            forget_others(&base, &folder);
        }
        let mut cmd = Command::new(folder.join(PROGRAM));
        cmd.args(env::args_os().skip(1));
        // With this folder beside the program, settings travel with it.
        if let Some(data) = own.parent().map(|p| p.join("Fyzen Explorer Data"))
            && data.is_dir()
            && env::var_os("FYZEN_PROFILE").is_none()
        {
            cmd.env("FYZEN_PROFILE", data);
        }
        launch(cmd, splash)
    }
    /// Older versions go, unless one of them runs: then its folder cannot be
    /// renamed. What another window unpacks right now is not a day old.
    fn forget_others(base: &Path, current: &Path) {
        for entry in fs::read_dir(base).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let fresh = entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|age| age.as_secs() < 86400));
            if path == current || name.starts_with("new-") && fresh {
                continue;
            }
            let old = base.join(format!("new-old-{:016x}", number()));
            if fs::rename(&path, &old).is_ok() {
                let _ = fs::remove_dir_all(old);
            }
        }
    }
}
