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

## Fifth round (2026-11-30, persist-m): the user's 12 points + an unambiguous cheat sheet

Request: 1 an extension takes the curvature of the point before the end it grows from (the user then withdrew
"an inserted point gets the average of its neighbours": insertion stays at curvature 1); 2 1/2/3/4/E/R while
extending or inserting, and the selection stays after an extension; 3 Ctrl+LButton / Shift+LButton in an insert
zone: the new point at curvature 0 / 1; 4 F1 a recent files menu (100, scrolls); 5 F2 = N; 6 key 4: free / even
corners (D and S start even); 7 F4 a defaults panel (the active object as its kind's default / every kind's, a
"vary" slider, reset); 8 the colour panel: a Line column 60 % as wide, an Inside column for closed shapes (alpha 0
at first), the inside drawn under the line in every look; 9 an eyedropper with a loupe; 10 glitch arrow heads with a
base twice as long; 11 scribbles: smooth faint tries twice as long, confident lines twice as thick and more opaque,
bundles closing to a point at thickness 1; 12 Alt+A / Alt+LButton on a point: only it. Mid-task: "Better describe
ambiguous entries on the cheat sheet" (Alt+Q: "Only the active object's selected points remain selected").

Done and tested:
- Core: 74 tests (25 unit, 49 gestures). New: even corners (a stadium, circular corners, even open handles), the
  wider glitch head, scribble bundles closing at 1 px and smooth tries, F4 (Q, W, the slider, R twice), extension
  curvature and kept selection, Ctrl / Shift in insert zones, 2 + wheel and 4 while extending, R while inserting,
  key 4 (D even, 4 while drawing gives the ellipse, 4 alone is one "corners" operation, arrows), Alt+click, F2, F1
  (list, wheel, Down + Enter), the colour panel's inside (hue with the padlock, eyedropper from a loupe, alpha 0 =
  none). Old tests changed where the behaviour changed on purpose: Alt+A pressed away from points, the D test
  presses 4 for its ellipse, two tests deselect after an extension.
- Replay shots (scratchpad dd5 shots1/shots3): stadium / ellipse / even and free rounded corners, the two-column
  panel, the loupe, the F4 panel, the recent menu, the cheat sheet (no key overflows), glitch head, scribbles with a
  fill under them, arrow tails and free-hand ends closing to points.
- The eyedropper's screen copy read Drawdoo's own drawn fill back (H 200.6 S 79.9 V 80 for a fill of 200.8/80/80),
  with and without CAPTUREBLT: without is the default.

Not tested: any of it with the user's own keyboard and mouse; the eyedropper on a second screen or mixed scaling.

Decisions taken without asking (the user should know):
- 1: "the point before the one being extended" = the extremity's inner neighbour. Its curvature goes to the new
  point AND to the end it grew from (that end becomes a middle point, where curvature shows); a lone point gives its
  own. Ctrl / Shift override both (0 / 1). Insertion stays at curvature 1 (there is no refit on insertion today:
  the inserted point does not keep the curve exactly as it was; ask if that is wanted). `extend_curvature` left the
  settings (config.yaml ignores it now).
- 2: the selection before an extension stays and the new point joins it (active), so the wheel's jobs and 4 act on
  all selected points. E / R while extending or inserting turn / size the selected points about their centre and put
  the pointer on the new point's new place (with only the new point selected they do nothing). Insertion still
  selects only the new point (only the extension was asked).
- 6: even = both sides of a point reach by the shorter side (closed corners: `corner_reach` with the shorter half on
  both; open points: handles as long as a third of the shorter chord; pinches the same). Stored per point as
  `even_corners` (omitted when false, so old files read as free). A rectangle with even corners at curvature 1 is
  named a rectangle ("a stadium" in looks_like); a square is a circle either way. 4 with mixed points: all even.
- 7: kinds: points and lines, arrows (a line made an arrow too), rectangles and ellipses, squares and circles,
  free-hand lines. Q uses the head's thickness for arrows and the thickest for free-hand lines, averages otherwise;
  W uses averages for everything (as the request said). Curvature: the average; corners: most points'. The arrow's
  middle point and the wheel's bend points stay at curvature 1 (they are handles). Vary: deterministic (a
  low-discrepancy sequence by object number), hue up to 180° x the share either way, saturation and value up to
  100 x it, bounced at 0 / 100 so white gets tinted; the inside varies the same way. Reset needs two clicks (or R
  twice). The previous F4 cycle (default / previous / varied 20 %) is gone; its `new-colour` events too (`defaults`
  events instead; Mindoo never read them). DEFAULT in the colour panel = the kind's default now.
- 8: the inside is stored in the object's `fill` (HSVA; null when alpha 0). With the padlock locked a new inside
  hue sets S, V to 80 and makes a see-through inside opaque; the inside's alpha is never locked. Its column only
  shows when a selected object is a closed shape, and only closed shapes take it. The inside is a flat fill of the
  curve's outline under the line in every look (no pixel or pencil texture of its own).
- 9: the panel hides while the eyedropper is out (its pixels would cover what you aim at); the loupe shows 15 x 15
  pixels about 8.8 times as large; arrow keys move the pointer by one pixel; a click takes H, S, V (alpha kept, an
  inside's 0 becomes 100); Esc or RButton puts it away.
- 10: "base" = the back edge from barb to barb: twice as long = the head twice as wide (glitch look only).
- 11: the faint tries have one gentle bow instead of waves; the bundle's spread and the strokes' width follow the
  curve's own width at each place (closing to 8 % at 1 px).
- F1's list is by the files' modified time; "N min / h / days ago" (no clock time: no time-zone code needed).

## Sixth round (2026-11-30, persist-m): the user's 11 points

Request: 1 Space+N renames the file, Tab+N toggles names; 2 glitch: thin lines 3 to 5 px (were 6 to 10), twice the
glitter, twice as far; 3 Ctrl+LButton elsewhere: a line held to the X/Y axis while Ctrl is held; 4 a new line the
wheel never bent: curvature 0 at both ends; 5 after a Ctrl/Shift insertion, Ctrl let go and pressed again holds
the axis; 6 the wheel sets an inserted point's curvature (until 2/3/4/E/R); 7 insertion keeps the shape (closed:
a corner near the click; open: on the green dot), the pointer put on the point; 8 F closes with the points moved to
keep the curve, Ctrl+F the old way; 9 bind only the keys Drawdoo uses (LWin was inert); 10 Shift+X: nothing on a
tap, held + wheel down dissolves, up restores (up to the original); 11 dragging an end, the wheel bends its segment.

