"""Test 2: a drawdoo's final objects drawn on as if while the video played: each starts at the time it was
first drawn (pauses over 1.2 s shortened), its final curve revealed along its length at a pen-like pace
(ease in and out), an arrow's head popping in at the end. Input: export_timeline JSON. Output: MP4 + sheet."""
import json, math, subprocess, sys, os
import numpy as np
import cv2

src, out_dir = sys.argv[1], sys.argv[2]
W, H, FPS, SS = 1920, 1080, 30, 2  # supersampled 2x for smooth edges
objs = sorted(json.load(open(src)), key=lambda o: o['first'])

# Timeline: real times with long pauses cut to 1.2 s.
t_prev, v = None, 0.5
for o in objs:
    if t_prev is not None:
        v += min((o['first'] - t_prev) / 1000.0, 1.2)
    t_prev = o['first']
    pts = np.array([s[:2] for s in o['samples']], float)
    seg = np.r_[0.0, np.cumsum(np.linalg.norm(np.diff(pts, axis=0), axis=1))] if len(pts) > 1 else np.zeros(1)
    o['cum'], o['len'] = seg, seg[-1]
    o['start'] = v
    o['dur'] = min(max(0.35 + o['len'] / 1400.0, 0.5), 2.2)
end = max(o['start'] + o['dur'] for o in objs) + 1.2

def bgr(c):
    h, s, val = c[0] / 2.0, c[1] * 2.55, c[2] * 2.55
    px = cv2.cvtColor(np.uint8([[[h, s, val]]]), cv2.COLOR_HSV2BGR)[0, 0]
    return tuple(int(x) for x in px)

def ease(x):
    x = min(max(x, 0.0), 1.0)
    return 4 * x ** 3 if x < 0.5 else 1 - (-2 * x + 2) ** 3 / 2

def draw(img, o, frac):
    """Object `o` drawn up to `frac` of its length (variable width: circles along the samples)."""
    col, edge = bgr(o['color']), (40, 40, 40)
    upto = frac * o['len']
    s = o['samples']
    for pass_, color, grow in ((0, edge, 1.0), (1, col, 0.0)):
        prev = None
        for i, (x, y, w) in enumerate(s):
            if o['cum'][i] > upto:
                if prev is not None and i > 0:
                    # The last partial piece.
                    a, b = np.array(s[i - 1][:2]), np.array([x, y])
                    f = (upto - o['cum'][i - 1]) / max(o['cum'][i] - o['cum'][i - 1], 1e-9)
                    q = a + (b - a) * f
                    cv2.line(img, (int(prev[0] * SS), int(prev[1] * SS)), (int(q[0] * SS), int(q[1] * SS)), color, max(1, int((w + 2 * grow) * SS)), cv2.LINE_AA)
                break
            p = (int(x * SS), int(y * SS))
            r = max(1, int((w / 2 + grow) * SS))
            cv2.circle(img, p, r, color, -1, cv2.LINE_AA)
            if prev is not None:
                cv2.line(img, (int(prev[0] * SS), int(prev[1] * SS)), p, color, max(1, int((w + 2 * grow) * SS)), cv2.LINE_AA)
            prev = (x, y)
    if o['head'] and frac >= 1.0:
        hp = np.array(o['head'], float)
        cv2.fillPoly(img, [np.int32(hp * SS)], col, cv2.LINE_AA)

# The background: a stand-in for the clean recording (a dark grey grid).
bg = np.full((H * SS, W * SS, 3), 38, np.uint8)
for x in range(0, W * SS, 80 * SS):
    bg[:, x:x + SS] = 52
for y in range(0, H * SS, 80 * SS):
    bg[y:y + SS, :] = 52
base = bg.copy()
done = set()
mp4 = os.path.join(out_dir, 't2_writeon.mp4')
ff = subprocess.Popen(['ffmpeg', '-y', '-loglevel', 'error', '-f', 'rawvideo', '-pix_fmt', 'bgr24', '-s', f'{W}x{H}', '-r', str(FPS), '-i', '-', '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-crf', '18', mp4], stdin=subprocess.PIPE)
frames = int(end * FPS)
sheet = []
picks = set(int(frames * k / 8) for k in range(1, 8)) | {frames - 1}
for fi in range(frames):
    t = fi / FPS
    img = base.copy()
    for k, o in enumerate(objs):
        if k in done or t < o['start']:
            continue
        frac = ease((t - o['start']) / o['dur'])
        if frac >= 1.0:
            draw(base, o, 1.0)
            done.add(k)
            draw(img, o, 1.0)
        else:
            draw(img, o, frac)
    small = cv2.resize(img, (W, H), interpolation=cv2.INTER_AREA)
    ff.stdin.write(small.tobytes())
    if fi in picks:
        sheet.append(cv2.resize(small, (480, 270), interpolation=cv2.INTER_AREA))
ff.stdin.close()
ff.wait()
rows = [np.hstack(sheet[i:i + 4]) for i in range(0, len(sheet), 4)]
cv2.imwrite(os.path.join(out_dir, 't2_sheet.png'), np.vstack(rows))
print(f'{len(objs)} objects, {end:.1f} s, {frames} frames -> {mp4}')
