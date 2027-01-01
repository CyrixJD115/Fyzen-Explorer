use serde_json::{Value, json};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::LazyLock,
};
use tempfile::NamedTempFile;

use crate::style;

fn base() -> PathBuf {
    crate::sys::config_dir()
}
/// On the Mirai desktop Fyzen's settings are beside those of the desktop, whose
/// colours it follows. Elsewhere it has a folder of its own.
pub fn config() -> PathBuf {
    if cfg!(target_os = "linux") {
        base().join("furarchy/fyzen-explorer")
    } else {
        base().join("Fyzen Explorer")
    }
}
#[cfg(target_os = "linux")]
pub fn theme_dir() -> PathBuf {
    base().join("cyberkde")
}
fn read(path: &Path) -> Value {
    crate::sys::patiently(|| fs::read(path))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}
/// What was chosen in Fyzen itself. Before the scale from modern to futuristic
/// the hologram was on or off, which are its two ends.
fn appearance() -> Value {
    scaled(read(&config().join("appearance.json")))
}
fn scaled(mut local: Value) -> Value {
    let old = local.as_object_mut().and_then(|l| l.remove("hologram"));
    if let (Some(on), true) = (old.as_ref().and_then(Value::as_bool), local["holoStyle"].is_null()) {
        local["holoStyle"] = json!(if on { 100 } else { 0 });
    }
    local
}
pub fn preferences() -> Value {
    read(&config().join("preferences.json"))
}
#[cfg(target_os = "linux")]
/// The terminal chosen for the whole desktop in Den, with its arguments.
pub fn desktop_terminal() -> String {
    let den = read(&base().join("furarchy/hypr-shell.json"));
    den["terminal"].as_str().unwrap_or_default().to_owned()
}
pub fn save(value: &Value) -> io::Result<()> {
    write_config("preferences.json", value)
}

fn write_config(name: &str, value: &Value) -> io::Result<()> {
    let dir = config();
    fs::create_dir_all(&dir)?;
    let file = NamedTempFile::new_in(&dir)?;
    serde_json::to_writer_pretty(&file, value)?;
    file.as_file().sync_all()?;
    let target = dir.join(name);
    let mut kept = Some(file);
    crate::sys::patiently(|| match kept.take().expect("the file comes back with every error").persist(&target) {
        Ok(_) => Ok(()),
        Err(e) => {
            kept = Some(e.file);
            Err(e.error)
        }
    })?;
    Ok(())
}

// Appearance is shared across running windows without racing the file that
// contains per-folder view history. A missing key always follows Den.
pub fn customize(key: &str, value: &Value) -> io::Result<Value> {
    let file = "appearance.json";
    let mut local = appearance();
    if key == "reset" {
        local = json!({});
    } else if value.is_null() {
        local.as_object_mut().unwrap().remove(key);
    } else if matches!(
        key,
        "theme"
            | "view"
            | "motion"
            | "speed"
            | "scrollSpeed"
            | "iconTheme"
            | "fileStyle"
            | "folderStyle"
            | "thumbnails"
            | "places"
            | "details"
            | "terminalFont"
            | "reveal"
            | "holoStyle"
    ) {
        local[key] = value.clone();
    } else {
        return Err(io::Error::other("Unknown Fyzen setting"));
    }
    write_config(file, &local)?;
    Ok(theme(false))
}

// A folder is keyed by its absolute path. A suffix override (e.g. "*.md")
// applies in every folder. Keep both separate from personal appearance so
// following Den again never loses manually assigned icons.
pub fn assign_icon(key: &str, icon: &str) -> io::Result<Value> {
    if !Path::new(key).is_absolute() && !(key.starts_with("*.") && key.len() > 2 && !key.contains('/')) {
        return Err(io::Error::other("Choose a folder or file extension"));
    }
    let file = "icons.json";
    let mut icons = read(&config().join(file));
    if icon.is_empty() {
        icons.as_object_mut().unwrap().remove(key);
    } else {
        icons[key] = json!(icon);
    }
    write_config(file, &icons)?;
    Ok(theme(false))
}