Done and tested (core 83 tests: 28 unit, 55 gestures):
- `geom::fit_inserted` (coordinate search on the mean squared distance both ways, the new point's and its
  neighbours' curvature, a closed corner's place within its limit) and `geom::fit_closed` (each corner moved until
  its arc's middle passes the open curve's point; None if it does not settle, then the points stay). Tests: an
  S-curve insertion gets closer, a rounded rectangle's too; a half circle closed passes all its points within 0.5 px.
- Editor tests for every point but 2 and 9 (glitch has its own unit test; 9 is the host's hooks). Old tests changed
  on purpose: straight lines' sharp ends (the extension test, F4, the curvature bar), Tab+N, Shift+X with the wheel,
  the insertion test (the pointer is put on the green dot, so the point lands under the pointer), the held-2 test
  (letting 2 go makes the wheel bend the dragged end).
- Glitch: a 2 px horizontal line is one row of 3 px pixels; glitter test.

Not tested: the hooks' key filter with real keys (Windows keys passing, typing names, colour fields); any of it with
the user's own keyboard and mouse.

Decisions taken without asking:
- 3/5: Ctrl+LButton away from points and dot zones starts a new line (or point) whose Ctrl holds the axis at once;
  any Ctrl that was part of a press stops counting as part of it once let go, so pressing it again holds the axis.
- 4: only new lines drawn by dragging (A, LButton, Space+A); not arrows. A line whose curvature was changed with
  1 + wheel keeps it.
- 6: the wheel's step is 0.1 a notch; the note says "wheel: curvature". 4 still switches corners (not a wheel job).
- 7: exact is impossible in this model (a corner's rounding and an open point's handles depend on the lengths of
  its edges, which the new point shortens), so it is a fit: the new point's curvature (unless Ctrl/Shift fix it)
  and both neighbours' curvature; a closed shape's new corner may move up to a quarter of the edge or 60 px. Tests:
  a strongly bent 400 px line keeps within 3.1 px; a rounded rectangle's edge improves ~60 %. Free-hand lines keep
  their sharp corners and 0.5 or more elsewhere. Insertion now always puts the pointer on the new point.
- 7, refined the same evening (the user: a point inserted on a perfect circle tucked the curve in, a "D"): a
  closed shape now has a second way, `geom::insert_on_closed`: every corner's arc middle (a place on the curve) plus
  the clicked place; fully rounded corners' places may slide along the curve (starts: spread evenly by length, as
  they were, evenly by corner, and for a D/S ellipse evenly by its own angle), searched against the old curve (mean
  squared distance both ways plus a third of the worst), and every corner put where its arc's middle passes its
  place (`fit_closed`). Whichever way changes the curve less (`curve_gap`) wins, so irregular shapes keep the local
  fit. This moves the shape's other corners too (a circle's 4 become a regular pentagon): the only way, in this model,
  to keep a circle a circle. Measured: a circle within 0.13 px (was 12 px off), a 2:1 ellipse within 3 px, 3:1 within
  6 px (was 9-11); 6-17 ms a click. An ellipse cannot be exact with 5 corners: a corner's arc weight follows its
  angle, which stretching changes. Test: two insertions on an S circle stay within 2 px of it.
- 8: points moved so each corner's arc middle passes where the open curve went through that point (curvature kept);
  the closing edge is whatever results. Ctrl+F also joins two selected ends, like F.
- 9: the keys taken: Backspace, Tab, Enter, Shift, Ctrl, Alt, Esc, Space, End, Home, the arrows, Insert, Delete,
  1-4, A C D E F N Q R S V W X Y Z, F1-F6, vkC0; everything else passes, and everything while a Windows key is held;
  all keys while a text field is open. Alt and Ctrl are still taken (Alt+Tab does not work while drawing, as before).
- 10: one point per whole notch (fractions add up); "back" restores the object as it was before that notch and
  reselects the point if it was selected; pressing and letting go without the wheel leaves no operation.
- 11: read as dragging an existing open object's end point (extending already bent its segment). The middle point is
  half way between the end and its neighbour, as for a new line; wheel back to 0 removes it. The note says "its end
  segment bent".

## Seventh round (2026-12-01, persist-m): the user's 17 points

The request, in short: 1 wheel while dragging several points = their curvature; 2 F4: Q -> 1, W -> 2; 3 F4 key 3:
"New <kind> copies settings of previous <kind>" (per kind, default on; tooltip on 1/2 when on); 4 F4 key 4: "New
objects of any kind copy settings of previous of any kind" (default on; compatible settings only); 5 Ctrl during
S/D/Space+S/Space+D holds the scaling to the X or Y axis; 6 "last" = last altered or created; a kind = what an object
was created as; stored settings per kind (rect/square/picture: thickness and curvature of all points, colour, corner;
line/free: thickness of ends and of middle points, colour; arrow: start/head/middle thickness and curvature, colour;
point: nothing; "all points" = "middle points" for compatibility; a reference without a setting leaves it); the vary
slider varies from "its kind's last colour"; 7 parenting: T (to the active point's object, centre to centre; children
follow moves and turns; dotted line, grey-green when the parent has the active point), Alt+T cuts, Tab+T shows/hides
the lines; 8 recodoos log the active window's position and size (not Drawdoo's windows); 9 RButton: no free-hand, a
context menu on a quick click (later: pan); 10 idex = a folder of files (drawdoos, pictures); F3 menu: Open, Save
As..., Import (idex / drawdoos / pictures); CapsLock & g: a new idex with a new drawdoo; 11 F1 recent idexes; n/F2
rename the object; Space+N/Insert: menu to rename the drawdoo or the idex; 12 drawdoo files never locked; 13 naming:
Drawdoo the app/service, drawdoo a file; 14 (later, not now: Ideator/Curator; Mindoo must keep working without
Drawdoo); 15 pictures: P pastes images (clipboard bitmap or files) as rectangles filled with the picture (pixel size,
clamped; even corners, small curvature; aspect and rotation locked; copied into the idex); border HSVA, fill opacity,
HSV like Blender's node; RButton on a picture: aspect/scale/position/rotation padlocks, parent new objects here,
fit to screen, selectable (off: muted, clicks pass, points hidden until in their zone; on again: all padlocks lock);
CapsLock+P: a screenshot (without the drawdoo) as a picture covering the screen, bottom layer, not selectable, new
objects parented to it (Drawdoo off: a new idex first); 16 align: centre of the selected objects to the active point
/ to the active object's centre; 17 objects may not leave the screen by more than half (unless already out).

Plan (phases, each one committed when it builds and its tests pass):
A. core small items: 1, 2, 5, 3/4/6 (stored settings), 9 (menu), 11 keys, 13 wording, 16, 17.
B. 7 parenting (model field `parent`, follow in gestures, lines on the editing layer, describe).
C. 10/11/12 idex store (folders, migration of the old root files, recent idexes, F3 menu with Windows dialogs,
   import, rename menu), 8 + Mindoo's session lookup in idex folders (backup first).
