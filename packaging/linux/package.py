#!/usr/bin/env python3
"""Make the Linux releases: an AppImage and a zip with the same folder.

    packaging/linux/package.py --binary target/release/fyzen-explorer --qt QT --tar DIR --out dist

Runs on the oldest system that shall be supported. Needs patchelf, readelf and
mksquashfs. No environment variables are set for the program: it finds its own
libraries by the path in its header, and Qt's plugins by qt.conf.
"""
import argparse
import hashlib
import os
import pathlib
import re
import shutil
import subprocess
import sys
import urllib.request
import zipfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))
import common  # noqa: E402
from common import ROOT, libraries, run  # noqa: E402

ID = "org.furarchy.FyzenExplorer"
# What starts the AppImage. It is static, so not even FUSE 2 is needed.
RUNTIME = ("https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64",
           "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d")
PLUGINS = ("platforms/libqxcb", "platforms/libqwayland", "platforms/libqoffscreen", "platformthemes/*", "platforminputcontexts/*",
           "xcbglintegrations/*", "wayland-*/*", "imageformats/*", "iconengines/*", "multimedia/*")
# These have to be the system's: they belong to its drivers, its settings or its
# other libraries.
SYSTEM = re.compile(r"ld-linux|lib(c|m|dl|rt|pthread|resolv|util|gcc_s|stdc\+\+|GL|GLX|EGL|OpenGL|GLdispatch|drm|gbm|X11|X11-xcb|Xext|Xrandr|"
                    r"Xrender|Xau|Xdmcp|xcb|xcb-(randr|render|shm|sync|xfixes|shape|xkb)|xkbcommon|wayland-.*|fontconfig|freetype|dbus-1|"
                    r"glib-2\.0|gobject-2\.0|gio-2\.0|z|zstd|bz2|brotli(common|dec|enc)|systemd|apparmor|expat|selinux|cap|lzma|lz4|gcrypt|gpg-error|"
                    r"gtk-3|gdk-3|pango.*|harfbuzz|atk-1\.0|cairo.*|gdk_pixbuf-2\.0|pcre2-8|uuid)\.so")
# Taken along in case the system lacks them. Its own come first.
FALLBACK = re.compile(r"lib(xcb-.*|xkbcommon-x11|va|va-drm|pulse|bz2)\.so")


def system_library(name):
    text = subprocess.run(["/sbin/ldconfig", "-p"], check=True, capture_output=True, text=True).stdout
    found = re.search(r"^\s+" + re.escape(name) + r" \(libc6,x86-64.*=> (.+)$", text, re.M)
    if not found:
        sys.exit(f"{name} is not installed here")
    return pathlib.Path(found[1])


def rpath(file, path):
    run("patchelf", "--set-rpath", path, file)


def bundle(args, out):
    qt, lib = args.qt, out / "lib"
    lib.mkdir()
    exe = out / "fyzen-explorer"
    shutil.copy(args.binary, exe)
    rpath(exe, "$ORIGIN/lib")
    (out / "qt.conf").write_text("[Paths]\nPrefix = .\nLibraries = lib\nPlugins = plugins\nQmlImports = qml\n")
    for pattern in PLUGINS:
        found = [p for p in (qt / "plugins").glob(pattern + ("" if "*" in pattern else ".so")) if p.suffix == ".so"]
        if not found:
            sys.exit(f"No plugin {pattern}")
        for plugin in found:
            target = out / "plugins" / plugin.relative_to(qt / "plugins")
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(plugin, target)
    # Only the modules that are named in Fyzen's QML, and what they name.
    import json
    scan = subprocess.run([qt / "libexec/qmlimportscanner", "-rootPath", ROOT / "qml", "-importPath", qt / "qml"],
                          check=True, capture_output=True, text=True).stdout
    for module in json.loads(scan):
        path = module.get("relativePath")
        if module["type"] != "module" or not path or not (qt / "qml" / path).is_dir() or re.search("|".join(common.STYLES), path):
            continue
        target = out / "qml" / path
        target.mkdir(parents=True, exist_ok=True)
        for item in (qt / "qml" / path).iterdir():
            if item.is_file():
                shutil.copy(item, target)
            elif not (item / "qmldir").exists():
                shutil.copytree(item, target / item.name, dirs_exist_ok=True)
    common.prune_qml(out / "qml")

    fallback = lib / "fallback"
    fallback.mkdir()
    todo = [exe, *(out / "plugins").rglob("*.so"), *(out / "qml").rglob("*.so")]
    while todo:
        file = todo.pop()
        for name in libraries(file):
            if (lib / name).exists() or (fallback / name).exists() or SYSTEM.match(name) and not FALLBACK.match(name):
                continue
            own = qt / "lib" / name
            aside = not own.exists() and (FALLBACK.match(name) or file.parent == fallback)
            target = (fallback if aside else lib) / name
            shutil.copy(own if own.exists() else private(name, file), target)
            target.chmod(0o755)
            if not own.exists():
                rpath(target, "$ORIGIN")
                run("patchelf", "--set-soname", name, target)
            todo.append(target)
    # The twin of libxkbcommon-x11, see loadMissing in src/qt.cpp.
    twin = fallback / "xkb/libxkbcommon.so.0"
    twin.parent.mkdir()
    shutil.copy(system_library(twin.name), twin)
    rpath(twin, "$ORIGIN")
    shutil.copy(args.tar / "bsdtar", out)
    more = "bsdtar of libarchive (BSD-2-Clause, see libarchive.txt), with zlib, bzip2, liblzma and zstd\nLibraries of Ubuntu 22.04 in lib/fallback and lib (MIT, BSD, LGPL-2.1-or-later), sources: https://packages.ubuntu.com/jammy/"
    common.licenses(out / "licenses", "x86_64-unknown-linux-gnu", more=more)
    shutil.copy(args.tar / "libarchive.txt", out / "licenses")
    shutil.copy(ROOT / "assets" / f"{ID}.svg", out)
    shutil.copy(ROOT / f"{ID}.desktop", out)


