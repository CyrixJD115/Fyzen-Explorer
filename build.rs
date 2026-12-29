//! Compile QML to Qt bytecode, and link its registry and the resource tree into
//! the Rust executable.
//!
//! Qt is found through `qmake6` or `qmake`, or through `QMAKE`. `FYZEN_QT` names
//! its folder instead, for building for another system than this one; the tools
//! then come from `FYZEN_QT_TOOLS`.
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn run(cmd: &mut Command) {
    assert!(
        cmd.status()
            .unwrap_or_else(|e| panic!("{cmd:?}: {e}"))
            .success(),
        "{cmd:?}"
    );
}
fn var(name: &str) -> Option<String> {
    println!("cargo:rerun-if-env-changed={name}");
    env::var(name).ok().filter(|v| !v.is_empty())
}

struct Qt {
    headers: PathBuf,
    libs: PathBuf,
    tools: PathBuf,
}
fn find_qt() -> Qt {
    if let Some(dir) = var("FYZEN_QT").map(PathBuf::from) {
        let tools = var("FYZEN_QT_TOOLS").map(PathBuf::from);
        let own = ["libexec", "bin"].map(|d| dir.join(d));
        let own = own.into_iter().find(|d| tool(d, "moc").is_file());
        return Qt {
            headers: dir.join("include"),
            libs: dir.join("lib"),
            tools: tools.or(own).expect("set FYZEN_QT_TOOLS to Qt's libexec"),
        };
    }
    let query = |qmake: &str| {
        let out = Command::new(qmake).arg("-query").output().ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let known = var("QMAKE").map_or_else(
        || ["qmake6", "qmake"].iter().find_map(|q| query(q)),
        |q| query(&q),
    );
    let known = known.expect("install the Qt 6 development tools, or set QMAKE");
    let get = |key: &str| {
        let line = known.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':'));
        line.unwrap_or_else(|| panic!("qmake does not know {key}"))
            .trim()
            .to_owned()
    };
    let version = get("QT_VERSION");
    let mut parts = version.split('.').map(|p| p.parse().unwrap_or(0));
    let number: (u32, u32) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    assert!(number >= (6, 7), "Qt 6.7 or newer is needed, this is {version}");
    Qt {
        headers: get("QT_INSTALL_HEADERS").into(),
        libs: get("QT_INSTALL_LIBS").into(),
        tools: get("QT_HOST_LIBEXECS").into(),
    }
}
fn tool(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}{}", env::consts::EXE_SUFFIX))
}