D. 15 pictures (object kind, paste P, drawing, constraints, context menu, HSV), CapsLock+P (+ AutoHotkey).
Then README, cheat sheet, install, push, memory.

Mid-task: "Download and install whatever you need" (Windows features added to the crates); "store the original path
that pasted files (now limited to pictures) came from, and make it available to recodoos; if images in the clipboard
have a path, store that too" (`picture.source`, in looks_like too).

Done and tested (core 95 tests: 30 unit, 65 gestures; commits 2403eb4, d116a85 and the last):
- A/B (see above) and C/D: `store.rs` rewritten for idexes (migration, recent idexes, open, new, rename, save as, import,
  pictures copied, snapshot written in place when a reader holds it); `dialogs.rs` (IFileOpenDialog / IFileSaveDialog
  on their own thread, an owner window brought to the front first; Drawdoo off while open); `clipboard.rs` (CF_HDROP,
  PNG, DIBV5/DIB, FileNameW / HTML Format / UniformResourceLocatorW sources); pictures drawn (image mapped on the
  corners, clipped to the rounded outline, Blender-like HSV colour matrix, opacity) in every look; CapsLock+P = command
  23 (the drawing window left out of the shot with WDA_EXCLUDEFROMCAPTURE for the capture only).
- Replay on a copy of the real drawdoos folder: the 12 drawdoos moved into idexes of their own, F1 listed them, a
  picture from a file (its source path kept), CapsLock+P while off: a new idex with the screen under everything, a
  line drawn on it became its child with exact picture pixels, T parenting with the dotted lines, the picture menu,
  the context menu, the F3 menu, the F4 panel. Installed: the real folder migrated the same way.
