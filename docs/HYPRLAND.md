# Fyzen Explorer in Hyprland

## Use Fyzen by default in Hyprland

From a checkout, choose one command.

```sh
./install.sh --hyprland-default
# With a program that is built already
./install.sh --hyprland-default --binary ./fyzen-explorer
```

This option requires `kwriteconfig6`, `update-desktop-database` and a systemd
user session with `hyprland-session.target`. It sets `inode/directory` in
`$XDG_CONFIG_HOME/hyprland-mimeapps.list` (normally under `~/.config`).
Other desktops keep their own folder handlers. File associations and file
picker dialogs are separate from this setting.

Den's **Super+E** shortcut starts a separate Fyzen Home window with every
press. It falls back to `xdg-open "$HOME"` when Fyzen is unavailable. For a
custom binding, use `fyzen-explorer --no-dbus "$HOME"`. **Ctrl+N** opens the
current folder in its own window. Ordinary folder opens still use the shared
D-Bus instance. The desktop entry ID for pins is `org.furarchy.FyzenExplorer`.

The user unit `fyzen-filemanager.service` starts and stops with Hyprland.
It listens for “Show in Folder” and properties requests on the user bus
without opening a window at login. If another file manager already owns
`org.freedesktop.FileManager1`, the helper waits for that process to exit.
The bus name is shared if multiple desktops run concurrently on one user bus.

To check the folder handler in Hyprland, run `xdg-mime query default inode/directory`.
To remove the override and fall back to the shared default, close any Fyzen
windows after transfers finish and run

```sh
systemctl --user disable --now fyzen-filemanager.service
kwriteconfig6 --file "${XDG_CONFIG_HOME:-$HOME/.config}/hyprland-mimeapps.list" \
  --group 'Default Applications' --key inode/directory --delete
```

## File dialogs in Hyprland

Fyzen can also handle file and folder requests through the desktop portal.
This is independent of the folder association and works without Den. To opt
in from a checkout, run

```sh
./install.sh --hyprland-portal
# With a program that is built already
./install.sh --hyprland-portal --binary ./fyzen-explorer
```

The installer registers a D-Bus activated backend and writes
`~/.config/xdg-desktop-portal/hyprland-portals.conf`. It copies the existing
portal preferences and changes only `org.freedesktop.impl.portal.FileChooser`.
Your general `portals.conf` and other desktops' choices stay in place.
This uses per-user backend discovery, tested with xdg-desktop-portal 1.22.2.

For a writable, regular `~/.config/hypr/hyprland.lua`, the installer adds an
include for a floating picker window and sets `GTK_USE_PORTAL=1` and
`PLASMA_INTEGRATION_USE_PORTAL=1` for Hyprland-launched clients. For a
custom Lua configuration, source the printed `clients.lua` path yourself.
The second setting works with the KDE Qt platform theme. Firefox 162 and
GTK 4 used the portal by default in testing. Apps with private file pickers
may ignore desktop portals.

Log into Hyprland again, or restart `xdg-desktop-portal.service` in the user
session once any active sharing sessions and file dialogs have ended. Existing
applications may need a restart to inherit environment changes. To undo the
integration, run `./portal.sh remove` and log in again.

The picker supports open, save, multiple files, folder selection, batch
destinations, app-defined file filters and **Options**. Use **Ctrl+L** for
an exact path, **Ctrl+F** to filter the folder, **Ctrl+H** for hidden files,
**Ctrl+Shift+N** for a new folder, and **Ctrl+Enter** to confirm. Use
**Ctrl+click**, **Shift+click** or **Ctrl+A** when the caller allows multiple
items. Save requests return paths to the caller. The caller writes the files.