fn controls(den: &Value, local: &Value) -> Value {
    let choice = |key: &str, id: &str, options: &[&str]| {
        [&local[key], &den[id]]
            .into_iter()
            .filter_map(Value::as_str)
            .find(|v| options.contains(v))
            .unwrap_or(options[0])
            .to_owned()
    };
    let flag = |key: &str, id: &str| {
        local[key]
            .as_bool()
            .or_else(|| den[id].as_bool())
            .unwrap_or(true)
    };
    let number = |key: &str, id: &str, default: f64| {
        local[key]
            .as_f64()
            .or_else(|| den[id].as_f64())
            .unwrap_or(default)
    };
    let look = style::own(den, local);
    json!({
        "theme":choice("theme", "fyzenTheme", &["desktop", "mirai", "furarchy-vortex", "furarchy-aurora", "furarchy-ember", "furarchy-midnight", "furarchy-navy", "furarchy-synth", "furarchy-twilight"]),
        "view":choice("view", "fyzenView", &["last","stacks","list","grid","racks"]),
        "motion":choice("motion", "fyzenMotion", &["full","subtle","off"]),
        "speed":number("speed","fyzenSpeed",1.).clamp(0.5,2.),
        "scrollSpeed":number("scrollSpeed","fyzenScrollSpeed",1.).clamp(0.5,3.),
        "iconTheme":local["iconTheme"].as_str().unwrap_or_default(),
        "fileStyle":choice("fileStyle","fyzenFileStyle",&["holo","native"]),
        "folderStyle":choice("folderStyle","fyzenFolderStyle",&["holo","native"]),
        "thumbnails":choice("thumbnails","fyzenThumbnails",&["color","holo","icons"]),
        "reveal":look.get("holoReveal").and_then(Value::as_str).filter(|r| style::REVEALS.contains(r)).unwrap_or("auto"),
        "terminalFont":number("terminalFont","fyzenTerminalFont",13.).round().clamp(9.,22.) as u8,
        "places":flag("places","fyzenPlaces"), "details":flag("details","fyzenDetails"),
        "holoStyle":style::position(&look)
    })
}

pub fn catalog() -> &'static Value {
    static EN: LazyLock<Value> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../i18n/en.json")).expect("English catalog")
    });
    &EN
}

pub fn tr(key: &str) -> &'static str {
    catalog()[key].as_str().unwrap_or("")
}

// Watch the parent as well. Den uses atomic replacement, which retires the
// inode a watch on a regular file is attached to.
fn watch(targets: &[PathBuf]) -> Vec<PathBuf> {
    let mut paths = std::collections::BTreeSet::new();
    for path in targets {
        if path.exists() {
            paths.insert(path.clone());
        }
        if let Some(parent) = path.ancestors().skip(1).find(|p| p.is_dir()) {
            paths.insert(parent.to_owned());
        }
    }
    paths.into_iter().collect()
}

// Den writes these formats independently of its GUI. Reading the files
// keeps the explorer buildable and runnable outside the desktop workspace.
#[path = "../assets/themes/palettes.rs"]
mod palettes;
use palettes::DEFAULT as DEFAULT_THEME;
fn pack_name(settings: &Value) -> &str {
    settings["theme"]
        .as_str()
        .filter(|s| !s.is_empty() && !s.starts_with('.') && !s.contains(['/', '\0']))
        .unwrap_or(DEFAULT_THEME)
}

fn palette_for(pack: &Path, name: &str) -> Value {
    let local = fs::read_to_string(pack.join("colors.toml")).ok();
    let table = palettes::palette(name, local.as_deref());
    // Keep the legacy fallbacks for incomplete custom palettes.
    let color = |key: &str, default: &str| {
        table
            .get(key)
            .and_then(toml::Value::as_str)
            .filter(|s| {
                s.strip_prefix('#').is_some_and(|hex| {
                    matches!(hex.len(), 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())
                })
            })
            .map_or_else(|| default.to_owned(), str::to_owned)
    };
    json!({
        "accent":color("accent", "#00E0F0"),
        "second":color("blue", "#60A8F0"),
        "danger":color("red", "#F06A98"),
        "good":color("green", "#00D8A8"),
        "bg":color("background", "#081020"),
        "ink":color("darker_background", "#000010"),
        "fg":color("foreground", "#E8F4FC"),
        "dim":color("dark_foreground", "#7E9ABC"),
        "line":color("muted", "#305070")
    })
}

