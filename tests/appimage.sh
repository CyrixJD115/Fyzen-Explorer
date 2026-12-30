#!/usr/bin/env bash
# AppImages: their own icons in every view, the question before the first start, the
# entry in the launcher, and their properties. In a private home without a desktop.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
bin=$(realpath "$(bash "$here/find-binary.sh" "${1:-}")")
shown=${2:-}
tmp=$(mktemp -d)
trap 'rm -r -- "$tmp"' EXIT
cd "$tmp"
export HOME="$tmp/home" XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/data" XDG_CACHE_HOME="$tmp/cache"
export XDG_STATE_HOME="$tmp/state" XDG_RUNTIME_DIR="$tmp/rt" FYZEN_TRASH=home FYZEN_DEVICES="$tmp/devices.json"
export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_FORCE_STDERR_LOGGING=1
unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS HYPRLAND_INSTANCE_SIGNATURE
base="$HOME/apps"
mkdir -p "$base" "$XDG_DATA_HOME/applications"
mkdir -m700 "$XDG_RUNTIME_DIR"
echo '[]' >"$FYZEN_DEVICES"

# A real program with an image behind it, which writes down that it ran.
printf '#include <stdio.h>\n#include <stdlib.h>\nint main(void){char p[4096];snprintf(p,sizeof p,"%%s/ran",getenv("HOME"));FILE*f=fopen(p,"w");return !f||fclose(f);}\n' >run.c
cc -o run run.c
python3 - run "$here/data" "$base" <<'PY'
import pathlib, struct, sys
head = bytearray(pathlib.Path(sys.argv[1]).read_bytes())
data, base = map(pathlib.Path, sys.argv[2:])
head[8:11] = b"AI\x02"
end = struct.unpack_from("<Q", head, 0x28)[0] + struct.unpack_from("<H", head, 0x3A)[0] * struct.unpack_from("<H", head, 0x3C)[0]
assert end == len(head)
for name, kind in (("Paper Fox.AppImage", "zstd"), ("Other.AppImage", "gzip"), ("Known.AppImage", "gzip")):
    (base / name).write_bytes(head + (data / f"appimage-{kind}.squashfs").read_bytes())
(base / "Empty.AppImage").write_bytes(head)
(base / "notes.txt").write_text("paper")
PY
# Another tool made an entry for this one already.
printf '[Desktop Entry]\nType=Application\nName=Known\nExec="%s" %%U\n' "$base/Known.AppImage" >"$XDG_DATA_HOME/applications/known.desktop"
# This one's file is gone: a newer version took its place.
printf '[Desktop Entry]\nType=Application\nName=Paper Fox\nExec=x\nX-Fyzen-AppImage=%s\n' "$base/Old.AppImage" >"$XDG_DATA_HOME/applications/fyzen-Old.desktop"

for view in grid list stacks racks; do
    timeout 20 "$bin" --no-dbus --view "$view" --width 1200 --height 820 --wait 3000 --capture "$view.png" "$base" >"$view.log" 2>&1 &
done
wait
timeout 20 "$bin" --no-dbus --view grid --width 1200 --height 820 --wait 9000 --capture properties.png \
    --script "$here/appimage.js" "$base" >script.log 2>&1 || true
[ -z "$shown" ] || { mkdir -p "$shown"; cp ./*.png "$shown"; }
cat script.log
grep -q APPIMAGE_OK script.log
if grep -Eq 'qrc:|Error:|FAILED|panicked' ./*.log; then grep -E 'qrc:|Error:|FAILED|panicked' ./*.log; exit 1; fi

[ -e "$HOME/ran" ] && [ -x "$base/Paper Fox.AppImage" ] && [ ! -x "$base/Empty.AppImage" ]
entry="$XDG_DATA_HOME/applications/fyzen-Other.desktop"
[ -e "$entry" ] && [ ! -e "$XDG_DATA_HOME/applications/fyzen-Old.desktop" ] && [ ! -e "$XDG_DATA_HOME/applications/fyzen-Paper-Fox.desktop" ]
grep -qx "Exec=\"$base/Other.AppImage\" --fold %F" "$entry"
cmp <(ls "$XDG_DATA_HOME/fyzen-explorer/appimages") <(echo fyzen-Other.png)
if command -v desktop-file-validate >/dev/null; then desktop-file-validate "$entry"; fi
python3 - <<'PY'
from PIL import Image
for view in ("grid", "list", "stacks", "racks"):
    colours = dict((rgb, n) for n, rgb in Image.open(view + ".png").convert("RGB").getcolors(1 << 22))
    own = sum(n for (r, g, b), n in colours.items() if abs(r - 250) < 30 and abs(g - 130) < 25 and b < 60)
    assert own > {"grid": 5000, "list": 300}.get(view, 1500), (view, own)
    print(view, own)
PY
# With a compression Fyzen does not know, libappimage is asked if it is here.
if command -v mksquashfs >/dev/null && ldconfig -p | grep -q libappimage.so; then
    mkdir -p root && printf '[Desktop Entry]\nName=Backup\n' >root/a.desktop
    mksquashfs root xz.squashfs -comp xz -quiet -no-progress >/dev/null
    python3 -c 'import sys; h=open(sys.argv[1],"rb").read(); d=bytearray(h); d[8:11]=b"AI\2"; open("xz.AppImage","wb").write(d+open("xz.squashfs","rb").read())' run
    "$bin" --read-appimage entry "$tmp/xz.AppImage" | grep -qx Name=Backup
    echo "libappimage answered"
fi
echo "AppImages verified"
