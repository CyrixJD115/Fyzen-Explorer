<p align="center"><img src="assets/org.furarchy.FyzenExplorer.svg" width="112" alt=""></p>
<h1 align="center">Fyzen Explorer</h1>
<p align="center">A holographic file manager for Linux, macOS and Windows.</p>

![A folder as a hall of racks](docs/images/racks.webp)

Folders as stacks of what is in them, a list, a grid, or a hall of server racks to
fly through. New files are written onto the screen while they are copied, and
deleted ones break up. It has tabs, a split view, a terminal, archives, batch
rename, tags, themes and undo. Written in Rust with Qt Quick.

## Download

From the [latest release](https://github.com/CyrixJD115/Fyzen-Explorer/releases/latest):

| System | File | |
| --- | --- | --- |
| **Windows** 10 and 11 | `…-windows-x64-setup.exe` | Installs for your account, without an administrator |
| | `…-windows-x64-portable.exe` | One file that runs from anywhere |
| **macOS** 14.4 or newer | `…-macos-universal.dmg` | Drag it onto Applications, or open it and it installs itself |
| | `…-macos-universal.pkg` | The same through Apple's Installer |
| **Linux** x86-64, glibc 2.35 or newer | `…-linux-x86_64.AppImage` | Make it executable and start it |
| | `…-linux-x86_64.zip` | The program in a folder, with an optional `install.sh` |

`SHA256SUMS.txt` has the checksums.

### The first start on macOS and Windows

The releases have no paid certificate from Apple or Microsoft, so both systems warn
about them once.

- **macOS** says that it cannot check the app. Close that message, then choose
  **System Settings → Privacy & Security → Open Anyway**. The same goes for the
  package.
- **Windows** may show “Windows protected your PC”. Choose **More info → Run anyway**.

If you would rather not, [build it yourself](docs/BUILDING.md).

### Good to know

- **Windows portable:** the first start of a version unpacks it to
  `%LOCALAPPDATA%\Fyzen Explorer\portable`. Make a folder `Fyzen Explorer Data` beside
  the program to keep the settings there too, for example on a USB drive.
- **Windows setup** also works without its window:
  `setup.exe --quiet [--folder PATH] [--desktop] [--menu]`. Remove it in **Settings →
  Apps**.
- **macOS** asks before Fyzen may read your desktop, documents and downloads.
- **Settings** stay when you update or remove Fyzen.

## Start

**Ctrl+K** (**⌘K**) finds every command. **Ctrl+1** to **Ctrl+4** switch between
Stacks, List, Grid and Racks. **Space** previews, **F3** splits the view, **F4** opens
the terminal, and **F1** shows and changes all shortcuts.

| Stacks | List |
| --- | --- |
| ![A folder in Stacks](docs/images/stacks.webp) | ![A folder as a list](docs/images/list.webp) |

```sh
fyzen-explorer ~/Downloads ~/Pictures       # a tab for each
fyzen-explorer --view racks .
fyzen-explorer --select ~/Downloads/a.zip   # show it in its folder
```

- [Using Fyzen](docs/GUIDE.md): views, archives, admin mode, terminal and appearance
- [Hyprland](docs/HYPRLAND.md): the default file manager and file dialogs
- [Building and testing](docs/BUILDING.md)

## What differs between systems

| | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Trash | XDG, on every drive | The system's | The Recycle Bin |
| Admin mode | polkit | Password dialog | User Account Control |
| Tags, comments and ratings | Extended attributes | Extended attributes | NTFS streams |
| Devices | With mount and eject | With eject | Drives |
| Terminal | Your `$SHELL` | Your `$SHELL` | PowerShell, from Windows 10 1809 |
| Look | Follows [Mirai](https://github.com/CyrixJD115/Mirai-Hypr) if it is there | Built-in themes | Built-in themes |

## Credits

Adapted from [CyberKDE DATASHARD](https://github.com/jrcn1991/theme-cyberkde/tree/5b1e174e13c03b6053a8fba0df6adba815858583/app/arquivos),
copyright © 2026 Rafael Neves, under [GPL-3.0-or-later](LICENSE). The port
reuses and modifies its QML views, English text, palette values and shortcuts.
It replaces the Python backend with Rust and Qt, adds Den integration and
adapts the window to Mirai’s holographic style. Corporation logos are
excluded. The bundled fonts retain their respective SIL Open Font Licenses:
[Orbitron](assets/fonts/OFL-Orbitron.txt),
[Rajdhani](assets/fonts/OFL-Rajdhani.txt) and
[Space Grotesk](assets/fonts/OFL-SpaceGrotesk.txt).
