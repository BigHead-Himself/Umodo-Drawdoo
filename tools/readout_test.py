r"""Manual test (2026-12-26) of the tips bar's right end, live: a second Drawdoo (--test: its hooks take only this
script's marked input) over patches of known colours. For about 8 seconds it covers the screen and moves the pointer, so
it first waits until nobody has touched the keyboard or mouse for 15 seconds (10 minutes at most), and stops if somebody
does. The clipboard and the pointer are put back.
1 the bar shows the colour under the pointer, exactly (the veil taken off), and how soon; 2 vkC0+C copies it as F6 says;
3 the drawing counts, recorded or not; 4 how much of a processor core it takes, the pointer still and moving.
C:\Anaconda\envs\py312\python.exe tools\readout_test.py [drawdoo.exe]
"""
import ctypes as C
import json
import subprocess
import sys
import tempfile
import time
from ctypes import wintypes as W
from pathlib import Path

import numpy as np
import win32clipboard as wc
from PIL import ImageGrab

EXE = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[1] / 'target' / 'release' / 'drawdoo.exe'
MARK = 0x0D0DD00D
u, k = C.WinDLL('user32', use_last_error=True), C.WinDLL('kernel32', use_last_error=True)
g = C.WinDLL('gdi32')
P = C.c_void_p
u.SetProcessDpiAwarenessContext(P(-4))
u.CreateWindowExW.restype = P
u.CreateWindowExW.argtypes = [W.DWORD, W.LPCWSTR, W.LPCWSTR, W.DWORD] + [C.c_int] * 4 + [P] * 4
u.UpdateLayeredWindow.argtypes = [P, P, P, P, P, P, W.DWORD, P, W.DWORD]
u.ShowWindow.argtypes, u.DestroyWindow.argtypes = [P, C.c_int], [P]
u.PostMessageW.argtypes = [P, W.UINT, P, P]
g.CreateCompatibleDC.restype, g.CreateCompatibleDC.argtypes = P, [P]
g.CreateDIBSection.restype, g.CreateDIBSection.argtypes = P, [P, P, C.c_uint, P, P, W.DWORD]
g.SelectObject.argtypes = [P, P]


class MI(C.Structure):
    _fields_ = [('dx', W.LONG), ('dy', W.LONG), ('data', W.DWORD), ('flags', W.DWORD), ('time', W.DWORD), ('extra', C.c_size_t)]


class KI(C.Structure):
    _fields_ = [('vk', W.WORD), ('scan', W.WORD), ('flags', W.DWORD), ('time', W.DWORD), ('extra', C.c_size_t)]


class U(C.Union):
    _fields_ = [('mi', MI), ('ki', KI)]


class INPUT(C.Structure):
    _fields_ = [('type', W.DWORD), ('u', U)]


class BIH(C.Structure):
    _fields_ = [('size', W.DWORD), ('w', W.LONG), ('h', W.LONG), ('planes', W.WORD), ('bits', W.WORD)] + [(n, W.DWORD) for n in 'abcdef']


OK, SPOT = True, None
VX, VY, VW, VH = (u.GetSystemMetrics(i) for i in (76, 77, 78, 79))


class Touched(Exception):
    pass


def check(what, ok, more=''):
    global OK
    OK &= bool(ok)
    print('ok  ' if ok else 'FAIL', what, more, flush=True)


def send(i):
    u.SendInput(1, C.byref(i), C.sizeof(INPUT))


def cursor():
    p = W.POINT()
    u.GetCursorPos(C.byref(p))
    return p.x, p.y


def untouched():
    if SPOT and max(abs(a - b) for a, b in zip(cursor(), SPOT)) > 2:
        raise Touched


