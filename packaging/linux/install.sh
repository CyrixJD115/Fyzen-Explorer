#!/bin/sh
# Put this folder where programs of your account live, and into the menu.
#   ./install.sh [--remove]
set -eu
id=org.furarchy.FyzenExplorer
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
app=$HOME/.local/lib/fyzen-explorer
link=$HOME/.local/bin/fyzen-explorer
refresh() {
    update-desktop-database "$data/applications" 2>/dev/null || true
}
case ${1-} in
--remove)
    if [ "$(readlink "$link" 2>/dev/null)" = "$app/fyzen-explorer" ]; then rm "$link"; fi
    if [ -f "$app/fyzen-explorer" ]; then rm -r "$app"; fi
    rm -f "$data/applications/$id.desktop" "$data/icons/hicolor/scalable/apps/$id.svg"
    refresh
    echo "Removed. Your settings are still in ${XDG_CONFIG_HOME:-$HOME/.config}/furarchy/fyzen-explorer."
    exit ;;
"") ;;
*) echo "Usage: $0 [--remove]" >&2; exit 2 ;;
esac
here=$(cd -- "$(dirname -- "$0")" && pwd)
[ "$here" != "$app" ] || { echo "It is installed already." >&2; exit 1; }
if [ -e "$link" ] && [ ! -L "$link" ]; then
    echo "$link is a program of its own. Move it away first." >&2; exit 1
fi
new=$app.new.$$
trap 'rm -rf "$new"' EXIT
mkdir -p "$HOME/.local/lib" "$HOME/.local/bin" "$data/applications" "$data/icons/hicolor/scalable/apps"
cp -R "$here" "$new"
"$new/fyzen-explorer" --version >/dev/null
if [ -d "$app" ]; then mv "$app" "$new/old"; fi
mv "$new" "$app"
rm -rf "$app/old"
ln -sfn "$app/fyzen-explorer" "$link"
cp "$here/$id.svg" "$data/icons/hicolor/scalable/apps/$id.svg"
# In a .desktop file these characters are special between quotes.
exe=$(printf '%s' "$app/fyzen-explorer" | sed 's/["$`\\]/\\\\&/g; s/%/%%/g')
while IFS= read -r line; do
    case $line in
    Exec=fyzen-explorer*) printf 'Exec="%s"%s\n' "$exe" "${line#Exec=fyzen-explorer}" ;;
    *) printf '%s\n' "$line" ;;
    esac
done <"$here/$id.desktop" >"$data/applications/$id.desktop"
refresh
echo "Installed. Start it from the menu, or as fyzen-explorer."
