#!/usr/bin/env python3
"""Pictures of Fyzen at places from modern to futuristic, with its real graphics.

    python tests/style.py FOLDER [BINARY] [--places 0,25,50] [--scenes list,racks]
                          [--size 1360x840] [--set KEY=JSON ...] [--name SUFFIX]

They are for looking at. It also checks that a change of the look leaves the
folder, the view and the selection alone, and that QML has nothing to complain
about. The settings of the desktop come from `--set`, as they stand in Mirai's
hypr-shell.json. On Linux it opens a hidden KWin for itself.
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import zlib
import struct
from pathlib import Path

HERE = Path(__file__).resolve().parent
SCENES = "stacks,list,grid,racks,settings,menu,properties,commands,split,groups"
BAD = re.compile(r"qrc:|Error:|_FAILED|panicked|Binding loop|Unable to assign")


def picture(path, tone):
    rows = b"".join(b"\0" + b"".join(bytes((tone[0] * x // 159, tone[1] * y // 99, tone[2])) for x in range(160)) for y in range(100))
    def chunk(name, data):
        return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 160, 100, 8, 2, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def fill(home):
    for folder, count in (("Documents", 7), ("Downloads", 3), ("Music", 0), ("Pictures", 12), ("Projects", 5), ("A folder with a rather long name", 2)):
        (home / folder).mkdir(parents=True)
        for i in range(count):
            (home / folder / f"{folder.lower()} {i}").mkdir()
            (home / folder / f"{folder.lower()} {i}" / "file.txt").write_text("Fyzen\n" * i * 90)
    for i, name in enumerate(("notes.md", "budget 2026.xlsx", "main.rs", "song.flac", "film.mkv", "archive.zip", "plans for the summer, second version.pdf",
                              "page.html", "script.py", "data.json", "Illustration.svg", "BIG DATA.bin")):
        (home / name).write_bytes((b"Fyzen Explorer keeps files\n# and shows them\n" * (i * i * 60 + 1)))
    picture(home / "sunset.png", (250, 120, 90))
    picture(home / "sea.png", (40, 160, 200))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("output", type=lambda p: Path(p).resolve())
    parser.add_argument("binary", nargs="?", type=lambda p: Path(p).resolve())
    parser.add_argument("--places", default="0,25,50,75,100")
    parser.add_argument("--scenes", default=SCENES)
    parser.add_argument("--size", default="1360x840")
    parser.add_argument("--set", action="append", default=[], metavar="KEY=JSON")
    parser.add_argument("--name", default="")
    parser.add_argument("--wait", type=int, default=1500)
    parser.add_argument("--part", type=int, default=600, help="how long after a change the pictures of writing and erasing are taken")
    args = parser.parse_args()
    if args.binary is None:
        args.binary = Path(subprocess.check_output(["bash", HERE / "find-binary.sh"], text=True).strip())
    args.output.mkdir(parents=True, exist_ok=True)
    width, height = args.size.split("x")
    desktop = dict(pair.split("=", 1) for pair in args.set)
    desktop = {key: json.loads(value) for key, value in desktop.items()}
    with tempfile.TemporaryDirectory(prefix="fyzen-style-", ignore_cleanup_errors=True) as temp:
        temp = Path(temp).resolve()
        home = temp / "home"
        fill(home)
        config = temp / "config/furarchy"
        config.mkdir(parents=True)
        (config / "hypr-shell.json").write_text(json.dumps(desktop))
        (temp / "run").mkdir(mode=0o700)
        plan = {"places": [int(p) for p in args.places.split(",") if p], "scenes": args.scenes.split(","), "out": str(args.output),
                "suffix": args.name and "-" + args.name, "wait": args.wait, "part": args.part, "live": "holoStyle" not in desktop}
        if not plan["live"]:
            plan["places"] = [desktop["holoStyle"]]
        script = temp / "style.js"
        script.write_text("const plan = " + json.dumps(plan) + "\n" + (HERE / "style.js").read_text())
        (temp / "devices.json").write_text(json.dumps([{"nome": "System", "caminho": "/", "raiz": True, "montado": True, "uso": 0.62, "tamanho": 500000000000, "livreTexto": "190 GB", "sistema": "btrfs"}]))
        env = {k: v for k, v in os.environ.items() if k in ("PATH", "LANG", "USER", "FYZEN_BACKEND")}
        env.update(HOME=str(home), XDG_CONFIG_HOME=str(temp / "config"), XDG_RUNTIME_DIR=str(temp / "run"), XDG_CACHE_HOME=str(temp / "cache"),
                   XDG_DATA_HOME=str(temp / "data"), XDG_STATE_HOME=str(temp / "state"), FYZEN_TRASH="home", FYZEN_DEVICES=str(temp / "devices.json"),
                   QT_FORCE_STDERR_LOGGING="1", SHELL="/bin/sh", ENV="", PS1="$ ", QT_ICON_THEME="")
        command = [str(args.binary), "--no-dbus", "--view", "list", "--width", width, "--height", height, "--script", str(script), str(home)]
        if os.environ.get("QT_QUICK_BACKEND"):
            env.update(QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND=os.environ["QT_QUICK_BACKEND"])
        else:
            kwin = shutil.which("kwin_wayland") or sys.exit("needs kwin_wayland, or QT_QUICK_BACKEND=software")
            go = temp / "go.sh"
            go.write_text("#!/bin/sh\nexport QT_QPA_PLATFORM=wayland\n" + " ".join("'" + c.replace("'", "'\\''") + "'" for c in command) + f" >{temp}/log 2>&1\necho $? >{temp}/code\n")
            go.chmod(0o755)
            command = [kwin, "--virtual", "--width", str(int(width) + 40), "--height", str(int(height) + 60), "--no-lockscreen", "--no-global-shortcuts",
                       "--socket", "fyzen-style", "--exit-with-session", str(go)]
        done = subprocess.run(command, env=env, cwd=temp, timeout=600, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
        log = (temp / "log").read_text(errors="replace") if (temp / "log").is_file() else done.stdout
        lines = [l for l in log.splitlines() if "propagateSizeHints" not in l]
        print("\n".join(lines[-40:]))
        if "STYLE_OK" not in log or any(BAD.search(l) for l in lines):
            sys.exit("failed")


if __name__ == "__main__":
    main()
