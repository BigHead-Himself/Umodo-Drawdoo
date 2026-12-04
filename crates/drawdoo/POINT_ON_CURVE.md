# Branch drawdoo-point-on-curve: plan and progress

The user's request (2026-12-01): implement the second pass of the research note
`N-ALL\UMOD\Research\Drawdoo - points always on the curve for closed objects.md` with the decisions settled in
chat (below, "Settled"), plus 18 extra items (below, "Extra items"). Work on branch `drawdoo-point-on-curve`
(never commit to main; the root `STATUS.md` change and the untracked `.obsidian/`, `Untitled.md`,
`tools/bench-*` are not ours: leave them alone). Old drawdoos need not load the same (no backward compatibility).

Status marks: [ ] to do, [~] partly, [x] done (with the commit).

## Settled (the model)

- [x] Points always on the curve, open and closed. Closed objects use the same curve rule as open ones.
- [x] Curve rule: circle rule (tangent of the circle through the point and its two neighbours) with arc-exact
      handle lengths `c L / (3 cos^2(a/2))` (a = angle between tangent and chord, capped at 90 deg), and a
      guard: blend to the chords' bisector where the circle's tangent is far from it (hairpins).
      Open ends: Drawdoo's "aim" rule (an end aims at its neighbour's handle).
- [x] Straight-side tangency: a point whose handle length is 0 on one side and > 0 on the other takes the
      straight side's direction.
- [x] Handles per point, stored RELATIVE to the automatic ones: `handles: Option<Handles>`, None = automatic;
      `Handles { turn: [in, out] (radians from the rule's tangent), len: [in, out] (as curvature: 1 = smooth) }`.
      Aligned when turn[0] == turn[1]. Curvature < 0 (pinch) applies only to automatic handles.
- [x] Roundness: a reversible modifier on corner points (sharp, or broken handles; not smooth, not pinched):
      `round: [in, out]` = requested reach in px along each side; clamped when drawn (two reaches on one side
      scaled down together if they overlap). `even` = the two sides linked (same reach). The bar and the wheel
      show/set a fraction 0..1 of half the shorter side (even) or half the own side (free); D/S at 1: stadium
      (even) / ellipse (free).
- [x] Ticks: the two would-be points of a rounded corner, drawn as short ticks across the curve (even: pale
      purple, free: pale orange); selectable; wheel / drag changes that side's roundness (both if even);
      X on a tick: that side's roundness 0; Lwin+click on a tick: bake the corner.
- [x] Bake (exact): geom::bake done and used for insertion on an arc and for cuts; Lwin+click / Alt+X triggers to do. a rounded corner becomes its two ticks as real points (straight side | arc, arc handles
      4w/(3(1+w)) of the way to the control point), the corner point goes. Triggers: insertion between the
      ticks; the rounded point becoming an end (cut next to it, a copied run ending there); Alt+X on it;
      Lwin+click on a tick. X deletes the point with its arc.
- [x] Insertion keeps every other segment: a click (no drag) splits the curve exactly (de Casteljau: the new
      point and both neighbours get the split handles); insert-and-drag: the new point automatic, the
      neighbours' outer handles kept. Neighbours are pinned (non-automatic) only if their automatic handles
      would differ by more than 0.1 px.
- [x] Closing (F, Ctrl+F the same): the ends keep their open handles (pinned). Opening (cutting a segment,
      deleting points): the new ends keep their handles.
- [x] Lwin: tap (< 250 ms, nothing else) toggles showing handles (points within 70 px of the pointer); held:
      handles show while held; Lwin+click: on a handle tip, break it; on a point, align its handles (aligned
      already: back to automatic); on a tick, bake. Lwin + a keyboard key: replayed to Windows (Win+Shift+S,
      Win+D keep working). RWin untouched. (hooks.rs passes Windows keys today: change.)
- [x] Handle tips (shown) are selectable; dragging one moves it (the other mirrors if aligned; its length too
      if even); a selected handle shows its point and the other handle. Ctrl holds the direction to X/Y.
- [x] R on one selected point: turn its handles (+-180); E: scale them (/3..x3); on a rounded point E scales
      its roundness, R does nothing; on an end, its one handle.
