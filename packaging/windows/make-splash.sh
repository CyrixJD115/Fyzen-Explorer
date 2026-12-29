#!/bin/bash
# Draw what the stub shows while it unpacks: the plan of the emblem, and the
# emblem itself. Raw BGRA, 880x560, both frames after each other, compressed.
# Needs rsvg-convert, ImageMagick and zstd. Run it after a change to the emblem.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
root=$here/../..
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export XDG_DATA_HOME=$tmp/data; mkdir -p "$XDG_DATA_HOME/fonts"
cp "$root"/assets/fonts/*.ttf "$XDG_DATA_HOME/fonts/"
emblem=$(sed -e '1s/<svg[^>]*>/<g>/' -e 's/<\/svg>/<\/g>/' "$root/assets/org.furarchy.FyzenExplorer.svg")
frame() { # name, strength of the emblem
cat >"$tmp/$1.svg" <<SVG
<svg xmlns="http://www.w3.org/2000/svg" width="880" height="560" viewBox="0 0 440 280">
<defs>
 <linearGradient id="panel" x2="0" y2="1"><stop stop-color="#0c1c33"/><stop offset="1" stop-color="#060d1c"/></linearGradient>
 <linearGradient id="edge" x2="1" y2="1"><stop stop-color="#7ff6ff"/><stop offset=".5" stop-color="#00e0f0" stop-opacity=".55"/><stop offset="1" stop-color="#488df8"/></linearGradient>
 <pattern id="lines" width="4" height="4" patternUnits="userSpaceOnUse"><path d="M0 .5h4" stroke="#00e0f0" stroke-opacity=".05"/></pattern>
 <filter id="glow" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="7"/></filter>
</defs>
<path d="M34 14H412L426 28V252L412 266H28L14 252V34Z" fill="none" stroke="#00d5ea" stroke-opacity=".55" stroke-width="5" filter="url(#glow)"/>
<path id="p" d="M34 14H412L426 28V252L412 266H28L14 252V34Z" fill="url(#panel)" fill-opacity=".97"/>
<path d="M34 14H412L426 28V252L412 266H28L14 252V34Z" fill="url(#lines)" stroke="url(#edge)" stroke-width="1.4"/>
<path d="M14 60V34L34 14H96" fill="none" stroke="#9affff" stroke-width="3"/>
<path d="M426 220V252L412 266H350" fill="none" stroke="#488df8" stroke-width="3"/>
<g opacity="$2" transform="translate(156 36)">$emblem</g>
<text x="220" y="196" text-anchor="middle" font-family="Orbitron" font-weight="700" font-size="21" letter-spacing="3" fill="#e6fbff">FYZEN EXPLORER</text>
</svg>
SVG
rsvg-convert "$tmp/$1.svg" -o "$tmp/$1.png"
magick "$tmp/$1.png" -background none -channel RGBA -depth 8 "BGRA:$tmp/$1.raw"
}
frame plan 0.13
frame full 1
cat "$tmp/plan.raw" "$tmp/full.raw" | zstd -q -19 -f -o "$here/stub/src/splash.zst"
cp "$tmp/full.png" "${1:-/dev/null}" 2>/dev/null || true
ls -l "$here/stub/src/splash.zst"
