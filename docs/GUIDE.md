# Using Fyzen Explorer

Shortcuts are written as on Linux and Windows. On a Mac, **Ctrl** is **⌘** unless
**F1** shows something else.

## Working with files

| Task | Default controls |
| --- | --- |
| Find a command, open tab or terminal session | Ctrl+K |
| Settings, edit shortcuts | Ctrl+comma, F1 |
| Stacks, list, grid, racks | Ctrl+1, Ctrl+2, Ctrl+3, Ctrl+4 |
| Explore a stack or a rack | Arrow keys, Tab, Enter, Escape |
| Change location, filter current view, search recursively | Ctrl+L, Ctrl+I, Ctrl+F |
| Open tab, new window, split pane | Ctrl+T, Ctrl+N, F3 |
| Reopen a closed tab, focus the other pane | Ctrl+Shift+T, Ctrl+F3 |
| Copy or move to the opposite pane | Shift+F5, Shift+F6 |
| Toggle built-in terminal, maximize or restore it | F4, Ctrl+Shift+F4 |
| Open external terminal | Shift+F4 |
| Places, details | F9, F11 |
| Preview, properties | Space, Alt+Enter |
| Select by glob or regular expression | Ctrl+S |
| Rename one or several selected items | F2 |
| Select several items | Drag around them, Ctrl+drag to add |
| Show hidden files, group types | Ctrl+H, Ctrl+G |
| Trash, permanently delete, undo a supported operation | Delete, Shift+Delete, Ctrl+Z |
| Turn admin mode on or off | Ctrl+Alt+A |

The queue shows progress, conflicts and cancellation controls. Closing a
window with active operations keeps it open so a transfer can be finished or
cancelled. Undo history belongs to the current process. Permanent deletion
and emptying Trash require confirmation and cannot be undone. Fyzen Explorer
refuses to turn a failed Trash request into permanent deletion.

Start a drag beside a file to draw a selection around several. In a list,
anywhere right of the name will do. Hold the pointer past the top or bottom
edge to scroll. Dragging a file by its icon or name, or any selected row, moves
the files instead. In Stacks, open a type group to select the files inside.

**F2** edits a single name where it is shown. **Enter** or a click elsewhere
keeps the new name and **Esc** discards it. Several selected items open the
batch rename dialog. The **✕** in the top right corner closes the window.

Drag the split divider to resize the panes. Double-click to recenter it.
Right-click a tab to duplicate it, copy its location or reopen a closed tab.
Fyzen keeps the last 15 closed tabs in memory, including both folders,
view modes, selections and the active side. Use the wheel to scroll a
crowded tab strip.

Click the current folder or empty space in the address bar to edit the full
path. Click a parent folder to go there. When a path is too long, **…** on
the left lists its parent folders. Middle-click a breadcrumb to open it in
a tab. Right-click it for a new window, a terminal or its path. Mouse Back
and Forward buttons navigate the pane under the pointer.

Click the magnifying glass or press **Ctrl+F** to search beside the path.
Typing filters the current folder. Press **Enter** to search subfolders, or
use the funnel to refine the search. **Esc** or **×** closes the search.

The view button shows the current layout. Open it to switch between Stacks,
List, Grid and Racks. In Stacks, the adjacent **Group by type** button groups files
by type. The **⋮** menu contains Split view, Show in groups, Places and
Details. With a tall terminal, the Details panel scrolls independently so
you can reach tags, comments and the preview.

**Racks** shows the folder as a server hall, seen from above its middle aisle.
Every item is a rack, and what it shows is real:

- A folder has a slot for each item inside, folders first and as wide as the
  item is big. A file grows with its size, and its lights are its own bytes,
  read at even steps from its beginning to its end.
- Point at a rack, however far away, and it comes closer. The slots of a
  folder slide out under the pointer. Click one to open that folder or preview
  that file, drag it out, drop files on it, or right-click it for a menu.
- On a file, each light reads out its place in the file, its four bytes and
  the text around them.