- [x] Display: automatic handles pale purple; non-automatic handles pale orange, and those points get a pale
      orange border. Even ticks pale purple, free ticks pale orange. Ticks hidden when the reach < 8 px.
- [x] Remove the closed conic model: `corners`, `closed_pieces`, `fit_closed`, `insert_on_closed`, `Loop`,
      `closed_run_to_open` (bake replaces it), the corner-moving in `begin_insert`, F's fitting.

## Extra items (user, 2026-12-01)

1. [x] Keys: 1 curvature, 2 roundness (tap: even/free; hold: bar), 3 thickness, 4 colour; their combinations
       move with them (vkC0+1..4 copy curvature/roundness/thickness/colour; wheel jobs during gestures
       1/2/3/4/E/R = curvature/roundness/thickness/hue/size/turn).
2. [x] Even ticks pale purple, free ticks pale orange.
3. [x] Automatic handles pale purple; non-automatic: pale orange handles and a pale orange border on the point.
4. [x] Creation is sticky: Lmouse (on empty), A, S, D, Q, Z pressed and released keep drawing; moving keeps
       moving/scaling; an Lmouse click ends it. Whatever relied on the key being held relies on "an object is
       being created".
5. [x] V held + wheel while creating a square/rectangle: number of points (triangle, pentagon, hexagon...).
6. [x] D during S creation: rectangle; S during D: square; Shift held: the other one while held.
7. [x] F1+q / F1+a / F1+z / F1+s / F1+d: what Lmouse-drag on empty screen creates (free-hand / line (default) /
       arrow / square / rectangle). F2+s / F2+d: flip from-centre vs from-corner for S / D (Space+S, Space+D).
8. [x] LAlt or LWin held + wheel where the wheel changes curvature or roundness: one side only (the handle
       breaks; an even roundness goes free).
9. [x] LAlt held + a quick tap (little movement) of 1/2/3/4/E/R: that setting back to what it was when the
       object was created, for objects with a selected point (ignored where not reversible).
10. [x] CapsLock+P picture: copies no settings; border thickness 0, opacity 0 (the border), points curvature 0
       and roundness 0.
11. [x] Picture modes (Rmouse menu): Clip (default; distorts: moving some points warps the image, all points
       move/scale it), Mirror (no distortion; image stays, moving points reveals mirrored tiles across the
       bounding rectangle; gaps transparent for non-rectangles), Edge (no distortion; repeated edge pixels;
       switching from Mirror keeps the tile nearest the centre, the rest becomes edge pixels).
12. [x] Space+G: an object becomes a picture of the screen under it (without drawdoos); squares/rectangles
       start in Clip mode, others in Mirror mode.
13. [x] G during S/D creation: ends it and makes it a picture at once (square/rectangle defaults).
14. [x] G alone: creates a rectangle with picture defaults; the ending click grabs the image under it;
       1/2/3/4/E/R during it as for S/D.
15. [x] Pictures: border thickness 1 by default; F4 option 4 does not copy thickness into pictures; option 3
       (picture from picture) still does.
16. [x] Ctrl+V: images or image files on the clipboard paste pictures (P no longer does); drawdoo objects
       paste objects; an idex folder merges into the current idex (the copied one untouched).
17. [x] Plain wheel changes curvature where it did, except while creating S/D: roundness, until 1/2/3/4/E/R
       switches it.
18. [x] Pictures: scaling or dragging all points works; several (not all) points: distort (Clip mode, aspect
       ratio unlocked) instead of nothing; one point: distort instead of jumping scale.

## Progress log

