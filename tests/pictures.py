#!/usr/bin/env python3
"""Take pictures of the real window with its real graphics.

    python tests/pictures.py FOLDER [BINARY]

They are for looking at: that shaders, fonts and icons work on this system.
"""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
out = Path(sys.argv[1]).resolve()
out.mkdir(parents=True, exist_ok=True)
name = "fyzen-explorer.exe" if os.name == "nt" else "fyzen-explorer"
binary = Path(sys.argv[2]) if len(sys.argv) > 2 else HERE.parent / "target/release" / name
failed = False
with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as temp:
    temp = Path(temp).resolve()
    home = temp / "home"
    for folder in ("Documents", "Downloads", "Music", "Pictures", "Videos", "Desktop", "Projects/fyzen", "Projects/notes"):
        (home / folder).mkdir(parents=True)
    for file in ("Plans.pdf", "Budget.xlsx", "main.rs", "photo.png", "song.flac", "film.mkv", "archive.zip", "readme.md", "page.html", "script.py", "data.json", "Projects/fyzen/a.txt"):
        (home / file).write_text("Fyzen Explorer\n" * 40)
    env = dict(os.environ, HOME=str(home), USERPROFILE=str(home), FYZEN_PROFILE=str(temp / "profile"), FYZEN_TRASH="home", QT_FORCE_STDERR_LOGGING="1")
    for view in ("stacks", "list", "grid", "racks"):
        for screen in ("", "offscreen"):
            if screen:
                env.update(QT_QPA_PLATFORM=screen, QT_QUICK_BACKEND="software")
            elif sys.platform == "linux" and not (env.get("DISPLAY") or env.get("WAYLAND_DISPLAY")):
                continue
            else:
                env.pop("QT_QPA_PLATFORM", None)
                env.pop("QT_QUICK_BACKEND", None)
            picture = out / f"{view}{'-' + screen if screen else ''}.png"
            command = [str(binary), "--no-dbus", "--view", view, "--width", "1280", "--height", "800", "--wait", "4000", "--capture", str(picture), str(home)]
            try:
                done = subprocess.run(command, env=env, timeout=60, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
                text = done.stdout.decode("utf-8", "replace").strip()
            except subprocess.TimeoutExpired:
                text = "no answer"
            good = picture.is_file()
            failed |= not good
            print("ok     " if good else "FAILED ", picture.name, text)
sys.exit(failed)
