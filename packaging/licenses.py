#!/usr/bin/env python3
"""Write the licences of everything a release contains into a folder.

    packaging/licenses.py OUT [--target TRIPLE]
"""
import argparse
import json
import pathlib
import shutil
import subprocess

root = pathlib.Path(__file__).resolve().parent.parent
NOTICE = """Fyzen Explorer {version}
Copyright CyrixJD115 and contributors. GPL-3.0-or-later, see GPL-3.0.txt.
Source: https://github.com/CyrixJD115/Fyzen-Explorer

This release also contains the following, in files of their own unless noted.

Qt {qt} (LGPL-3.0, see LGPL-3.0.txt and GPL-3.0.txt)
  Unchanged, as published by The Qt Company. You may replace these libraries.
  Source: https://download.qt.io/official_releases/qt/
FFmpeg (LGPL-2.1-or-later, see LGPL-2.1.txt)
  Unchanged, as it comes with Qt. Source: https://ffmpeg.org and
  https://download.qt.io/official_releases/qt/
libvterm (MIT, see libvterm.txt), inside the program
Orbitron, Rajdhani and Space Grotesk (SIL Open Font License 1.1, see OFL-*.txt), inside the program
Libraries in Rust (see rust.txt), inside the program
{more}"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=pathlib.Path)
    parser.add_argument("--target", action="append", default=[])
    parser.add_argument("--qt", default="6")
    parser.add_argument("--more", default="")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    command = ["cargo", "metadata", "--locked", "--format-version", "1", "--manifest-path", str(root / "Cargo.toml")]
    for target in args.target:
        command += ["--filter-platform", target]
    data = json.loads(subprocess.run(command, check=True, stdout=subprocess.PIPE).stdout)
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    # Follow what ends up in the program, not what only builds or tests it.
    seen, todo = set(), [data["resolve"]["root"]]
    while todo:
        name = todo.pop()
        if name in seen:
            continue
        seen.add(name)
        for dep in nodes[name]["deps"]:
            if any(kind["kind"] is None for kind in dep["dep_kinds"]):
                todo.append(dep["pkg"])
    texts = {}
    for package in data["packages"]:
        if package["id"] not in seen or package["id"] == data["resolve"]["root"]:
            continue
        folder = pathlib.Path(package["manifest_path"]).parent
        title = f'{package["name"]} {package["version"]} ({package["license"] or "see below"})'
        found = [f for f in sorted(folder.iterdir()) if f.is_file()
                 and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE"))]
        for file in found or [None]:
            text = file.read_text(errors="replace").strip() if file else "Licence as named above."
            texts.setdefault(text, []).append(title)
    with open(args.out / "rust.txt", "w", encoding="utf-8", newline="\n") as out:
        for text, titles in sorted(texts.items(), key=lambda t: t[1]):
            out.write("\n".join(titles) + "\n\n" + text + "\n\n" + "=" * 78 + "\n\n")
    version = next(p["version"] for p in data["packages"] if p["id"] == data["resolve"]["root"])
    (args.out / "NOTICE.txt").write_text(NOTICE.format(version=version, qt=args.qt, more=args.more), encoding="utf-8")
    shutil.copy(root / "LICENSE", args.out / "GPL-3.0.txt")
    shutil.copy(root / "vendor/libvterm/LICENSE", args.out / "libvterm.txt")
    for file in [*(root / "packaging/licenses").glob("*.txt"), *(root / "assets/fonts").glob("OFL-*.txt")]:
        shutil.copy(file, args.out / file.name)


if __name__ == "__main__":
    main()
