//! Programs as Launch Services knows them. An app is named by its bundle.
use super::*;
use objc2::rc::Retained;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};
use std::process::Command;

fn url(path: &str) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(path))
}
fn path_of(url: &NSURL) -> Option<String> {
    Some(url.path()?.to_string().trim_end_matches('/').to_owned())
}
fn app(path: &str) -> Value {
    let title = name(path).trim_end_matches(".app");
    json!({"id":path,"nome":title,"icone":format!("file:{path}"),"arquivo":path,"semExibir":false})
}
pub fn templates() -> Vec<Value> {
    own_templates(&dirs::template_dir().unwrap_or_else(|| home().join("Templates")))
}
/// Every program that opens files, by its own account.
pub(super) fn all() -> Vec<Value> {
    let mut found = vec![];
    let folders = ["/Applications", "/Applications/Utilities", "/System/Applications", "/System/Applications/Utilities"];
    for folder in folders.map(PathBuf::from).into_iter().chain([home().join("Applications")]) {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let info = path.join("Contents/Info.plist");
            if path.extension().is_some_and(|e| e == "app")
                && plist::from_file::<_, plist::Dictionary>(info).is_ok_and(|i| i.contains_key("CFBundleDocumentTypes"))
                && let Some(path) = path.to_str()
            {
                found.push(app(path));
            }
        }
    }
    found.sort_by_cached_key(|a| string(&a["nome"]).to_lowercase());
    found
}
pub(super) fn for_path(path: &str) -> Vec<Value> {
    let space = NSWorkspace::sharedWorkspace();
    let file = url(path);
    let default = space.URLForApplicationToOpenURL(&file).and_then(|u| path_of(&u));
    let others = space.URLsForApplicationsToOpenURL(&file);
    let others = others.iter().filter_map(|u| path_of(&u));
    let mut seen = std::collections::HashSet::new();
    let mut list: Vec<_> = default.into_iter().chain(others).filter(|p| seen.insert(p.clone())).map(|p: String| app(&p)).collect();
    for (i, item) in list.iter_mut().enumerate() {
        item["padrao"] = json!(i == 0);
    }
    list
}
pub(super) fn open(path: &str, id: Option<&str>) -> Reply {
    if !Path::new(path).is_absolute() {
        return Err("Not a local path".into());
    }
    let mut cmd = Command::new("/usr/bin/open");
    if let Some(app) = id {
        if !Path::new(app).is_absolute() || !app.ends_with(".app") || !Path::new(app).is_dir() {
            return Err("Unknown application".into());
        }
        cmd.args(["-a", app]);
    }
    finished(cmd.arg(path))
}
// `open` only passes the request on, so its answer says whether that worked.
fn finished(cmd: &mut Command) -> Reply {
    let done = cmd.output().map_err(|e| e.to_string())?;
    if done.status.success() {
        return Ok(Value::Null);
    }
    Err(String::from_utf8_lossy(&done.stderr).trim().to_owned())
}
pub(super) fn terminal() -> Option<Vec<String>> {
    let chosen = std::env::var("TERM_PROGRAM_APP").ok().filter(|a| Path::new(a).is_dir());
    let known = ["/Applications/iTerm.app", "/Applications/Ghostty.app", "/Applications/WezTerm.app", "/System/Applications/Utilities/Terminal.app"];
    chosen.or_else(|| known.iter().find(|p| Path::new(p).is_dir()).map(|p| p.to_string())).map(|p| vec![p])
}
pub(super) fn open_terminal(folder: &str) -> Reply {
    let term = terminal().ok_or("No terminal")?;
    let folder = Some(PathBuf::from(folder)).filter(|p| p.is_absolute()).unwrap_or_else(home);
    finished(Command::new("/usr/bin/open").args(["-a", &term[0]]).arg(folder))
}
pub(super) fn set_default(mime: &str, id: &str) -> bool {
    use objc2_uniform_type_identifiers::UTType;
    let Some(kind) = UTType::typeWithMIMEType(&NSString::from_str(mime)) else {
        return false;
    };
    if !id.ends_with(".app") || !Path::new(id).is_dir() {
        return false;
    }
    // macOS 12 and later may ask the user first, and takes its time.
    NSWorkspace::sharedWorkspace()
        .setDefaultApplicationAtURL_toOpenContentType_completionHandler(&url(id), &kind, None);
    true
}
pub(super) fn email(paths: &[&str]) -> Reply {
    let files: Vec<_> = paths.iter().filter(|p| Path::new(p).is_absolute() && Path::new(p).is_file()).collect();
    if files.is_empty() {
        return Err("Missing attachment".into());
    }
    let mail = NSURL::URLWithString(&NSString::from_str("mailto:"));
    let program = mail.and_then(|m| NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&m));
    let program = program.and_then(|u| path_of(&u)).ok_or("No e-mail program")?;
    finished(Command::new("/usr/bin/open").args(["-a", &program]).args(files))
}
pub(super) fn reload() {}
pub(super) fn services(_paths: &[&str]) -> Vec<Value> {
    vec![]
}
pub(super) fn run_service(_id: &str, _paths: &[&str]) -> Reply {
    Err("Invalid action".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_file_has_a_program() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        fs::write(&file, "a").unwrap();
        let apps = for_path(file.to_str().unwrap());
        assert!(!apps.is_empty());
        assert_eq!(apps[0]["padrao"], true);
        assert!(all().iter().any(|a| a["nome"] == "TextEdit"), "{:?}", all());
        assert!(terminal().is_some());
    }
}
