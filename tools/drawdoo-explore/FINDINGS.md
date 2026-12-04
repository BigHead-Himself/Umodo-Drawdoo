# Drawdoo explorations (2026-12-01, persist-m)

The user's question: record tutorial explainers where the drawdoos are NOT in the screen recording, then draw
their final forms on top in post, smoothly, as if drawn while the video played (from the times each point was
made and last edited); and drawings that stay on a web page while it scrolls (naive wheel matching, or UI
Automation). No change to Drawdoo yet; tests only.

## 1. Leaving the drawdoo out of the recording: works (t1_exclude.py)

A topmost window marked WDA_EXCLUDEFROMCAPTURE at runtime is left out of both ffmpeg ddagrab (Mindoo's recorder)
and gdigrab frames; the frame shows what is under it. Unmarked: it is in the frame. Measured with a magenta
200 x 200 window: shown -> (255, 0, 255); excluded -> the desktop's own pixel (179, 166, 130), both grabbers.
So a "clean recodoo" needs only `SetWindowDisplayAffinity(drawing window, WDA_EXCLUDEFROMCAPTURE)` while it
records (the editing window already has it). The user still sees the drawdoo on the screen.

## 2. Drawing the final forms on in post: works (export_timeline.rs + t2_writeon.py)

What a drawdoo already keeps is enough: every operation with its Unix-ms time and the objects before / after,
and each point's created / modified times. export_timeline.rs (a drawdoo-core example) writes each final object's
curve (its samples with widths, an arrow's head outline) with `first` (its first operation) and `last` (its last
edit). t2_writeon.py draws them on a stand-in background: each starts at its first time (pauses over 1.2 s cut
for the test; in the real pipeline the recodoo's own clock places them, as Mindoo's process.py already maps op
times to session ms), its final curve revealed along its length (0.35 s + length / 1400 px/s, 0.5-2.2 s, ease in
and out), an arrow's head popping in at the end. drawdoo-00012 (25 objects, some edited up to 18 times): 31 s of
video rendered in 17 s (1080p, 2x supersampled, OpenCV).

## 3. Drawings that stay on a scrolling web page (t3_scroll.py, t3b_scroll.py, t3c_track.py)

A Chromium window of its own (Playwright, headed; the user's Chrome untouched) on en.wikipedia.org/wiki/Drawing,
window.scrollY as the truth (device pixel ratio 1 here).

- Naive (a wheel notch = a fixed distance): a real Windows wheel notch (WM_MOUSEWHEEL posted to Chromium's page
  window) scrolled exactly 100 px each time, smoothly over about 190 ms (moving from ~15 ms, 36 px at 85 ms, 95 at
  170, settled ~200 ms). The end point is predictable (100 px x page zoom x screen scale), the way there is Chrome's
  easing; it breaks at the page's end, in scrollable boxes inside the page, with touchpads (pixel deltas), with
  other browsers' settings. Also: while Drawdoo is on its hooks swallow the wheel, so scrolling the page needs a
  pass-through (for example Drawdoo off, or the wheel passed on while a key is held).
- UI Automation (ScrollPattern percent and view size; a paragraph's bounding rectangle): exact (to the pixel, from
  percent x (content - view), content = view / view size) but about 165 ms late (6 runs: 163-169 ms; Chrome updates
  its accessibility tree on a timer), and mid-animation it shows only an occasional value (0, 87, 100). Reading it
  costs 0.3 ms. Good for "where is the page now" after a scroll, not for following a scroll frame by frame live.
- The picture itself (phase correlation between frames): exact. Screenshots after each scroll: errors 0.00-0.01 px
  for shifts up to 300 px (a 500 px jump in one go failed: too far between frames). Frame by frame along Chrome's
  curve at 60 fps for 1,200 px: full size (1000 x 700) 0.06 px worst, 15 ms a frame; half size 0.31 px worst,
  4.4 ms a frame. Caveats: sticky headers and animated parts of a page do not move with the content (use a strip
  of the content area, or several strips and their median), and a region with nothing in it gives no answer.

## What this suggests

- For the polished explainers, the drawings need not follow the page live at all: record clean (1), then in post
  measure the page's scroll in the recording frame by frame by picture matching (3, exact, any app, no browser
  hooks), and draw the final forms (2) moved by that offset from the time each was drawn. Live drawings during the
  session can be rough; the video's are exact.
- Live, for the user while drawing: picture tracking of a strip under the drawings (DXGI capture with Drawdoo's own
  windows left out, as in 1; ~4 ms a frame at half size) is the general way; for browsers, the Umodo Web extension
  could tell Drawdoo the page's scrollY on every scroll event (exact, a frame late at most, and it knows which
  element a shape sits on); UI Automation is the fallback that needs nothing installed (exact, ~165 ms late).
- What Drawdoo would need (not built): a "clean recording" switch (WDA_EXCLUDEFROMCAPTURE on the drawing window while
  a recodoo records); per-object "scrolls with the page" (an anchor: window or element, and an offset log in the
  ops so post-production can use it); the wheel passed through to the page in that mode.

How to run again (since 2026-12-03 the crate is `drawdoo-edit`: rename `drawdoo_core` to `drawdoo_edit` in it): copy export_timeline.rs into crates/drawdoo-edit/examples/, `cargo run --release -p drawdoo-core
--example export_timeline -- <drawdoo.json> > t.json`, then `python t2_writeon.py t.json <out folder>`.
