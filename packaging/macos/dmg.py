# Settings for dmgbuild: how the window of the disk image looks.
import os.path

app = defines["app"]  # noqa: F821
here = defines["here"]  # noqa: F821
name = os.path.basename(app)

format = "ULFO"
filesystem = "HFS+"
files = [app]
symlinks = {"Applications": "/Applications"}
# No hide_extensions: that leaves a note of the Finder on the app, and then its
# signature does not pass a strict check.
icon = os.path.join(here, "fyzen.icns")
background = os.path.join(here, "dmg.png")
window_rect = ((220, 180), (660, 448))  # with the title bar
default_view = "icon-view"
show_toolbar = show_status_bar = show_tab_view = show_pathbar = show_sidebar = False
icon_size = 112
text_size = 13
icon_locations = {name: (170, 182), "Applications": (490, 182)}
