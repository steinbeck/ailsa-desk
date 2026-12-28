#!/usr/bin/env python3
"""A window that offers a folder for dragging. Usage: dragsource.py FOLDER SECONDS"""

import sys
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, GLib, Gtk

w = Gtk.Window(title="drag source")
w.set_default_size(150, 90)
w.move(0, 40)
w.set_keep_above(True)
b = Gtk.EventBox()
b.add(Gtk.Label(label="drag me"))
w.add(b)
b.override_background_color(Gtk.StateFlags.NORMAL, Gdk.RGBA(1, 0.83, 0.29, 1))
b.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [], Gdk.DragAction.COPY)
b.drag_source_add_uri_targets()
b.connect("drag-data-get", lambda _w, _c, data, _i, _t: data.set_uris([Path(sys.argv[1]).as_uri()]))
b.connect("drag-end", lambda _w, c: print("drag ended", c.get_selected_action(), flush=True))
w.connect("map-event", lambda _w, _e: print("ready", flush=True))
w.connect("destroy", Gtk.main_quit)
w.show_all()
GLib.timeout_add(int(float(sys.argv[2]) * 1000), Gtk.main_quit)
Gtk.main()
