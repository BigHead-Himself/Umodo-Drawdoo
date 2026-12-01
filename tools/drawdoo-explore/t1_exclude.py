"""Test 1: a topmost window marked WDA_EXCLUDEFROMCAPTURE is left out of an ffmpeg ddagrab/gdigrab frame
while it shows on the screen; without the mark it is in the frame. A 200 x 200 magenta square at (40, 40)."""
import ctypes, subprocess, sys, time, os
import win32con, win32gui, win32api
import numpy as np
import cv2

OUT = os.path.dirname(os.path.abspath(__file__))
user32 = ctypes.windll.user32
user32.SetProcessDPIAware()
WDA_NONE, WDA_EXCLUDEFROMCAPTURE = 0, 0x11

def wndproc(h, msg, w, l):
    if msg == win32con.WM_PAINT:
        hdc, ps = win32gui.BeginPaint(h)
        br = win32gui.CreateSolidBrush(win32api.RGB(255, 0, 255))
        win32gui.FillRect(hdc, (0, 0, 200, 200), br)
        win32gui.EndPaint(h, ps)
        return 0
    return win32gui.DefWindowProc(h, msg, w, l)

wc = win32gui.WNDCLASS()
wc.lpfnWndProc = wndproc
wc.lpszClassName = 'DrawdooExcludeTest'
wc.hInstance = win32api.GetModuleHandle(None)
win32gui.RegisterClass(wc)
ex = win32con.WS_EX_TOPMOST | win32con.WS_EX_TOOLWINDOW | win32con.WS_EX_NOACTIVATE | win32con.WS_EX_TRANSPARENT | win32con.WS_EX_LAYERED
h = win32gui.CreateWindowEx(ex, wc.lpszClassName, 'exclude test', win32con.WS_POPUP, 40, 40, 200, 200, 0, 0, wc.hInstance, None)
win32gui.SetLayeredWindowAttributes(h, 0, 255, win32con.LWA_ALPHA)
win32gui.ShowWindow(h, win32con.SW_SHOWNOACTIVATE)

def pump(sec):
    end = time.time() + sec
    while time.time() < end:
        win32gui.PumpWaitingMessages()
        time.sleep(0.01)

def grab(name, how):
    path = os.path.join(OUT, f'{name}.png')
    if how == 'ddagrab':
        cmd = ['ffmpeg', '-y', '-loglevel', 'error', '-f', 'lavfi', '-i', 'ddagrab=output_idx=0:framerate=30,hwdownload,format=bgra', '-frames:v', '1', path]
    else:
        cmd = ['ffmpeg', '-y', '-loglevel', 'error', '-f', 'gdigrab', '-framerate', '30', '-offset_x', '0', '-offset_y', '0', '-video_size', '400x400', '-i', 'desktop', '-frames:v', '1', path]
    p = subprocess.Popen(cmd)
    while p.poll() is None:
        pump(0.05)
    img = cv2.imread(path)
    px = img[140, 140]  # inside the square
    return tuple(int(x) for x in px[::-1])  # RGB

pump(0.5)
results = {}
for how in ('ddagrab', 'gdigrab'):
    user32.SetWindowDisplayAffinity(h, WDA_NONE)
    pump(0.3)
    results[(how, 'shown')] = grab(f't1_{how}_shown', how)
    user32.SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE)
    pump(0.3)
    results[(how, 'excluded')] = grab(f't1_{how}_excluded', how)
win32gui.DestroyWindow(h)
for k, v in results.items():
    magenta = v[0] > 200 and v[1] < 60 and v[2] > 200
    print(k, v, 'MAGENTA (in the frame)' if magenta else 'not magenta (left out)')
