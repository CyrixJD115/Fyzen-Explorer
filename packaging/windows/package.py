#!/usr/bin/env python3
"""Make the Windows releases: setup and the portable program.

    packaging/windows/package.py --binary fyzen-explorer.exe --qt QT --out dist

--runner is put before programs of Windows, to pack with Wine. --triple names
what Rust builds the stub for.
"""
import argparse
import glob
import os
import pathlib
import shutil
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))
import common  # noqa: E402
from common import ROOT, run  # noqa: E402

RUNTIME = ("vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll", "msvcp140_1.dll", "msvcp140_2.dll")


def bundle(args, out):
    exe = out / "fyzen-explorer.exe"
    shutil.copy(args.binary, exe)
    run(*args.runner, args.qt / "bin/windeployqt.exe", "--release", "--qmldir", ROOT / "qml", "--no-translations",
        "--no-opengl-sw", "--no-compiler-runtime", "--no-system-d3d-compiler", "--no-system-dxc-compiler", "--verbose", "0", exe)
    if args.tar:
        shutil.copy(args.tar / "bsdtar.exe", out)
        more = "bsdtar of libarchive (BSD-2-Clause, see libarchive.txt), with zlib, bzip2, liblzma and zstd"
        common.licenses(out / "licenses", "x86_64-pc-windows-msvc", more=more)
        shutil.copy(args.tar / "libarchive.txt", out / "licenses")
    else:
        common.licenses(out / "licenses", "x86_64-pc-windows-msvc")
    common.prune_qml(out / "qml")
    for style in common.STYLES:
        for part in ("", "StyleImpl"):
            common.remove(out / f"Qt6QuickControls2{style}{part}.dll")
    for unused in ("Qt6QuickNativeStyle.dll", "generic", "networkinformation", "qmltooling", "tls"):
        common.remove(out / unused)
    if args.runtime:
        for name in args.runtime.glob("*.dll"):
            shutil.copy(name, out)
    else:
        # Beside the program, so that nothing has to be installed first.
        found = sorted(glob.glob(os.path.join(os.environ["VCToolsRedistDir"], "x64", "Microsoft.VC*.CRT")))
        for name in RUNTIME:
            shutil.copy(os.path.join(found[-1], name), out)
    common.size(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=pathlib.Path, required=True)
    parser.add_argument("--qt", type=pathlib.Path, required=True)
    parser.add_argument("--out", type=pathlib.Path, required=True)
    parser.add_argument("--tar", type=pathlib.Path, help="folder made by build-tar.py")
    parser.add_argument("--runtime", type=pathlib.Path)
    parser.add_argument("--runner", action="append", default=[])
    parser.add_argument("--triple", default="x86_64-pc-windows-msvc")
    args = parser.parse_args()
    args.qt = args.qt.resolve()
    folder = common.fresh(args.out / "Fyzen Explorer")
    bundle(args, folder)
    stub = ROOT / "packaging/windows/stub"
    version = common.version()
    run("cargo", "build", "--locked", "--release", "--bin", "pack", cwd=stub)
    suffix = ".exe" if os.name == "nt" else ""
    for kind, name, what in (
        ("setup", f"Fyzen-Explorer-{version}-windows-x64-setup.exe", "Fyzen Explorer Setup"),
        ("portable", f"Fyzen-Explorer-{version}-windows-x64-portable.exe", "Fyzen Explorer Portable"),
    ):
        run("cargo", "build", "--locked", "--release", "--bin", "fyzen-stub", "--target", args.triple, cwd=stub,
            env=common.env(FYZEN_VERSION=version, FYZEN_WHAT=what, RUSTFLAGS="-Ctarget-feature=+crt-static"))
        run(stub / f"target/release/pack{suffix}", stub / f"target/{args.triple}/release/fyzen-stub.exe",
            folder, args.out / name, kind)


if __name__ == "__main__":
    main()
