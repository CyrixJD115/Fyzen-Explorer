#!/usr/bin/env bash
# Make the two small disk images that stand in for what is inside an AppImage.
# They are kept in the repository, so tests need no squashfs-tools.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -r -- "$tmp"' EXIT
root="$tmp/root"
icons="$root/usr/share/icons/hicolor/256x256/apps"
mkdir -p "$icons" "$root/usr/share/applications"
python3 - "$icons/paperfox.png" "$root/small.png" <<'PY'
import struct, sys, zlib
def png(path, side, colour):
    part = lambda name, data: struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))
    rows = (b"\0" + bytes(colour) * side) * side
    open(path, "wb").write(b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">2I5B", side, side, 8, 2, 0, 0, 0))
                           + part(b"IDAT", zlib.compress(rows, 9)) + part(b"IEND", b""))
png(sys.argv[1], 256, (250, 130, 20))
png(sys.argv[2], 32, (20, 130, 250))
PY
cat > "$root/usr/share/applications/paperfox.desktop" <<'ENTRY'
[Desktop Entry]
Type=Application
Name=Paper Fox
Comment=Folds paper
Comment[de]=Faltet Papier
Comment[en]=Folds paper in English
Exec=env FOX=1 AppRun --fold %F
Icon=paperfox
Categories=Graphics;
NoDisplay=true
TryExec=AppRun
X-AppImage-Version=1.4.2
Actions=new;

[Desktop Action new]
Name=New sheet
Exec=AppRun --new
ENTRY
ln -s usr/share/applications/paperfox.desktop "$root/paperfox.desktop"
ln -s small.png "$root/.DirIcon"
ln -s loop "$root/loop"
ln -s ../../etc/hostname "$root/outside"
yes 'paper fox' | head -c 300000 > "$root/usr/long.txt" || true
for kind in zstd gzip; do
    rm -f "$here/appimage-$kind.squashfs"
    mksquashfs "$root" "$here/appimage-$kind.squashfs" -comp "$kind" -all-root -nopad -no-xattrs \
        -all-time 0 -mkfs-time 0 -no-progress -quiet
done