#[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
pub fn theme(classic: bool) -> Value {
    #[cfg(target_os = "linux")]
    if classic {
        return cyberkde();
    }
    let root = base().join("furarchy");
    let file = root.join("hypr-shell.json");
    let settings = read(&file);
    let custom = config().join("appearance.json");
    let local = appearance();
    let profile = controls(&settings, &local);
    let name = profile["theme"]
        .as_str()
        .filter(|name| *name != "desktop")
        .unwrap_or_else(|| pack_name(&settings));
    let pack = root.join("themes").join(name);
    let palette = palette_for(&pack, name);
    let meta = pack.join("theme.json");
    let title = read(&meta)["title"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| match name {
            "furarchy-vortex" => "Furarchy".into(),
            _ => name.trim_start_matches("furarchy-").replace('-', " "),
        });
    let managed = file.is_file();
    let icons = config().join("icons.json");
    let overrides = read(&icons);
    let mut targets = vec![file, pack.join("colors.toml"), meta, custom, icons];
    let mut levels = Value::Null;
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute() && dir.is_dir())
    {
        let file = runtime.join("furarchy/tuner.json");
        levels = read(&file);
        targets.push(file);
    }
    let tuner = settings["tuner"] != false && settings["tunerApps"] != "never";
    let number = |key: &str, default: f64| settings[key].as_f64().unwrap_or(default);
    let fps = number("appFps", 60.)
        .min(number("fpsLimit", 240.))
        .min(if tuner {
            levels["app_fps"].as_f64().unwrap_or(240.)
        } else {
            240.
        })
        .clamp(0., 240.);
    let motion = settings["motion"] != false && fps > 0. && profile["motion"] != "off";
    let detail =
        !tuner || levels["levels"]["Apps"].as_f64().unwrap_or(100.) >= number("tunerDetail", 50.);
    let speed =
        (number("motionSpeed", 1.) * profile["speed"].as_f64().unwrap_or(1.)).clamp(0.1, 4.);
    let subtle = profile["motion"] == "subtle" || !detail;
    let own = style::own(&settings, &local);
    let mut look = style::of(&own);
    // For small lines, which the strength of the large ones is not meant for.
    look.insert("wire".into(), json!(style::plain(&own, "line")));
    let duration = (look["duration"].as_f64().unwrap_or(520.) / speed).round();
    if !detail {
        look["glow"] = json!(look["glow"].as_f64().unwrap_or(0.) * 0.6);
        look["grid"] = json!(0);
        look["shadow"] = json!(0);
    }
    let mut colors = json!({"destaque":palette["accent"],"secundaria":palette["second"],"alerta":palette["danger"],
        "fundo":palette["bg"],"nome":title.to_uppercase(),"den":palette});
    colors["frame"] = json!({
        "on":look["hologram"], "heavy":look["heavy"],
        "grid":detail && settings["holoDots"]!=false, "line":number("holoLine",1.).clamp(0.,3.),
        "glow":number("holoGlow",1.).clamp(0.,2.)*if detail{1.}else{0.6},
        "duration":if motion{duration}else{0.}, "style":look["reveal"], "speed":speed, "fps":fps,
        "subtle":subtle
    });
    colors["look"] = json!(look);
    json!({"paleta":colors,"movimento":if motion {"completo"}else{"minimo"},"watch":watch(&targets),
        "profile":profile, "local":local, "icons":overrides, "managed":managed})
}