- Mindoo (backup `.old6-12-01 before drawdoo round 7\`): drawdoo.py looks in idex folders (tested on the replay's
  copy); capture.py logs the active window's rect on every change ("moved" lines) and skips Drawdoo's windows.
- AutoHotkey (backups `Other AHK\![Discard Line]\* [2026-12-01] [01-46-40-407].ahk`): Master `CapsLock & p::DD_Key(23,
  "p")`; Blender First's CapsLock & p commented out ("Commented for implementing Drawdoo."); loads (/iLib), reloaded.

Not tested: the Windows dialogs and the clipboard with real input (no dialog was opened in the tests: they wait for a
person); pictures with the user's own mouse (padlocks, resize from a corner); the key filter with real keys.

Decisions taken without asking:
- 3: per kind (the active object's kind; with no active object, 3 switches every kind); 4 global; both on by
  default; 4 applied after 3 (the newer object wins). "Last" = the largest `modified` (then the number).
- 6: lines store no curvature (as listed): a new line's points start at 1 and an unbent line's ends go to 0 (round 6).
  Rectangles and squares also store their inside (as "colour"); pictures do not (their image is the inside).
  Points: a new click makes a point that becomes a line when dragged, so it takes a line's settings; as a source a
  point gives nothing. A picture that is not selectable is not "previous" (it is "as if it were not there"); the
  pictures' default border is white, 1 px (a dark one leaked into every new object through copying).
- 5: Ctrl+S / Ctrl+D also start a square / rectangle; Ctrl held from the press holds nothing until let go and
  pressed again (as with Ctrl+LButton inserting): held from the start it would make a flat rectangle.
- 7: "Each object can o..." (cut off) read as "only have one parent". Alt+T cuts both a selected object's parent and
  its children. Scale follows too (needed for masks on pictures). Followers are not kept on the screen (that would
  break the exact relation). Pasted copies have no parent.
- 9: RButton in batch mode no longer deselects (Q does). The context menu's items act on the object clicked.
- 10: imports merge objects into the open drawdoo (an idex shows one drawdoo at a time); an imported idex's pictures
  are copied; "Save As" copies the idex to a new folder and opens it. Old drawdoos became idexes named after them.
- 15: "turning selectable on activates all locks above" taken literally (on again: all four padlocks locked). A
  picture's corners cannot be deleted alone (all four: it goes); no points go on its edges. P with files copied makes
  one picture each, slightly offset. A copied image is saved as PNG ("pasted <time>.png").
- 16: "centre" = the middle of the object's curve's box; the active object itself is not moved.
- 17: "more than half off" = its box's centre leaves the desktop; moves are clamped, turns/spreads/aligns nudge back.

## Eighth round (2026-12-01, persist-m, branch drawdoo-point-on-curve): points on the curve + 18 points

Plan, decisions and progress: `POINT_ON_CURVE.md` (this folder). Done and unit-tested (36 core + 75 editor
tests): the point-on-curve geometry (handles relative to automatic ones, roundness as a modifier, ticks, exact
split, bake, close/cut keeping the curve), keys 1-4 remapped, sticky creation, polygons, S/D/Shift swaps, F1/F2
modes, handles and ticks (LWin), one-side wheel, LAlt reset, picture modes, G / Space+G grabbing, Ctrl+V for
pictures and idexes, picture defaults. Not tried live yet: the LWin hook (SendInput replay of Win+key), the
screen grab, the bake to Clip (offscreen Skia), the distorted Clip drawing (triangle fan), Mirror/Edge tiling.
Decisions taken without asking:
- Extending an end is sticky too (it draws new segments, like creating).
- 2 during a gesture: the wheel's roundness job; 2 again while the wheel rounds (D/S from the start): even/free.
- LAlt/LWin + wheel while drawing D/S rounds the horizontal sides only; elsewhere the side towards the pointer.
- Handles show within 70 px of the point or of its handles' tips; the selected handle's point always.
- LWin+click on a point: aligned handles; on aligned ones: automatic again.
- LAlt reset needs the same number of points as when made (colour and size reset regardless); objects
  made before this branch have no record of how they were made (nothing to reset).
- Mirror/Edge pictures: moving all points by the same step carries the image; any other change leaves it in place.
- Space+G acts on the object with selected points, else the nearest; only closed shapes.
- Ctrl+C empties the Windows clipboard so Ctrl+V pastes the copied objects rather than an older image.

## Ninth round (2026-12-02, persist-m, same branch): round 2, the user's 24 points

Checklist with what each became: `POINT_ON_CURVE.md`, "Round 2". Unit-tested (36 core + 76 editor + 13 round-2
tests). Rectangle-5 of the heythere drawdoo (item 11): three corners had curvature 0.0033 left by the wheel's
fractional steps (shown 0.00, the snapshot rounded it to 0.0), so they were smooth points, which roundness does not
round; only the corner at exactly 0 was rounded. Fixed three ways: the curvature stops at 0 on its way across and
values within 0.005 of 0 are 0; D/S/G start at curvature 0; curvature and roundness exclude each other.
Decisions taken without asking:
- LAlt + wheel: a point's incoming side (towards the point before it), LWin: its outgoing side; D/S: LAlt horizontal,
  LWin vertical sides. An open end's one handle answers either key.
- LWin+Rmouse: curvature 0 for every selected point, and hand-set handles aligned (they stay set by hand: an explicit
  exception to "changing the curvature makes handles automatic"). LWin+Lmouse: align only; the old "again:
  automatic" is gone (automatic: the point's or handle's RButton menu, or changing the curvature).
- A tap of 1/2/3/E/R means let go within 250 ms with the bar not moved yet (a quick flick that set a value still
  just sets it). 2 tapped no longer switches even/free by itself: 2 again on the sticky bar does. Any mouse click or
  Enter confirms the sticky bar; 1, 3 and R again confirm too.
- E with Ctrl: X or Y by how the pointer moved since Ctrl went down (right / up: bigger); let go of Ctrl: both ways
  again at the same factor. E's X lock moves with left / right movement, Y with up / down.
- Toasts: every note (not only help) shows 6 to 12 s; any key down after 6 s hides it.
- Mirror X = left-right (x mirrored), Y = upside down; pictures are never mirrored; a mirror turns hand-set handles'
  turns round too. The menu stays open only for Duplicate; the mirror items close it. Keys 1-6 (5/6: the pointer).
- Comments: Shift+Enter makes a new line; shown for every object that has some (not only selected ones), on by
  default; the object's RButton menu deletes them all (Y). They are drawn in the drawing layer, like names (so they
  appear in recordings).
- Handle stubs (length-0 handles) are 18 px long, along their side; dragging one pulls the handle to the pointer.
- The objects whose handles or ticks show get their point marks drawn in the editing layer's dynamic part, over the
  handles; the base is redrawn when that set of objects changes.
Not tried live: everything of round 2 (built, installed for the user to try).

## Tenth round (2026-12-02, same session): the tips bar, the cheat sheet checked

The tips bar as asked (README, "The tips bar"). Core: `drawdoo-core/src/tips.rs` (the tips, each with where it
applies and a rank; `tips_for`), `Editor::tip_context`, `tips_now`, `tips_rect`, `set_screen` (the host gives the work
area and the monitor; `screen` is the work area above the bar), clicks on the bar. Host: its own layered window
(`render_tips`, `render::tips_layout`, `tips_bar`), drawn again only when what it shows changes; prefs.json "tips".
Decisions taken without asking:
- Two lines (the report: "More" shows in the same contexts, about half the expected time, with 2 or 3 lines).
- Plain key presses get no behaviour circle (Ctrl+Z); a key that is also held or dragged gets one (2 H, X Q).
- Tips for where the pointer is come first; what is selected a little ahead of the general ones (so undo and the
  drawing keys still show with points selected); each key and use once.
- A leading key held alone shows its combinations only (if it has none here, the usual tips).
- The bar sits on the screen under the pointer and follows it to another screen.
The cheat sheet checked against every tip and the code: added Ctrl+D / Ctrl+S, F2+D / F2+S on its own row, Ctrl+Y,
the colour panel's typing and eyedropper keys, menus' letters, text fields' Enter / Esc, LWin with a keyboard key,
the tips bar (F3: T), the wheel over the sheet. Unit-tested (38 core + 76 editor + 14 round-2 tests); the bar seen in
replay screenshots (idle, a rectangle being drawn, points selected, on a point, Tab held, a sticky bar). Not tried
live: the bar over the real taskbar, several screens.

## Eleventh round (2026-12-02): automatic handles become set by hand without a jump

Recodoo 00004 (polygon-6 of "No handle visible", every point pinched, curvature -1): dragging a tip of automatic
handles treated them as aligned (`grip_move`: `handles.is_none_or(aligned)`), so the other handle jumped into line
with the dragged one (equal turns right after each drag: points 51, 52, 53). Now automatic handles count as aligned
only when their tips are in one line through the point (`geom::in_line`: a smooth point); at a corner or pinch the
other handle stays exactly where the automatic one was and the handles set by hand are broken. Hand-set handles,
LWin/LAlt (alone) and Ctrl (axis) as before. Unit-tested (round-2 tests: the pinched corner, the smooth point).
Decision taken without asking: on a smooth point the other handle still turns with the dragged one (no jump there
either, and the point stays smooth).

## Twelfth round (2026-12-03/04, persist-m, branch fix-pictures-capslock-d-snip): recodoo 00007

Issues #1-#5 of BigHead-Himself/Umodo-Drawdoo.
- **Pictures no longer crash Drawdoo** (#2): skia-safe 0.157's `Vertices::new_copy` asserts that the colours are as
  many as the positions, and `render.rs` passed none for the textured fan of every picture (CapsLock & p, Ctrl+V, F3
  import: all of them panicked). The fan is built with `vertices::Builder` (texture coordinates, no colours). Test:
  `render::tests::a_picture_is_drawn_with_skia_in_every_mode` (it panicked the same way with the old call). Live: a
  screen picture (command 23), the PNG that crashed it imported (replay), Ctrl+V of a bitmap and of two picture files
  copied as files (replays in a test data folder, the clipboard put back afterwards).
- **The CapsLock keys** (#3): d = the screen as a picture under everything (command 23, was p), f = on / off (was d),
  h = hide / show, peek while on (was f), p no longer Drawdoo's, g as before. Master AHK V1 and Functions AHK V1
  (`DD_Peek` waits for h), Blender AHK - First's CapsLock & h commented ("Commented for implementing Drawdoo.") and
  its CapsLock & p back; Blender AHK - Integration is not loaded anywhere, left alone. Backups in
  `Other AHK\![Discard Line]` (2026-12-03 22-34-29-994, 2026-12-04 01-21-06-150). README, cheat sheet, tips bar,
  comments.
- **Every object's menu** (#4): "Aspect ratio: locked / free" (L) and "Parent new objects here" (P), as pictures have
  (theirs stay in the picture's own settings and keep a / h). draw-core 0.2.0 (`Object.parent_here`,
  `Object.lock_aspect`, `Picture.pinned`; Umodo-Core branch `draw-core-object-options`), pinned by rev in Cargo.toml.
  A locked shape dragged by some of its points is scaled from the opposite side of its bounds (`fix_aspect`).
  While a menu is open the hooks take every key (L and H are not keys Drawdoo otherwise uses).
- **The snip** (#5): LWin & RButton (AutoHotkey `DD_Snip`: command 24 as the RButton goes down, 25 when it is let go),
  see README "Snip and pins". Pins are pinned pictures of the open drawdoo; while Drawdoo is off they keep it on only
  where they are (a third layer, "Drawdoo pins", with an alpha-1 veil over them; `hooks::set_constrained`).
  Tested live with marked input: the snip (RButton held, and after a click an Lmouse drag), a pin dragged, a corner
  dragged (scaled, ratio kept), a click beside a pin reaching the window under it, the menu's Delete it, Esc over a
  pin and CapsLock & h's command, LWin+RButton on a pin. Found live and fixed: after a pin was dragged its points
  stayed selected, so a corner then dragged the whole pin (now a pin's gesture lets its points go, and a pin's corner
  is always dragged alone); AutoHotkey swallows the RButton, so Windows never says it is held (hence command 25); a
  pin's target was Drawdoo's own pins window.

Decisions taken without asking:
- CapsLock & d while Drawdoo is on adds a new screen picture to the open drawdoo (as CapsLock & p did); with only
  pins on it starts a new idex, as when off.
- "Parent new objects here" on an object: new objects drawn inside a closed shape's outline, or within 16 px of an
  open one's bounds, become its children (the topmost such object; else the topmost picture with it on). Shapes start
  with the aspect ratio free; pictures keep their defaults.
- Pins live in the open drawdoo (no separate store, no new idex); opening another drawdoo leaves them with theirs.
  No "copy to clipboard" choice. A pin goes with its menu's "Delete it"; Esc over a pin hides the drawings and the
  pins. Keys go to a pin only after a click on it (until a click elsewhere), so typing elsewhere is never taken.
  The snip's corners are always sharp. While Drawdoo is fully on, LWin+RButton stays its own (selected points sharp).
- The draw-core change is not merged into Umodo-Core's main nor tagged (that would be a release): merge
  `draw-core-object-options`, tag `draw-core-v0.2.0`, then pin the tag instead of the rev.

Not tested live: the real LWin+RButton and CapsLock keys pressed by hand (their AutoHotkey lines are in place and
AutoHotkey was reloaded; the commands themselves were tested), a snip across two screens, a pin on a screen scaled
other than 100 %.

## Thirteenth round (2026-12-04, same branch): never locked out again (`guard.rs`)

The user tried CapsLock & d (installed build of round twelve) and had to restart the PC: the screen picture covered
the whole screen while Drawdoo was on, Task Manager came up under it, and switching virtual desktops showed it on
every desktop. The log has nothing after the last operation at 01:38:21 (no Esc, no command from AutoHotkey for four
minutes), so most likely the main thread was stuck: the hooks then let the keys go (3 s), but the clicks still landed
on the frozen veil, which was topmost. The user commented out the Drawdoo lines in Master AHK V1 (and its hello at
start). Asked for: Drawdoo never over Task Manager, never on other desktops, and Ctrl+Shift+Alt+PrintScreen (not
AutoHotkey's) ending drawdoo.exe and AutoHotkey (which would start it again).
- **The guard** (`guard.rs`): a thread that does nothing else. It cloaks every layer (DWM `DWMWA_CLOAK`: not drawn,
  and the mouse goes through to the windows below; tested from another thread while the window's thread is blocked:
  instant, and `WindowFromPoint` skips it) while
  - Task Manager is the window in front (class `TaskManagerWindow`, or a program of config.yaml's `hide_for`, default
    `[Taskmgr.exe]`): Drawdoo also turns off (`WM_AWAY` to the main thread);
  - another virtual desktop is shown than Drawdoo's own: the layers are tool windows, which Windows shows on every
    desktop, so Drawdoo keeps its desktop itself: the one shown when it started, or when a command last showed it or
    turned it on (1, 2, 4, 5, 8, 23, 24 bring it to the desktop shown; 2 there shows it rather than switching it).
    The current desktop comes from the registry (`Explorer\VirtualDesktops\CurrentVirtualDesktop`; Windows 10's
    `SessionInfo\<n>` too), with `RegNotifyChangeKeyValue`: hidden as the desktop switches. A closed desktop: the one
    shown becomes Drawdoo's. Also off;
  - the main thread has not proved it is alive for 3 s (`hooks::since_alive`): hidden until it answers again.
- **The emergency key** Ctrl+Shift+Alt+PrintScreen: `RegisterHotKey` on the guard thread; and the hooks catch it
  while Drawdoo is on (they swallow Ctrl, Shift and Alt, so Windows doesn't see them and the registered key can't
  fire), swallow the PrintScreen and tell the guard. It ends every AutoHotkey*.exe, the other drawdoo.exe, then
  itself (`TerminateProcess`, nothing saved: the operations are on disk already), logged. PrintScreen always passes
  the hooks otherwise.
- **Ctrl+Shift+Esc** opens Task Manager while Drawdoo is on (it swallowed the Ctrl and Shift; the three are sent
  again).
- A layer made while cloaked (the tips bar) is cloaked at once (`guard::register` in `Layer::new`).
- Command 90 (--test only): the main thread stops for lparam ms (the stuck-thread test).

Tested live (debug build, `--test` with its own data and app folders, `--cmd` from outside): the stuck main thread
(command 90 for 5 s with the screen picture on: cloaked after 3 s, the point under it another program's, back after);
a `hide_for` program in front (Notepad in the test's config: cloaked and off, back when it closed, on again with
command 5); the desktops (Ctrl+Win+Right sent: cloaked and off; command 5 on desktop 2 brought it there; back on
desktop 1 cloaked again; command 2 showed it there); the emergency key registered, four times (Drawdoo off), and
through the hooks (Drawdoo on, marked Ctrl/Shift/Alt swallowed): with `DRAWDOO_EMERGENCY_SCOPE` set (--test only) only
programs in that folder end, so a copy of ping.exe named AutoHotkeyDummy.exe was ended instead of the user's
AutoHotkey. Two tests (`guard::tests`).
Not tested live: Task Manager itself (its class name is the one Windows 8 and later use) and Ctrl+Shift+Esc while on;
the emergency key ending the real AutoHotkey; pressed by hand.
Found while testing: keys sent in one burst through AutoHotkey's remaps (RCtrl::RCtrl...) can leave Ctrl, Shift and
Alt down for Windows; send them with pauses, check `GetAsyncKeyState` afterwards.

Then (the user's yes): **CapsLock & d's screen pictures show only while Drawdoo is fully on** (`Editor::
is_screen_background`: a picture whose source is `SCREEN_SOURCE`, not pinned). Off, or with only the pins on, the
drawings stay over the real screen, and with nothing else to show the drawing window hides (before, Drawdoo off still
showed the whole stale screen, and at start it opened the last idex, idex-00019, with one). Live: on, off (every layer
hidden), on again. Test `only_capslock_d_screen_pictures_count_as_screen_backgrounds`. The Drawdoo lines in Master
AHK V1 commented out after the lockout are back (backup in `Other AHK\![Discard Line]`).

## Fourteenth round (2026-12-04, persist-m, same branch): recodoo 00008, issues #6-#11

A test session of the snip and its pins, recorded with Mindoo (its screen recording stopped after 56 s, so the
requests come from the voice, the key log and drawdoo.log).
- **LWin stayed down after a snip** (#7). Confirmed with the build of `0e21214` in `--test` mode: LWin held, the snip
  started (command 24), LWin's auto-repeats were taken as Drawdoo's own LWin and its going up swallowed, and Windows
  kept LWin down (hence Win+F Feedback Hub, Win+G Game Bar, Win+PrintScreen for the emergency key). Fixed in
  `hooks.rs`: a key Windows already holds down is never taken half-way (its repeats and its going up pass); a Windows
  key Drawdoo took input under is let go behind a masking key (vkE8: no Start menu); when a mode that takes the keys
  ends (off, the pins off, a snip done) a Ctrl / Shift / Alt / Win that Windows holds but that went up is let go
  (`release_stuck`, logged). Checked live in `--test` mode with LWin let go before, during and after the drawing,
  between the RButton and command 25, and through the real AutoHotkey `#RButton` (marked keys, one at a time): never
  left down, no Start menu. The emergency key is also registered with a Windows key down (fired with LWin held, Drawdoo
  off and on, `DRAWDOO_EMERGENCY_SCOPE` with a dummy AutoHotkey).
  - **The first lockout of the session** (CapsLock+G at 15:35:01, out only through Task Manager at 15:36:17), cause not
    found. drawdoo.log: command 4, "activated (a new drawdoo)", then nothing until the guard hid Drawdoo in front of
    Task Manager: no command 11 for the eight CapsLock taps, no Esc reaching the editor, no fail-safe, no stuck-thread
    hiding (the main thread answered). Mindoo's key log: the CapsLock taps and the Esc presses reached Windows, so
    neither AutoHotkey's `#If DD_On()` CapsLock nor Drawdoo's hooks acted on them; Drawdoo's hooks were set again every
    5 s meanwhile. Most likely the hooks were not being called (removed by Windows after a timeout, or their thread
    stuck) while the drawing window covered the screen. Added: the guard watches for input that goes by the hooks
    while Drawdoo is on (`GetLastInputInfo` newer than their last call for 1.5 s), sets them again, and turns Drawdoo
    off if that does not help (tested with commands 91 / 92, `--test` only); SetWindowsHookEx failures are logged.
- **Sticky** (#8): every object's and picture's menu, *Sticky: On / Off* (T). A snip is a picture with it on, its
  aspect ratio locked, nobody's child; older files' pinned pictures open sticky (draw-core `Object::sticky`,
  `is_sticky`, `set_sticky`; Umodo-Core `8f68d49` on `draw-core-object-options`, pinned by rev). While Drawdoo is off,
  sticky objects take the mouse only where they are: closed ones' insides in 12 px bands, open ones' strokes in 24 px
  pieces, 16 px round every point (a slanted line no longer takes its whole box). Live: a sticky line dragged on its
  stroke and its end dragged while Drawdoo was off, the veil only along it.
- **Snip idexes** (#9): `snips\snip-#####`, own counter `snips\.last-snip-number`, common drawdoo numbers; a literal
  `snip-#####` folder is not counted. Live: two snips into snip-00001, a line drawn there, the next snip opened
  snip-00002; a snip cancelled after leaving a work idex put that idex back.
- **The snip is click, move, click** (#6, request 4): no drag variant; Esc or a RButton click cancels; command 25
  changes nothing (AutoHotkey unchanged).
- **Short menu labels, explanations in tooltips** (#10): every menu (objects', pictures', handles', rounded corners',
  the empty screen's, F3's, Space+N's, Mirror's, Align's); short key hints stay in labels. Replays checked.
- **F1 magnifier** (#11): F1 alone on / off; F2 / F3 held + wheel its size / zoom; recent idexes in F3's menu (R).
  Replay checked (the screen and a drawn line magnified); live: the keys through the hooks; about 110 ms of CPU in 3 s
  idle with it on (debug build), 16 ms off.
- **Fit to screen follows the aspect-ratio padlock** (#6, request 7): `fix_pictures` took the fitted corners back as a
  drag the padlock forbids (the seen bug); now an exact edit. Test failed with the old code.
- **F3's dialogs in front** (#6, request 8): topmost owner, the dialog made topmost with the focus, layers raised just
  below it, the pins off while it is open. Live, Drawdoo fully on and pins only: the dialog was the foreground window
  above every layer.

Decisions taken without asking (the open questions):
- Sticky objects keep their own layer (One layer up / down); a snip is put on top when made, as before. An open sticky
  object is usable on its stroke (10 px, or its half width + 4) and round its points.
- Snip idexes have their own counter; they show in the recent idexes and in F3's dialogs (in `snips`). CapsLock & f does
  not skip them: it turns on the idex that is open, which after a snip is the snip idex (its sticky snips are the ones
  on the screen). Drawdoo still starts with the idex changed last. A snip whose Sticky was turned off still counts as a
  snip (its source says so). Only the open drawdoo's sticky objects are usable while Drawdoo is off, so a snip that
  starts snip-00002 leaves snip-00001's snips behind (they come back with it).
- A RButton click during the snip cancels it, as before.
- Short key hints ("(Tab+1)") stay in the labels; tooltips show at once on hover (no delay), beside the menu.
- The magnifier: F1 alone toggles it, F1 + Q / A / Z / S / D kept; only a view; left out of captures (editing layer);
  default 260 px, 2.5 times; off when Drawdoo goes off. The editing marks (points, handles) are not in it.
- Fit to screen uses the whole screen the picture is on (taskbar included), not the work area.

Not tested live: CapsLock+F / CapsLock+G after a snip pressed by hand (the root cause, LWin left down, was tested), the
emergency key pressed by hand with a stuck Windows key, the magnifier on a screen scaled other than 100 %.

## Next


- One window pair per screen; focus fallback for administrator windows.
- Curator and Ideator hosting `drawdoo-core` (2026-12-03: they will read and write drawdoos through draw-core, the
  core service; drawing them stays to be settled).

## Fifteenth round (2026-12-04, gh-i + persist-m): F5 and F6 menus, recordings, magnifier, snips; issues #12, #13

Branch `recording-options` (from `fix-pictures-capslock-d-snip`), in a temporary worktree. The user's request, typed:
F5 a menu of the artistic modes; F6 a menu of what is recorded (Mindoo and other recorders alike) and what appears in
the magnifier and snips, in the hierarchy Record Mindoo / Record Drawdoo (off disables the rest) / recorded (objects,
widgets, magnifier) / magnifier shows (objects, widgets, Mindoo widgets) / snipped (objects, widgets, magnifier, Mindoo
widgets); other apps (Mindoo) can set it; widgets hidden on screen stay hidden in recordings; switching mid-recording,
a warning if it must pause; subsections in the menus of both apps (Umodo Core's standard panels later).

Done (README "Recordings, the magnifier and snips"):
- F5: a menu (D, G, S). F6: a menu with section titles and indented items (`MenuItem.level`, `header`); keys by rows
  of the keyboard (1 2, Q W E, A S D, Z X C V). Switches keep the menu open; greyed items say why.
- One window per kind: drawing (objects), editing + tips bar (widgets; names and comments moved here, also drawn while
  off), magnifier (its own window, beside the pointer while recorded). WDA per window, applied at once.
- Magnifier: screen copy + Drawdoo's own unrecorded layers composited (`composite_layers`). Snips: screen without
  Drawdoo + chosen layers composited, the snip's frame hidden first (`hide_obj`), Mindoo asked (command 33); the
  drawing open before a snip that opens a new snip idex stays on screen meanwhile (`snip_backdrop`).
- Command 30 (answer | 0x8000); replay `cmd N [lparam]`; Mindoo's commands 30/31/33 used.
- Fixed on the way: `capture_under` used to put the drawing and editing windows *into* captures afterwards (WDA_NONE),
  so after a G or a snip the editing marks were in recordings.

Decisions (mine):
- "Subsections" = section titles with indented items in one menu (everything visible at once, one key each), not
  fly-out submenus. Mindoo: a pop-up with the same nesting under a fourth button.
- No pause and no "Switching recording mode, hold on..." warning: Windows applies the change on the next frame of a
  running recording (tested with ffmpeg ddagrab, the editing marks left and came back mid-recording). F6's switches
  show in the menu at once; a switch from Mindoo gets a toast here and a flash there.
- What Windows can't do is greyed in the menu: the magnifier can't drop what is recorded (it copies the screen as
  recorders see it) nor show a window left out of recordings (PrintWindow gives black): "Mindoo widgets" in the
  magnifier follows Record Mindoo; recorded objects/widgets always show in it.
- Record Drawdoo off counts every item under it as off (also the magnifier's and snips' items).
- Defaults keep the old behaviour (objects recorded; widgets, magnifier, Mindoo not; snips the screen alone).
- While the drawing isn't recorded, a recodoo's recording no longer forces plain strokes on screen.

Tested: 152 tests; replay shots of both menus, names while off, the magnifier beside the pointer; WDA of each window
after command 30; a ddagrab recording switched mid-way; snips with and without objects (the previous drawing in, the
frame never). Not tested by hand: the live snip with Mindoo's widgets stepping in/out (command 33 unit path only).

## Sixteenth round (2026-12-25, branch snip-clipboard): snips on the clipboard, "Copy image", what pictures cover

The user's request: snips copy as an image to the clipboard (not CapsLock & d's); pasted while Drawdoo is on, that makes
another object with the picture, while it is off the image is pasted as usual; "Copy image" in the RButton menu of closed
objects with an image; and what is behind a snip or CapsLock & d's picture stays visible to Mindoo's recodoo.

Done (README "Snips and the clipboard"; `clipboard.rs` `set_image`, `Clip::Object`; `copy_picture`, `picture_as_shown`,
`paste_object`, `sync_covers` in main.rs; `paste_objects`, `picture_covers`, `shows_whole_image` in the editor).

Decisions (mine):
- Ctrl+V with the pointer on a sticky object while Drawdoo is otherwise off goes to the program (the pointer is on the
  snip right after taking it). So Ctrl and Shift reach Windows there too; the other keys there are Drawdoo's as before.
- A snip pasted in Drawdoo is a snip again (sticky, its aspect ratio locked).
- "Copy image" copies what shows, not what was cropped away.
- Ctrl+C with nothing selected no longer empties the clipboard.

Fixed on the way: Mirror / Edge to Clip read the image from the drawdoos folder instead of the open idex (a missing
image was baked in).

## Seventeenth round (2026-12-26, gh-i, branch tips-bar-readout): the tips bar's right end; issues #14, #15

The request: the tips bar shows the HSV and RGB colour under the pointer, vkC0+C copies it, F6 has options to show HEX and
HSL instead of RGB and to copy RGB, HEX or HSL instead of HSV; and the length of the curve, in pixels, between the active
point and the selected point farthest from it in the same object.

Done (README "The tips bar"; `drawdoo_edit::readout`, `Editor::selected_length`, `geom::edge_lengths`, `pixel.rs`,
`render::readout`, prefs.json `readout`).

Decisions (mine):
- RGB, HEX and HSL are three switches beside HSV, which always shows (so HEX and HSL together, or all four, are possible
  too); what vkC0+C copies is one of the four, whether it shows or not.
- Copied without brackets: "210, 45, 80"; HEX as the eyedropper writes it, "#70a0cc".
- "Farthest" is along the curve, not in a straight line; on a closed object the shorter way round, as Shift+LButton.
- The bar's own thread looks at the screen: a copy of one pixel takes 13 ms (it waits for Windows' next frame).

Fixed on the way: the eyedropper read colours through Drawdoo's own veil (white came out as 254, 254, 254), and did not see
the drawing while F6 leaves it out of recordings. Both now read what shows (`as_shown`).

Tests: both crates' (45 + 87 + 21 + 8), replay screenshots of the bar and F6's menu, and live `tools/readout_test.py`
(a second Drawdoo over patches of known colours): the bar shows them exactly, vkC0+C copies HSV, RGB, HEX and HSL, a line
is seen recorded or not; no measurable processor time with the pointer still, 5 % of one core with it moving 200 times a
second. Its checks passed; it then ended while putting the clipboard back, since pywin32 takes a copied text of digits only
for a handle. Mended there and in `tools/clipboard_test.py` (`put`), and checked on a clipboard of its own, not by another
live run.

## Eighteenth round (2026-12-27, gh-i, branch points-while-drawing): Tab+H; issue #16

The request: Tab+H shows or hides handles and points while objects are being drawn, hidden by default, nothing else
affected; hidden, they are not in the magnifier (which goes on working) nor in recordings; it works while an object is
being drawn; another hotkey if it conflicts.

Done (README "While an object is being drawn"; `Editor::points_hidden`, `draw_points`, prefs.json `draw_points`).
No conflict: Tab+H had no use, and the hooks take H only while they hold Tab, so H alone still goes to the program in
front.

Decisions (mine):
- "Being drawn" is what goes on until a click ends it: new objects, a snip, and an end being extended. Dragging or
  inserting a point is editing: points show.
- Ticks (a rounded corner's would-be points) and the blue / green insert dots go with the points and handles.
- Every object's points hide meanwhile, not only the new one's.
- Tab+H works with nothing under way too, and is remembered between runs.

Tests: both crates' (45 + 87 + 25 + 9), and replay screenshots: a rectangle, a line extended, a free-hand line in glitch
pixels, a snip, and the magnifier with the widgets in it, each hidden and (but the snip) shown. Not tried with real keys
or in a real recording: the points are left out of the window that recorders copy, as the screenshots of it show.

Mended the same night: with Tab let go before H, H's repeats went to the program in front but its going up did not, so
Windows would have kept H down. A key taken as it went down is now taken until it goes up.

## Nineteenth round (2026-12-27, gh-i, branch space-m-mirror-menu, on points-while-drawing): Space+M; issue #17

Space+M (the mirror menu) never opened with the real keyboard: the editor had it, but M was not among the keys the hooks
take, so it went to the program in front (replays go past the hooks, so the tests did not see it). The hooks now take M
while they hold Space; M alone still goes on to the program in front, as H does without Tab.

It was the only such key: `every_key_in_the_tips_is_taken` presses every key and combination of the tips bar (CapsLock's
and LWin's apart) and checks that the hooks take it; without the mend it fails at Space+M. Tests: both crates'
(45 + 87 + 25 + 11).

## Twentieth round (2026-12-27, gh-i, branch free-lines-while-drawing, on space-m-mirror-menu): free lines; issues #18, #19, #20

The request: speed up the free-hand smoothing, changing nothing else, and apply it while drawing to the points that are
finished; scribbles must not slide around while a free line is drawn; a free line's first point thin before it is
finished.

Done (README, Q; `drawdoo_edit::freehand`, which replaces `geom::fit_freehand`; `Editor::preview` gives an object and its
curve; `scribble::strokes` for free lines):
- The steps and settings are the old ones (a sample every 1.5 px, tremor, corners, wobble, a point where the curve strays
  most until it is within 4 px). New: each part is worked out once, as soon as what follows can't change it. A point is
  placed for good once another one follows it, so a line's points can differ a little from what the old fit chose. A new
  point only has the four edges beside it measured again, not the whole line.
- Scribbles: a free line's strokes are placed by their distance from its start, not by their share of its length, and they
  go by its middle points' thickness, not by the mean of the whole. The line being drawn has the id it will get, so its
  strokes (and the glitch look's pixels) are the finished line's already.

Measured on the 81 free lines in the history (8 to 2,811 px, their pointer's way kept there), old against new:
- letting go: 2,940 ms -> 6 ms for all of them, the longest line 799 ms -> under 0.3 ms; the work while drawing is 2.6 ms
  per line, spread over it;
- points 962 -> 809 (two lines with loops had over 100 each, now 30 and 13; the other 79: 745 -> 766); distance from the
  pointer's way 1.04 -> 1.02 px on average, 5.99 -> 5.74 px at most;
- what is shown as done never moved, and is exactly the finished line; the part that still follows the pointer is 178 px
  long in the median, under 338 px 95 times of 100 (longer on nearly straight lines);
- scribbles, from one picture to the next: 82 % of their parts moved by more than 1 px before, 0.8 % now (where a stretch
  is fitted, by 5.6 px at most).

Decisions (mine):
- The last stretch shows the smoothed stroke, not the pointer's raw way.
- Finished free lines get other pencil strokes than before in the scribbles look (the look is worked out each time, not
  stored). All other objects' are exactly the same (140 compared).

Tests: both crates' (51 + 87 + 26 + 11), and replays of a real line, short marks, a straight line, a spiral and a zigzag in
all three looks, next to the build before. Not tried by hand.

## Twenty-first round (2026-12-27, gh-i, branch scaled-roundness-hidden-points): issues #21, #22

The request: scaling an object keeps it the same object (its roundness did not scale with it); vkC0+H hides the selected
points and makes them unselectable, their curves staying, and with none selected brings all hidden ones back.

Done (README, E and vkC0+H; `Editor::scale_rounds`, `geom::scaled_rounds`; `Editor::hide_points`, `out_of_reach`,
`edge_hidden`):
- Roundness is kept in pixels, so an object scaled up came out sharper and one scaled down rounder, up to an ellipse. It is
  now set after every step that scales an object whole, from how the object was when the gesture began.
- Hidden points are a list of ids in the editor, logged with each vkC0+H. The hooks take H while they hold vkC0.

Decisions (mine):
- Held to X or Y, a corner keeps its share of its sides (the bar's value): even corners stay even, a stadium a stadium.
- Only an object scaled whole: some of its points spread or dragged leave its roundness as many pixels as before.
- LAlt+2 (the roundness as made) is for the size the object has now.
- The thickness does not scale, as before.
- A curve between two hidden points is out of reach too, and an object with all of them hidden is as if it were not there:
  otherwise a press near it would still put a point on it instead of drawing.

Tests: both crates' (51 + 87 + 33 + 11; the four new ones of scaling fail without the change), and a replay next to the
build before: a rectangle, a stadium and a free line scaled up and down, hidden and brought back. Not tried by hand.

## Twenty-second round (2026-12-26 and 27, persist-m, branch file-formats): Umodo's file formats

All of Drawdoo's files are in the formats of Umodo-Core's `formats/` now; README "Files" lists them. The old ones are not
read any more (as the user wanted: no backward compatibility) and stay untouched. Not installed, not in main.

- `drawdoo-#####.draw` + `.draw.tcore` instead of `.json` + `.ops.jsonl`; `_idek\id.json` instead of `idek.json`;
  `settings.json` instead of `config.yaml` + `prefs.json`; the tracks `draw.view` and `draw.selection` instead of
  `state.json` + `events.jsonl`. In texts, "idex" became "idek".
- draw-core 0.3.0 reads and writes the files. Steps hold only what changed. A drawdoo can be changed by several programs,
  and by hand, while it is open here: tested with thousands of random rounds of three programs and hand edits, and with a
  script that changed the file of a running Drawdoo (Ctrl+Z took back Drawdoo's own line, and left what the script did).
- Saving has a thread of its own: the first save to a USB disk that was asleep took 7.8 s.
- The copy on the clipboard is a drawdoo as text (`draw/1`), so an AI or a text editor can take it too.
- Rounds 17 to 21 taken in: hidden points (vkC0+H) say it themselves in the drawdoo (`"hidden": true`), with a step called
  "hid" or "showed" that undo passes over; what the tips bar shows and Tab+H are settings (`pointer-color/…`,
  `points-while-drawing`).
- Tests: 183 in the workspace, `tools\clipboard_test.py`, replays with screenshots.

Decided without asking: the tracks lie in Drawdoo's own folder until trakore exists; settings hold only what differs from
how Drawdoo comes; a change by hand is taken back after one's own steps.
