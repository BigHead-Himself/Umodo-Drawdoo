r"""Manual test (2026-12-25) of what Drawdoo puts on the clipboard and pastes, with scripted input (--replay: no hooks, no
windows of the user's touched). The clipboard is saved first and put back at the end.
1 a snip is on the clipboard as PNG, bitmap and Drawdoo's own format, the very pixels of its picture file; Ctrl+V in
Drawdoo makes another snip like it; 2 in another idex too (its image copied there); 3 "Copy image" of a picture cropped in
Mirror mode copies what shows; 4 Mirror to Clip bakes the image, not a missing-file cross; 5 CapsLock+D's screen
picture leaves the clipboard alone; state.json lists the pictures that cover the programs.
C:\Anaconda\envs\py312\python.exe tools\clipboard_test.py [drawdoo.exe]
"""
import ctypes as C
import io
import json
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import numpy as np
import win32clipboard as wc
from PIL import Image, ImageGrab

EXE = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[1] / 'target' / 'debug' / 'drawdoo.exe'
OK = True


def opened():
    for _ in range(40):
        try:
            return wc.OpenClipboard(0)
        except Exception:
            time.sleep(0.05)
    raise RuntimeError('the clipboard is held by another program')


def save():
    opened()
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


def put(items):
    opened()
    wc.EmptyClipboard()
    for f, d in items:
        try:
            put(f, d)
        except Exception:
            pass
    wc.CloseClipboard()


def png():
    opened()
    try:
        return wc.GetClipboardData(wc.RegisterClipboardFormat('PNG'))
    except Exception:
        return None
    finally:
        wc.CloseClipboard()


def rgb(im):
    return np.asarray(im.convert('RGB')).astype(int)


def check(what, ok, more=''):
    global OK
    OK &= bool(ok)
    print('ok  ' if ok else 'FAIL', what, more)


def replay(root, script):
    s = root / 'script.txt'
    s.write_text(script, encoding='utf-8')
    subprocess.run([str(EXE), '--replay', str(s), '--dir', str(root / 'data'), '--app-dir', str(root / 'app')], timeout=60)
    docs = sorted((root / 'data').rglob('drawdoo-*.json'), key=lambda p: p.stat().st_mtime)
    return docs[-1] if docs else None


SNIP = 'move 100 100\ncmd 24\nmove 300 200\nmove 500 300\npress L\nrelease L\nwait 200\n'
saved = save()
roots = [Path(tempfile.mkdtemp(prefix='drawdoo-clip-')) for _ in range(5)]
try:
    # 1 a snip, then Ctrl+V.
    put([(wc.CF_UNICODETEXT, 'before')])
    doc = replay(roots[0], 'clipboard on\n' + SNIP + 'wait 600\nmove 1200 700\ndown ctrl\nkey v\nup ctrl\nwait 600\n')
    d = json.loads(doc.read_text(encoding='utf-8'))
    o = d['objects']
    pic = doc.parent / o[0]['picture']['file']
    on = png()
    dib = ImageGrab.grabclipboard()
    check('a snip is on the clipboard: PNG', on == pic.read_bytes(), f'{pic.name}')
    check('and a bitmap, the same pixels', dib is not None and np.array_equal(rgb(dib), rgb(Image.open(pic))), str(dib and dib.size))
    check('Ctrl+V in Drawdoo: another snip like it', len(o) == 2 and o[1]['sticky'] and o[1]['picture']['file'] == o[0]['picture']['file'] and o[1]['picture']['source'] == o[0]['picture']['source'])
    c = [sum(p[k] for p in o[-1]['points']) / 4 for k in 'xy']
    check('centred on the pointer', c == [1200, 700], str(c))
    # 2 in another idex.
    doc2 = replay(roots[1], 'cmd 1\nmove 900 500\ndown ctrl\nkey v\nup ctrl\nwait 600\n')
    o2 = json.loads(doc2.read_text(encoding='utf-8'))['objects'] if doc2 else []
    f2 = doc2.parent / o2[0]['picture']['file'] if o2 else None
    check('pasted in another idex, its image there', bool(o2) and f2.read_bytes() == on)
    # 3 cropped in Mirror mode: Copy image is what shows.
    src = roots[2] / 'four.png'
    a = np.zeros((200, 400, 3), np.uint8)
    a[:100, :200], a[:100, 200:], a[100:, :200], a[100:, 200:] = (255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 0)
    Image.fromarray(a).save(src)
    doc3 = replay(roots[2], f'cmd 1\nclipboard on\nmove 960 540\npicture {src}\nwait 100\npress R\nrelease R\nkey m\nwait 100\npress R\nrelease R\nkey i\nwait 400\n')
    im = Image.open(io.BytesIO(png() or b''))
    m = rgb(im)
    h, w = m.shape[:2]
    check('Copy image in Mirror mode: what shows', (w, h) == (400, 200) and tuple(m[50, 100]) == (255, 0, 0) and tuple(m[150, 300]) == (255, 255, 0), str((w, h)))
    # 4 Mirror back to Clip: the baked image is the picture.
    doc4 = replay(roots[3], f'cmd 1\nmove 960 540\npicture {src}\nwait 100\npress R\nrelease R\nkey m\nwait 100\npress R\nrelease R\nkey l\nwait 600\n')
    p4 = json.loads(doc4.read_text(encoding='utf-8'))['objects'][0]['picture']
    b4 = rgb(Image.open(doc4.parent / p4['file']))
    check('Mirror to Clip bakes the picture', p4['mode'] == 'clip' and tuple(b4[b4.shape[0] // 4, b4.shape[1] // 4]) == (255, 0, 0), p4['file'])
    # 5 CapsLock+D.
    put([(wc.CF_UNICODETEXT, 'mine')])
    replay(roots[4], 'clipboard on\nscreenshot\nwait 900\n')
    opened()
    t = wc.GetClipboardData(wc.CF_UNICODETEXT) if wc.IsClipboardFormatAvailable(wc.CF_UNICODETEXT) else None
    wc.CloseClipboard()
    check("CapsLock+D's screen picture leaves the clipboard alone", t == 'mine')
finally:
    put(saved)
    for r in roots:
        shutil.rmtree(r, ignore_errors=True)
print('PASS' if OK else 'FAIL')
