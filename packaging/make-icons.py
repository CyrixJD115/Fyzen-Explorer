#!/usr/bin/env python3
"""Draw Fyzen's own icon theme, icons/fyzen. macOS and Windows have none.

The shapes are those of the application's icon: dark glass, a bright rim and
cut corners. Run it again after a change here, and commit what it writes.
"""
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent / "icons" / "fyzen"
CYAN = ("#9affff", "#00e0f0", "#488df8")
TONES = {
    "cyan": CYAN,
    "blue": ("#b4d4ff", "#5aa2ff", "#4a5ff0"),
    "violet": ("#e0c8ff", "#a97bff", "#6f55f0"),
    "red": ("#ffc4cf", "#ff6a86", "#d8427c"),
    "orange": ("#ffdcae", "#ff9d4d", "#f0644a"),
    "yellow": ("#fff3b0", "#f7cf4b", "#e8973a"),
    "green": ("#c4ffe2", "#3fe3a0", "#1fa8a0"),
    "grey": ("#e2ecf7", "#9fb4cc", "#667f9e"),
}

# Marks are drawn in a box from -10 to 10 and moved to where they belong.
MARKS = {
    "home": '<path d="M-9 1 0-8 9 1M-6 0v8h12V0" {l}/>',
    "desktop": '<path d="M-9-7H9V4H-9zM0 4v4M-5 8H5" {l}/>',
    "document": '<path d="M-6-8H3l4 4V8H-6zM-2-1h5M-2 3h5" {l}/>',
    "download": '<path d="M0-9V3M-5-2 0 3 5-2M-8 8H8" {l}/>',
    "music": '<path d="M-3 6V-7L7-9V4" {l}/><circle cx="-5.500" cy="6" r="2.600" {f}/><circle cx="4.500" cy="4" r="2.600" {f}/>',
    "picture": '<path d="M-9-7H9V7H-9zM-9 5-3-1 1 3 5-2 9 3" {l}/><circle cx="3" cy="-3" r="1.500" {f}/>',
    "video": '<path d="M-9-6H4V6H-9zM4-1 9-5V5L4 1" {l}/>',
    "play": '<path d="M-5-8 8 0-5 8z" {f}/>',
    "app": '<path d="M-7-7h5v5h-5zM2-7h5v5H2zM-7 2h5v5h-5zM2 2h5v5H2z" {f}/>',
    "star": '<path d="m0-9 2.700 5.600 6.100.8L4.300 1.700 5.500 8 0 5-5.500 8l1.200-6.300-4.500-4.300 6.100-.8z" {f}/>',
    "globe": '<circle r="8.500" {l}/><path d="M-8.500 0h17M0-8.500c5 5 5 12 0 17M0-8.500c-5 5-5 12 0 17" {l}/>',
    "cloud": '<path d="M-5 6h11a4 4 0 0 0 0-8 6 6 0 0 0-11.500-1A4.500 4.500 0 0 0-5 6z" {l}/>',
    "lock": '<path d="M-6-1H6v9H-6zM-4-1v-3a4 4 0 0 1 8 0v3" {l}/><circle cy="3.500" r="1.500" {f}/>',
    "game": '<path d="M-9 5v-7l4-3H5l4 3v7l-4-2h-10zM-5-3v4M-7-1h4" {l}/><circle cx="4" cy="-1" r="1.400" {f}/>',
    "code": '<path d="m-4-6-6 6 6 6M4-6l6 6-6 6M1.500-8l-3 16" {l}/>',
    "people": '<circle cx="-3" cy="-4" r="3" {l}/><path d="M-9 7c0-4 2-6 6-6s6 2 6 6M4-7a3 3 0 0 1 0 6M6 1c2 1 3 3 3 6" {l}/>',
    "template": '<path d="M-7-8H7V8H-7zM-7-2H7M-1-2V8" {l}/>',
    "project": '<path d="M-9-4H9V7H-9zM-4-4v-4h8v4M-9 1H9" {l}/>',
    "lines": '<path d="M-8-7H8M-8-2.300H4M-8 2.300H8M-8 7H1" {l}/>',
    "sheet": '<path d="M-9-7H9V7H-9zM-9-2H9M-9 2.500H9M-3-7V7" {l}/>',
    "chart": '<path d="M-9-8V8H9M-4 5V0M1 5V-4M6 5V-7" {l}/>',
    "zip": '<path d="M0-9v3M0-4v3M-2-6.500h4M-2-1.500h4M-3 2h6v6h-6z" {l}/>',
    "gear": '<circle r="3.500" {l}/><path d="M0-9v4M0 5v4M-9 0h4M5 0h4M-6.400-6.400l2.800 2.800M3.600 3.600l2.800 2.800M-6.400 6.400l2.800-2.800M3.600-3.600l2.800-2.800" {l}/>',
    "disc": '<circle r="8.500" {l}/><circle r="2.500" {l}/>',
    "font": '<path d="M-8 8 0-9 8 8M-5 2H5" {l}/>',
    "terminal": '<path d="m-8-6 6 6-6 6M1 6h8" {l}/>',
    "braces": '<path d="M-3-8h-2q-2 0-2 2v3q0 3-2 3 2 0 2 3v3q0 2 2 2h2M3-8h2q2 0 2 2v3q0 3 2 3-2 0-2 3v3q0 2-2 2H3" {l}/>',
    "pdf": '<path d="M-8 7C0 3 3-3 0-8c-3 0-1 9 8 11C2 2-4 4-8 7z" {l}/>',
    "link": '<path d="M-8 7c0-7 4-9 11-9M-1-7l5 5-5 5" {l}/>',
    "cross": '<path d="M-6-6 6 6M6-6-6 6" {l}/>',
    "vector": '<path d="M-8 6C-6-8 6-8 8 6M-9-5H9" {l}/><circle cy="-5" r="2" {f}/>',
    "drop": '<path d="M0-9c5 6 7 8 7 11a7 7 0 0 1-14 0c0-3 2-5 7-11z" {l}/>',
    "bolt": '<path d="M2-9-6 1h5l-3 8 8-10H-1z" {f}/>',
    "hash": '<path d="M-3-8-5 8M5-8 3 8M-8-3H8M-8 3H8" {l}/>',
}


