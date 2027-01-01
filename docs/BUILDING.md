# Building Fyzen Explorer

## Linux

```sh
cargo build --release
./target/release/fyzen-explorer .
./install.sh        # into ~/.local, for your account
```

The build uses Rust 1.90 or newer, a C++17 compiler, pkg-config,
libvterm 0.3 or newer, Qt 6.7 or newer, and the development tools
`qmake6`, `moc`, `rcc` and `qmlcachegen`.
On Arch the Qt packages include `qt6-base`, `qt6-declarative`,
`qt6-multimedia`, `qt6-svg` and `qt6-wayland`. Install `libvterm` too.
The build was tested with Qt 6.12.1. When available at build time,
`KF6WindowSystem` (Arch package `kwindowsystem`) links dialogs to their
calling windows using XDG Foreign on Wayland.
The executable embeds the QML sources and compiled Qt bytecode, fonts, English
catalog, shortcut definitions, standard palettes and the shell’s hologram
shader. It runs outside the checkout with libvterm, the system Qt libraries, platform
plugins and QML modules installed. These include Qt Quick, Shapes, Effects,
Controls Basic, Dialogs and Multimedia. Python is only used by tests.

## macOS and Windows

Neither has Qt, so fetch it first. The script takes the official libraries from
download.qt.io and checks them.

```sh
python3 packaging/get-qt.py qt
export FYZEN_QT="$PWD/qt"        # Windows: set FYZEN_QT=%CD%\qt and add qt\bin to PATH
cargo build --release
```

