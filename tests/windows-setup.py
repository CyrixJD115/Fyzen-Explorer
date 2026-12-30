#!/usr/bin/env python3
"""Install, start, update, remove and carry around the Windows releases.

    tests/windows-setup.py SETUP.exe PORTABLE.exe OUT [--runner CMD --drive DIR]

It installs for the account that runs it, so use a computer or a Wine prefix
made for tests. --runner starts programs, --drive is where that finds C:.
"""
import argparse
import json
import os
import pathlib
import subprocess
import sys
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("setup", type=pathlib.Path)
parser.add_argument("portable", type=pathlib.Path)
parser.add_argument("out", type=pathlib.Path)
parser.add_argument("--runner")
parser.add_argument("--drive", type=pathlib.Path)
args = parser.parse_args()
runner = [args.runner] if args.runner else []
out = args.out.resolve()
out.mkdir(parents=True, exist_ok=True)
count = 0


def there(path):
    """Where this script finds a file that Windows calls C:/..."""
    return args.drive / path[3:].replace("\\", "/") if args.drive else pathlib.Path(path)


def windows(path):
    path = str(pathlib.Path(path).resolve())
    return "Z:" + path if args.runner else path


def check(what, fine):
    global count
    if not fine:
        sys.exit(f"FAILED: {what}")
    count += 1
    print("ok  ", what, flush=True)


def run(*command, seconds=120, env=None):
    # A file and not a pipe: a program that stays open would hold a pipe open.
    log = out / "last.txt"
    with open(log, "wb") as file:
        done = subprocess.run([*runner, *map(str, command)], stdin=subprocess.DEVNULL, stdout=file,
                              stderr=subprocess.STDOUT, timeout=seconds, env={**os.environ, **(env or {})})
    return done.returncode, log.read_text(errors="replace")


def query(key, name=None):
    code, text = run("reg", "query", "HKCU\\" + key, *(["/v", name] if name else ["/ve"]))
    for line in text.splitlines():
        if code == 0 and "REG_" in line:
            return line.split("REG_", 1)[1].split(None, 1)[1].strip()
    return None


def same(shown, path):
    """reg prints in the old alphabet of the console, so compare the rest."""
    plain = lambda text: "".join(c for c in text or "" if " " <= c <= "~")
    return plain(path) in plain(shown)


def gone(path, seconds=20):
    end = time.time() + seconds
    while time.time() < end and there(path).exists():
        time.sleep(0.3)
    return not there(path).exists()


def picture(name, exe, *more, wait=4000):
    file = out / name
    file.unlink(missing_ok=True)
    code, text = run(exe, "--wait", wait, "--capture", windows(file), *more)
    if code or not file.is_file():
        print(text)
    check(f"{name} is drawn", code == 0 and file.stat().st_size > 8000)


UNINSTALL = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\FyzenExplorer"
MENU = r"Software\Classes\Directory\shell\FyzenExplorer"
folder = r"C:\Fyzen test äö\Fyzen Explorer"
setup, portable = windows(args.setup), windows(args.portable)

picture("setup.png", setup)
script = out / "begin.js"
script.write_text(f"janela.folder = {json.dumps(folder)}\njanela.begin()\n", encoding="utf-8")
cancel = out / "cancel.js"
cancel.write_text(f"janela.folder = {json.dumps(folder)}\n" + (pathlib.Path(__file__).parent / "setup-cancel.js").read_text(), encoding="utf-8")
code, text = run(setup, "--script", windows(cancel))
print("" if code == 0 else text, end="")
check("setup can be cancelled while it writes", code == 0)
left = lambda: list(there(folder).glob(".fyzen-*"))
check("and leaves nothing behind", not there(folder).exists() and not left())
picture("setup-writing.png", setup, "--script", windows(script), wait=2600)
check("nor does it when closed meanwhile", not left())
picture("setup-done.png", setup, "--script", windows(script), wait=9000)
exe = folder + r"\fyzen-explorer.exe"
check("setup's window installs into the chosen folder", there(exe).is_file())
check("Windows lists the program", same(query(UNINSTALL, "InstallLocation"), folder))
check("folders have an entry in their menu", same(query(MENU + r"\command"), exe))
code, version = run(exe, "--version")
check("what is installed runs", code == 0 and "Fyzen Explorer " in version)
check("and is the version that Windows lists", (query(UNINSTALL, "DisplayVersion") or "?") in version)
picture("installed.png", exe, "--no-dbus")

mine = there(folder) / "mine.txt"
mine.write_text("mine")
busy = subprocess.Popen([*runner, exe, "--no-dbus"], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(4)
check("Fyzen stays open", busy.poll() is None)
code, text = run(setup, "--quiet", "--folder", folder)
print(text.strip())
check("setup updates while Fyzen runs", code == 0 and "Installed" in text)
check("the new one runs beside it", run(exe, "--version")[0] == 0 and busy.poll() is None)
check("no entry in the menu of folders if not chosen", query(MENU + r"\command") is None)
code, text = run(exe, "--setup", "remove", "--quiet")
print(text.strip())
check("removing works while Fyzen runs", code == 0 and "Removed" in text)
check("Windows no longer lists it", query(UNINSTALL, "InstallLocation") is None)
check("a file of the user stays", mine.read_text() == "mine")
mine.unlink()
run("taskkill", "/f", "/im", "fyzen-explorer.exe")
busy.wait(20)
check("the folder goes when Fyzen has ended", gone(folder, 90))
code, text = run(setup, "--quiet")
usual = text.strip().splitlines()[-1].split(" in ", 1)[-1]
check("setup finds a folder of its own", code == 0 and there(usual + r"\fyzen-explorer.exe").is_file())
picture("remove.png", usual + r"\fyzen-explorer.exe", "--setup", "remove")
check("it goes again", run(usual + r"\fyzen-explorer.exe", "--setup", "remove", "--quiet")[0] == 0 and gone(usual, 90))
check("removing twice says so", run(setup, "--setup", "remove", "--quiet")[0] == 1)

begin = time.time()
code, text = run(portable, "--version")
first = time.time() - begin
check("the portable program unpacks and runs", code == 0 and "Fyzen Explorer " in text)
begin = time.time()
code, _ = run(portable, "--version")
print(f"     first start {first:.1f} s, later {time.time() - begin:.1f} s")
check("and again", code == 0)
data = args.portable.resolve().parent / "Fyzen Explorer Data"
data.mkdir(exist_ok=True)
picture("portable.png", portable, "--no-dbus")
print("     beside it:", sorted(p.name for p in data.rglob("*"))[:8])
broken = out / "broken.exe"
broken.write_bytes(args.portable.read_bytes()[:-1000])
code, text = run(windows(broken), "--version")
check("a broken download says so", code == 1 and "damaged" in text)
for _ in range(20):  # a scanner may still hold it
    try:
        broken.unlink()
        break
    except PermissionError:
        time.sleep(0.5)
print(f"{count} checks passed")