def mark(name, x, y, size, colour):
    line = f'fill="none" stroke="{colour}" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"'
    inside = MARKS[name].format(l=line, f=f'fill="{colour}"')
    return f'<g transform="translate({x} {y}) scale({size})">{inside}</g>'


def svg(tone, body):
    a, b, c = TONES[tone]
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">'
        f'<defs><linearGradient id="r" x2=".8" y2="1"><stop stop-color="{a}"/><stop offset=".55" stop-color="{b}"/>'
        f'<stop offset="1" stop-color="{c}"/></linearGradient>'
        '<linearGradient id="g" x2=".3" y2="1"><stop stop-color="#16405f"/><stop offset="1" stop-color="#071329"/></linearGradient></defs>'
        f"{body}</svg>\n"
    )


RIM = 'stroke="url(#r)" stroke-width="2.500" stroke-linejoin="round"'


def folder(tone="cyan", sign=None):
    body = (
        f'<path fill="#123354" {RIM} d="M5 48V13l4-4h15l6 6h22l4 4v29l-5 5H9z"/>'
        '<path fill="url(#r)" d="M10 18h15l3 3H10z"/>'
        f'<path fill="url(#g)" {RIM} d="M4 25h53l4 4-3.500 22-5 5H11l-4-4z"/>'
        '<path fill="url(#r)" opacity=".9" d="M45 50h8l.5-2.500h-6z"/>'
    )
    if sign:
        body += mark(sign, 32, 40, 0.95, "#e4ffff")
    return svg(tone, body)


def sheet(tone, sign):
    body = (
        f'<path fill="url(#g)" {RIM} d="M12 10l5-5h22l14 14v35l-5 5H17l-5-5z"/>'
        f'<path fill="url(#r)" opacity=".85" d="M39 5v14h14z"/>'
        '<path fill="url(#r)" opacity=".9" d="M41 54h7l.5-2.500h-5z"/>'
    )
    return svg(tone, body + mark(sign, 31, 36, 1.05, TONES[tone][0]))


def drive(tone, sign=None):
    body = (
        f'<path fill="#123354" {RIM} d="M14 12h36l9 22H5z"/>'
        f'<path fill="url(#g)" {RIM} d="M5 34h54v13l-5 5H10l-5-5z"/>'
        '<path fill="url(#r)" d="M12 42h20l-2 2.500H12z"/>'
        f'<circle cx="50" cy="43" r="2.500" fill="{TONES[tone][0]}"/>'
    )
    if sign:
        body += mark(sign, 32, 23, 0.75, "#e4ffff")
    return svg(tone, body)


def stick(tone):
    return svg(
        tone,
        f'<path fill="#123354" {RIM} d="M22 5h20v15H22z"/><path fill="url(#r)" d="M27 10h3v5h-3zM34 10h3v5h-3z"/>'
        f'<path fill="url(#g)" {RIM} d="M15 25l5-5h24l5 5v29l-5 5H20l-5-5z"/>' + mark("bolt", 32, 38, 0.9, TONES[tone][0]),
    )


def trash(full):
    body = (
        f'<path fill="url(#g)" {RIM} d="M13 20h38l-4 34-5 5H22l-5-5z"/>'
        f'<path fill="#123354" {RIM} d="M8 13l3-3h42l3 3v7H8zM24 10l3-5h10l3 5"/>'
        '<path fill="none" stroke="url(#r)" stroke-width="2.500" stroke-linecap="round" d="M25 28l1.500 22M39 28l-1.500 22M32 28v22"/>'
    )
    if full:
        body += '<path fill="url(#r)" d="M20 40h24l-1.500 13-3 3H24l-3-3z"/>'
    return svg("orange" if full else "cyan", body)


