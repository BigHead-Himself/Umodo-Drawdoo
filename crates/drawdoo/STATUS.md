# Drawdoo: status

Built 2026-11-29 (persist-m session). The user's request: "I've added decisions to
`C:\WORKSPACE\N-ALL\UMOD\Drawdoo - evaluation.md` in parenthesis. Proceed with making Drawdoo now and wire it up to
recodoos from Mindoo." README.md here has every key, the files and how Mindoo uses them.

Second round, the same evening: "I've made edits to `C:\WORKSPACE\N-ALL\UMOD\Drawdoo.md`. They are generally marked
with strike-through formatting or a parenthesized "(Edits)". Implement them.", plus, while working: make recodoo record
which object has the active point ("this shape"), the cheat sheet grows up and down from the centre, and sits at 1/4
or 3/4 of the screen, the less busy side.

Branch `drawdoo` of `C:\WORKSPACE\UMOD` (from `prototype-flexible-ui`). Not mine, left alone: the modified `STATUS.md`
at the root (a table reformat), `.obsidian/`, `Untitled.md`, `tools/bench-*`.

## Done and tested

- `drawdoo-core`: 45 tests (geometry, cutting, joining, dissolving, history, every gesture as input events, the
  second round's edits each).
- `drawdoo`: replay tests with screenshots of both layers (first round: lines, extend + wheel, arrow, rectangle ->
  ellipse, square, free-hand, thickness popup, colour panel, align menu, hover dots, undo/redo, UI Automation targets;
  second round: points near the pointer, names, cheat sheet, "Various" pushed past the bar, dissolve, Shift+X,
  Space drag, batch dissolve and Esc, the cursor at 100 % and 150 %).
- Live hook tests in `--test` mode (marked input only): first round A, X, Ctrl+Z, Esc. Second round: a point pressed
  8 px off its centre and dragged: the pointer is put on its centre and follows it; the thickness bar takes the
  swallowed moves as distances (3 runs alike); the four-triangle cursor shows over the point (Drawdoo's own
  GetCursorInfo); the late-move race (a move let through just before the hooks began swallowing) seen once and fixed
  by putting the pointer back.
- The user's own use between the rounds (`drawdoo-00001-test`, 578 operations) went through the real keyboard and
  mouse.
- AutoHotkey (backups in `Other AHK\![Discard Line]\`): first round as before; second round Master only
  (`Master AHK V1 [2026-11-29] [17-11-43-864].ahk`): `#If DD_On()` + `CapsLock::DD_Send(11)` (the cheat sheet), placed
  before the Keyboard Override's CapsLock variants so it wins only while Drawdoo is on.
- Mindoo (backups `speech2text-claude\.old\2026-11-29 before drawdoo\` and `...before drawdoo selection\`):
  `recodoo\drawdoo.py` (the last selection before the session too), process.py ("✏️ active:" lines, a list in
  drawdoos.md, the new actions), prompts\recodoo-ai1.md ("this shape"), README.

## Not tested

- A real recodoo session with drawings (the processing was tested on synthetic sessions and replay events).
- Several screens, mixed scaling, a program run as administrator in front.
- The cheat sheet's CapsLock through AutoHotkey with a real key (command 11 itself was tested in the replay).

## Decisions taken without asking (the user should know)

First round:
- Curve insert zone 28 px (the decision said 24-32); selection zone min(16, 40 % of the distance to the neighbour), at
  least 3 px (18 at an open object's ends since the second round).
- Space+A always starts a new object (selection zones ignored too, not only insert zones).
- Handle emulation: wheel up = to the left of the drawing direction, 4 % of the segment per notch.
- Rotation: bar up = counterclockwise. "Align ... on X axis" = the points get the same X (as in Blender).
- New rectangles, squares, ellipses, circles: all 4 corners selected (a drag inside moves them); lines, arrows,
  free-hand lines: only the last point.
- Arrow preset base 4 px; Space+Z on a 2-point line adds a middle point.
- Point deletion splits open objects and leaves lone points; Space+X drops points left without a segment; batch S
  keeps middle points, drops extremities; closed objects' corners left alone are dropped.
- Closed -> open: arcs become on-curve points about 15 degrees apart (within a pixel); open -> closed (F) keeps the
  points as corners (a smooth open curve gets a little tighter when closed).
- Files: a new file gets its number at its first operation; empty files are deleted when leaving them, or moved to
  `.deleted\` if they have a history (Mindoo may still need it).
- CapsLock & f peek: AutoHotkey's KeyWait sees physical keys only, so with sent keys the peek ends at once; with a
  real keyboard it lasts while f is held.

Second round:
- Extending from an end sets that end's curvature to 0.3 only if it was 0 and the object had 2 points or more (a lone
  point's end stays an end); a curvature set by hand stays.
- Space drag starts after 8 px (not 3): Space is mostly a leading key, so Space+A/X/Z/S/D/N must be pressed before
  moving the mouse that far. The object is the one whose curve is nearest where Space went down, with no distance
  limit.
- Alt+X, Alt+MButton, Alt+Delete and batch Alt dissolve with either Alt; they pick points like X (the selection, or
  the unselected point under the pointer). The two neighbours of each dissolved run get their curvature chosen again
  (0 to 1 in tenths) to keep the curve close to what it was. A closed object left with 2 points becomes an open line.
- Shift+X: only the X key (not Delete or MButton); one operation per hold ("simplified"); a closed object keeps at
  least 3 corners.
- "Various" popups: every value moves by the same amount; the pointer shows their unclamped mean, held at the bar's
  end; coming back, the values move at once, the pointer once that mean is back on the bar.
- The cheat sheet: CapsLock alone while Drawdoo is on (AutoHotkey sends command 11; while it is off CapsLock alone still
  toggles the Keyboard Override). "Least busy" = fewer points and stroke extent in that half of the screen, decided
  when it opens. Not part of the recording (editing layer).
- Names (Space+N): toggled for all objects with a selected point together (shown if any was hidden); above the highest
  point (centred between equally high ones), clear of the stroke; box value 40 below the text's when its value is 50
  or more, else 40 above; text opaque.
- The point drag and the popups now swallow the mouse's moves (no more ClipCursor); if Drawdoo hung meanwhile the
  hooks let go after 3 s, as for keys.
- Free-hand: fit tolerance 2 px (was 1.25) and the stroke smoothed over about 4 px between corners first: a shaky
  circle came out with half the points (test).
- `selection` events: written when the selection changes while on, checked every 150 ms.

## Third round (2026-11-29 night): the user's 10 points

Request (persist-m): 1 Space+N a toggle: while on, selected objects show their names, hidden when not selected;
2 in a curve's insert zone (green dot) all its points show (6 px at least) and no other object's; Tab+LButton selects
every point of the nearest object only; 3 a little lag; 4 fewer free-hand points; 5 three points at least on a free
line; 6 the cheat sheet's mouse variants on the line after the keyboard ones ("Same as above."); 7 Shift+X keeps free
lines smooth; 8 CapsLock+G flashed the previous file; 9 Space pressed while drawing a new object moves it (the wheel
still works), letting go resumes; 10 F4 artistic mode: glitchy flat-colour pixels instead of strokes, for BigHead
software demos (xplaindoo, later).

Done and tested:
- Core (53 tests): names toggle (`Editor::names`, `name_shown`; the per-object `show_name` field is gone), hover
  curve marks, Tab+LButton / Tab+A (`select_nearest_object`, nearest object found with a box check first), free-hand
  fit 4 px and smoothing 6 px (a shaky circle: 26 -> 9 points, within 2.4 px of the intended circle; a spiral 47 ->
  20), 3 points at least, free lines refit with curvature 0.5 to 1 (corners left alone), Space moves a new object
  (`space_move`, `translate_new`), F4 (`set_artistic`), `glitch.rs` (deterministic pixels, 2 tests), `draw_version`
  for the drawing layer, `on_move` marks dirty only near unselected points.
- Host: drawing layer keyed by `draw_version`; names drawn for `name_shown`; artistic pixels cached per object rev;
  drawn at most every 7 ms; cheat layout cached; `debug!` macro formats nothing unless DRAWDOO_DEBUG; layers drawn
  before shown (activate and render); commands 12/13/14, state bits 16/32, prefs.json, events `names`/`artistic`.
- Replay shots: names, artistic pixels (zoomed), hover curve, Tab+LButton, Space-moved square with the wheel.
- Mindoo: timeline lines for `names` and `artistic` events.

Decisions taken without asking:
- Names stay in the drawing layer (recordings show them), as before.
- Tab+A does what Tab+LButton does (the plan's A = LButton). The active point is the one nearest the pointer.
- Space only moves a new object when pressed after the main key (Space held from before is Space+A/S/D's own).
- Artistic pixels: grid cells about as wide as the stroke (4 to 14 px), global screen grid (an object moving crawls
  across it, as pixel art does); 12 % offset colour, 5 % stretched (mostly sideways), 4 % turned, 7 % double-size
  blocks, 10 % with 1-3 sprinkles, 45 % of edge cells see-through, 4 % cyan/magenta ghosts, a shadow under each
  (value 30 under light colours, 70 under dark). Static: nothing animates (cheap; no constant redrawing). The
  free-hand preview while drawing is pixelated too. Names, points and menus unchanged.
- The lag: not measured on your machine; the likely causes (the editing layer redrawn on every mouse move since the
  second round, the drawing layer redrawn on every selection change, the cheat sheet laid out on every frame) are
  all gone.

## Fourth round (2026-11-29 late, finished in a continuation chat): the user's 13 points

Request (the prompt ended "persit-m", a typo, so the persist hook did not fire; the chat hit the usage limit mid-build
and a continuation chat finished it, with two corrections: 1 = "Arrow extensions and new points always should have
maximum curvature", a directive; 2 = "If this is viable", not "variable"): 1 new points at maximum curvature; 2
curvature -1 to 1, negative a funnel; 3 arrow heads with a curved base and slightly rounded corners; 4 the glitch
arrow head easier to tell apart; 5 under glitch pixels, room round the points (the user's view, not recordings); 6
unselected points readable on any background, still see-through; 7 glitch moves to F5, scribbles (pencil sketch) on
F6; 8 recodoo videos never show the artistic looks; 9 F4 cycles the colour of new objects; 10 1/2/3/E/R while drawing
give the wheel that key's job; 11 the same held while LButton is down, for the selected points; 12 popups near the
screen's top keep their title on screen; 13 bug: far corners of a shape could not be clicked.

Done and tested:
- Core (64 tests: 23 unit, 41 gestures): pinches (`geom::pinch_axis`, `PINCH` 0.5, open handles along the axis, closed
  spike corners with cubic edges, `closed_run_to_open` keeps a spike's curvature, refit tries -1..1 on objects that
  have pinches), the head (`Head::base`, `HEAD_NOTCH` 0.22, `outline()` with rounded corners, the shaft cut at 0.55 of
  the head), `geom::in_polygon`, `glitch` heads (fine cells, a dark pixel ring, cyan/magenta split, calm shaft near
  it), `scribble.rs` (new), `editor`: `Art` (F5/F6), `NewColor` (F4, `varied`, `hue_shifted`), `color_locked` kept,
  `WheelMode` (tap = switch, held + wheel = only while held; `transform_gesture`, `put_pointer`), the curvature bar
  -1..1 (`bar_norm`), the rectangle's wheel to -1, `Gesture::Rect` k/angle, notes "(wheel: thickness, turn)", the
  popup's 52 px of room, `hit()` boxes with the points' box (13), describe ("a pinched square ... (a star ...)").
- Host: the head drawn from its outline (edge: the outline stroked 2 px, round joins); scribbles with a paper grain
  (`paper()`, 256 px A-noise, `shaders::blend(DstIn, colour, grain)` in desktop coordinates, firm strokes shadowed);
  holes (`render::holes`, back to the veil's alpha 1 so clicks still come; the selected points' in the base, the near
  ones' and the gesture's on top); commands 12-16 and 20/21 (+22 inside), bits 16/64/128, state.json art/recording/
  new_color, prefs.json art/new_color/color_locked (old "artistic": true reads as glitch), events `recording`,
  `new-colour`, `artistic` with `look`.
- Replay shots (scratchpad r1, r2): arrows on four backgrounds, the pinched square and V and wave, the popup at the
  top, unselected points on white and on the old grey, glitch with holes, glitch heads zoomed (before/after), the
  scribbles (arrows, circle, star), plain strokes while "recording" with scribbles on, the look back after.
- Live, against the installed Drawdoo: Mindoo's `drawdoo.wait_plain()` got bit 128 in 31 ms, `recording_ended()`
  cleared it, a lone heartbeat lapsed after 2.5 s; events.jsonl got the four `recording` lines.
- Mindoo (backup `speech2text-claude\.old\2026-11-29 before drawdoo round 4\`): `drawdoo.py` (`state(recording)`,
  `recording_ended`, `wait_plain`, bit names), `capture.py` (asks with recording=True; waits for plain before the
  recorder starts; ends after it stopped), `process.py` (the looks' timeline lines), README.

Not tested:
- Any of it with the user's own keyboard and mouse; a real recodoo session with an artistic look on.

Decisions taken without asking (the user should know):
- 1: every new point gets curvature 1: a new point or line's points, inserted points, an extended line's new end and
  the end it grew from (always now, even one set by hand), the arrow's three points. The settings file's
  extend_curvature is 1 (its line in the installed config.yaml, a comment, now says 1 too).
- 2: negative = a PINCH: the curve comes to a cusp at the point with its sides bowed in (a funnel), both handles along
  the axis toward the neighbours, half each neighbour's depth along it at -1; on a straight run nothing happens. A
  closed shape's corner becomes a spike too (a square at -1 is a four-pointed star with concave sides), not a scoop
  carved into the corner. Popup bar 1 runs -1 (bottom) to 1 (top), 0 in the middle; the rectangle's wheel goes to -1
  (the object stays a rectangle/square by name). Dissolve and Shift+X try negative values only on objects that
  already have one.
- 3: the base curves in by 22 % of the head's length (a "stealth" head), the tip rounded over 7 % of it, the barbs 6 %.
- 4: head pixels about a twelfth of the head's length (2.5 to half the shaft's), solid, a ring of the edge colour
  (value 30 under light colours, 70 under dark) round them as pixel-art sprites have, cyan and magenta copies split
  off to the sides (the glitch), an offset colour now and then; no streaks, blocks, sprinkles or see-through pixels in
  the shaft near the head. The row-slip glitch was tried and dropped: it broke the outline.
- 5: only under glitch pixels (scribbles are thin enough), only while Drawdoo is on and no recodoo records; the
  points' own size and 3 px more. In a recording the art is never there to be cut (8).
- 6: a see-through disc (30 %) ringed dark (62 %) outside and light (82 %) inside: a layered window can't read the
  screen under it to invert colours as the cursor does, so both rings are always there.
- 7: F5 glitch on/off, F6 scribbles on/off (one look at a time; the other key switches straight over). Scribbles:
  faint tries (2.5 + 0.9 x thickness per 100 px, up to 16; 22-92 px long; alpha 0.14-0.34, more with thickness),
  1-4 confident passes (one per 7-8 px of thickness), 340 px stretches with the pencil lifted between (closed shapes
  520), every stroke tapered at both ends; a paper grain of alpha 0.45-1 tied to the screen; firm strokes get a faint
  shadow of the edge colour so white shows on white. Points become a few small pencil loops.
- 8: plain strokes for everyone while a recodoo records (the user sees what the video shows); the toggles stay on and
  the look comes back after. Xplaindoo (later) must not send command 20.
- 9: "the previous object" is the last one made (the highest `created`, then id), of any kind; "varied by 20 %" is a
  step, not random: the hue +72 degrees each time (five steps round the wheel); with the padlock open, saturation and
  value +20 (or -20 where +20 passes 100); with it locked, saturation and value 80 and alpha 100, as the colour panel's
  locked hue does, so even white varies. The padlock is now remembered (it used to lock again at each panel).
- 10/11: one rule for both: tapping 1/2/3/E/R switches the wheel's job (the same key again: back; another key: its
  job); holding it while the wheel turns makes it last only while held. While drawing a new line, arrow, rectangle or
  square it changes the whole new object; with points pressed or dragged (Press/Move gestures, LButton or A), the
  selected points (3: their objects' hue). Steps per notch: curvature 0.1, thickness x1.1, hue 10 degrees, size
  x1.06, turn 5 degrees (up counterclockwise, like the R bar). Not during free-hand drawing (Q: the object only exists
  when let go), extending or inserting. "1 changes the hue" in point 11 was read as 3 (1 is curvature).
- 12: the bar keeps 52 px (times the scale) above it for its title and value; the pointer moves down with it.
- 13: the user's "unselectable-points" ellipse (drawdoo-00004) had corners up to 224 px outside its curve; `hit()`
  skipped objects by the curve's box only. Fixed (the box now includes the points); a test clicks both far corners.

## Next

- One window pair per screen; focus fallback for administrator windows.
- Curator and Ideator hosting `drawdoo-core`.

## Fifth round (2026-11-30, persist-m): the user's 12 points + clearer cheat sheet (IN PROGRESS)

Request: 1 an extension takes the curvature of the point before the end it grows from (insertion: unchanged, the
user withdrew "average of the neighbours"); 2 1/2/3/4/E/R while extending or inserting, the selection stays after an
extension; 3 Ctrl+LButton / Shift+LButton in an insert zone: new point at curvature 0 / 1; 4 F1 recent files menu
(100, scrolls); 5 F2 = N; 6 key 4: free / even corners (even = both sides by the shorter one; D and S default even);
7 F4 defaults panel (active object as default for its kind / everywhere, vary slider, reset); 8 colour panel: line
column (60 %) + inside (fill) column for closed shapes, alpha 0 by default, fills under every look; 9 eyedropper
with a loupe; 10 glitch arrow heads twice as wide; 11 scribbles: smooth faint tries twice as long, confident lines
twice as thick and more opaque, bundles close to a point where the stroke thins; 12 Alt+A / Alt+LButton on a point:
only it. Mid-task: the cheat sheet's entries rewritten to be unambiguous (e.g. Alt+Q).

Code state: all of it written (core + host build). Next: tests (old F4 test, new ones), replay shots, install,
README, commit.
