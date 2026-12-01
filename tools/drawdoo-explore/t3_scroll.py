"""Test 3: following a web page's scroll from outside the browser. A Chromium window of its own (Playwright,
headed; the user's Chrome is not touched) on a Wikipedia article; the truth is window.scrollY. Compared:
(a) the naive rule (a wheel notch = 100 CSS px), with the smooth-scroll animation timed; (b) UI Automation's
ScrollPattern (percent and view size); (c) UI Automation's bounding rectangle of a paragraph; (d) the picture
itself (phase correlation between screenshots)."""
import time, json, os, ctypes
import numpy as np
import cv2
import win32gui
import comtypes.client
from playwright.sync_api import sync_playwright

ctypes.windll.user32.SetProcessDPIAware()
comtypes.client.GetModule('UIAutomationCore.dll')
from comtypes.gen import UIAutomationClient as U  # noqa: E402

OUT = os.path.dirname(os.path.abspath(__file__))
uia = comtypes.client.CreateObject(U.CUIAutomation._reg_clsid_, interface=U.IUIAutomation)

def find_window(part):
    found = []
    win32gui.EnumWindows(lambda h, _: found.append(h) if part in win32gui.GetWindowText(h) and win32gui.IsWindowVisible(h) else None, None)
    return found[0] if found else None

res = {}
with sync_playwright() as p:
    b = p.chromium.launch(headless=False, args=['--force-renderer-accessibility', '--window-position=60,60', '--window-size=1100,900'])
    page = b.new_page(viewport=None)
    page.goto('https://en.wikipedia.org/wiki/Drawing', wait_until='load', timeout=60000)
    page.wait_for_timeout(1500)
    dpr = page.evaluate('devicePixelRatio')
    hwnd = None
    for _ in range(50):
        hwnd = find_window('Drawing - Wikipedia')
        if hwnd:
            break
        time.sleep(0.1)
    root = uia.ElementFromHandle(hwnd)
    doc = root.FindFirst(U.TreeScope_Descendants, uia.CreatePropertyCondition(U.UIA_ControlTypePropertyId, U.UIA_DocumentControlTypeId))
    sp = doc.GetCurrentPattern(U.UIA_ScrollPatternId).QueryInterface(U.IUIAutomationScrollPattern) if doc else None
    doc_rect = doc.CurrentBoundingRectangle
    res['dpr'] = dpr
    res['doc_rect'] = [doc_rect.left, doc_rect.top, doc_rect.right, doc_rect.bottom]
    # A paragraph near the middle of the view to follow.
    texts = doc.FindAll(U.TreeScope_Descendants, uia.CreatePropertyCondition(U.UIA_ControlTypePropertyId, U.UIA_TextControlTypeId))
    mid = (doc_rect.top + doc_rect.bottom) / 2
    anchor, best = None, 1e9
    for i in range(min(texts.Length, 400)):
        el = texts.GetElement(i)
        r = el.CurrentBoundingRectangle
        if r.bottom > r.top and len(el.CurrentName) > 40 and abs((r.top + r.bottom) / 2 - mid) < best:
            anchor, best = el, abs((r.top + r.bottom) / 2 - mid)
    res['anchor'] = anchor.CurrentName[:60] if anchor else None

    def truth():
        return page.evaluate('scrollY')

    def uia_read():
        t0 = time.perf_counter()
        pct, view = sp.CurrentVerticalScrollPercent, sp.CurrentVerticalViewSize
        r = anchor.CurrentBoundingRectangle
        return pct, view, r.top, (time.perf_counter() - t0) * 1000

    def shot():
        return cv2.cvtColor(cv2.imdecode(np.frombuffer(page.screenshot(), np.uint8), cv2.IMREAD_COLOR), cv2.COLOR_BGR2GRAY).astype(np.float32)

    page.mouse.move(550, 450)
    rows = []
    y0 = truth()
    pct0, view0, top0, _ = uia_read()
    img_prev = shot()
    content_h = (doc_rect.bottom - doc_rect.top) / (view0 / 100.0)  # device px, from the view size
    for notches in [1, 1, 3, 1, 5, 2, -2, 1]:
        y_before = truth()
        t_start = time.perf_counter()
        page.mouse.wheel(0, 100 * notches)
        # The smooth-scroll animation: scrollY sampled until it settles.
        curve, last, still = [], None, 0
        while time.perf_counter() - t_start < 1.5:
            y = truth()
            curve.append((round((time.perf_counter() - t_start) * 1000), y))
            still = still + 1 if y == last else 0
            last = y
            if still > 8:
                break
        settle_ms = next((t for t, y in curve if y == last), None)
        y_after = truth()
        pct, view, top, ms = uia_read()
        img = shot()
        (dx, dy), resp = cv2.phaseCorrelate(img_prev, img)
        img_prev = img
        est_pct_px = pct / 100.0 * (content_h - (doc_rect.bottom - doc_rect.top))  # device px from the top
        rows.append({
            'notches': notches, 'moved_css': y_after - y_before, 'settle_ms': settle_ms,
            'truth_dev': y_after * dpr, 'scrollpattern_dev': round(est_pct_px, 1), 'scrollpattern_err': round(est_pct_px - y_after * dpr, 1),
            'anchor_moved_dev': round(top0 - top, 1), 'anchor_err': round((top0 - top) - (y_after - y0) * dpr, 1),
            'image_shift_css': round(-dy, 2), 'image_err': round(-dy - (y_after - y_before), 2), 'image_resp': round(resp, 3),
            'uia_ms': round(ms, 2), 'curve_head': curve[:6],
        })
    res['rows'] = rows
    # UI Automation's own speed: 200 reads of the scroll percent and the anchor's rectangle.
    t0 = time.perf_counter()
    for _ in range(200):
        sp.CurrentVerticalScrollPercent
        anchor.CurrentBoundingRectangle
    res['uia_read_ms_avg'] = round((time.perf_counter() - t0) / 200 * 1000, 3)
    b.close()

json.dump(res, open(os.path.join(OUT, 't3_scroll.json'), 'w'), indent=1)
print(json.dumps({k: v for k, v in res.items() if k != 'rows'}, indent=1))
for r in res['rows']:
    print({k: v for k, v in r.items() if k != 'curve_head'})
print('curve of the first notch:', res['rows'][0]['curve_head'])
