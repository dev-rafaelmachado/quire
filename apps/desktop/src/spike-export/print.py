#!/usr/bin/env python3
"""T7 spike (disposable, v0.3): drives the same WebKitGTK as the app (webkit2gtk-4.1, through
PyGObject) to (1) load the spike page, which builds the export HTML and posts it to $SPIKE_OUT,
and (2) print each HTML to PDF with a WebKit print operation and no dialog, into $SPIKE_OUT.
Writes only inside $SPIKE_OUT. Usage: print.py <page url> <out dir>"""
import json, os, sys, time
import gi
gi.require_version("WebKit2", "4.1")
gi.require_version("Gtk", "3.0")
from gi.repository import GLib, Gtk, WebKit2

url, out = sys.argv[1], sys.argv[2]
PDFS = ["export.html", "export-htmllabels.html", "export-appfonts.html", "export-keep.html"]

win = Gtk.Window(title="Quire export spike")
win.set_default_size(1200, 900)
view = WebKit2.WebView()
settings = view.get_settings()
settings.set_allow_file_access_from_file_urls(True)
win.add(view)
win.show_all()
log = open(os.path.join(out, "print.log"), "a")
queue = list(PDFS)
started = time.time()

def done_generating():
    path = os.path.join(out, "report.jsonl")
    if os.path.exists(path) and '"done": true' in open(path).read().replace('"done":true', '"done": true'):
        next_pdf()
        return False
    if time.time() - started > 120:
        log.write("timeout waiting for the page\n"); Gtk.main_quit(); return False
    return True

def next_pdf():
    if not queue:
        Gtk.main_quit(); return
    name = queue.pop(0)
    handler = {}
    def loaded(v, event):
        if event != WebKit2.LoadEvent.FINISHED:
            return
        v.disconnect(handler["id"])
        # Give fonts and layout a moment, then print without a dialog.
        GLib.timeout_add(1500, lambda: (print_now(name), False)[1])
    handler["id"] = view.connect("load-changed", loaded)
    view.load_uri("file://" + os.path.join(out, name))

def print_now(name):
    pdf = os.path.join(out, name.replace(".html", ".pdf"))
    ps = Gtk.PrintSettings()
    ps.set_printer("Print to File")
    ps.set(Gtk.PRINT_SETTINGS_OUTPUT_FILE_FORMAT, "pdf")
    ps.set(Gtk.PRINT_SETTINGS_OUTPUT_URI, "file://" + pdf)
    setup = Gtk.PageSetup()
    setup.set_paper_size(Gtk.PaperSize.new(Gtk.PAPER_NAME_A4))
    op = WebKit2.PrintOperation.new(view)
    op.set_print_settings(ps)
    op.set_page_setup(setup)
    t = time.time()
    def finished(_op):
        log.write(json.dumps({"pdf": os.path.basename(pdf), "printMs": round((time.time() - t) * 1000), "bytes": os.path.getsize(pdf) if os.path.exists(pdf) else -1}) + "\n")
        log.flush()
        GLib.idle_add(lambda: (next_pdf(), False)[1])
    def failed(_op, err):
        log.write(f"print failed {name}: {err}\n"); log.flush()
    op.connect("finished", finished)
    op.connect("failed", failed)
    op.print_()

view.load_uri(url)
GLib.timeout_add(500, done_generating)
Gtk.main()
log.write("exit\n"); log.close()