macOS needs the Xcode command line tools. Windows needs the C++ build tools of
Visual Studio 2022 and [7-Zip](https://www.7-zip.org) or bsdtar to unpack Qt.
With `FYZEN_QT` on Linux, Fyzen builds with that Qt as well, and with
`FYZEN_VENDORED=1` with the libvterm in `vendor/`.

## Releases

A tag `v1.2.3` builds and tests them and makes a draft of the release to look over, see
[the workflow](../.github/workflows/build.yml). The parts can run alone:

| System | Make | Test |
| --- | --- | --- |
| Linux, on Ubuntu 22.04 | `packaging/linux/package.py` | `tests/linux-package.sh` |
| macOS | `packaging/macos/package.py` | `tests/macos-package.sh` |
| Windows | `packaging/windows/package.py` | `tests/windows-setup.py` |

- **Windows setup** is Fyzen itself in `--setup install`. `packaging/windows/stub`
  carries the whole folder compressed behind its end, unpacks it and starts it.
  The portable program is the same stub in its other mode.
- **The disk image and the package** hold one bundle for both processors. It has
  an ad-hoc signature. With a certificate from Apple in the keychain, `FYZEN_SIGN`
  names it, and `xcrun notarytool` can take the results from there.
- **The AppImage and the zip** hold the same folder. Its program finds everything
  by paths relative to itself. `lib/fallback` is used only for what a system lacks.

After a change to the emblem, run `packaging/macos/make-art.sh`,
`packaging/windows/make-splash.sh` and `packaging/make-icons.py`. After a change to
a shader in `assets/shaders`, run `packaging/make-shaders.sh`.

## What comes from Mirai

Fyzen works alone, so it has copies of what it shares with
[Mirai](https://github.com/CyrixJD115/Mirai-Hypr). Take a newer one like this, with
`MIRAI` as the folder of its checkout:

```sh
cp "$MIRAI/shell/core/style.json" assets/           # what each place from modern to futuristic looks like
cp "$MIRAI"/shell/shaders/{holo,icon}.frag assets/shaders/
packaging/make-shaders.sh                            # also for macOS and Windows
```

`src/style.rs` reads the table as `den_core::style` does, and has the same tests. If a
number is new in the table, give it a place in `qml/components/Tema.qml`. Nothing in
QML asks whether the hologram is on: it takes a number there, such as `Tema.soft` or
`Tema.rounded(4, 9)`, and its letters by use, such as `Tema.nome(13)` for names and
`Tema.numero(11)` for what stands in columns. `themes/mirai/colors.toml` there and
`assets/themes/mirai/colors.toml` here are to be the same too.

## Testing

`tests/ui.py` drives the real window on every system, in a home of its own. It is
what runs on GitHub after every change, together with `cargo test`.

```sh
cargo test
cargo build --release
python3 tests/ui.py
python3 tests/pictures.py pictures   # look at what it draws
```

On Linux `python3 tests/style.py pictures` opens a hidden KWin and photographs the
views and dialogs at places from modern to futuristic, and checks that a change of the
look leaves the view and the selection alone. `--scenes writing,racking` catches files
while they are written and erased, `--set holoStyle=100 --set styleType=0` tries what
Mirai may say, `--size 900x560` the smallest window.
`QT_QUICK_BACKEND=software` draws without a graphics card.

These are for Linux only.

```sh
bin=$(bash tests/find-binary.sh)
cargo clippy --all-targets --no-deps -- -D warnings
cargo test
tests/workflow.sh "$bin"
tests/theme.sh "$bin"
tests/stress.sh "$bin"
tests/motion.sh "$bin"
tests/menus.sh "$bin"
tests/selection.sh "$bin"
tests/live.sh "$bin"
tests/appimage.sh "$bin"
tests/racks.sh "$bin"
tests/archive.sh "$bin"
tests/admin.sh "$bin"
tests/native.sh "$bin"
python3 tests/scroll.py "$bin"
tests/terminal.sh
tests/wayland.sh "$bin" "$(mktemp -d)"
tests/portal-install.sh "$bin"
tests/portal.sh "$bin" "$(mktemp -d)"
```

The offscreen tests use isolated homes. The motion test samples intermediate
frames, rapid switches and instant transitions, then checks restored settings.
The menu test uses the QtTest QML module to exercise toolbar clicks and
shortcuts while resizing the window.
The selection test drags, renames and closes with real mouse events in all
four views, and records which terminal the menu starts.
It also presses Enter in the built-in terminal and refreshes the folder with
animations on, and fails if anything on screen flashes or starts over.
The admin test needs user namespaces, an entry in `/etc/subuid` and a C compiler.
It makes a private world with its own root, a user and a stand-in for `pkexec`,
and checks who owns every file afterwards. It never asks for a password.
The live test creates, renames and deletes files from a shell behind each view
and checks every frame: only new files are written in, only deleted ones break
up, and everything ends up in its place.
The terminal test uses Qt Test, Bash and a real PTY with Linux procfs.
The archive test requires bsdtar. The icon and clipping checks use Pillow.
The scroll test uses PyQt6 for wheel events and exercises all five layouts
with a collection of 5,144 items.
The Wayland suite starts nested KWin and Hyprland inside
Bubblewrap with a private session bus. It tests the installer, desktop-specific
defaults, folder launchers and FileManager1 ownership handoff. It needs `bwrap`,
`kwin_wayland`, `Hyprland`, `hyprctl`, `gdbus`, `dbus-run-session`, `jq`, `grim`,
`kwriteconfig6`, `systemctl`, desktop-file-utils, GIO and xdg-utils.
Install `wl-copy` and `wl-paste` for the shell and external clipboard checks. Set
`FYZEN_DEN` to a Den of [Mirai](https://github.com/CyrixJD115/Mirai-Hypr) for the additional live test.
The output directory must be empty. It receives screenshots and state logs.

The portal tests verify installation and removal under an isolated home, then
exercise the public FileChooser interface in a private Wayland session. They
also require xdg-desktop-portal, Python with PyGObject, and wl-clipboard.
They cover concurrent callers, mixed filters, option values, Unicode paths,
overwrite prompts, batch collisions, cancellation and client-initiated close.

For comparison tests, point `FYZEN_REFERENCE` at the original
`theme-cyberkde/app/arquivos` directory. These tests require Python,
PyQt6 and Pillow.

```sh
export FYZEN_REFERENCE=/path/to/theme-cyberkde/app/arquivos
ref="$FYZEN_REFERENCE/cyberkde-arquivos.py"
cargo test -- --include-ignored
python3 tests/compare.py "$bin" "$ref"
python3 tests/visual.py "$bin" "$ref" "$(mktemp -d)"
```

The visual comparison uses identical fixtures in classic mode and counts
exact RGB matches across the entire window, including the clock. The test
fails below 99% per case. The Fyzen branding, English labels, font rendering and
live counters can differ. `--script` runs trusted local test code with the
application’s file access. Never use it with an untrusted script.