- **Double click** anywhere on a rack opens the rack itself.
- The wheel flies along the aisle and the arrow keys walk through it: **↑**
  leads further away. **Tab** goes through the slots of the chosen rack,
  **Enter** opens one, **Space** previews it and **Esc** goes back.

**Show in groups** paints the names of the groups on the floor. Everything else
works as in the other views, from dragging a selection to **F2**. Racks on
network drives stay dark, since Fyzen does not read inside them.

### Files that come and go

Fyzen follows a folder while it changes, whoever changes it. A new file or
folder is written on screen block by block while its name decodes, and the
others make room for it. A deleted one breaks up where it stood before they
close the gap. During a long copy or permanent deletion inside Fyzen, the item
on screen is as complete as the operation: a folder at 60% is 60% there.
Renamed files just move to their new place. The more modern the look, the less
there is of the blocks, until only a soft edge writes the file in. Subtle motion
uses a short fade, and motion off shows the result at once.

Right-click a file, folder or empty space and choose **Customize menu…**.
Each has an independent layout. Use **F2** to rename an action, **Space** to
show or hide it, and **Ctrl+Up** or **Ctrl+Down** to move it. Choose **Save**
to keep changes. **Settings → Edit menus** also lets you reset a menu.
Availability, permissions and confirmation prompts still apply to renamed
actions. Individual service commands come from the desktop.

### AppImages

An AppImage shows the icon of its own application in every view, and its
properties show the application's name, version and description. Fyzen reads them
out of the file without running it, on every system and with nothing installed.
A few rare or very old AppImages are packed in another way. Those are left to
`libappimage` if it is installed.

On Linux there is more:

- **Open** starts it. One that may not run yet is asked about first, and **Allow and
  run** does both. Other programs for AppImages are under **Open with**.
- **Add to the launcher** in the context menu gives it an entry with its name and
  icon. The file stays where it is. **Remove from the launcher** takes the entry
  away again and leaves the file alone. An entry that another tool made is never
  changed.
- Adding a new version replaces the entry of an old one whose file is gone.

The entries are ordinary desktop files in `~/.local/share/applications` with the key
`X-Fyzen-AppImage`, which holds the path. Other tools can find them by it.

### Files of root and of other owners

A backup, a container or a command run with `sudo` can leave files that you may
not change, even inside a folder of your own. When something is refused, Fyzen
says so and offers three ways on.

- **Do it as administrator** repeats only the refused part as root.
- **Take ownership…** makes the files yours, with everything inside and the
  right to read and change them if you leave those boxes ticked. It first counts
  whose files they are. **Ctrl+Z** gives them back while the helper runs. It is also under
  **Administrator** in the context menu and in the properties.
- **Admin mode** shows and changes everything as root until you leave it. Press
  **Ctrl+Alt+A** or **Admin** in the header. The pane turns to the warning
  colour for as long as it is on.

The window itself never runs as root. `pkexec` asks for your password through
the desktop's polkit agent, and starts Fyzen a second time as a helper without a
window that only knows file operations. It ends with the window or with admin
mode. After a single task it stays ready for five minutes, shown as **Admin
ready**, so that the next one needs no password.

What root creates or copies belongs to the owner of the folder it is put in, and
what it deletes goes to your trash. Fyzen does not change the owner of system
folders such as `/etc` and `/usr`, or of another account's home. Files are still
opened by your own programs with your own rights, and there are no thumbnails of
pictures you may not read. A folder that is closed to you is not watched for
changes, so press **F5** there.

On macOS the helper starts through the system's own password dialog, and on
Windows through User Account Control. Folders of the system keep their owner
there as well. macOS guards some folders, the trash among them, even from their
owner: allow Fyzen Explorer under **System Settings → Privacy & Security → Full
Disk Access** to see them.

## Archives