def private(name, file):
    """Some libraries sit in a folder that only their siblings know."""
    for folder in ("/usr/lib/x86_64-linux-gnu/pulseaudio",):
        path = pathlib.Path(folder) / name
        if path.exists():
            return path
    # Debian calls it differently from everyone else, Qt's builders included.
    if name == "libbz2.so.1":
        name = "libbz2.so.1.0"
    return system_library(name)


def check(folder, newest):
    """Nothing may need a newer system than promised."""
    limit = tuple(map(int, newest.split(".")))
    for file in [*folder.rglob("*.so*"), folder / "fyzen-explorer", folder / "bsdtar"]:
        text = subprocess.run(["readelf", "-V", str(file)], check=True, capture_output=True, text=True).stdout
        for version in set(re.findall(r"GLIBC_(\d+\.\d+)", text)):
            if tuple(map(int, version.split("."))) > limit:
                sys.exit(f"{file} needs glibc {version}")


def make_zip(folder, target):
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as out:
        for path in sorted(folder.rglob("*")):
            if path.is_symlink():
                sys.exit(f"{path} is a link, which many programs do not unpack")
            if path.is_file():
                out.write(path, path.relative_to(folder.parent))


def make_appimage(folder, target):
    with urllib.request.urlopen(RUNTIME[0], timeout=60) as answer:
        runtime = answer.read()
    if hashlib.sha256(runtime).hexdigest() != RUNTIME[1]:
        sys.exit("The runtime does not match its checksum")
    (folder / "AppRun").symlink_to("fyzen-explorer")
    (folder / ".DirIcon").symlink_to(f"{ID}.svg")
    image = target.with_suffix(".squashfs")
    common.remove(image)
    run("mksquashfs", folder, image, "-root-owned", "-noappend", "-comp", "zstd", "-Xcompression-level", "19", "-b", "256K", "-quiet", "-no-progress")
    target.write_bytes(runtime + image.read_bytes())
    target.chmod(0o755)
    image.unlink()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("binary", "qt", "tar", "out"):
        parser.add_argument(f"--{name}", type=pathlib.Path, required=True)
    parser.add_argument("--glibc", default="2.35")
    args = parser.parse_args()
    args.qt, out = args.qt.resolve(), args.out.resolve()
    version = common.version()
    folder = common.fresh(out / f"fyzen-explorer-{version}")
    bundle(args, folder)
    check(folder, args.glibc)
    common.size(folder)
    make_appimage(folder, out / f"Fyzen-Explorer-{version}-linux-x86_64.AppImage")
    for name in ("AppRun", ".DirIcon"):
        (folder / name).unlink()
    for name in ("install.sh", "README.txt"):
        shutil.copy(ROOT / "packaging/linux" / name, folder)
    make_zip(folder, out / f"Fyzen-Explorer-{version}-linux-x86_64.zip")


if __name__ == "__main__":
    main()