def panel(tone, sign, size=1.5):
    body = (
        f'<path fill="url(#g)" {RIM} d="M6 13l7-7h38l7 7v38l-7 7H13l-7-7z"/>'
        '<path fill="url(#r)" opacity=".9" d="M12 11h16l-2 2.500H12z"/>'
    )
    return svg(tone, body + mark(sign, 32, 33, size, TONES[tone][0]))


ICONS = {
    "folder": folder(),
    "inode-directory": folder(),
    **{f"folder-{c}": folder(c) for c in TONES},
    "folder-applications": folder("blue", "app"),
    "folder-cloud": folder("blue", "cloud"),
    "folder-development": folder("violet", "code"),
    "folder-documents": folder("cyan", "document"),
    "folder-download": folder("green", "download"),
    "folder-favorites": folder("yellow", "star"),
    "folder-games": folder("violet", "game"),
    "folder-locked": folder("red", "lock"),
    "folder-music": folder("orange", "music"),
    "folder-pictures": folder("violet", "picture"),
    "folder-projects": folder("green", "project"),
    "folder-publicshare": folder("blue", "people"),
    "folder-remote": folder("blue", "globe"),
    "folder-templates": folder("grey", "template"),
    "folder-videos": folder("red", "video"),
    "user-home": folder("cyan", "home"),
    "user-desktop": panel("cyan", "desktop"),
    "user-trash": trash(False),
    "user-trash-full": trash(True),
    "computer": panel("cyan", "desktop"),
    "network-workgroup": panel("blue", "globe"),
    "drive-harddisk": drive("cyan"),
    "drive-harddisk-root": drive("green", "star"),
    "drive-removable-media": stick("yellow"),
    "drive-removable-media-usb": stick("yellow"),
    "media-optical": panel("violet", "disc"),
    "text-x-generic": sheet("grey", "lines"),
    "text-x-log": sheet("grey", "lines"),
    "text-markdown": sheet("blue", "hash"),
    "text-html": sheet("orange", "globe"),
    "text-css": sheet("blue", "drop"),
    "text-x-script": sheet("green", "terminal"),
    "application-x-shellscript": sheet("green", "terminal"),
    "application-javascript": sheet("yellow", "braces"),
    "text-javascript": sheet("yellow", "braces"),
    "application-json": sheet("yellow", "braces"),
    "application-yaml": sheet("yellow", "braces"),
    "application-toml": sheet("yellow", "braces"),
    "application-xml": sheet("orange", "code"),
    "text-xml": sheet("orange", "code"),
    "text-x-c++src": sheet("blue", "code"),
    "text-x-csrc": sheet("blue", "code"),
    "text-x-chdr": sheet("blue", "code"),
    "text-x-c++hdr": sheet("blue", "code"),
    "text-x-java": sheet("red", "code"),
    "text-x-go": sheet("cyan", "code"),
    "text-x-python": sheet("yellow", "code"),
    "text-x-rust": sheet("orange", "gear"),
    "text-x-qml": sheet("green", "code"),
    "image-x-generic": sheet("violet", "picture"),
    "image-svg+xml": sheet("violet", "vector"),
    "audio-x-generic": sheet("orange", "music"),
    "video-x-generic": sheet("red", "play"),
    "font-x-generic": sheet("grey", "font"),
    "application-pdf": sheet("red", "pdf"),
    "application-zip": sheet("yellow", "zip"),
    "application-x-compressed-tar": sheet("yellow", "zip"),
    "package-x-generic": sheet("yellow", "zip"),
    "application-x-cd-image": sheet("violet", "disc"),
    "application-x-executable": panel("cyan", "terminal"),
    "application-x-ms-dos-executable": panel("cyan", "app"),
    "application-vnd.microsoft.portable-executable": panel("cyan", "app"),
    "application-x-sharedlib": sheet("grey", "gear"),
    "application-x-generic": sheet("grey", "gear"),
    "application-octet-stream": sheet("grey", "gear"),
    "x-office-document": sheet("blue", "document"),
    "x-office-spreadsheet": sheet("green", "sheet"),
    "x-office-presentation": sheet("orange", "chart"),
    "x-office-calendar": sheet("red", "sheet"),
    "system-config": panel("grey", "gear"),
    "emblem-symbolic-link": sheet("grey", "link"),
    "dialog-error": panel("red", "cross"),
}


def main():
    target = ROOT / "scalable"
    target.mkdir(parents=True, exist_ok=True)
    for old in target.glob("*.svg"):
        old.unlink()
    for name, text in ICONS.items():
        (target / f"{name}.svg").write_text(text)
    (ROOT / "index.theme").write_text(
        "[Icon Theme]\nName=Fyzen\nComment=Fyzen Explorer's own icons\nDirectories=scalable\n\n"
        "[scalable]\nSize=64\nMinSize=8\nMaxSize=512\nType=Scalable\n"
    )
    print(f"{len(ICONS)} icons in {target}")


if __name__ == "__main__":
    main()
