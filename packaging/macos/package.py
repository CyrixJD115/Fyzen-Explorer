#!/usr/bin/env python3
"""Make the macOS releases: a disk image and a package. Runs on a Mac.

    packaging/macos/package.py --binary ARM --binary INTEL --qt QT --out dist

Several binaries become one for all of their processors. Without a certificate
the bundle gets an ad-hoc signature, which Apple silicon demands, but which
Gatekeeper does not know. FYZEN_SIGN names a certificate for use instead.
"""
import argparse
import os
import pathlib
import plistlib
import re
import shutil
import subprocess
import sys

here = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(here.parent))
import common  # noqa: E402
from common import ROOT, run  # noqa: E402

NAME = "Fyzen Explorer"


def output(*command):
    return subprocess.run([str(c) for c in command], check=True, capture_output=True, text=True).stdout


def fill(path, target, **values):
    text = path.read_text(encoding="utf-8")
    for name, value in values.items():
        text = text.replace(f"@{name}@", value)
    target.write_text(text, encoding="utf-8")


def machos(app):
    for path in sorted(app.rglob("*")):
        if path.is_file() and not path.is_symlink() and path.open("rb").read(4) in (b"\xca\xfe\xba\xbe", b"\xcf\xfa\xed\xfe"):
            yield path


def bundle(args, app, version, minimum):
    contents = app / "Contents"
    (contents / "MacOS").mkdir(parents=True)
    (contents / "Resources").mkdir()
    exe = contents / "MacOS/fyzen-explorer"
    run("lipo", "-create", *args.binary, "-output", exe)
    exe.chmod(0o755)
    fill(here / "Info.plist", contents / "Info.plist", VERSION=version, MINIMUM=minimum)
    (contents / "PkgInfo").write_text("APPL????")
    shutil.copy(here / "fyzen.icns", contents / "Resources")
    run(args.qt / "bin/macdeployqt", app, f"-qmldir={ROOT / 'qml'}", "-verbose=1", "-always-overwrite")

    # What only other styles, databases and debuggers would need.
    common.prune_qml(contents / "Resources/qml")
    plugins = contents / "PlugIns"
    for unused in ("sqldrivers", "tls", "networkinformation", "qmltooling", "generic", "virtualkeyboard", "platforminputcontexts"):
        common.remove(plugins / unused)
    for plugin in plugins.glob("quick/*.dylib"):
        if re.search("|".join(common.STYLES[:-2]) + "|macosstyle|iosstyle|nativestyle", plugin.name, re.I):
            common.remove(plugin)
    frameworks = contents / "Frameworks"
    # Links in Resources lead to the plugins. Drop those that lead nowhere now.
    for link in list(contents.rglob("*")):
        if link.is_symlink() and not link.exists():
            link.unlink()
    # Then keep only the frameworks that something still loads.
    while True:
        used = set()
        for file in machos(app):
            own = file.name
            for line in output("otool", "-L", file).splitlines():
                found = re.search(r"/([^/]+)\.framework/|/([^/]+\.dylib) \(", line)
                if line.startswith("\t") and found and (found[1] or found[2]) != own:
                    used.add(found[1] or found[2])
        idle = [f for f in frameworks.iterdir() if f.name.removesuffix(".framework") not in used]
        if not idle:
            break
        for item in idle:
            print("not used:", item.name)
            common.remove(item)
    common.licenses(contents / "Resources/licenses", "aarch64-apple-darwin", "x86_64-apple-darwin")


def check(app, minimum):
    """Nothing may come from the computer this was made on."""
    exe = app / "Contents/MacOS/fyzen-explorer"
    for file in machos(app):
        archs = output("lipo", "-archs", file).split()
        if {"arm64", "x86_64"} - set(archs):
            sys.exit(f"{file} is only for {archs}")
        for line in output("otool", "-L", file).splitlines():
            if line.startswith("\t") and not line.strip().startswith(("@rpath/", "@executable_path/", "@loader_path/", "/usr/lib/", "/System/")):
                sys.exit(f"{file} needs {line.strip()}")
        paths = re.findall(r"LC_RPATH\n.*\n\s+path (.+) \(offset", output("otool", "-l", file))
        for path in paths:
            if path.startswith("/") and not path.startswith(("/usr/lib", "/System/")):
                run("install_name_tool", "-delete_rpath", path, file)
        for found in re.findall(r"minos (\S+)", output("otool", "-l", file)):
            if tuple(map(int, found.split("."))) > tuple(map(int, minimum.split("."))):
                sys.exit(f"{file} needs macOS {found}")
    if "@executable_path/../Frameworks" not in output("otool", "-l", exe):
        run("install_name_tool", "-add_rpath", "@executable_path/../Frameworks", exe)


def sign(app):
    identity = os.environ.get("FYZEN_SIGN") or "-"
    # Libraries of an ad-hoc signature do not pass the checks of the hardened
    # runtime, so it needs a real one.
    more = [] if identity == "-" else ["--options", "runtime", "--timestamp"]
    exe = app / "Contents/MacOS/fyzen-explorer"
    nested = [f for f in machos(app) if f != exe and ".framework/" not in str(f)]
    nested += sorted((app / "Contents/Frameworks").glob("*.framework"))
    for item in [*nested, app]:
        subprocess.run(["codesign", "--force", "--sign", identity, *more, str(item)], check=True, capture_output=True)
    run("codesign", "--verify", "--deep", "--strict", app)


def package(app, out, version, minimum):
    work = common.fresh(out / "work")
    root = work / "root"
    root.mkdir()
    run("ditto", app, root / app.name)
    parts = work / "parts.plist"
    run("pkgbuild", "--analyze", "--root", root, parts)
    items = plistlib.loads(parts.read_bytes())
    for item in items:
        # Always into Applications, also if there is a copy somewhere else.
        item["BundleIsRelocatable"] = False
        item["BundleIsVersionChecked"] = False
        item["BundleOverwriteAction"] = "upgrade"
    parts.write_bytes(plistlib.dumps(items))
    run("pkgbuild", "--root", root, "--component-plist", parts, "--identifier", "org.furarchy.FyzenExplorer.pkg",
        "--version", version, "--install-location", "/Applications", "--ownership", "recommended", work / "app.pkg")
    resources = work / "resources"
    resources.mkdir()
    for file in (here / "pkg").iterdir():
        if file.suffix == ".png":
            shutil.copy(file, resources)
        else:
            fill(file, (work if file.suffix == ".xml" else resources) / file.name, VERSION=version, MINIMUM=minimum)
    target = out / f"Fyzen-Explorer-{version}-macos-universal.pkg"
    run("productbuild", "--distribution", work / "distribution.xml", "--resources", resources, "--package-path", work, target)
    common.remove(work)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=pathlib.Path, action="append", required=True)
    parser.add_argument("--qt", type=pathlib.Path, required=True)
    parser.add_argument("--out", type=pathlib.Path, required=True)
    parser.add_argument("--minimum", default="14.4")
    args = parser.parse_args()
    args.qt, out = args.qt.resolve(), args.out.resolve()
    version = common.version()
    app = common.fresh(out / f"{NAME}.app")
    bundle(args, app, version, args.minimum)
    check(app, args.minimum)
    sign(app)
    common.size(app)
    image = out / f"Fyzen-Explorer-{version}-macos-universal.dmg"
    common.remove(image)
    run("dmgbuild", "-s", here / "dmg.py", "-D", f"app={app}", "-D", f"here={here}", NAME, image)
    package(app, out, version, args.minimum)


if __name__ == "__main__":
    main()