Releases bring all they need for archives. After building it yourself on Linux,
install `bsdtar` from libarchive. Right-click a selection and use
**Compress → ZIP here** for a quick copy, or **Create archive…** to choose a
name, destination and format. Supported output formats are ZIP, 7z, tar,
tar.gz, tar.xz and tar.zst. Compressed formats offer **Fast**, **Balanced**
and **Smallest**. The transfer queue tracks the job.

Double-click an archive or press **Space** to inspect it. Filter the listing
by name or path. The preview is read-only and shows up to 2,000 entries or
2 MiB of listing output, with a 20-second timeout. Filtering only changes
the preview. Extraction includes all entries. There is no password prompt.

Right-click to extract here, create a new folder per archive, or choose a
destination. Name conflicts get numbered copies. Fyzen checks the staged
tree for special files and unsafe or broken symbolic links before moving
entries into place.

## Built-in terminal

**F4** starts an interactive shell in the active local directory. The terminal
runs the program in `$SHELL` or falls back to `/bin/sh`. On Windows it runs
PowerShell in a pseudoconsole, which needs Windows 10 1809 or newer. Set
`FYZEN_SHELL` for another one. Hiding the panel leaves the session running.
Changing folders leaves shell input alone. Use **+ New Here** to start another
session in the new folder, and switch sessions with the arrows or **Ctrl+K**
from the file view. Drag the top edge to change the panel height. Double-click
it or click **↕** to fill the work area or restore the previous height.
Hover over **↕** to see the action and your current shortcut.

The menus have both terminals. **Open terminal here**, or **Shift+F4**, opens
the one chosen in Den, then `$TERMINAL`, then the first one it finds installed.
**Open built-in terminal** opens the folder in Fyzen's own panel.

While the shell has focus, regular file shortcuts go to the terminal.
Use **Ctrl+Shift+C** and **Ctrl+Shift+V** for the clipboard,
**Shift+PageUp** and **Shift+PageDown** for scrollback, and **Ctrl+Shift+K**
to clear the display and history. Each session keeps up to 2,000 scrollback
lines. Ending a session can interrupt its jobs. Fyzen asks for confirmation
when it detects a running job during window close. Detached sessions are
independent of the window.

## Appearance

Open **Settings** in Fyzen or run `fyzen-explorer --settings`.

**Look** goes from modern (0) to futuristic (100): round raised panels, a font to
read and plain lines at one end, cut frames of light, codes and the fine grid at the
other. Nine places have a name, and every one between is as good. The window changes
while you drag. **Page Up** and **Page Down** go from name to name. In Mirai, Fyzen
stands where the desktop does, with the parts that have a place of their own, until
you move the slider here.

Choose full, subtle or disabled motion and adjust the speed from 0.5× to 2×. The
reveal goes with the look on **Auto**, or is always Unfold, Sweep, Scan or Fade. See
it with **Preview**. The same motion controls apply
to popups, view changes, pane transitions and the terminal. Drag a popup by
its title and double-click the title to recenter it.

Hyprland handles window opening and closing, including new windows launched
with **Super+E** or **Ctrl+N**. Fyzen draws the full window on its first
frame. On other desktops Fyzen runs its own reveal. This works with or
without Den.

In Den, open **Extras → Fyzen Explorer** or run `den open "Fyzen Explorer"`.
The page shows the installed version, opens the app or its settings, and
controls the palette, animations, starting view, terminal text size, Places,
Details, scroll speed, file and folder colors and thumbnails.
Use `den search fyzen explorer` to see the CLI keys.

### Icons and scrolling

Choose **Settings → Icons & scrolling**, also available from **Ctrl+K**.
Pick a desktop icon theme such as Papirus-Dark. **Load theme folder…**
uses an unpacked theme containing `index.theme` in place. **Rescan** finds
new installations. **System** follows the desktop theme detected at launch.
This changes only Fyzen. File and folder icons can independently keep their
original colors or those of the theme. Thumbnails can use their
original colors, match the palette, or give way to icons.

