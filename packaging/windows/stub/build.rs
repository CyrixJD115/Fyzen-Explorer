//! Give the program Fyzen's icon, manifest and version. FYZEN_VERSION and
//! FYZEN_WHAT name what is being made.
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-env-changed=FYZEN_VERSION");
    println!("cargo:rerun-if-env-changed=FYZEN_WHAT");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let dir = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("..").canonicalize().unwrap();
    let dir_text = dir.to_str().unwrap().trim_start_matches(r"\\?\").replace('\\', "/");
    let version = env::var("FYZEN_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let what = env::var("FYZEN_WHAT").unwrap_or_else(|_| "Fyzen Explorer".into());
    let mut number: Vec<_> = version.split(['.', '-']).filter(|n| n.parse::<u16>().is_ok()).collect();
    number.resize(4, "0");
    for file in ["fyzen.rc", "fyzen.manifest", "fyzen.ico"] {
        println!("cargo:rerun-if-changed={dir_text}/{file}");
    }
    let text = fs::read_to_string(dir.join("fyzen.rc"))
        .unwrap()
        .replace("@DIR@", &dir_text)
        .replace("@NUMBER@", &number.join(","))
        .replace("@VERSION@", &version)
        .replace(r#""FileDescription", "Fyzen Explorer""#, &format!(r#""FileDescription", "{what}""#))
        .replace("fyzen-explorer.exe", &format!("{what}.exe"));
    let script = Path::new(&env::var("OUT_DIR").unwrap()).join("fyzen.rc");
    fs::write(&script, text).unwrap();
    embed_resource::compile_for(script, ["fyzen-stub"], embed_resource::NONE).manifest_required().unwrap();
}
