"""Test 3c: following a scroll by the picture, as a live tracker would: a page screenshot shifted along Chrome's
measured smooth-scroll curve (0, 36, 77, 95, 100 px per ~40 ms...), phase correlation frame to frame; error,
drift after many frames, and the time each estimate takes at full and half size."""
import time, cv2, numpy as np
img = cv2.cvtColor(cv2.imread('../shots7/screenshot.png'), cv2.COLOR_BGR2GRAY).astype(np.float32)
H = 700
strip = img[:1080, 100:1100]
# A long "page": the screenshot stacked a few times (text-like content), scrolled 0..1500 px.
page = np.vstack([strip, strip[::-1], strip, strip[::-1]])
curve = [0, 4, 11, 20, 36, 52, 65, 77, 86, 92, 95, 98, 100]  # per 16.7 ms frame, one notch (from test 3b's shape)
pos, truth = [], 0
for notch in range(12):
    for k in range(1, len(curve)):
        truth_k = notch * 100 + curve[k]
        pos.append(truth_k)
frames = [page[y:y + H] for y in [0] + pos]
for scale in (1.0, 0.5):
    est, t_sum = 0.0, 0.0
    errs = []
    prev = cv2.resize(frames[0], None, fx=scale, fy=scale)
    win = cv2.createHanningWindow(prev.shape[::-1], cv2.CV_32F)
    for i, f in enumerate(frames[1:]):
        cur = cv2.resize(f, None, fx=scale, fy=scale)
        t0 = time.perf_counter()
        (dx, dy), r = cv2.phaseCorrelate(prev, cur, win)
        t_sum += time.perf_counter() - t0
        est += -dy / scale
        errs.append(est - pos[i])
        prev = cur
    print(f'scale {scale}: {len(errs)} frames, {pos[-1]} px scrolled; error now {errs[-1]:+.2f} px, worst {max(map(abs, errs)):.2f} px; {t_sum / len(errs) * 1000:.2f} ms a frame ({prev.shape[1]}x{prev.shape[0]})')
