#!/usr/bin/env python3
"""Screenshots of the v6 prototype's named screens, desktop and iPhone, light and dark.

Usage (Linux, on a virtual X screen; needs WebKitGTK 4.1 with its Python bindings, Xvfb,
ImageMagick's import and convert):

    xvfb-run -a -s "-screen 0 1700x1100x24" python3 tests/visual/parity/proto-v6-shots.py \
        [--proto docs/design/prototype/inkuno-v6.3.html] [--out target/visual/v6/proto] \
        [--app desktop|iphone|both] [--theme light|dark|both] [--only NAME ...] [--list]

The names are the prototype's own (``inkunoProto.shot(app, name)``) and match the app states
of ``ui-check.sh`` (see ``docs/design/prototype/SYNC.md``), so the two sets of PNGs pair up
by file name: ``<out>/<app>/<theme>/<name>.png``.

This uses the WebKit that comes with the system instead of Playwright's Chromium, so nothing
is downloaded. Each shot loads the page afresh, so no screen carries state into the next.
"""

import argparse
import json
import os
import subprocess
import sys
import tempfile

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("WebKit2", "4.1")
from gi.repository import GLib, Gtk, WebKit2  # noqa: E402

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
DEFAULT_PROTO = os.path.join(ROOT, "docs", "design", "prototype", "inkuno-v6.3.html")
DEFAULT_OUT = os.path.join(ROOT, "target", "visual", "v6", "proto")
WIN_W, WIN_H = 1700, 1100
# The element each app's shot is cropped to: the desktop window without the prototype's own
# top bar, and the whole phone.
CROP = {"desktop": "#inkDk #app", "iphone": "#inkIp"}


class Shooter:
    def __init__(self, proto, out):
        self.url = "file://" + os.path.abspath(proto)
        self.out = out
        self.win = Gtk.Window()
        self.win.set_decorated(False)
        self.win.set_default_size(WIN_W, WIN_H)
        self.win.move(0, 0)
        self.view = WebKit2.WebView()
        settings = self.view.get_settings()
        settings.set_enable_developer_extras(False)
        self.win.add(self.view)
        self.win.show_all()
        self.queue = []
        self.failed = []
        self.view.connect("load-changed", self.on_load)

    def js(self, code, then):
        def done(view, result):
            try:
                value = view.evaluate_javascript_finish(result)
                text = value.to_json(0) if value is not None else "null"
                then(json.loads(text) if text and text != "undefined" else None)
            except Exception as err:  # a page error ends this shot, not the run
                print(f"  script error: {err}", file=sys.stderr)
                then(None)

        self.view.evaluate_javascript(code, -1, None, None, None, done)

    def run(self, jobs):
        self.queue = list(jobs)
        self.next()
        Gtk.main()

    def next(self):
        if not self.queue:
            Gtk.main_quit()
            return
        self.job = self.queue.pop(0)
        self.after_load = self.prepare
        self.view.load_uri(self.url)

    def on_load(self, view, event):
        if event == WebKit2.LoadEvent.FINISHED and self.after_load:
            step, self.after_load = self.after_load, None
            # Fonts and the first paint settle before anything is driven.
            GLib.timeout_add(700, lambda: (step(), False)[1])

    def prepare(self):
        app, theme, name = self.job
        view = "iphone" if app == "iphone" else "desktop"
        code = f"""(() => {{
          document.querySelector('#pViews [data-view="{view}"]').click();
          document.getElementById('dwrap').style.zoom = 1;
          document.getElementById('iwrap').style.zoom = 1;
          inkunoProto.theme({json.dumps(theme.capitalize())});
          return inkunoProto.shot({json.dumps(app)}, {json.dumps(name)});
        }})()"""
        self.js(code, self.drawn)

    def drawn(self, ok):
        app, theme, name = self.job
        if ok is not True:
            print(f"MISS  {app} {theme} {name}: the prototype has no such screen", file=sys.stderr)
            self.failed.append(self.job)
            return self.next()
        GLib.timeout_add(900, lambda: (self.measure(), False)[1])

    def measure(self):
        app = self.job[0]
        code = f"""(() => {{
          const el = document.querySelector({json.dumps(CROP[app])});
          el.scrollIntoView({{block: 'start', inline: 'start'}});
          const r = el.getBoundingClientRect();
          return [r.left, r.top, r.width, r.height];
        }})()"""
        self.js(code, self.capture)

    def capture(self, rect):
        app, theme, name = self.job
        if not rect:
            self.failed.append(self.job)
            return self.next()
        x, y, w, h = (int(round(v)) for v in rect)
        w, h = min(w, WIN_W - x), min(h, WIN_H - y)
        file = os.path.join(self.out, app, theme, f"{name}.png")
        os.makedirs(os.path.dirname(file), exist_ok=True)
        with tempfile.TemporaryDirectory() as tmp:
            full = os.path.join(tmp, "full.png")
            subprocess.run(["import", "-window", "root", full], check=True)
            subprocess.run(["convert", full, "-crop", f"{w}x{h}+{x}+{y}", "+repage", file], check=True)
        print(f"ok  {app} {theme} {name} -> {file}")
        self.next()


DESKTOP = [
    "home", "note", "notes", "folder", "tasks", "palette", "addrmenu", "focus", "peek",
    "settings-appearance", "settings-editor", "settings-files", "menu-folder", "menu-note",
]
IPHONE = ["home", "notes", "folder", "note", "tasks", "search"]


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--proto", default=DEFAULT_PROTO)
    ap.add_argument("--out", default=DEFAULT_OUT)
    ap.add_argument("--app", choices=["desktop", "iphone", "both"], default="both")
    ap.add_argument("--theme", choices=["light", "dark", "both"], default="both")
    ap.add_argument("--only", nargs="*", default=[])
    ap.add_argument("--list", action="store_true", help="print the screen names and stop")
    args = ap.parse_args()
    apps = ["desktop", "iphone"] if args.app == "both" else [args.app]
    themes = ["light", "dark"] if args.theme == "both" else [args.theme]
    if args.list:
        for app in apps:
            print(app + ": " + " ".join(DESKTOP if app == "desktop" else IPHONE))
        return 0
    jobs = []
    for app in apps:
        names = args.only or (DESKTOP if app == "desktop" else IPHONE)
        for theme in themes:
            jobs += [(app, theme, n) for n in names]
    shooter = Shooter(args.proto, args.out)
    shooter.run(jobs)
    return 1 if shooter.failed else 0


if __name__ == "__main__":
    sys.exit(main())