#[cfg(target_os = "linux")]
fn cyberkde() -> Value {
    let dir = theme_dir();
    let text = |name: &str| {
        fs::read_to_string(dir.join(name))
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let id = text("corp");
    let tokens: Value =
        serde_json::from_str(include_str!("../palettes.json")).expect("bundled palettes");
    let corp = &tokens[&id];
    let extra = read(&dir.join("paleta"));
    // The reference's default token set overrides its generic fallback
    // orange with red for destructive menus and confirmations.
    let mut colors = json!({
        "destaque":"#F75049","secundaria":"#5EF6FF","alerta":"#F75049","fundo":"#0E0E17",
        "nome":corp["nome"].as_str().unwrap_or("CyberKDE")
    });
    if corp.is_object() {
        let icon = dir.join("corporacoes").join(format!("{id}-icone.png"));
        if icon.is_file() {
            colors["icon"] = json!(icon);
        }
    }
    let accent = json!({"destaque":text("cor")});
    for source in [corp, &extra, &accent] {
        for key in ["destaque", "secundaria", "alerta", "fundo"] {
            if source[key].as_str().is_some_and(|v| {
                v.len() == 7 && v.starts_with('#') && v[1..].bytes().all(|c| c.is_ascii_hexdigit())
            }) {
                colors[key] = source[key].clone();
            }
        }
    }
    let ini = ini::Ini::load_from_file(dir.join("efeitos")).unwrap_or_default();
    let movement = ini
        .get_from(Some("movimento"), "nivel")
        .filter(|s| matches!(*s, "reduzido" | "minimo"))
        .unwrap_or("completo");
    let targets = ["corp", "cor", "paleta", "efeitos"].map(|file| dir.join(file));
    json!({"paleta":colors,"movimento":movement,"watch":watch(&targets)})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_palettes_work_without_the_checkout_and_allow_local_overrides() {
        let tmp = crate::sys::scratch();
        for (name, accent) in [
            ("furarchy-aurora", "#3CF0B0"),
            ("furarchy-ember", "#FF8A3C"),
            ("furarchy-midnight", "#ADBAFF"),
            ("furarchy-synth", "#F45CD0"),
            ("furarchy-navy", "#57D4FF"),
            ("furarchy-vortex", "#00E0F0"),
            ("furarchy-twilight", "#FFA6CC"),
            (DEFAULT_THEME, "#62F5D6"),
        ] {
            assert_eq!(palette_for(&tmp.path().join(name), name)["accent"], accent);
        }
        let pack = tmp.path().join("furarchy-ember");
        fs::create_dir(&pack).unwrap();
        fs::write(
            pack.join("colors.toml"),
            "accent = '#AA7733'\nbackground = 'oops'",
        )
        .unwrap();
        let colors = palette_for(&pack, "furarchy-ember");
        assert_eq!(colors["accent"], "#AA7733");
        assert_eq!(colors["bg"], "#081020");
    }

    #[test]
    fn theme_names_stay_in_the_user_pack_directory() {
        for invalid in ["", ".", "..", "../a", "/tmp", "abc/def", "a\0b"] {
            assert_eq!(pack_name(&json!({"theme":invalid})), DEFAULT_THEME);
        }
    }

    #[test]
    fn standalone_controls_inherit_individually_and_clamp_invalid_input() {
        let den = json!({"fyzenTheme":"furarchy-ember","fyzenView":"list","fyzenMotion":"subtle",
            "fyzenSpeed":1.25,"fyzenTerminalFont":16,"fyzenPlaces":false,"fyzenDetails":true,"holoReveal":"scan"});
        let profile = controls(
            &den,
            &json!({"theme":"../bad","speed":3,"view":"grid","details":false,
            "terminalFont":2,"motion":true,"reveal":"fade"}),
        );
        assert_eq!(
            profile,
            json!({"theme":"furarchy-ember","speed":2.0,"view":"grid","details":false,
            "scrollSpeed":1.0,"iconTheme":"","fileStyle":"holo","folderStyle":"holo","thumbnails":"color",
            "terminalFont":9,"motion":"subtle","places":false,"holoStyle":100.0,"reveal":"fade"})
        );
        let fallback = controls(&Value::Null, &Value::Null);
        assert_eq!(fallback["view"], "last");
        assert_eq!(fallback["theme"], "desktop");
        assert_eq!(fallback["terminalFont"], 13);
        assert_eq!((&fallback["holoStyle"], &fallback["reveal"]), (&json!(100.0), &json!("auto")));
        let place = |den: Value, local: Value| controls(&den, &scaled(local))["holoStyle"].clone();
        assert_eq!(place(json!({"hologram":false}), json!({})), 0.0);
        assert_eq!(place(json!({"hologram":true,"holoStyle":38}), json!({})), 38.0);
        assert_eq!(place(json!({"hologram":true,"holoStyle":38}), json!({"holoStyle":62})), 62.0);
        // What an older Fyzen wrote down.
        assert_eq!(place(json!({"holoStyle":38}), json!({"hologram":false})), 0.0);
        assert_eq!(place(json!({"hologram":false}), json!({"hologram":true})), 100.0);
        assert_eq!(scaled(json!({"hologram":true,"speed":2})), json!({"holoStyle":100,"speed":2}));
    }

    #[test]
    fn browser_settings_use_valid_styles_and_bound_wheel_speed() {
        let p = controls(
            &json!({"fyzenScrollSpeed":1.5}),
            &json!({
                "iconTheme":"Papirus-Dark", "fileStyle":"native","folderStyle":"bogus",
                "scrollSpeed":12, "thumbnails":"icons"
            }),
        );
        assert_eq!(p["iconTheme"], "Papirus-Dark");
        assert_eq!(p["fileStyle"], "native");
        assert_eq!(p["folderStyle"], "holo");
        assert_eq!(p["scrollSpeed"], 3.0);
        assert_eq!(p["thumbnails"], "icons");
        assert!(assign_icon("../bad", "folder").is_err());
    }

    #[test]
    fn watch_new_directories_and_atomic_replacements() {
        let tmp = crate::sys::scratch();
        let pack = tmp.path().join("new");
        let file = pack.join("colors.toml");
        assert_eq!(watch(std::slice::from_ref(&file)), [tmp.path()]);
        fs::create_dir(&pack).unwrap();
        fs::write(&file, "").unwrap();
        assert_eq!(watch(std::slice::from_ref(&file)), [pack, file]);
    }
}