- 2026-12-01: branch created; plan written.
- 2026-12-01 commit 1 (WIP): geometry core in `geom.rs` (handles, roundness arcs, ticks, pin/pin_many, split,
  far_handles/keep_beside/loosen, bake, close_keeping, run_keeping, reach_of/fraction_of; old closed model
  removed; 20 geom tests pass). `model.rs`: Point.handles/round, Point::at/take/gpt, cut() keeps curves (bakes
  rounded ends), join keeps the joined ends, dissolve unpins the neighbours it refits. `stored.rs`: `round`
  setting for rectangles/squares/pictures. `editor.rs`: insertion = exact split (bake first on an arc), the
  Insert gesture loosens on drag keeping far handles (`keep_beside`), F = Ctrl+F = close_keeping, copy of runs
  keeps curves, D/S use roundness (Rect gesture `round` + `curv`).
  NOT yet updated: 7 editor tests that assume the old rectangle/close behaviour (they will be rewritten with
  items 1 and 4); describe.rs looks_like still reads curvature for rectangles (should read roundness).
- User (mid-turn): do not convert old drawdoos; discard them.
- commit 2 (WIP): keys 1 curvature / 2 roundness (tap: even-free, held 250 ms or moved: the bar; `Bar.pending`,
  `HOLD_MS`, `next_tick`) / 3 thickness / 4 colour; vkC0+1..4; wheel jobs 1..4/E/R (during a gesture, 2 when the
  wheel already does roundness switches even/free); R/E with one point selected turn/scale its handles (a
  rounded point: E scales its roundness) via `Bar.single`. Sticky creation: `creating()`, `creating_down()`
  (Lmouse ends; S/D switch square/rectangle), `main_up` ignores the creation key; Shift held swaps
  square/rectangle; V held + wheel: 3..12 points (`polygon_in`, kinds Triangle/Pentagon/Hexagon/Polygon).
  Tests: helpers `drag_btn`/`drag_key` end creation with a click (`end_creating`); 22 editor tests still
  encode old flows (manual btn/key sequences for creation, old rectangles, F, keys) -> TEST PASS TO DO.
- commit 3: tests follow sticky creation / keys / roundness (65 -> 70 tests); describe.rs reads roundness.
- commit 4: grips. `Grip` (handle tip / tick), `grip_items` (handles: LWin held or tapped, within 70 px of
  the point or its tips, or the selected handle's point; ticks: rounded corners, reach >= 8 px, point
  selected/near or tick selected), `grip_at`, `press_grip` (tick: select + `Gesture::Tick` drag along the
  side, LWin: `bake_under`; handle: `Gesture::Handle`, aligned or automatic in line -> the other turns with it, automatic corner/pinch -> the other stays, LWin -> alone),
  `align_handles` (LWin+click on a point: aligned, again: automatic), `zero_ticks` (X), Alt+X on a rounded
  point bakes it, `wheel_ticks`. Item 8: `one_side()` (LAlt/ALT/LWin) -> `curv_one_side` (handle len on
  the side towards the pointer) / `round_one_side`; Rect gesture `round: [f64; 2]` (horizontal sides,
  other sides) so LAlt/LWin+wheel during D/S rounds the horizontal sides only. Item 9: `Object.born`
  (set in `commit` for objects new in the op) + `reset_to_born` (LAlt + quick 1/2/3/4/E/R; E by RMS
  radius, R by best-fit turn; 1-3 and R need the same point count). Item 7: `Defaults.lmouse: Make`,
  `s_flip`, `d_flip`; F1/F2 act on key-up alone (`fkey`), with Q/A/Z/S/D -> `f_combo`; `begin_made`.
  hooks.rs: LWin alone/with mouse is Drawdoo's; with a keyboard key -> SendInput(LWin, key) and pass
  the rest (pushes vk 0xE8 `LWIN_SENT` so the editor sees no tap). render.rs: `grips`, `grips_rect`,
  `pinned_ring`; main.rs draws grips in the dynamic layer. 74 editor tests pass.
  TODO next: pictures (items 10-16, 18), cheat sheet / README / STATUS, E scaling roundness reach.
