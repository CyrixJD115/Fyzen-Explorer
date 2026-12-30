#!/bin/bash
# Start and install the Linux releases on this system, in a home of their own.
#   tests/linux-package.sh IMAGE.AppImage ARCHIVE.zip OUT
set -euo pipefail
image=$(realpath "$1") archive=$(realpath "$2"); mkdir -p "$3"; out=$(cd "$3" && pwd)
root=$(cd "$(dirname "$0")/.." && pwd)
[[ -z ${UI-} ]] || UI=$(realpath "$UI")
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export HOME=$tmp/home FYZEN_PROFILE=$tmp/profile FYZEN_TRASH=home XDG_RUNTIME_DIR=$tmp/run
export XDG_DATA_HOME=$HOME/.local/share XDG_CONFIG_HOME=$HOME/.config LIBGL_ALWAYS_SOFTWARE=1
mkdir -p "$HOME/Documents" "$HOME/Music" "$FYZEN_PROFILE"; mkdir -m 700 "$XDG_RUNTIME_DIR"
echo text >"$HOME/notes.txt"
unset DISPLAY WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS
n=0
ok() { n=$((n + 1)); echo "ok   $1"; }
fail() { echo "FAILED: $1"; exit 1; }
picture() { # name, command
    local file=$out/$1; shift; rm -f "$file"
    timeout 90 "$@" --no-dbus --wait 3500 --capture "$file" "$HOME" >"$tmp/log" 2>&1 || { cat "$tmp/log"; fail "$(basename "$file")"; }
    [[ -s $file && $(stat -c %s "$file") -gt 8000 ]] || { cat "$tmp/log"; fail "$(basename "$file") is not drawn"; }
    # Without its own plugins, Qt would say so and go on.
    if grep -iE "cannot open shared|not installed|could not load|plugin .* not found" "$tmp/log"; then fail "$(basename "$file") misses something"; fi
    ok "$(basename "$file") is drawn"
}
. /etc/os-release; echo "$PRETTY_NAME, $(ldd --version 2>&1 | head -1)"
missing=$(ldconfig -p | grep -cE 'libxcb-cursor|libva.so|libpulse.so' || true); echo "     of libxcb-cursor, libva and libpulse, $missing are installed"
python3 -c 'import sys, zipfile; zipfile.ZipFile(sys.argv[1]).testzip()' "$archive" 2>/dev/null || true
cd "$tmp"; unzip -q "$archive"; folder=$(echo "$tmp"/fyzen-explorer-*)
version=$(basename "$folder" | sed 's/fyzen-explorer-//')
[[ $("$folder/fyzen-explorer" --version) == "Fyzen Explorer $version" ]]; ok "the zip runs, version $version"
"$folder/bsdtar" --version | grep -q liblzma; ok "its bsdtar runs"
QT_QPA_PLATFORM=offscreen picture zip.png "$folder/fyzen-explorer"
if command -v Xvfb >/dev/null; then
    Xvfb :93 -screen 0 1280x800x24 >/dev/null 2>&1 & x=$!; sleep 2
    DISPLAY=:93 QT_QPA_PLATFORM=xcb picture zip-x11.png "$folder/fyzen-explorer"
    DISPLAY=:93 QT_QPA_PLATFORM=xcb picture zip-racks.png "$folder/fyzen-explorer" --view racks
    kill $x
fi
if ! weston --version >/dev/null 2>&1; then echo "     no working weston here, so Wayland is not tried"; else
    weston --backend=headless-backend.so --socket=wl-fyzen --idle-time=0 >"$tmp/weston" 2>&1 & w=$!; sleep 3
    WAYLAND_DISPLAY=wl-fyzen QT_QPA_PLATFORM=wayland picture zip-wayland.png "$folder/fyzen-explorer"
    kill $w
fi
run=("$image"); if [[ ! -e /dev/fuse ]] || ! "$image" --version >/dev/null 2>&1; then run=("$image" --appimage-extract-and-run); echo "     no FUSE here, so it unpacks itself"; fi
[[ $("${run[@]}" --version) == "Fyzen Explorer $version" ]]; ok "the AppImage runs"
QT_QPA_PLATFORM=offscreen picture appimage.png "${run[@]}"
"$folder/install.sh"; [[ $("$HOME/.local/bin/fyzen-explorer" --version) == "Fyzen Explorer $version" ]]; ok "install.sh works"
"$folder/install.sh" >/dev/null; [[ ! -e $HOME/.local/lib/fyzen-explorer/old ]]; ok "and once more"
grep -q "^Exec=\"$HOME/.local/lib/fyzen-explorer/fyzen-explorer\" -- %U" "$XDG_DATA_HOME/applications/org.furarchy.FyzenExplorer.desktop"; ok "the menu has it"
"$HOME/.local/lib/fyzen-explorer/install.sh" --remove >/dev/null; [[ -z $(find "$HOME/.local" ! -type d ! -name mimeinfo.cache ! -name intent.cache) ]]; ok "and it can be removed"
# With UI=FOLDER also the tests of the window, which take QtTest from that folder.
if [[ ${UI-} ]]; then cp -r "$UI/." "$folder"; (cd "$root" && python3 tests/ui.py "$folder/fyzen-explorer"); ok "the window tests pass with it"; fi
echo "$n checks passed"
