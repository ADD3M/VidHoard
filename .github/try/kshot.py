# Takes a picture of the KDE screen.
import os, sys, threading
from gi.repository import Gio, GLib
from PIL import Image
r, w = os.pipe(); got = []
def read():
    with os.fdopen(r, 'rb') as f: got.append(f.read())
t = threading.Thread(target=read); t.start()
fds = Gio.UnixFDList.new(); i = fds.append(w); os.close(w)
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
a, _ = bus.call_with_unix_fd_list_sync('org.kde.KWin.ScreenShot2', '/org/kde/KWin/ScreenShot2', 'org.kde.KWin.ScreenShot2', 'CaptureWorkspace', GLib.Variant('(a{sv}h)', ({}, i)), None, 0, 10000, fds, None)
del fds; m = a.unpack()[0]; t.join(8)
Image.frombuffer('RGBA', (m['width'], m['height']), got[0], 'raw', 'BGRA', m['stride'], 1).convert('RGB').save(sys.argv[1])