- commit 5: pictures. `Picture.mode: PicMode` (Clip default / Mirror / Edge), `frame` (Mirror/Edge: image
  top left + width/height vectors, stays while points move; a pure translation of all points carries it),
  `tex` (Clip: image px per point; drawn as a triangle fan from the centre -> distortion). fix_pictures:
  `moving` = the gesture's own points (fixes the one-corner resize jumping back and forth), Clip with
  aspect and scale unlocked: moved corners distort (others stay). RButton menu: l/m/d modes
  (`set_pic_mode`: Clip->Mirror/Edge fits the frame by least squares `fit_frame`; Mirror->Edge keeps the
  tile nearest the centre; ->Clip asks the host to bake: Effect::BakePicture -> `bake_picture` renders
  offscreen with skia -> `Editor::baked`). G alone: Rect gesture `grab` with picture settings; G while
  drawing S/D: ends and grabs (S/D look); Space+G: `grab_under` (selected object or nearest; closed
  shapes) -> Effect::Grab -> host `grab_picture` (capture under both layers, non-rectangles masked
  see-through outside the outline) -> `Editor::grabbed` (kind Picture; rect -> Clip, else Mirror). P no
  longer pastes; Ctrl+V -> Effect::Paste -> host `paste` (idex folder -> `import_idex`, image/files ->
  pictures, else `Editor::paste`); Ctrl+C -> Effect::Copied -> `clipboard::clear`. CapsLock+P: border 0
  px, alpha 0, curvature 0, roundness 0. Pictures take thickness only from pictures (stored::for_new).
  hooks: G (0x47) is used. 75 editor tests pass.
  TODO: cheat sheet / README / STATUS docs; E scaling roundness reach; try it live (`run`).
- commit 6-7: cheat sheet / README ("Since 2026-12-01" section) / STATUS (eighth round, decisions); 2 held with
  ticks selected sets those sides (`Bar.ticks`). 36 core + 76 editor tests pass; `drawdoo` builds. Branch pushed
  to origin/drawdoo-point-on-curve.
- State: every item above is implemented and unit-tested in the editor; NOT tried live: the LWin hook
  (SendInput replay), Space+G / G screen grab, bake to Clip (offscreen Skia), distorted Clip drawing (triangle
  fan: creases on strong distortion; subdivide if it shows), Mirror/Edge tiling, the grips layer's redraw area.
  Small leftovers: E (scale bar) does not scale roundness reaches (px) with the shape; a selected handle's point
  mark is not forced visible (its handles are).

## Round 2 (user, 2026-12-02, persist-m): 24 changes

Install for live testing: `pwsh -File install.ps1` (until 2026-12-03 `tools/drawdoo-install.ps1`) (release build, copied to LOCALAPPDATA/Umodo/Drawdoo).

1. [x] Roundness changed -> curvature 0, curvature changed -> roundness 0 (`Point::set_round`, `set_curvature`,
       `step_curvature` in model.rs, used by every setter: wheel, bars, ticks, menus, vkC0 copies). D/S/G start at
       curvature 0 (stored curv_mid ignored); the wheel's roundness on D/S sets the gesture's curvature to 0 and its
       curvature job takes the roundness off.
2. [x] Handles under points: main.rs draws grips first in the editing layer's dynamic part, then the marks of the
       objects whose grips show (`Grips::objs`, kept out of the base; the base key includes that set).
3. [x] Toasts 6..12 s (`TOAST_MIN_MS`, `TOAST_MAX_MS`, `Editor::toast_from`): a key down after 6 s hides it.
4. [x] LWin+Rmouse (anywhere): `sharpen_selected` (curvature 0, hand-set handles aligned). LWin+Lmouse no longer
       aligns-then-automatic on a point.
5. [x] LAlt+Lmouse on a handle's tip: alone (main_down's Alt branch checks `grip_under` first).
6. [x] LWin+Lmouse anywhere (also a click without drag on a tip): `align_selected`.
7. [x] RButton menus: MenuKind::Handle (a align, u automatic, z length 0, k sharp, m smooth), MenuKind::Tick (e even,
       f free, x side off, o off, b two points); the object menu on a point adds h u k m o e r (b) for the selected
       points when the point is one of them (`points_action`, `grip_action`).
8. [x] Length-0 handles shown as 18 px stubs along their side (`STUB_PX`), draggable.
9. [x] `hover_grip` / `hot_grip`: CursorShape::Hidden (a blank cursor), no hint dots, the grip bigger and brighter
       (Grips entries carry a hovered flag); also while dragging it.