def move(x, y):
    global SPOT
    untouched()
    fx, fy = -(-(x - VX) * 65536 // VW), -(-(y - VY) * 65536 // VH)
    send(INPUT(0, U(mi=MI(fx, fy, 0, 0x0001 | 0x8000 | 0x4000, 0, MARK))))
    SPOT = (x, y)
    time.sleep(0.004)


def key(vk, *mods):
    untouched()
    for v, up in [(m, 0) for m in mods] + [(vk, 0), (vk, 2)] + [(m, 2) for m in reversed(mods)]:
        send(INPUT(1, U(ki=KI(v, 0, up, 0, MARK))))
        time.sleep(0.02)


def button(down):
    send(INPUT(0, U(mi=MI(0, 0, 0, 2 if down else 4, 0, MARK))))
    time.sleep(0.03)


def idle():
    li = (W.DWORD * 2)(8, 0)
    u.GetLastInputInfo(li)
    return ((k.GetTickCount() - li[1]) & 0xFFFFFFFF) / 1000


def put(f, d):
    """Not pywin32's SetClipboardData: it takes a text of digits only for a handle, and Python ends there."""
    d = (d + '\0').encode('utf-16-le') if isinstance(d, str) else d
    if not isinstance(d, bytes) or not d:
        return
    k32, u32 = C.WinDLL('kernel32'), C.WinDLL('user32')
    k32.GlobalAlloc.restype, k32.GlobalAlloc.argtypes = C.c_void_p, [C.c_uint, C.c_size_t]
    k32.GlobalLock.restype, k32.GlobalLock.argtypes = C.c_void_p, [C.c_void_p]
    k32.GlobalUnlock.argtypes, u32.SetClipboardData.argtypes = [C.c_void_p], [C.c_uint, C.c_void_p]
    h = k32.GlobalAlloc(2, len(d))
    C.memmove(k32.GlobalLock(h), d, len(d))
    k32.GlobalUnlock(h)
    u32.SetClipboardData(f, h)


def clip(text=None):
    for _ in range(40):
        try:
            wc.OpenClipboard(0)
            break
        except Exception:
            time.sleep(0.05)
    try:
        if text is not None:
            wc.EmptyClipboard()
            put(wc.CF_UNICODETEXT, text)
        return wc.GetClipboardData(wc.CF_UNICODETEXT) if wc.IsClipboardFormatAvailable(wc.CF_UNICODETEXT) else None
    finally:
        wc.CloseClipboard()


def saved_clipboard():
    wc.OpenClipboard(0)
    out, f = [], wc.EnumClipboardFormats(0)
    while f:
        if f not in (2, 3, 9, 14) and not 0x200 <= f <= 0x3FF:
            try:
                out.append((f, wc.GetClipboardData(f)))
            except Exception:
                pass
        f = wc.EnumClipboardFormats(f)
    wc.CloseClipboard()
    return out


COLORS = [(255, 255, 255), (112, 160, 204), (200, 100, 50), (1, 2, 3), (255, 0, 0)]
X, Y, PW, PH = 600, 400, 100, 100


def patches():
    w = PW * len(COLORS)
    h = u.CreateWindowExW(0x80000 | 0x20 | 0x8 | 0x80 | 0x8000000, 'Static', 'readout test', 0x80000000, X, Y, w, PH, None, None, None, None)
    mem, bi, bits = g.CreateCompatibleDC(None), BIH(40, w, -PH, 1, 32), P()
    g.SelectObject(mem, g.CreateDIBSection(mem, C.byref(bi), 0, C.byref(bits), None, 0))
    a = np.ctypeslib.as_array((C.c_ubyte * (w * PH * 4)).from_address(bits.value)).reshape(PH, w, 4)
    for i, (r, gg, b) in enumerate(COLORS):
        a[:, i * PW:(i + 1) * PW] = (b, gg, r, 255)
    pt, sz, src, bl = W.POINT(X, Y), W.SIZE(w, PH), W.POINT(0, 0), (C.c_ubyte * 4)(0, 0, 255, 1)
    u.UpdateLayeredWindow(h, None, C.byref(pt), C.byref(sz), mem, C.byref(src), 0, bl, 2)
    u.ShowWindow(h, 8)
    return h


def window_of(pid):
    found = []

    @C.WINFUNCTYPE(W.BOOL, P, P)
    def each(h, _):
        p, name = W.DWORD(), C.create_unicode_buffer(64)
        u.GetWindowThreadProcessId(P(h), C.byref(p))
        u.GetClassNameW(P(h), name, 64)
        if p.value == pid and name.value == 'Drawdoo':
            found.append(h)
        return True

    for _ in range(100):
        u.EnumWindows(each, 0)
        if found:
            return found[0]
        time.sleep(0.05)
    raise RuntimeError('no test window')


def cpu(p):
    t = [W.FILETIME() for _ in range(4)]
    k.GetProcessTimes(P(int(p._handle)), *map(C.byref, t))
    return sum((x.dwHighDateTime << 32 | x.dwLowDateTime) for x in t[2:]) / 1e7


def swatch():
    """The colour most of the bar's right end shows that is no text or background: the square's."""
    a = np.asarray(ImageGrab.grab((1920 - 150, 1036, 1920 - 112, 1080)).convert('RGB'))
    return tuple(int(v) for v in a[22, 12])


end = time.time() + 600
while idle() < 15:
    if time.time() > end:
        sys.exit('the PC was in use all the time: not tested')
    time.sleep(1)
root = Path(tempfile.mkdtemp(prefix='drawdoo-readout-'))
(root / 'app').mkdir()
(root / 'app' / 'settings.json').write_text(json.dumps({'umodo': 'settings/1', 'of': 'drawdoo', 'set': {'record/widgets': True}}))
back, clipboard = cursor(), saved_clipboard()
SPOT = back
win = patches()
app = subprocess.Popen([str(EXE), '--test', '--dir', str(root / 'data'), '--app-dir', str(root / 'app')])
try:
    h = window_of(app.pid)
    u.PostMessageW(h, 0x8541, 5, 0)
    time.sleep(0.6)
    view = [json.loads(l) for f in (root / 'app').glob('tracks/*/drawdoo/draw.view/*.jsonl') for l in f.read_text(encoding='utf-8').splitlines()]
    if not view or not view[-1]['v']['on']:
        raise RuntimeError('the test Drawdoo did not turn on')
    # 1 the bar follows the pointer.
    took = []
    for i, c in enumerate(COLORS):
        move(X + i * PW + 50, Y + 50)
        t = time.perf_counter()
        while (s := swatch()) != c and time.perf_counter() - t < 0.5:
            pass
        took.append(round((time.perf_counter() - t) * 1000))
        check(f'the bar shows {c}', s == c, str(s))
    print('     shown after', took, 'ms (a look at the bar included)')
    ImageGrab.grab((1100, 1036, 1920, 1080)).save(root / 'bar.png')
    # 2 vkC0+C, as F6 says.
    clip('before')
    move(X + 150, Y + 50)
    key(0x43, 0xC0)
    time.sleep(0.15)
    check('vkC0+C copies the HSV', clip() == '209, 45, 80', repr(clip()))
    for ch, want in (('H', '#70a0cc'), ('G', '112, 160, 204'), ('J', '209, 47, 62')):
        key(0x75), key(ord(ch)), key(0x75), key(0x43, 0xC0)
        time.sleep(0.15)
        check(f'F6, {ch}: copied as', clip() == want, repr(clip()))
    move(X + 50, Y + 50)
    key(0x43, 0xC0)
    time.sleep(0.15)
    check('white is white, not 254', clip() == '0, 0, 100', repr(clip()))
    # 4 what it costs.
    move(300, 700)
    a, t = cpu(app), time.time()
    time.sleep(1.5)
    still = (cpu(app) - a) / (time.time() - t)
    a, t, n = cpu(app), time.time(), 0
    while time.time() - t < 1.5:
        n += 1
        move(300 + n * 7 % 900, 700 + n % 60)
    print(f'     one core: {100 * still:.0f} % with the pointer still, {100 * (cpu(app) - a) / (time.time() - t):.0f} % with it moving ({n / 1.5:.0f} moves a second)')
    # 3 a line across the blue patch, white; the pointer on it: the drawing recorded, then not (widgets not either).
    move(X + 105, Y + 80), button(True)
    for x in range(110, 196, 5):
        move(X + x, Y + 80)
    button(False), button(True), button(False)
    move(300, 700)
    key(0x75), key(ord('W')), key(ord('G')), key(0x75)
    for what in ('recorded', 'left out of recordings'):
        move(X + 150, Y + 80)
        time.sleep(0.1)
        key(0x43, 0xC0)
        time.sleep(0.15)
        check(f'on a line, {what}: its colour', clip() == '255, 255, 255', repr(clip()))
        key(0x75), key(ord('Q')), key(0x75)
        time.sleep(0.1)
except Touched:
    OK = False
    print('FAIL stopped: the mouse was touched')
finally:
    try:
        u.PostMessageW(h, 0x8541, 9, 0)
        app.wait(5)
    except Exception:
        app.kill()
    u.DestroyWindow(win)
    if SPOT == cursor():
        u.SetCursorPos(*back)
    wc.OpenClipboard(0)
    wc.EmptyClipboard()
    for f, d in clipboard:
        try:
            put(f, d)
        except Exception:
            pass
    wc.CloseClipboard()
print('files in', root)
print('all ok' if OK else 'something failed')
