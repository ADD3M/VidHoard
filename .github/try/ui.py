# Uses the app through the desktop's accessibility tools, like a screen reader does.
#   ui.py names | press NAME [seconds] | wait NAME [seconds] | text | list APP
import sys, time, gi
gi.require_version('Atspi', '2.0')
from gi.repository import Atspi
def app(name):
    d = Atspi.get_desktop(0)
    for i in range(d.get_child_count()):
        a = d.get_child_at_index(i)
        if a and name.lower() in (a.get_name() or '').lower(): return a
def walk(n, depth=0):
    if n is None or depth > 40: return
    yield n
    try: count = n.get_child_count()
    except Exception: return
    for i in range(min(count, 400)):
        try: c = n.get_child_at_index(i)
        except Exception: continue
        yield from walk(c, depth + 1)
def text(n):
    try: return Atspi.Text.get_text(n, 0, -1) if n.get_text_iface() else ''
    except Exception as e: return ''
def find(who, name, role=None):
    a = app(who)
    for n in walk(a) if a else []:
        try:
            if (n.get_name() or '') == name and (role is None or role in n.get_role_name()): return n
        except Exception: pass
def act(n):
    for i in range(Atspi.Action.get_n_actions(n) if n.get_action_iface() else 0):
        if Atspi.Action.get_action_name(n, i).lower() in ('click', 'press', 'activate', 'open', 'default.activate', 'toggle', ''): return Atspi.Action.do_action(n, i)
    return 'no action'
who = 'vidhoard'
args = sys.argv[1:]
if args[0].startswith('@'): who = args.pop(0)[1:]
Atspi.init()
Atspi.set_timeout(3000, 3000)
what = args[0]
if what in ('press', 'wait'):
    end = time.time() + float(args[2] if len(args) > 2 else 5)
    while True:
        n = find(who, args[1])
        if n or time.time() > end: break
        time.sleep(.4)
    if not n: print(f'MISSING: {args[1]}'); sys.exit(1)
    if what == 'press': print('press', args[1], act(n))
    else: print('there:', args[1])
elif what == 'apps':
    d = Atspi.get_desktop(0); print([d.get_child_at_index(i).get_name() for i in range(d.get_child_count())])
else:
    for n in walk(app(who)):
        try: name, role, t = n.get_name() or '', n.get_role_name(), text(n)
        except Exception as e: continue
        if name or t: print(f'{role}: {name}' + (f' = {t!r}' if t and t != name else ''))