Right-click a folder or a file with an extension to assign a specific themed
icon or local image. Folder choices follow the exact path. File choices
apply to the final extension, ignoring case. Use **Reset → Save** to remove
one. Assignments live in `icons.json`, separate from appearance settings.
Fyzen leaves the actual files and directories untouched.

The default wheel step moves five rows in a list or one tile row in a grid.
In Racks it flies along the aisle and stops at a row.
**Scroll speed** changes wheel and touchpad travel from 0.5× to 3× in file
views, panels, tabs and terminal history. Touchpads keep system momentum.
**Ctrl+wheel** zooms the file view independently of scroll speed.

### Shared defaults

Changes made inside Fyzen override individual defaults in
`furarchy/fyzen-explorer/appearance.json`. Click **↶** beside an option to
restore its inherited value, or **Follow Den** to restore them all. Without
Den the same button reads **Reset defaults**. Desktop-wide motion limits
still apply. Switching off motion globally or setting the app frame rate to
zero pauses animations even if Fyzen has a local speed setting.

The default mode reads Den’s `furarchy/hypr-shell.json` under the XDG config
directory and watches the active theme pack. Den and Hyprland are optional at
runtime. The explorer reads Den’s configuration and tuner data directly. Changes apply to the open window. User packs in
`furarchy/themes/<name>` take precedence. The crate includes the stock
Mirai, Furarchy, Aurora, Ember, Midnight, Navy, Synth and Twilight palettes.
New profiles default to Mirai. The original `furarchy-vortex` ID selects Furarchy.
The Mirai frame shader follows
`holoStyle` and its parts, frame weight and brackets, brightness, glow, grid and
reveal settings. A profile that knows the hologram only as on or off stands at 100
or 0. Software rendering draws the same shapes without the light. Motion settings and the Apps tuner
control in-app motion, the standalone reveal and the level of detail.

`--cyberkde` opens an independent window with the original frame design,
always-visible search field, separate view buttons and CyberKDE palette.
It can read an existing CyberKDE color configuration.
Both modes use English. Some internal model keys and component names retain
the reference spelling to support comparisons against the original.

Preferences, shortcuts, places, per-folder views and column visibility live
under `$XDG_CONFIG_HOME/furarchy/fyzen-explorer/` (normally
`~/.config/furarchy/fyzen-explorer/`). The application uses the XDG cache
directory for thumbnails. On macOS they are in `~/Library/Application Support/Fyzen Explorer`
and on Windows in `%APPDATA%\Fyzen Explorer`. `FYZEN_PROFILE` names one folder
for all of it on every system.

## Linux integration

Rust handles directory reads, search, file operations, metadata and desktop
commands. The Qt adapter hosts the GUI, the item model, image providers,
filesystem watches, clipboard, D-Bus and the worker pool. This is a
user-space application and runs with the permissions of its caller. Only the
helper of admin mode, in `src/admin.rs`, runs as root.

- XDG places, bookmarks, recent documents, templates, application associations
  and supported KDE service menus use local desktop files. Opening files uses
  available helpers including `gio`, `kioclient` and `xdg-open`.
- Tags, comments and ratings use the XDG and Baloo extended attributes.
  Filesystem support is required.
- Storage discovery uses Linux mount information and `lsblk`. Device actions
  use `udisksctl` with normal desktop authorization.
- Install `bsdtar` from libarchive for ZIP, 7z, tar and archive extraction.
  Individual compressed streams use gzip, bzip2, xz or zstd. PDF and video
  thumbnails use `pdftoppm` and `ffmpegthumbnailer` or `ffmpeg`.
- A session instance uses `org.furarchy.FyzenExplorer`. Use `--no-dbus` for an
  independent window. Use `--service` to offer the standard
  `org.freedesktop.FileManager1` methods when the name is free.

Fyzen Explorer browses local and mounted filesystems. Mount network storage
before browsing it. Full KIO protocol support is outside this implementation.
The UI skips names that cannot be represented as UTF-8. The reference search
limits are 5,000 results and 4 MiB per file for content search. Regular
expressions use Rust syntax, with some differences from Python.
