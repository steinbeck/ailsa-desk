#!/usr/bin/python3
"""Says what a file manager would show for a file: its type, and the picture GTK finds for it. Usage: fileicon.py FILE"""

import sys

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gio, Gtk

info = Gio.File.new_for_path(sys.argv[1]).query_info("standard::content-type,standard::icon", 0, None)
found = Gtk.IconTheme.get_default().lookup_by_gicon(info.get_icon(), 48, 0)
print(info.get_content_type(), Gio.content_type_get_description(info.get_content_type()), found.get_filename() if found else None, sep="\n")
