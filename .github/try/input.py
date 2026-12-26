# A pretend keyboard and mouse for GNOME. Reads lines: key CODE... | click X Y | type TEXT
import sys, time
from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
M = 'org.gnome.Mutter.RemoteDesktop'
def call(path, name, args=None): return bus.call_sync(M, path, name[0], name[1], args, None, 0, 5000, None)
path = call('/org/gnome/Mutter/RemoteDesktop', (M, 'CreateSession')).unpack()[0]
S = M + '.Session'
call(path, (S, 'Start'))
def key(code, down): call(path, (S, 'NotifyKeyboardKeycode'), GLib.Variant('(ub)', (code, down))); time.sleep(.02)
def sym(s):
    for d in (True, False): call(path, (S, 'NotifyKeyboardKeysym'), GLib.Variant('(ub)', (s, d))); time.sleep(.01)
key(42, True); key(42, False)
print('keyboard ready', flush=True)
for line in open(sys.argv[1]) if False else iter(lambda: open(sys.argv[1]).read(), None):
    for one in line.splitlines():
        what, _, rest = one.partition(' ')
        try:
            if what == 'key':
                codes = [int(c) for c in rest.split()]
                for c in codes: key(c, True)
                for c in reversed(codes): key(c, False)
            elif what == 'type':
                for c in rest: sym(ord(c))
            elif what == 'click':
                x, y = map(float, rest.split())
                move = lambda a, b: call(path, (S, 'NotifyPointerMotionRelative'), GLib.Variant('(dd)', (a, b)))
                move(-5000., -5000.); time.sleep(.1); move(x, y); time.sleep(.2)
                for d in (True, False): call(path, (S, 'NotifyPointerButton'), GLib.Variant('(ib)', (272, d))); time.sleep(.05)
        except Exception as e: print(one, e, flush=True)
