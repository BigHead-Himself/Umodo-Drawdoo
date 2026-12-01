"""Test 3b: (1) how long after a scroll UI Automation shows it (ScrollPattern and a paragraph's rectangle);
(2) a real Windows wheel notch (WM_MOUSEWHEEL posted to Chromium's page window, the pointer not moved): how
far it scrolls and how the smooth-scroll animation runs (scrollY every few ms), and whether UI Automation,
polled at the same time, follows it frame by frame."""
import time, json, os, ctypes
import win32gui, win32con, win32api
import comtypes.client
from playwright.sync_api import sync_playwright

ctypes.windll.user32.SetProcessDPIAware()
comtypes.client.GetModule('UIAutomationCore.dll')
from comtypes.gen import UIAutomationClient as U  # noqa: E402
uia = comtypes.client.CreateObject(U.CUIAutomation._reg_clsid_, interface=U.IUIAutomation)
OUT = os.path.dirname(os.path.abspath(__file__))

def find_window(part):
    f = []
    win32gui.EnumWindows(lambda h, _: f.append(h) if part in win32gui.GetWindowText(h) and win32gui.IsWindowVisible(h) else None, None)
    return f[0] if f else None

def page_child(top):
    f = []
    win32gui.EnumChildWindows(top, lambda h, _: f.append(h) if win32gui.GetClassName(h) == 'Chrome_RenderWidgetHostHWND' else None, None)
    return f[0] if f else top

res = {}
with sync_playwright() as p:
    b = p.chromium.launch(headless=False, args=['--force-renderer-accessibility', '--window-position=60,60', '--window-size=1100,900'])
    page = b.new_page(viewport=None)
    page.goto('https://en.wikipedia.org/wiki/Drawing', wait_until='load', timeout=60000)
    page.wait_for_timeout(1500)
    top = find_window('Drawing - Wikipedia')
    root = uia.ElementFromHandle(top)
    doc = root.FindFirst(U.TreeScope_Descendants, uia.CreatePropertyCondition(U.UIA_ControlTypePropertyId, U.UIA_DocumentControlTypeId))
    sp = doc.GetCurrentPattern(U.UIA_ScrollPatternId).QueryInterface(U.IUIAutomationScrollPattern)
    dr = doc.CurrentBoundingRectangle
    view_h = dr.bottom - dr.top

    def sp_px():
        pct, vs = sp.CurrentVerticalScrollPercent, sp.CurrentVerticalViewSize
        return pct / 100.0 * (view_h / (vs / 100.0) - view_h)

    # (1) UI Automation's delay after an instant scroll.
    lags = []
    for k in range(6):
        before = sp_px()
        t0 = time.perf_counter()
        page.evaluate('window.scrollBy(0, 137)')
        while time.perf_counter() - t0 < 2.0:
            if abs(sp_px() - before) > 0.5:
                break
            time.sleep(0.001)
        lags.append(round((time.perf_counter() - t0) * 1000, 1))
    res['uia_lag_ms'] = lags

    # (2) A real wheel notch posted to the page's window.
    child = page_child(top)
    cx, cy = dr.left + 400, dr.top + 300
    curves = []
    for notch in range(3):
        y0 = page.evaluate('scrollY')
        t0 = time.perf_counter()
        win32api.PostMessage(child, win32con.WM_MOUSEWHEEL, (-120 & 0xFFFF) << 16, (cy << 16) | (cx & 0xFFFF))
        curve = []
        while time.perf_counter() - t0 < 0.8:
            ms = round((time.perf_counter() - t0) * 1000, 1)
            curve.append((ms, page.evaluate('scrollY') - y0, round(sp_px() - y0, 1)))
        curves.append(curve)
        time.sleep(0.3)
    res['wheel_curves'] = curves
    b.close()

json.dump(res, open(os.path.join(OUT, 't3b_scroll.json'), 'w'), indent=1)
print('UI Automation lag after an instant scroll (ms):', res['uia_lag_ms'])
for c in res['wheel_curves']:
    moved = c[-1][1]
    start = next((t for t, y, _ in c if y != 0), None)
    end = next((t for t, y, _ in c if y == moved), None)
    print(f'wheel notch: {moved} px, page moving from {start} ms, settled at {end} ms; (ms, page, UIA) every ~40 ms:',
          [x for i, x in enumerate(c) if i % max(1, len(c) // 12) == 0])
