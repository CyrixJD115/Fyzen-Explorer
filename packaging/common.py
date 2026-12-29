"""What packing for all three systems has in common."""
import os
import pathlib
import re
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
QT = "6.12.1"
# Dialogs load the style that is set, and Fyzen sets Basic.
STYLES = ("Fusion", "Imagine", "Material", "Universal", "FluentWinUI3", "Windows", "macOS", "iOS")


def run(*command, **more):
    print("+", *command, flush=True)
    return subprocess.run([str(c) for c in command], check=True, **more)


def version():
    return re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]


def licenses(out, *targets, more=""):
    targets = [a for t in targets for a in ("--target", t)]
    run(sys.executable, ROOT / "packaging/licenses.py", out, "--qt", QT, "--more", more, *targets)


def remove(path):
    path = pathlib.Path(path)
    if path.is_dir() and not path.is_symlink():
        shutil.rmtree(path)
    elif path.exists() or path.is_symlink():
        path.unlink()


def fresh(path):
    path = pathlib.Path(path).resolve()
    remove(path)
    path.mkdir(parents=True)
    return path


def prune_qml(folder):
    """Leave out other styles, and what only editors and debuggers read."""
    controls = folder / "QtQuick/Controls"
    for style in STYLES:
        remove(controls / style)
    remove(folder / "QtQuick/NativeStyle")
    for style in STYLES:
        remove(folder / "QtQuick/Dialogs/quickimpl/qml" / f"+{style}")
    for path in list(folder.rglob("*")):
        if path.suffix in (".qmltypes", ".debug", ".pdb") or path.name == "designer" or path.name.endswith(".dSYM"):
            remove(path)


def libraries(path):
    """The libraries an ELF file asks for by name."""
    text = subprocess.run(["readelf", "-d", str(path)], check=True, capture_output=True, text=True, env=env(LC_ALL="C")).stdout
    return re.findall(r"\(NEEDED\).*\[(.+)\]", text)


def size(folder):
    files = [p for p in pathlib.Path(folder).rglob("*") if p.is_file() and not p.is_symlink()]
    total = sum(p.stat().st_size for p in files)
    print(f"{folder}: {len(files)} files, {total / 1048576:.0f} MB", flush=True)


def env(**more):
    return {**os.environ, **{k: str(v) for k, v in more.items()}}
