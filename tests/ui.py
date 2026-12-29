#!/usr/bin/env python3
"""Drive the real window on Linux, macOS and Windows, without a screen.

    python tests/ui.py [BINARY] [--only NAME,...] [--runner PROGRAM] [--show]

Every case has a home, a profile and a trash of its own. The checks that need a
shell of Unix, Mirai or a session bus are in the scripts beside this one.
"""
import argparse
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
WINDOWS = os.name == "nt"
BAD = re.compile(r"qrc:|Error:|_FAILED|roteiro:|panicked|Cannot assign|is not a type")
# Qt says these about its own files or about a missing screen.
HARMLESS = re.compile(r"usedbeforedeclared|This plugin does not support|propagateSizeHints")


class Case:
    def __init__(self, options, name):
        self.options = options
        self.dir = Path(tempfile.mkdtemp(prefix=f"fyzen-{name}-")).resolve()
        self.home = self.dir / "home"
        self.home.mkdir()
        self.env = {}

    def still(self):
        """Turn motion off, as in Fyzen's own settings."""
        for found in list((self.dir / "profile").rglob("preferences.json")):
            (found.parent / "appearance.json").write_text('{"motion":"off"}')

    def files(self, folder):
        base = self.home / folder
        base.mkdir(parents=True, exist_ok=True)
        return base

    def run(self, script, marker, base, *args, timeout=60):
        env = dict(os.environ)
        for name in ("WAYLAND_DISPLAY", "DISPLAY", "DBUS_SESSION_BUS_ADDRESS", "HYPRLAND_INSTANCE_SIGNATURE", "TERMINAL"):
            if not self.options.show:
                env.pop(name, None)
        devices = self.dir / "devices.json"
        devices.write_text("[]")
        env.update(
            HOME=str(self.home),
            USERPROFILE=str(self.home),
            FYZEN_PROFILE=str(self.dir / "profile"),
            FYZEN_TRASH="home",
            FYZEN_DEVICES=str(devices),
            QT_FORCE_STDERR_LOGGING="1",
            HISTFILE=os.devnull,
            **self.env,
        )
        if not self.options.show:
            env.update(QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software")
        command = [*self.options.runner, str(self.options.binary), "--no-dbus", "--script", str(HERE / script), *args, str(base)]
        try:
            done = subprocess.run(command, env=env, cwd=self.dir, timeout=timeout, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            text = done.stdout.decode("utf-8", "replace")
        except subprocess.TimeoutExpired as late:
            raise AssertionError(f"no answer in {timeout} s\n" + (late.stdout or b"").decode("utf-8", "replace")) from None
        bad = [line for line in text.splitlines() if BAD.search(line) and not HARMLESS.search(line)]
        assert marker in text and not bad, f"{marker} expected\n{text}"

    def close(self):
        shutil.rmtree(self.dir, ignore_errors=True)


def workflow(case):
    base = case.files("fyzen-explorer-test-fixture")
    for sub in ("dest", "second"):
        (base / sub).mkdir()
    (base / "data #1.txt").write_bytes(b"amber\n")
    (base / "sample.txt").write_bytes(b"blue\n")
    case.run("workflow.js", "WORKFLOW_OK", base, "--view", "list")
    assert (base / "second/data #1.txt").is_file()
    assert (base / "dest/data #1.txt").is_symlink()
    assert (base / "more.md").is_file() and (base / "fresh").is_dir()
    assert not (base / "sample.txt").exists()
    assert (base / "renamed.txt").read_bytes() == b"amber\n"


def menus(case):
    base = case.files("fyzen-menu-fixture")
    (base / "folder").mkdir()
    for name in ("note.txt", "other.txt"):
        (base / name).touch()
    for marker in ("MENUS_SAVED", "MENUS_RESTORED"):
        if marker == "MENUS_RESTORED":
            case.still()
        case.run("menus.js", marker, base, "--view", "list", "--width", "900", "--height", "560")
    (base / "folder/Projects/Long folder names/Assets/Environment/Materials/Textures/Coatings").mkdir(parents=True)
    case.run("navigation.js", "NAVIGATION_OK", base, "--view", "stacks", "--width", "1440", "--height", "560")


def racks(case):
    base = case.files("fyzen-racks-fixture")
    for i in range(1, 100):
        for sub in "abcd":
            (base / f"d{i:02}" / f"inner {sub}").mkdir(parents=True)
        (base / f"d{i:02}/text.txt").write_bytes(b"hello\n")
    (base / "bytes").mkdir()
    (base / "bytes/data.bin").write_bytes(b"RAKS" + bytes(100000))
    case.run("racks.js", "RACKS_OK", base, "--view", "racks", "--width", "1400", "--height", "860", timeout=120)


def archive(case):
    base = case.files("fyzen-archive-fixture")
    (base / "chosen").mkdir()
    content = "original UTF-8 content · β\n".encode()
    (base / "sample.txt").write_bytes(content)
    case.run("archive.js", "ARCHIVE_PASSED", base, "--view", "list", "--width", "900", "--height", "560")
    for member in ("sample (2).txt", "Bundle/sample.txt", "chosen/sample.txt"):
        assert (base / member).read_bytes() == content, member


def motion(case):
    base = case.files("fyzen-motion-fixture")
    (base / "other").mkdir()
    (base / "left.txt").touch()
    (base / "other/right.txt").touch()
    for phase in ("SAVED", "RESTORED"):
        case.run("motion.js", f"MOTION_{phase}", base, "--settings")


def live(case):
    if WINDOWS or case.options.runner:
        # The test types commands of a Unix shell.
        bash = Path(r"C:\Program Files\Git\bin\bash.exe")
        if not bash.is_file():
            print("skipped live: Git Bash is not here")
            return
        case.env["FYZEN_SHELL"] = str(bash)
    for view in ("stacks", "list", "grid", "racks"):
        # It turns motion off along the way.
        shutil.rmtree(case.dir / "profile", ignore_errors=True)
        base = case.files(f"{view}/fyzen-live-fixture")
        for name in ("a1", "c1"):
            (base / name).mkdir()
        for name in ("a2", "a3.txt", "c2.txt", "c3.txt"):
            (base / name).touch()
        case.run("live.js", "LIVE_OK", base, "--view", view, "--width", "1500", "--height", "1000", timeout=90)


def space(case):
    for view in ("list", "grid", "stacks", "racks"):
        base = case.files(f"{view}/fyzen-empty-space-fixture")
        for i in "123":
            (base / f"file {i}.txt").write_bytes(i.encode())
        case.run("empty-space.js", "EMPTY_SPACE_OK", base, "--view", view, "--width", "1260", "--height", "700")


def shell(case):
    base = case.files("fyzen-shell-fixture")
    (base / "inner").mkdir()
    case.run("shell.js", "SHELL_OK", base, timeout=90)


CASES = [workflow, menus, racks, archive, motion, live, space, shell]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("binary", nargs="?")
    parser.add_argument("--only", default="")
    parser.add_argument("--runner", default="")
    parser.add_argument("--show", action="store_true", help="on the screen, with its real graphics")
    options = parser.parse_args()
    options.runner = options.runner.split()
    name = "fyzen-explorer.exe" if WINDOWS else "fyzen-explorer"
    found = [options.binary] if options.binary else [HERE.parent / "target" / kind / name for kind in ("release", "debug")]
    options.binary = next((Path(p).resolve() for p in found if Path(p).is_file()), None)
    if not options.binary:
        sys.exit("Build Fyzen Explorer first, or name its binary")
    wanted = set(filter(None, options.only.split(",")))
    failed = 0
    for check in CASES:
        if wanted and check.__name__ not in wanted:
            continue
        case, start = Case(options, check.__name__), time.monotonic()
        try:
            check(case)
            print(f"ok      {check.__name__}  {time.monotonic() - start:.1f} s", flush=True)
        except (AssertionError, OSError) as problem:
            failed += 1
            print(f"FAILED  {check.__name__}\n{problem}\n", flush=True)
        finally:
            case.close()
    sys.exit(bool(failed))


if __name__ == "__main__":
    main()
