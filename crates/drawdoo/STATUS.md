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

## Next

- One window pair per screen; focus fallback for administrator windows.
- Curator and Ideator hosting `drawdoo-core`.
