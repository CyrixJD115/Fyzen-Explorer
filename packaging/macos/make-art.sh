#!/bin/bash
# Draw the icon of the bundle, the background of the disk image and that of the
# package. Needs rsvg-convert and Python. Run it after a change to the emblem.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
root=$here/../..
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export XDG_DATA_HOME=$tmp/data; mkdir -p "$XDG_DATA_HOME/fonts"
cp "$root"/assets/fonts/*.ttf "$XDG_DATA_HOME/fonts/"
emblem=$(sed -e '1s/<svg[^>]*>/<g>/' -e 's/<\/svg>/<\/g>/' "$root/assets/org.furarchy.FyzenExplorer.svg")

# macOS puts whatever does not fill its tile onto a grey one, so bring our own.
cat >"$tmp/icon.svg" <<SVG
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">
<defs>
 <linearGradient id="tile" x2="0" y2="1"><stop stop-color="#16345c"/><stop offset=".55" stop-color="#0a1830"/><stop offset="1" stop-color="#050b18"/></linearGradient>
 <linearGradient id="edge" x2="0" y2="1"><stop stop-color="#9affff" stop-opacity=".9"/><stop offset=".4" stop-color="#00e0f0" stop-opacity=".25"/><stop offset="1" stop-color="#488df8" stop-opacity=".5"/></linearGradient>
 <radialGradient id="light" cy=".42"><stop stop-color="#00d5ea" stop-opacity=".34"/><stop offset="1" stop-color="#00d5ea" stop-opacity="0"/></radialGradient>
 <pattern id="grid" width="51.5" height="51.5" patternUnits="userSpaceOnUse" x="100" y="100"><path d="M0 0H51.5M0 0V51.5" stroke="#7ff6ff" stroke-opacity=".07" stroke-width="2" fill="none"/></pattern>
 <filter id="shade" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="14"/></filter>
</defs>
<rect x="100" y="112" width="824" height="824" rx="186" fill="#000" fill-opacity=".45" filter="url(#shade)"/>
<rect x="100" y="100" width="824" height="824" rx="186" fill="url(#tile)"/>
<rect x="100" y="100" width="824" height="824" rx="186" fill="url(#grid)"/>
<rect x="100" y="100" width="824" height="824" rx="186" fill="url(#light)"/>
<rect x="104" y="104" width="816" height="816" rx="182" fill="none" stroke="url(#edge)" stroke-width="8"/>
<g transform="translate(224 222) scale(4.5)">$emblem</g>
</svg>
SVG
for size in 16 32 64 128 256 512 1024; do rsvg-convert -w $size "$tmp/icon.svg" -o "$tmp/$size.png"; done
python3 - "$tmp" "$here/fyzen.icns" <<'PY'
import struct, subprocess, sys
folder, out = sys.argv[1:]
kinds = [("ic11", 32), ("ic12", 64), ("ic07", 128), ("ic13", 256), ("ic08", 256), ("ic14", 512), ("ic09", 512), ("ic10", 1024)]
body = b""
# The two smallest as channels. As PNG the Finder draws noise.
for kind, size in (("ic04", 16), ("ic05", 32)):
    rgba = subprocess.run(["magick", f"{folder}/{size}.png", "-depth", "8", "RGBA:-"], check=True, capture_output=True).stdout
    data = b"ARGB"
    for channel in (3, 0, 1, 2):
        plane = rgba[channel::4]
        for at in range(0, len(plane), 128):  # stretches that do not repeat
            part = plane[at:at + 128]
            data += bytes([len(part) - 1]) + part
    body += kind.encode() + struct.pack(">I", len(data) + 8) + data
for kind, size in kinds:
    data = open(f"{folder}/{size}.png", "rb").read()
    body += kind.encode() + struct.pack(">I", len(data) + 8) + data
open(out, "wb").write(b"icns" + struct.pack(">I", len(body) + 8) + body)
PY

common='<linearGradient id="deep" x2=".3" y2="1"><stop stop-color="#0e2342"/><stop offset=".6" stop-color="#081326"/><stop offset="1" stop-color="#050b18"/></linearGradient>
 <linearGradient id="edge" x2="1" y2="1"><stop stop-color="#9affff"/><stop offset=".5" stop-color="#00e0f0" stop-opacity=".5"/><stop offset="1" stop-color="#488df8"/></linearGradient>
 <pattern id="grid" width="22" height="22" patternUnits="userSpaceOnUse"><path d="M0 .5H22M.5 0V22" stroke="#7ff6ff" stroke-opacity=".05" fill="none"/></pattern>
 <pattern id="lines" width="3" height="3" patternUnits="userSpaceOnUse"><path d="M0 .5h3" stroke="#00e0f0" stroke-opacity=".045"/></pattern>
 <radialGradient id="light"><stop stop-color="#00d5ea" stop-opacity=".30"/><stop offset="1" stop-color="#00d5ea" stop-opacity="0"/></radialGradient>
 <filter id="glow" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="5"/></filter>'
slot() { # x: a stage for an icon, with a plate for its name
    echo "<circle cx='$1' cy='190' r='104' fill='url(#light)'/>
    <path d='M$(($1-82)) 108H$(($1+68))L$(($1+82)) 122V272H$(($1-68))L$(($1-82)) 258Z' fill='#0b1f3a' fill-opacity='.55' stroke='url(#edge)' stroke-width='1.2'/>
    <path d='M$(($1-82)) 130V108H$(($1-58))M$(($1+82)) 250V272H$(($1+58))' fill='none' stroke='#9affff' stroke-width='2.4'/>
    <path d='M$(($1-74)) 248H$(($1+67))L$(($1+74)) 255V270H$(($1-67))L$(($1-74)) 263Z' fill='#008291'/>"
}
# The Finder writes names in black or white, as the user has it. Both can be read
# on the plates.
cat >"$tmp/dmg.svg" <<SVG
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 660 420">
<defs>$common</defs>
<rect width="660" height="420" fill="url(#deep)"/><rect width="660" height="420" fill="url(#grid)"/><rect width="660" height="420" fill="url(#lines)"/>
<text x="330" y="52" text-anchor="middle" font-family="Orbitron" font-weight="700" font-size="25" letter-spacing="4" fill="#e6fbff">FYZEN EXPLORER</text>
<path d="M210 70H318L324 76H336L342 70H450" fill="none" stroke="#00e0f0" stroke-opacity=".6"/>
$(slot 170)$(slot 490)
<g fill="none" stroke-linejoin="miter"><path d="M270 190H376" stroke="#5fefff" stroke-width="3" stroke-dasharray="9 4" stroke-opacity=".75"/>
<path d="M362 172L382 190L362 208" stroke="#9affff" stroke-width="7" stroke-opacity=".5" filter="url(#glow)"/><path d="M362 172L382 190L362 208" stroke="#9affff" stroke-width="3"/></g>
<text x="330" y="318" text-anchor="middle" font-family="Rajdhani" font-weight="600" font-size="19" letter-spacing="1" fill="#c9f6ff">Drag Fyzen onto Applications</text>
<text x="330" y="342" text-anchor="middle" font-family="Rajdhani" font-weight="500" font-size="16" fill="#8fb4cc">or open it here, and it installs itself</text>
<path d="M14 40V24L24 14H70M646 380V396L636 406H590" fill="none" stroke="#00e0f0" stroke-width="2"/>
<path d="M14 380V406H40M646 40V14H620" fill="none" stroke="#488df8" stroke-opacity=".7"/>
</svg>
SVG
rsvg-convert -w 660 "$tmp/dmg.svg" -o "$here/dmg.png"
rsvg-convert -w 1320 "$tmp/dmg.svg" -o "$here/dmg@2x.png"

# Installer lays this below its list of steps, on white or on black.
for look in light dark; do
    if [ $look = light ]; then strong=1; else strong=.95; fi
    cat >"$tmp/pkg.svg" <<SVG
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 620 418">
<defs>$common</defs>
<g opacity="$strong" transform="translate(14 262) scale(1.06)">
 <circle cx="64" cy="66" r="78" fill="url(#light)"/>
 $emblem
</g>
<path d="M10 408V252L20 242H60" fill="none" stroke="#00b8ca" stroke-width="1.5"/>
<path d="M150 408H168V390" fill="none" stroke="#488df8" stroke-width="1.5"/>
</svg>
SVG
    rsvg-convert -w 1240 -d 144 -p 144 "$tmp/pkg.svg" -o "$here/pkg/background-$look.png"
done
[ -z "${1-}" ] || cp "$tmp/1024.png" "$1/"