10. [x] Tick drag: Shift held -> that side alone, free; Ctrl -> both sides this side's reach, even; checked on every
        move, Shift/Ctrl pressed or let go re-apply; Ctrl+Lmouse / Shift+Lmouse on a tick start the drag.
11. [x] Cause: curvature 0.0033 (fractional wheel steps) on three corners, shown as 0.00 and saved rounded to 0.0:
        smooth points, not rounded. Fixed by 1 and the stop at 0 (`step_curvature`, `snap_curvature`).
12. [x] Selected and active marks fully opaque (render::mark).
13. [x] set_curvature / set_round make handles automatic (curv_one_side and LWin+Rmouse excepted: they set or keep
        hand-set handles on purpose).
14. [x] Handles show only while shown (or the one being dragged); hiding them clears the selected handle
        (`handles_toggled`).
15. [x] Pale purple ring round points with automatic handles, pale orange for hand-set (render::handles_ring).
16. [x] `one_side()` -> Some(0) LAlt (incoming), Some(1) LWin (outgoing); D/S: LAlt horizontal, LWin vertical.
        `keep_beside_inserted` keeps the point's own handles once its far handles are known; the Insert wheel
        records them first, so one-sided handles survive moving on.
17. [x] Tab+Y `invert_selection`.
18. [x] Bar `t0`, `sticky`: let go within HOLD_MS with the bar not moved -> sticky; `popup_key`: click / Enter
        confirm, 2 again even/free, E again axis, 1/3/R again confirm.
19. [x] Bar `axis` (X: left/right movement drives it, Y), `scale_axis`, `axis_scaled`; title "Scale X/Y".
20. [x] Bar `ctrl`: E with Ctrl held (held or sticky): X or Y by the pointer's movement since Ctrl went down.
21. [x] Space+M: MenuKind::Mirror, `mirror_dup`, `mirror` (duplicates via `selected_parts` + `add_copies`).
22. [x] Ctrl+Shift+V: `paste_at(true)`.
23. [x] `Object::comments`; Space+C (RenameTarget::Comment, Shift+Enter new line, the field grows); Tab+C
        (`Editor::comments`, on by default); render::comment_boxes / comment_labels (3 then "...").
24. [x] render::name_rect / comment_boxes clamped to `Editor::screen_of(o)` (the screen nearest the object's points;
        `Editor::screens` set by the host).

- 2026-12-02: round 2 handed off (persist): C:/Users/Anon/claude-persist/handoffs/2026-12-02_000211_5954138a.md
- 2026-12-02: round 2 done in a continuation (commit f4d55fc), installed with tools/drawdoo-install.ps1; not tried live yet.

## Tips bar (user, 2026-12-02)

- [x] A bar along the bottom of the screen under the pointer, over the taskbar (its own topmost window), 2 lines of
      22 px; hints of the keys that matter now in darker rounded sections; mouse buttons and the wheel as a small
      mouse; Q / H / D circles; Caps; ranked; "More on cheat sheet" (a click opens it) when they do not all fit;
      the cheat sheet and menus keep above it; F3's menu turns it on / off; texts at most 60 characters (tested).
- [x] 2 or 3 lines: `tipsreport` (replay) lays out 40 contexts with expected weights: "More" shows in exactly the
      same contexts with 2 and 3 lines (51 % of the expected time, all idle ones: 39 to 73 tips); every other
      context has at most 13 tips, which fit in 2 lines. So 2 (44 px).
- [x] The cheat sheet checked against the tips and the code; the missing keys added.


## "No handle visible" (user, 2026-12-02)

- [x] square-2's selected point (id 5) showed no handles: it kept a roundness from when it was a rounded corner,
      but a dissolve beside it gave it curvature 0.8 and an insert beside it pinned its handles: a smooth point,
      which the roundness cannot round (no arc, no ticks), and handles were hidden for any point with a roundness.
      Now handles hide only where the corner is actually rounded (`geom::arcs`), and every operation drops a
      roundness that rounds nothing from the objects it changed (`geom::roundable`, in `commit`). Test with the
      object from the file (`tests/no_handle_square.json`).
