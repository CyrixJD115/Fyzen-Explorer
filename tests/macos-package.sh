#!/bin/bash
# Install, start, replace and remove the macOS releases on this Mac, and take
# pictures of it. For a computer made for tests: it installs into /Applications.
#   tests/macos-package.sh IMAGE.dmg PACKAGE.pkg OUT
set -euo pipefail
image=$1 package=$2; mkdir -p "$3"; out=$(cd "$3" && pwd)
app="Fyzen Explorer.app"; exe="$app/Contents/MacOS/fyzen-explorer"
export FYZEN_PROFILE=$out/profile; mkdir -p "$FYZEN_PROFILE"
n=0
ok() { n=$((n + 1)); echo "ok   $1"; }
fail() { echo "FAILED: $1"; exit 1; }
picture() { # name, program, arguments
    local file=$out/$1; shift
    # A slow computer may still be opening the window.
    for _ in 1 2 3; do
        shot "$file" "$@"
        [[ -s $file && $(stat -f %z "$file") -gt 8000 ]] && { ok "$(basename "$file") is drawn"; return; }
    done
    cat "$out/log.txt"; fail "$(basename "$file") is not drawn"
}
shot() { # file, program, arguments
    local file=$1; shift; rm -f "$file"
    # macOS has no timeout of its own.
    "$@" --capture "$file" >"$out/log.txt" 2>&1 & local id=$!
    for _ in $(seq 90); do kill -0 $id 2>/dev/null || break; sleep 1; done
    if kill $id 2>/dev/null; then cat "$out/log.txt"; fail "$(basename "$file") takes too long"; fi
}
screen() { screencapture -x "$out/$1" 2>/dev/null && ok "$1 taken" || echo "     no picture of the screen"; }
sw_vers; uname -m
version=$(basename "$image" | cut -d- -f3)

rm -rf "/Applications/$app" "$HOME/Applications/$app"
hdiutil verify "$image" >/dev/null 2>&1; ok "the image is whole"
at=$(hdiutil attach "$image" -noverify -noautoopen | sed -n 's/.*\(\/Volumes\/.*\)/\1/p' | tail -1)
trap 'hdiutil detach "$at" -force >/dev/null 2>&1 || true' EXIT
[[ $(readlink "$at/Applications") == /Applications ]]; ok "the image leads to Applications"
[[ -f "$at/.DS_Store" && -n $(find "$at" -maxdepth 1 -name '.background*') ]]; ok "the image has its own look"
open "$at"; sleep 4; screen dmg.png
codesign --verify --deep --strict "$at/$app"; ok "the signature fits"
[[ $("$at/$exe" --version) == "Fyzen Explorer $version" ]]; ok "it runs from the image, version $version"
picture setup.png "$at/$exe" --setup install --wait 8000
printf 'janela.begin()\n' >"$out/begin.js"
shot "$out/none.png" "$at/$exe" --setup install --script "$(dirname "$0")/setup-cancel.js" --wait 80000
grep -q CANCEL_OK "$out/log.txt" && [[ ! -e "/Applications/$app" ]] || { cat "$out/log.txt"; fail "Cancel does not work"; }
ok "setup can be cancelled while it writes"
picture setup-writing.png "$at/$exe" --setup install --script "$out/begin.js" --wait 2600
picture setup-done.png "$at/$exe" --setup install --script "$out/begin.js" --wait 9000
[[ -x "/Applications/$exe" ]]; ok "setup's window installs into Applications"
codesign --verify --deep --strict "/Applications/$app"; ok "the copy is still signed"
diff -r "$at/$app" "/Applications/$app"; ok "and the same"
"$at/$exe" --setup install --quiet; ok "and it can be installed again"
[[ -z $(find /Applications -maxdepth 1 -name '.fyzen-*') ]]; ok "nothing is left over"
# Started as from the image, without a word about setup, it offers itself.
open -n "$at/$app"; sleep 6; screen opened-from-image.png
pkill -f "$at/$exe" || fail "it did not stay open"
ok "opened from the image, it stays open"
hdiutil detach "$at" -force >/dev/null; ok "the image can be ejected"

picture installed.png "/Applications/$exe" --no-dbus --wait 4000 "$HOME"
open -a "/Applications/$app" "$HOME"; sleep 6; screen opened.png
pgrep -f "/Applications/$exe" >/dev/null || fail "it did not stay open"; ok "the Finder's way of opening works"
pkill -f "/Applications/$exe"
if [[ $(uname -m) == arm64 ]] && arch -x86_64 /usr/bin/true 2>/dev/null; then
    arch -x86_64 "/Applications/$exe" --version >/dev/null; ok "the part for Intel runs in Rosetta"
fi
if spctl --assess --type execute "/Applications/$app" 2>/dev/null; then echo "     Gatekeeper knows it"; else echo "     Gatekeeper does not know it (no certificate)"; fi

rm -rf "/Applications/$app"
installer -pkg "$package" -dominfo | sed 's/^/     /'
sudo installer -pkg "$package" -target / | tail -2
[[ $("/Applications/$exe" --version) == "Fyzen Explorer $version" ]]; ok "the package installs for everyone"
codesign --verify --deep --strict "/Applications/$app"; ok "with its signature"
pkgutil --pkg-info org.furarchy.FyzenExplorer.pkg | sed 's/^/     /'
sudo installer -pkg "$package" -target / >/dev/null; ok "and once more over itself"
picture package.png "/Applications/$exe" --no-dbus --wait 4000 "$HOME"
sudo rm -rf "/Applications/$app"; sudo pkgutil --forget org.furarchy.FyzenExplorer.pkg >/dev/null
installer -pkg "$package" -target CurrentUserHomeDirectory | tail -1
[[ $("$HOME/Applications/$exe" --version) == "Fyzen Explorer $version" ]]; ok "or for one account, without an administrator"
rm -rf "$HOME/Applications/$app"
open -a Installer "$package"; sleep 7; screen installer.png; pkill -x Installer || true
echo "$n checks passed"
