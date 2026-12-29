//! Programs as the shell of Windows knows them. An app is named by its file.
use super::*;
use std::os::windows::process::CommandExt;
use sys::windows::{failed, narrow, wide, wide_text};
use windows::{
    Win32::{
        Storage::FileSystem::WIN32_FIND_DATAW,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
            CoInitializeEx, CoTaskMemFree, CoUninitialize, IDataObject, IPersistFile, STGM_READ,
        },
        UI::{
            Shell::{
                ASSOC_FILTER_NONE, ASSOC_FILTER_RECOMMENDED, ASSOC_FILTER, BHID_DataObject, IAssocHandler, IShellItem,
                IShellLinkW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHAssocEnumHandlers,
                SHCreateItemFromParsingName, SHELLEXECUTEINFOW, SLGP_RAWPATH, ShellExecuteExW, ShellLink,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{Interface, PCWSTR, PWSTR},
};

/// Most of the shell only works between these two calls, on each thread.
struct Com(bool);
impl Com {
    fn new() -> Self {
        // SAFETY: undone on the same thread, if it was this that did it.
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok())
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}
fn take(text: windows::core::Result<PWSTR>) -> String {
    // SAFETY: the caller of these functions has to release what they return.
    text.map(|t| unsafe {
        let copy = t.to_string().unwrap_or_default();
        CoTaskMemFree(Some(t.0.cast()));
        copy
    })
    .unwrap_or_default()
}
fn handlers(ext: &str, which: ASSOC_FILTER) -> Vec<IAssocHandler> {
    let ext = wide_text(ext);
    let mut list = vec![];
    // SAFETY: the text ends with a zero, and COM is ready on this thread.
    unsafe {
        let Ok(found) = SHAssocEnumHandlers(PCWSTR(ext.as_ptr()), which) else { return list };
        loop {
            let mut next = [None];
            if found.Next(&mut next, None).is_err() {
                break;
            }
            let [Some(handler)] = next else { break };
            list.push(handler);
        }
    }
    list
}
fn app(handler: &IAssocHandler) -> Option<Value> {
    // SAFETY: plain questions to a live object.
    let (id, title) = unsafe { (take(handler.GetName()), take(handler.GetUIName())) };
    if id.is_empty() || title.is_empty() {
        return None;
    }
    let file = sys::slashes(&id);
    let icon = if Path::new(&file).is_absolute() { format!("file:{file}") } else { "application-x-executable".into() };
    Some(json!({"id":id,"nome":title,"icone":icon,"arquivo":file,"semExibir":false}))
}
fn ending(path: &str) -> String {
    let ext = Path::new(path).extension().and_then(|e| e.to_str());
    ext.map_or_else(|| ".".into(), |e| format!(".{e}"))
}

pub fn templates() -> Vec<Value> {
    let folder = dirs::template_dir().filter(|p| p.is_dir());
    own_templates(&folder.unwrap_or_else(|| home().join("Templates")))
}
pub(super) fn all() -> Vec<Value> {
    let _com = Com::new();
    let mut seen = std::collections::HashSet::new();
    let known = [".txt", ".html", ".png", ".mp4", ".zip", ".pdf"];
    let list = known.iter().flat_map(|ext| handlers(ext, ASSOC_FILTER_NONE));
    let mut list: Vec<_> = list.filter_map(|h| app(&h)).filter(|a| seen.insert(string(&a["id"]).to_lowercase())).collect();
    list.sort_by_cached_key(|a| string(&a["nome"]).to_lowercase());
    list
}
pub(super) fn for_path(path: &str) -> Vec<Value> {
    if Path::new(path).is_dir() {
        return vec![];
    }
    let _com = Com::new();
    let mut list: Vec<_> = handlers(&ending(path), ASSOC_FILTER_RECOMMENDED).iter().filter_map(app).collect();
    for (i, item) in list.iter_mut().enumerate() {
        item["padrao"] = json!(i == 0);
    }
    list
}
pub(super) fn open(path: &str, id: Option<&str>) -> Reply {
    if !Path::new(path).is_absolute() {
        return Err("Not a local path".into());
    }
    let _com = Com::new();
    let file = wide(Path::new(path));
    if let Some(id) = id {
        let extensions = [ending(path), ".txt".into(), ".html".into(), ".png".into(), ".mp4".into(), ".zip".into(), ".pdf".into()];
        let known = extensions.iter().flat_map(|ext| handlers(ext, ASSOC_FILTER_NONE));
        // SAFETY: plain questions to a live object.
        let handler = known.into_iter().find(|h| unsafe { take(h.GetName()) } == id).ok_or("Unknown application")?;
        // SAFETY: the path ends with a zero.
        return unsafe {
            SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(file.as_ptr()), None)
                .and_then(|item| item.BindToHandler::<_, IDataObject>(None, &BHID_DataObject))
                .and_then(|data| handler.Invoke(&data))
        }
        .map(|()| Value::Null)
        .map_err(|e| e.message());
    }
    let folder = Path::new(path).parent().map(wide);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: folder.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: both texts end with a zero and outlive the call.
    match unsafe { ShellExecuteExW(&mut info) } {
        Ok(()) => Ok(Value::Null),
        // Nothing opens this kind yet: let Windows ask what should.
        Err(e) if failed(e.clone()).raw_os_error() == Some(1155) => ask(path),
        Err(e) => Err(e.message()),
    }
}
fn ask(path: &str) -> Reply {
    let mut cmd = std::process::Command::new("rundll32.exe");
    cmd.arg("shell32.dll,OpenAs_RunDLL").raw_arg(path.replace('/', "\\"));
    detached(&mut cmd)
}
pub(super) fn terminal() -> Option<Vec<String>> {
    // Windows Terminal is an alias, which only exists for starting it.
    let alias = dirs::data_local_dir().map(|d| d.join("Microsoft/WindowsApps/wt.exe"));
    if alias.is_some_and(|p| p.symlink_metadata().is_ok()) {
        return Some(vec!["wt.exe".into()]);
    }
    ["pwsh.exe", "powershell.exe", "cmd.exe"].iter().find(|p| exists(p)).map(|p| vec![p.to_string()])
}
pub(super) fn open_terminal(folder: &str) -> Reply {
    const NEW_CONSOLE: u32 = 0x10;
    let term = terminal().ok_or("No terminal")?;
    let folder = Some(PathBuf::from(folder)).filter(|p| p.is_absolute()).unwrap_or_else(home);
    let folder = folder.to_string_lossy().replace('/', "\\");
    let mut cmd = std::process::Command::new(&term[0]);
    if term[0] == "wt.exe" {
        // Its command line knows ";" as the start of another command.
        cmd.args(["-d", &folder.replace(';', "\\;")]);
    } else {
        cmd.creation_flags(NEW_CONSOLE);
    }
    cmd.current_dir(&folder).spawn().map(|_| Value::Null).map_err(|e| e.to_string())
}
/// Windows only lets the user choose, in its own settings.
pub(super) fn set_default(_mime: &str, _id: &str) -> bool {
    let mut cmd = std::process::Command::new("explorer.exe");
    detached(cmd.arg("ms-settings:defaultapps")).is_ok()
}
pub(super) fn email(_paths: &[&str]) -> Reply {
    Err("No e-mail program".into())
}
pub(super) fn reload() {}
pub(super) fn services(_paths: &[&str]) -> Vec<Value> {
    vec![]
}
pub(super) fn run_service(_id: &str, _paths: &[&str]) -> Reply {
    Err("Invalid action".into())
}

/// What a shortcut leads to.
pub(super) fn target(link: &Path) -> Option<String> {
    let _com = Com::new();
    let name = wide(link);
    let mut path = [0u16; 1024];
    // SAFETY: the name ends with a zero, and the buffer knows its length.
    unsafe {
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        shell.cast::<IPersistFile>().ok()?.Load(PCWSTR(name.as_ptr()), STGM_READ).ok()?;
        let mut found = WIN32_FIND_DATAW::default();
        shell.GetPath(&mut path, &mut found, SLGP_RAWPATH.0 as u32).ok()?;
    }
    Some(sys::slashes(&narrow(&path))).filter(|p| !p.is_empty())
}
