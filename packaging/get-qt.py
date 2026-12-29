#!/usr/bin/env python3
"""Fetch the official Qt libraries that the releases are built with.

    packaging/get-qt.py DEST [--system linux|mac|windows] [--version 6.12.1]

Only the parts Fyzen needs are fetched, from download.qt.io, and every file is
checked against the checksum published there. Prints the Qt folder to use.
"""
import argparse
import concurrent.futures
import hashlib
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request
import xml.etree.ElementTree as xml

ROOT = "https://download.qt.io/online/qtsdkrepository"
# folder on the server, suffix of the repository, name of the kit
KITS = {
    "linux": ("linux_x64", "", "linux_gcc_64"),
    "mac": ("mac_x64", "", "clang_64"),
    "windows": ("windows_x86", "_msvc2022_64", "win64_msvc2022_64"),
    "mingw": ("windows_x86", "_mingw", "win64_mingw"),
}
ADDONS = ["qtmultimedia", "qtshadertools", "qtimageformats"]
UNUSED = ("qtdoc", "qttranslations")


def read(url):
    for attempt in range(5):
        try:
            with urllib.request.urlopen(url, timeout=60) as answer:
                return answer.read()
        except OSError as error:
            if attempt == 4:
                raise SystemExit(f"{url}: {error}")
            time.sleep(3 * (attempt + 1))


def fetch(url, folder):
    data = read(url)
    wanted = read(url + ".sha1").decode().split()[0]
    if hashlib.sha1(data).hexdigest() != wanted:
        raise SystemExit(f"{url} does not match its checksum")
    path = os.path.join(folder, url.rsplit("/", 1)[1])
    with open(path, "wb") as file:
        file.write(data)
    return path


def unpack(path, dest):
    # The tar of macOS is libarchive, which reads 7z as well. That of Windows
    # was built without what these archives need.
    seven = shutil.which("7z") or shutil.which("7zz")
    tar = shutil.which("bsdtar") or ("/usr/bin/tar" if sys.platform == "darwin" else None)
    if not seven and not tar:
        raise SystemExit("Install 7-Zip to unpack Qt")
    command = [seven, "x", "-y", "-bso0", "-bsp0", f"-o{dest}", path] if seven else [tar, "-xf", path, "-C", dest]
    subprocess.run(command, check=True)


def main():
    here = {"Darwin": "mac", "Windows": "windows"}.get(platform.system(), "linux")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dest")
    parser.add_argument("--system", choices=KITS, default=here)
    parser.add_argument("--version", default="6.12.1")
    args = parser.parse_args()
    folder, suffix, kit = KITS[args.system]
    short = args.version.replace(".", "")
    base = f"{ROOT}/{folder}/desktop/qt6_{short}/qt6_{short}{suffix}"
    wanted = {f"qt.qt6.{short}.{kit}"} | {f"qt.qt6.{short}.addons.{a}.{kit}" for a in ADDONS}
    jobs = []
    for package in xml.fromstring(read(base + "/Updates.xml")).iter("PackageUpdate"):
        title = package.findtext("Name")
        if title in wanted:
            wanted.discard(title)
            for archive in (package.findtext("DownloadableArchives") or "").split(","):
                archive = archive.strip()
                if archive and not archive.startswith(UNUSED):
                    jobs.append(f"{base}/{title}/{package.findtext('Version')}{archive}")
    if wanted:
        raise SystemExit(f"Not on the server: {', '.join(sorted(wanted))}")
    os.makedirs(args.dest, exist_ok=True)
    with tempfile.TemporaryDirectory() as temp, concurrent.futures.ThreadPoolExecutor(4) as pool:
        for path in pool.map(lambda url: fetch(url, temp), jobs):
            unpack(path, args.dest)
    # Shared parts such as ICU and the compiler's runtime come without a folder.
    home = os.path.join(args.dest, "lib" if args.system == "linux" else "bin")
    for name in os.listdir(args.dest):
        if name.endswith(".dll") or ".so" in name:
            os.replace(os.path.join(args.dest, name), os.path.join(home, name))
    # Paths inside are relative to this file.
    with open(os.path.join(args.dest, "bin", "qt.conf"), "w") as conf:
        conf.write("[Paths]\nPrefix=..\n")
    print(os.path.abspath(args.dest))


main()
