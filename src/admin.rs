//! Administrator rights. The window never has them: the system starts this same
//! program as a small helper without a window, after asking for a password, and
//! the two talk over a private socket that ends with the window.
//!
//! Requests are lines of JSON: `[id, method, args]`, or `[id]` to cancel one.
//! The helper answers `[id, "part" | "ok" | "err", value]`.
use crate::{ops, sys, tr};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::HashMap,
    env,
    io::{BufRead, BufReader, Write},
    net::Shutdown,
    path::Path,
    process::ExitCode,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError, Sender},
    },
    thread,
    time::Duration,
};

#[cfg_attr(target_os = "linux", path = "admin/linux.rs")]
#[cfg_attr(target_os = "macos", path = "admin/macos.rs")]
#[cfg_attr(windows, path = "admin/windows.rs")]
mod launch;
use launch::Stream;

pub const FLAG: &str = "--admin-helper";
/// Operations of the helper are numbered from here, so an id tells whose it is.
const FIRST: u64 = 1 << 30;
/// What only looks. These run side by side; everything else waits its turn.
const READS: &[&str] = &[
    "tab.location",
    "tab.scan",
    "tab.search",
    "tab.count",
    "tab.children",
    "tab.fronts",
    "detalhes",
    "detalhesSelecao",
    "propriedades",
    "propriedadesVarias",
    "previa",
    "completarCaminho",
    "prefixoComum",
    "archiveContents",
    "sameDevice",
    "posse",
];
/// Parsers of file contents only run as root for files the user cannot read.
const CONTENTS: &[&str] = &["previa", "archiveContents"];
/// Where the user's trash, folders and templates are.
const PLACES: &[&str] = &[
    "HOME",
    "XDG_DATA_HOME",
    "XDG_CONFIG_HOME",
    "XDG_CACHE_HOME",
    "FYZEN_PROFILE",
    "FYZEN_TRASH",
];

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn send(stream: &Mutex<Stream>, message: &Value) -> bool {
    let mut line = message.to_string();
    line.push('\n');
    lock(stream).write_all(line.as_bytes()).is_ok()
}

// The person at the window. In the helper this is who asked for the rights.
#[cfg(unix)]
type Who = (u32, u32);
#[cfg(windows)]
type Who = String;
static ASKED_BY: OnceLock<Who> = OnceLock::new();

pub fn elevated() -> bool {
    ASKED_BY.get().is_some()
}
#[cfg(unix)]
pub fn user() -> (u32, u32) {
    ASKED_BY.get().copied().unwrap_or_else(|| {
        use rustix::process::{getgid, getuid};
        (getuid().as_raw(), getgid().as_raw())
    })
}
/// Something root creates belongs to the owner of the folder it is in, so an
/// administrator does not leave files behind that their owner cannot delete.
#[cfg(windows)]
pub fn adopt(_path: &Path) {
    // The rights of a new file already come from its folder.
}
/// The number of the account, as Windows writes it.
#[cfg(windows)]
pub fn sid() -> &'static str {
    static OWN: OnceLock<String> = OnceLock::new();
    ASKED_BY
        .get()
        .unwrap_or_else(|| OWN.get_or_init(|| sys::windows::own_sid().unwrap_or_default()))
}
#[cfg(unix)]
pub fn adopt(path: &Path) {
    use std::os::unix::fs::MetadataExt;
    if elevated()
        && let Some(parent) = path.parent().and_then(|p| p.metadata().ok())
    {
        let _ = std::os::unix::fs::lchown(path, Some(parent.uid()), Some(parent.gid()));
    }
}

// ---- The window's side ----

type Reply = Result<Value, String>;
enum Answer {
    Part(Value),
    End(Reply),
}
struct Link {
    stream: Mutex<Stream>,
    // None once the helper is gone, so that nobody waits for it any more.
    waiting: Mutex<Option<HashMap<u64, Sender<Answer>>>>,
    next: AtomicU64,
}
static LINK: Mutex<Option<Arc<Link>>> = Mutex::new(None);
static MODE: AtomicBool = AtomicBool::new(false);