fn main() {
    // Enough to check the Rust code for a system whose Qt is not here.
    if var("FYZEN_SKIP_NATIVE").is_some() {
        return;
    }
    let system = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let (linux, mac, windows) = (system == "linux", system == "macos", system == "windows");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let qt = find_qt();
    let mut build = cxx_build::bridge("src/qt.rs");
    build.std("c++17").include(&out).include("src");
    if msvc {
        for flag in ["/Zc:__cplusplus", "/permissive-", "/utf-8", "/EHsc"] {
            build.flag(flag);
        }
    } else {
        build.flag_if_supported("-fPIC");
    }
    if windows {
        build
            .define("UNICODE", None)
            .define("_UNICODE", None)
            .define("NOMINMAX", None)
            .define("WIN32_LEAN_AND_MEAN", None)
            .define("_WIN32_WINNT", "0x0A00")
            .define("NTDDI_VERSION", "0x0A000006");
    }

    // What is linked. Qt's own libraries bring in the rest.
    let mut modules = vec!["Core", "Gui", "Network", "Qml", "Quick"];
    if linux {
        modules.push("DBus");
    }
    println!("cargo:rerun-if-changed={}", qt.libs.display());
    if mac {
        println!("cargo:rustc-link-search=framework={}", qt.libs.display());
        build.flag(format!("-F{}", qt.libs.display()));
    } else {
        println!("cargo:rustc-link-search=native={}", qt.libs.display());
    }
    // Those without a library of their own are here on macOS as well.
    build.include(&qt.headers);
    let mut links = vec![];
    for module in modules {
        if mac {
            links.push(format!("framework=Qt{module}"));
            build.include(qt.libs.join(format!("Qt{module}.framework/Headers")));
        } else {
            links.push(format!("Qt6{module}"));
            build.include(qt.headers.join(format!("Qt{module}")));
        }
    }
    // A build of one's own finds this Qt. Packages point somewhere else.
    if !windows {
        println!("cargo:rustc-link-arg-bins=-Wl,-rpath,{}", qt.libs.display());
    }

    // A linker reads libraries once, in this order: ours first, then what it uses.
    if terminal_library(&mut build, linux) {
        links.insert(0, "static=vterm".into());
    }
    // Optional XDG Foreign support for parenting dialogs to Wayland clients.
    if linux
        && var("FYZEN_VENDORED").is_none()
        && let Ok(kf) = pkg_config::Config::new().probe("KF6WindowSystem")
    {
        build
            .includes(kf.include_paths)
            .define("FYZEN_WINDOWSYSTEM", None);
    }
    let mut paths = Vec::new();
    let mut qrc = String::from("<RCC><qresource prefix=\"/\">\n");
    let style = std::path::absolute("assets/qtquickcontrols2.conf").unwrap();
    qrc += &format!(
        "<file alias=\"qtquickcontrols2.conf\">{}</file>\n",
        style.to_str().unwrap().replace('\\', "/").replace('&', "&amp;").replace('<', "&lt;")
    );
    let mut cache = String::new();
    for dir in [
        "qml/views",
        "qml/components",
        "assets",
        "assets/fonts",
        "assets/shaders",
        "icons/fyzen",
        "icons/fyzen/scalable",
    ] {
        println!("cargo:rerun-if-changed={dir}");
        let mut files: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        files.sort();
        for file in files {
            // One spelling on every system: these are names inside of Qt.
            let name = file.to_str().unwrap().replace('\\', "/");
            let qml = name.ends_with(".qml");
            if !qml
                && !name.ends_with(".qsb")
                && !name.ends_with(".svg")
                && !name.ends_with("qmldir")
                && !name.ends_with(".ttf")
                && !name.ends_with(".txt")
                && !name.ends_with(".theme")
            {
                continue;
            }
            let path = format!("/{name}");
            let abs = std::path::absolute(&file)
                .unwrap()
                .display()
                .to_string()
                .replace('\\', "/")
                .replace('&', "&amp;")
                .replace('<', "&lt;");
            qrc += &format!("<file alias=\"{name}\">{abs}</file>\n");
            if qml {
                let unit = format!("unit{}.cpp", paths.len());
                run(Command::new(tool(&qt.tools, "qmlcachegen"))
                    .args(["--only-bytecode", "--resource-path", &path, "-o"])
                    .arg(out.join(&unit))
                    .arg(&file));
                cache += &format!("#include \"{unit}\"\n");
                paths.push(path);
            }
        }
    }
    let manifest = out.join("data.qrc");
    fs::write(&manifest, qrc + "</qresource></RCC>").unwrap();
    run(Command::new(tool(&qt.tools, "rcc"))
        // Not every Qt was built to read zstd.
        .args(["--compress-algo", "zlib", "-name", "assets", "-o"])
        .arg(out.join("assets.cpp"))
        .arg(manifest));
    run(Command::new(tool(&qt.tools, "qmlcachegen"))
        .arg("-o")
        .arg(out.join("qmlcache_loader.cpp"))
        .args(["--resource-name", "fyzen"])
        .args(paths));
    fs::write(
        out.join("units.cpp"),
        cache + "#include \"qmlcache_loader.cpp\"\n",
    )
    .unwrap();
    println!("cargo:rerun-if-changed=src");
    let mut meta = vec!["model.hpp", "qt.cpp", "terminal.hpp"];
    let mut sources = vec!["qt.cpp", "terminal.cpp"];
    if linux {
        meta.extend(["bus.hpp", "portal.hpp"]);
        sources.push("portal.cpp");
    } else {
        meta.push("instance.hpp");
    }
    if mac {
        sources.push("frame_mac.mm");
    }
    sources.push(if windows { "terminal_windows.cpp" } else { "terminal_unix.cpp" });
    for file in meta {
        // moc has to take the same turns as the compiler.
        let system = if linux { "Q_OS_LINUX" } else if mac { "Q_OS_MACOS" } else { "Q_OS_WIN" };
        run(Command::new(tool(&qt.tools, "moc"))
            .arg(format!("-D{system}"))
            .arg(Path::new("src").join(file))
            .arg("-o")
            .arg(out.join(format!("{file}.moc"))));
    }
    for file in sources {
        build.file(Path::new("src").join(file));
    }
    build
        .file(out.join("units.cpp"))
        .file(out.join("assets.cpp"))
        .compile("fyzen_ui");
    for lib in links {
        println!("cargo:rustc-link-lib={lib}");
    }
    if windows {
        for lib in ["ole32", "shell32", "gdi32", "user32", "uuid", "dwmapi"] {
            println!("cargo:rustc-link-lib={lib}");
        }
        println!("cargo:rerun-if-changed=packaging/windows");
        let version = env::var("CARGO_PKG_VERSION").unwrap();
        let dir = std::path::absolute("packaging/windows").unwrap();
        let text = fs::read_to_string(dir.join("fyzen.rc"))
            .unwrap()
            .replace("@DIR@", &dir.display().to_string().replace('\\', "/"))
            .replace("@NUMBER@", &format!("{},0", version.replace('.', ",")))
            .replace("@VERSION@", &version);
        let script = out.join("fyzen.rc");
        fs::write(&script, text).unwrap();
        embed_resource::compile_for(script, ["fyzen-explorer"], embed_resource::NONE)
            .manifest_required()
            .unwrap();
    }
}

/// libvterm: the one of the system on Linux, and the copy in vendor elsewhere.
/// True if it was built here.
fn terminal_library(build: &mut cc::Build, linux: bool) -> bool {
    if linux
        && var("FYZEN_VENDORED").is_none()
        && let Ok(lib) = pkg_config::Config::new().atleast_version("0.3").probe("vterm")
    {
        build.includes(lib.include_paths);
        return false;
    }
    let dir = Path::new("vendor/libvterm");
    println!("cargo:rerun-if-changed=vendor/libvterm");
    let mut lib = cc::Build::new();
    for file in fs::read_dir(dir.join("src")).unwrap() {
        let file = file.unwrap().path();
        if file.extension().is_some_and(|e| e == "c") {
            lib.file(file);
        }
    }
    lib.include(dir.join("include"))
        .include(dir.join("src"))
        .warnings(false)
        .cargo_metadata(false)
        .compile("vterm");
    build.include(dir.join("include"));
    true
}