fn link() -> Option<Arc<Link>> {
    lock(&LINK).clone()
}
impl Link {
    fn request(&self, method: &str, args: &Value) -> Reply {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        match lock(&self.waiting).as_mut() {
            Some(waiting) => waiting.insert(id, tx),
            None => return Err(tr("admin.perdido").into()),
        };
        if !send(&self.stream, &json!([id, method, args])) {
            return Err(tr("admin.perdido").into());
        }
        loop {
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(Answer::Part(value)) => crate::partial(value),
                Ok(Answer::End(reply)) => return reply,
                Err(RecvTimeoutError::Disconnected) => return Err(tr("admin.perdido").into()),
                Err(RecvTimeoutError::Timeout) if crate::cancelled() => {
                    send(&self.stream, &json!([id]));
                    if let Some(waiting) = lock(&self.waiting).as_mut() {
                        waiting.remove(&id);
                    }
                    return Err("Cancelled".into());
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
    fn answer(&self, line: &str) {
        let Ok(mut message) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let value = message[2].take();
        let Some(id) = message[0].as_u64() else {
            return;
        };
        let mut waiting = lock(&self.waiting);
        let Some(waiting) = waiting.as_mut() else {
            return;
        };
        if message[1] == "part" {
            if let Some(tx) = waiting.get(&id) {
                let _ = tx.send(Answer::Part(value));
            }
        } else if let Some(tx) = waiting.remove(&id) {
            let _ = tx.send(Answer::End(if message[1] == "ok" {
                Ok(value)
            } else {
                Err(value.as_str().unwrap_or_default().into())
            }));
        }
    }
}

/// What the window and the thread that waits for the helper share, until the
/// helper is there or nobody wants it any more.
#[derive(Default)]
struct Pending {
    given_up: AtomicBool,
    stream: Mutex<Option<Stream>>,
}
impl Pending {
    fn give_up(&self) {
        self.given_up.store(true, Ordering::Release);
        if let Some(stream) = &*lock(&self.stream) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
    fn given_up(&self) -> bool {
        self.given_up.load(Ordering::Acquire)
    }
}

// Runs for as long as the helper does. pkexec asks the kernel to end it along
// with the thread that started it, so a pool thread must not be that one.
fn session(pending: Arc<Pending>, ready: Sender<Result<(), String>>) {
    let fail = |key: &str| {
        let _ = ready.send(Err(tr(key).into()));
    };
    let program = sys::program().ok().filter(|p| p.is_file());
    let Some(program) = program else {
        return fail("admin.falhou");
    };
    let (ours, mut child) = match launch::start(&program, &|| pending.given_up()) {
        Ok(started) => started,
        Err(key) => return fail(key),
    };
    let (Ok(stream), Ok(hangup)) = (ours.try_clone(), ours.try_clone()) else {
        return fail("admin.falhou");
    };
    let stream = Mutex::new(stream);
    *lock(&pending.stream) = Some(hangup);
    if pending.given_up() {
        pending.give_up()
    }
    let mut places: serde_json::Map<_, _> = PLACES
        .iter()
        .filter_map(|key| Some((key.to_string(), json!(env::var(key).ok()?))))
        .collect();
    places.insert("HOME".into(), json!(sys::home()));
    #[allow(unused_mut)]
    let mut hello = json!({"version":env!("CARGO_PKG_VERSION"),"env":places});
    #[cfg(windows)]
    {
        hello["sid"] = json!(sid());
    }
    send(&stream, &hello);
    let mut lines = BufReader::new(ours).lines();
    match lines.next() {
        Some(Ok(hello)) if hello == "\"ready\"" => {}
        Some(Ok(_)) => {
            child.end();
            return fail("admin.atualizado");
        }
        _ => return fail(child.refused()),
    }
    *lock(&pending.stream) = None;
    let link = Arc::new(Link {
        stream,
        waiting: Mutex::new(Some(HashMap::new())),
        next: AtomicU64::new(1),
    });
    *lock(&LINK) = Some(link.clone());
    let _ = ready.send(Ok(()));
    for line in lines.map_while(Result::ok) {
        link.answer(&line);
    }
    MODE.store(false, Ordering::Release);
    *lock(&LINK) = None;
    *lock(&link.waiting) = None;
    if let Some(problem) = child.problem() {
        eprintln!("fyzen-explorer: administrator helper ended ({problem})");
    }
}

fn start() -> Reply {
    if link().is_some() {
        return Ok(json!(true));
    }
    let pending = Arc::new(Pending::default());
    let (tx, rx) = mpsc::channel();
    let waiting = pending.clone();
    thread::spawn(move || session(waiting, tx));
    loop {
        match rx.recv_timeout(Duration::from_millis(80)) {
            Ok(reply) => return reply.map(|()| json!(true)),
            Err(RecvTimeoutError::Timeout) if crate::cancelled() => {
                pending.give_up();
                return Err("Cancelled".into());
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(tr("admin.falhou").into()),
        }
    }
}
fn stop() {
    MODE.store(false, Ordering::Release);
    if let Some(link) = lock(&LINK).take() {
        let _ = lock(&link.stream).shutdown(Shutdown::Both);
    }
}

// The window shows one queue. Keep the last word of both, and merge them.
thread_local! {
    static QUEUES: RefCell<[Value; 2]> = const { RefCell::new([Value::Null, Value::Null]) };
}
fn events(reply: Reply) -> Vec<Value> {
    match reply {
        Ok(Value::Array(events)) => events,
        _ => vec![],
    }
}
fn newest_undo(queues: &[Value; 2]) -> usize {
    let when = |q: &Value| q[3]["quando"].as_u64().unwrap_or(0);
    usize::from(when(&queues[1]) > when(&queues[0]))
}
fn merged(queues: &[Value; 2]) -> Value {
    if queues[1].is_null() {
        return queues[0].clone();
    }
    let mut rows: Vec<Value> = queues
        .iter()
        .flat_map(|q| q[1].as_array().cloned().unwrap_or_default())
        .collect();
    rows.sort_by_key(|r| r["quando"].as_u64());
    json!([
        "operations",
        rows,
        queues.iter().any(|q| q[2] == true),
        queues[newest_undo(queues)][3]
    ])
}
fn poll() -> Reply {
    let local = events(crate::local("poll", &Value::Null));
    let link = link();
    let remote = link
        .as_ref()
        .map(|l| events(l.request("poll", &Value::Null)))
        .unwrap_or_default();
    QUEUES.with_borrow_mut(|queues| {
        let mut out = vec![];
        let mut changed = false;
        if link.is_none() && !queues[1].is_null() {
            queues[1] = Value::Null;
            changed = true;
        }
        for (side, list) in [local, remote].into_iter().enumerate() {
            for event in list {
                if event[0] == "operations" {
                    queues[side] = event;
                    changed = true;
                } else {
                    out.push(event)
                }
            }
        }
        if changed {
            out.insert(0, merged(queues))
        }
        Ok(Value::Array(out))
    })
}

/// Decide who answers. None leaves the call to this process.
pub fn route(method: &str, args: &Value) -> Option<Reply> {
    if elevated() {
        return None;
    }
    match method {
        "poll" => return Some(poll()),
        "admin.start" => return Some(start()),
        "admin.stop" => {
            stop();
            return Some(Ok(Value::Null));
        }
        "admin.state" => return Some(Ok(json!(link().is_some()))),
        "admin.mode" => {
            let on = args[0] == true && link().is_some();
            MODE.store(on, Ordering::Release);
            return Some(Ok(json!(on)));
        }
        "admin.run" => {
            return Some(match link() {
                Some(link) => link.request(args[0].as_str().unwrap_or_default(), &args[1]),
                None => Err(tr("admin.perdido").into()),
            });
        }
        _ => {}
    }
    let link = link()?;
    match method {
        "cancelar" | "resolverConflito" => {
            return (args[0].as_u64()? >= FIRST).then(|| link.request(method, args));
        }
        "limparConcluidas" => {
            let _ = link.request(method, args);
            return None;
        }
        "desfazer" => {
            let admin = QUEUES.with_borrow(newest_undo) == 1;
            return admin.then(|| link.request(method, args));
        }
        _ => {}
    }
    if !MODE.load(Ordering::Acquire) {
        return None;
    }
    if !READS.contains(&method) {
        return ops::known(method).then(|| link.request(method, args));
    }
    if CONTENTS.contains(&method) {
        let path = Path::new(args[0].as_str().unwrap_or_default());
        if sys::readable(path, path.is_dir()) {
            return None;
        }
    }
    let reply = link.request(method, args);
    // Some mounts, FUSE among them, only let in the user who made them.
    let denied = match &reply {
        Ok(value) => value["negado"] == true,
        Err(message) => message == tr("erro.semPermissao") || lock(&link.waiting).is_none(),
    };
    (!denied).then_some(reply)
}

// ---- The helper's side ----

struct Request {
    id: u64,
    stop: Arc<AtomicBool>,
    out: Arc<Mutex<Stream>>,
}
thread_local! {
    static REQUEST: RefCell<Option<Request>> = const { RefCell::new(None) };
}
/// Whether the window gave up on this request. None outside the helper.
pub fn cancelled() -> Option<bool> {
    REQUEST.with_borrow(|r| r.as_ref().map(|r| r.stop.load(Ordering::Acquire)))
}
/// Pass a partial result on to the window. False outside the helper.
pub fn partial(value: &Value) -> bool {
    REQUEST.with_borrow(|r| {
        r.as_ref()
            .is_some_and(|r| send(&r.out, &json!([r.id, "part", value])))
    })
}
fn serve(id: u64, method: &str, args: &Value, out: &Mutex<Stream>) {
    let reply = std::panic::catch_unwind(|| crate::local(method, args))
        .unwrap_or_else(|_| Err(format!("Unexpected error in {method}")));
    send(
        out,
        &match reply {
            Ok(value) => json!([id, "ok", value]),
            Err(message) => json!([id, "err", message]),
        },
    );
}

/// Entry point of the process that the system starts for an administrator.
pub fn helper(args: &[String]) -> ExitCode {
    #[allow(unused_variables)]
    let (stream, who) = match launch::accept(args) {
        Ok(asked) => asked,
        Err(why) => {
            eprintln!("fyzen-explorer: {FLAG} is started by Fyzen Explorer itself: {why}");
            return ExitCode::from(2);
        }
    };
    let Ok(out) = stream.try_clone().map(|s| Arc::new(Mutex::new(s))) else {
        return ExitCode::FAILURE;
    };
    let mut lines = BufReader::new(stream).lines().map_while(Result::ok);
    let Some(hello) = lines
        .next()
        .and_then(|l| serde_json::from_str::<Value>(&l).ok())
    else {
        return ExitCode::FAILURE;
    };
    if hello["version"] != env!("CARGO_PKG_VERSION") {
        send(&out, &json!("version"));
        return ExitCode::FAILURE;
    }
    #[cfg(windows)]
    let who = hello["sid"].as_str().unwrap_or_default().to_owned();
    let _ = ASKED_BY.set(who);
    for key in PLACES {
        // SAFETY: no other thread exists yet.
        unsafe {
            match hello["env"][key].as_str() {
                Some(value) => env::set_var(key, value),
                None => env::remove_var(key),
            }
        }
    }
    crate::QUEUE.with_borrow_mut(|queue| queue.number_from(FIRST));
    send(&out, &json!("ready"));

    let running: Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>> = Arc::default();
    for line in lines {
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            break;
        };
        let Some(id) = message[0].as_u64() else { break };
        let Some(method) = message[1].as_str() else {
            if let Some(stop) = lock(&running).get(&id) {
                stop.store(true, Ordering::Release)
            }
            continue;
        };
        if READS.contains(&method) {
            let stop = Arc::new(AtomicBool::new(false));
            lock(&running).insert(id, stop.clone());
            let (out, running) = (out.clone(), running.clone());
            thread::spawn(move || {
                REQUEST.set(Some(Request {
                    id,
                    stop,
                    out: out.clone(),
                }));
                serve(
                    id,
                    message[1].as_str().unwrap_or_default(),
                    &message[2],
                    &out,
                );
                lock(&running).remove(&id);
            });
        } else if method == "poll" || ops::known(method) {
            serve(id, method, &message[2], &out)
        } else {
            send(
                &out,
                &json!([id, "err", format!("{method} is not for administrators")]),
            );
        }
    }
    // The window is gone. Dropping the queue cancels what still runs, and
    // waits until it has cleaned up.
    drop(crate::QUEUE.take());
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_queues_read_as_one() {
        let queue = |ids: &[u64], busy, when| {
            let rows: Vec<_> = ids.iter().map(|n| json!({"id":n,"quando":n})).collect();
            json!(["operations", rows, busy, {"pode":when>0,"quando":when}])
        };
        let alone = [queue(&[1], false, 5), Value::Null];
        assert_eq!(merged(&alone), alone[0]);
        let both = [queue(&[1, 4], false, 5), queue(&[2], true, 9)];
        let one = merged(&both);
        let ids: Vec<_> = one[1]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| &r["id"])
            .collect();
        assert_eq!(ids, [1, 2, 4]);
        assert_eq!(one[2], true);
        assert_eq!(one[3]["quando"], 9);
    }

    #[test]
    fn nothing_is_root_without_a_helper() {
        assert!(!elevated());
        assert_eq!(route("tab.scan", &json!(["/"])), None);
        assert_eq!(route("copiar", &json!([])), None);
        assert_eq!(route("admin.state", &Value::Null), Some(Ok(json!(false))));
        assert_eq!(
            route("admin.mode", &json!([true])),
            Some(Ok(json!(false))),
            "the mode needs a helper"
        );
        assert!(route("admin.run", &json!(["poll", []])).unwrap().is_err());
        assert_eq!(cancelled(), None);
        assert!(!partial(&json!(1)));
    }
}
