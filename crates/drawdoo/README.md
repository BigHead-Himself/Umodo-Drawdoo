# Drawdoo

Draw points, lines, arrows, rectangles, ellipses and free-hand lines over the screen, with the keyboard and mouse,
saved as files an AI can read. Mindoo's recodoos use it now (a drawing is pointing made lasting); other apps read
and write drawdoos through draw-core. Built 2026-11-29 from the plan `C:\WORKSPACE\N-ALL\UMOD\Drawdoo.md` and the
decisions in `Drawdoo - evaluation.md` beside it. A main app of Umodo (its own process), in its own repository
(Umodo-Drawdoo) since 2026-12-03; before, `crates/drawdoo` and `crates/drawdoo-core` of the Umodo repository.

- draw-core (the Umodo-Core repository, `crates/draw-core`, pinned to a release in `Cargo.toml`): the drawdoo data,
  its log and its files, the minimum any app needs to read and write drawdoos. A Umodo core service.
- `crates/drawdoo-edit` (was `drawdoo-core`): how they are drawn and edited by hand: geometry, every gesture, undo and
  redo, the looks, the derived fields. No Windows code, no Skia.
- `crates/drawdoo`: the Windows program (hooks, see-through windows, Skia drawing, files, UI Automation lookups).
- `install.ps1`: builds it (release) and installs it as `%LOCALAPPDATA%\Umodo\Drawdoo\drawdoo.exe`,
  where AutoHotkey starts it. `tools/drawdoo-feasibility`: the tests that came before it.

## Turning it on and off (AutoHotkey, Master AHK V1.ahk)

| Key | Does |
| --- | --- |
| CapsLock & d | The screen (without the drawdoo) as a picture under everything: not selectable, no border, sharp corners, new objects its children (Drawdoo off: in a new idek, then on; on: added to the open drawdoo). Shown only while Drawdoo is on (since 2026-12-04): off, or with only its sticky objects on, the drawings stay over the real screen. Was CapsLock & p until 2026-12-03 |
| CapsLock & f | On / off, with the latest file open (was CapsLock & d) |
| CapsLock & g | On, with a new idek holding a new drawdoo |
| CapsLock & h | Off: hide / show the drawings. On: the drawings are hidden while h is held (peek) (was CapsLock & f) |
| LWin & RButton | The snip (Drawdoo off, or only its sticky objects on; it was Snipaste's): click, move, click; a sticky picture in a snip idek of its own: see "Snip and sticky objects" below. While Drawdoo is on, LWin+RButton stays its own (the selected points sharp) |
| CapsLock (alone, while on) | The cheat sheet on / off: every key and what it does (a mouse variant on the line after its keyboard one, "Same as above."), centred a quarter of the screen in from the side with less drawing, growing up and down from the middle, scrolled with the wheel when the screen is too short |
| Esc | Off and hidden (while nothing else is under way: Esc first cancels a gesture, then closes a menu, then leaves batch mode) |
| Ctrl+Shift+Alt+PrintScreen | The emergency key, Drawdoo's own (not AutoHotkey's): ends AutoHotkey (which would start Drawdoo again) and every drawdoo.exe at once, whatever other keys are down (a Windows key too, since 2026-12-04). Start Master AHK V1 again afterwards |

### Never locked out (2026-12-04)

- While Task Manager is the window in front (Ctrl+Shift+Esc opens it, also while Drawdoo is on), Drawdoo is hidden
  and off; it shows again when another window is in front. More programs: `hide-for` in the settings.
- Drawdoo stays on its own virtual desktop: on another one it is hidden and off. CapsLock & d / f / g / h and the snip
  bring it to the desktop shown (CapsLock & h shows it there).
- If Drawdoo stops answering for 3 seconds, its windows are hidden (the mouse reaches the programs under them) and its
  hooks let the keys go; they come back if it answers again.
- Hidden here means cloaked: Windows neither draws the windows nor gives them the mouse, even while Drawdoo is stuck.
  See `guard.rs`.
- If keys and clicks go by Drawdoo's hooks while it is on (Windows removed them, or their thread is stuck), they are
  set again after 1.5 s; if input still goes by them 3 s later, Drawdoo turns off (the screen is the programs' again).
- Drawdoo never takes half of a key press (since 2026-12-04): a key Windows already holds down (its going down came
  before Drawdoo turned on, like the LWin of LWin+RButton held through the snip) goes on to Windows, its repeats and
  its going up too. Before, the snip took LWin's going up, Windows kept LWin down, and CapsLock+F / CapsLock+G opened
  Windows' Win+F (Feedback Hub) and Win+G (Game Bar) until LWin was pressed again. When Drawdoo took a click or a key
  while Windows held a Windows key, that key's going up comes after a masking key (vkE8), so the Start menu doesn't
  open. And when a mode that takes the keys ends (Drawdoo off, the pins off, a snip done), a Ctrl, Shift, Alt or
  Windows key that Windows still holds down but that went up is let go (logged).

While it is on, Drawdoo takes the mouse and the keys it uses itself: its hooks come before AutoHotkey's, and the
program in front sees none of them (not even the pointer's hover). Keys it has no use for (the Windows keys, other
letters and digits, other function keys, media keys) go on to the program in front, and everything does while a
Windows key is held (Win+D, Win+Shift+S); while a text field is open (renaming, a colour field) every key is
Drawdoo's. CapsLock, and whatever is pressed while it is held, still go to
AutoHotkey: CapsLock & d / f / g / h, and Mindoo's CapsLock keys, keep working while you draw. The app-specific CapsLock &
d / f / g / h (Explorer, Premiere, Obsidian's AdHoc Format, Excel, Blender, DAZ Studio) are commented out ("Commented for
implementing Drawdoo."); Blender's CapsLock & p is back since Drawdoo no longer uses it.

### Snip and sticky objects (LWin & RButton, 2026-12-03; sticky since 2026-12-04)

As Snipaste did on the same keys. LWin+RButton turns Drawdoo on only for the snip, which is drawn as every other object
is (since 2026-12-04: click, move, click; there is no drag any more): its first corner where the pointer is when
LWin+RButton is pressed, then the rectangle follows the pointer with no button held (always sharp; the wheel does
nothing to it; Space moves it), and a Lmouse click sets the opposite corner: the screen under it (without the drawdoo)
becomes a picture (`pictures\grabbed <ms>.png`), and its image is on the clipboard (see "Snips and the clipboard").
A click on the first corner itself waits for a move; Esc or an RButton
click ends the snip with nothing. AutoHotkey (`DD_Snip`, unchanged) sends command 24 as the RButton goes down (it
swallows it), then 25 once it is let go, which now changes nothing (the rectangle goes on following the pointer). On a
sticky object, where Drawdoo has the mouse and AutoHotkey never sees LWin+RButton, Drawdoo starts the snip itself.

A snip is only options every object has (since 2026-12-04): a picture of the screen, **Sticky** on, its aspect ratio
locked, nobody's child. Every object's RButton menu (pictures' too) has *Sticky: On / Off* (T): a line, a rectangle or a
pasted picture can be made sticky, and a snip made not sticky (it is then an ordinary picture).

Snips go to ideks of their own (since 2026-12-04): `snips\snip-#####` in the drawdoos folder, with their own counter
(`snips\.last-snip-number`; the drawdoos in them share the common drawdoo numbers, e.g.
`snips\snip-00001\drawdoo-00035.draw`, its pictures beside it). On a snip, if the open idek is a snip idek holding
nothing but snips (pictures made by the snip, sticky or not), the snip is added to its drawdoo; otherwise (a work idek
is open, or something else was drawn in the snip idek) a new snip idek is made and opened first, and if that snip ends
with nothing the idek that was open comes back. A folder whose name is not a number (a literal `snip-#####`) is not
counted. Snip ideks show in the recent ideks and are opened like any other (they are in `snips` in F3's dialog).

Sticky objects while Drawdoo is off: Drawdoo is on only where the open drawdoo's sticky objects are: a closed one's
inside (in 12 px bands, not its whole box), an open one's stroke (in 24 px pieces), and 16 px round every point. There
the mouse is Drawdoo's, with its pointer (a window as large as the desktop, see-through except for an alpha-1 veil over
those places), and the keys are too once a click went to one (until a click goes elsewhere). Everywhere else the
programs get the mouse and the keys as if Drawdoo were off, and AutoHotkey sees it off (CapsLock alone stays the
Keyboard Override). On a sticky object: pressed anywhere on it (inside, or on an open one's stroke), it is dragged whole;
a point of it is dragged alone (a snip's corners scale it from the opposite one, never distorted); let go, no point of it
stays selected; RButton: its menu (Sticky, Delete, padlocks, modes...); Esc hides the drawings and the sticky objects
(CapsLock & h shows them again); while a snip is drawn, an object dragged or a menu is open, Drawdoo takes the whole
screen for that moment. CapsLock & f turns Drawdoo fully on (LWin+RButton is then its own gesture); off again, the sticky
objects are usable again. They belong to their drawdoo: opening another one (F1, F3, CapsLock & d or g, a snip that
starts a new snip idek) leaves them there, and they come back with it (Drawdoo starts with them on if it is the one
opened). Sticky objects keep their layer (One layer up / down); a snip is put on top when it is made.

### Snips and the clipboard (2026-12-25)

A snip is put on the clipboard as it is taken, and so is any closed object with a picture in it by its RButton menu's
*Copy image* (I). It is there three times: as a PNG, as a bitmap (24 bits; see-through parts white) and in Drawdoo's own
format ("Drawdoo Object": the object as JSON and its image file).

- Ctrl+V in another program, or anywhere while Drawdoo is off: the image. Off includes the time when only sticky objects
  are there, also with the pointer on the snip just taken (Ctrl+V is never a sticky object's; Ctrl and Shift go to
  Windows there too).
- Ctrl+V (or P) while Drawdoo is on: another object like it (a snip gives a sticky snip), centred on the pointer, on top.
  Into another idek its image is copied too. If its image file is gone, the image comes as an ordinary picture.
- What is copied is what shows: the image file's own pixels while the whole image shows in its own colours; cropped or
  tiled (Mirror, Edge), distorted, or recoloured, the picture as drawn (without its line and opacity), at the image's own
  resolution. So what was cropped away isn't in the copied image.

CapsLock & d's picture of the screen and the pictures taken with G are not copied by themselves. Ctrl+C is still for
points; with nothing selected it leaves the clipboard alone.

## Keys while it is on

Sizes are full-HD pixels, scaled with the screen (150 %: half as large again).

**Points and the pointer.** Selected points are 16 px wide (the active one pale yellow). Unselected points show only
within 70 px of the pointer: 6 px there, growing to 12 px at the edge of their selection zone, each a see-through
disc ringed dark outside and light inside, so it shows on any background (even the grey it used to be). In a curve's insert
zone (the green dot) all of that object's points show (6 px at least) and no other object's. In a point's selection
zone the pointer becomes four small rounded triangles round an empty octagon (the point shows through); dragging a
point keeps the pointer on its centre, wherever on the point you pressed. Over a menu or panel the pointer is an arrow.

**While an object is being drawn** (2026-12-27), from the press that begins it to the click that ends it (a line or point,
an arrow, a square or rectangle, a free-hand line, G, a snip, an end being extended), no points and handles show, of any
object: no point marks, handles, ticks or insert dot, and no room round points in glitch pixels. **Tab+H** shows them, or
hides them again, before or while drawing; it is remembered (settings.json `points-while-drawing`, off at first). They are not drawn
at all then, so they are neither in the magnifier nor in recordings, whatever F6 says; everything else stays as it is
(the magnifier, names, comments, parent links, notes). Editing is not drawing: while points are dragged or inserted they
show as ever. H is Drawdoo's only while Tab is held, M only while Space is (Space+M, the mirror menu); alone they go on
to the program in front.

**Since 2026-12-01 (branch drawdoo-point-on-curve)**, where the rows below say otherwise, this holds:

- Points always lie on the curve, closed objects too. Each point has two handles, automatic (the circle through the
  point and its neighbours, guarded at hairpins) unless set by hand. Inserting a point keeps every other segment;
  F and Ctrl+F both close keeping the curve (only the closing segment is new).
- Roundness rounds a corner with an arc and can be taken back: its two would-be points show as short ticks across
  the curve (even: both sides alike, pale purple; free: each side by itself, pale orange). D and S use roundness
  (wheel), not curvature; at 1 a square is a circle, a free rectangle an ellipse, an even one a stadium.
- Keys: 1 curvature, 2 roundness (tapped: even / free; held: its bar), 3 thickness, 4 the colour panel; vkC0+1..4
  copy them from the active point; while drawing 1/2/3/4/E/R give the wheel curvature / roundness / thickness / hue
  / size / turn (2 again while the wheel rounds: even / free).
- Creating (A, LButton, S, D, Q, Z, G; extending too) goes on after the key or button is let go; an LButton click
  ends it. While drawing S / D: D / S swap square and rectangle, Shift held swaps them while held, V held with the
  wheel gives 3 to 12 points (triangle, pentagon, hexagon, polygon). F1 with Q / A / Z / S / D: what an LButton drag on
  the empty screen draws; F2 with S / D: S / D grow from a corner and Space+S / Space+D from the centre (again: back).
- LWin tapped (or held): handles of the points near the pointer show (automatic pale purple; set by hand pale orange,
  their points ringed pale orange). Drag a tip: on a smooth point (handles in line)
  the other turns with it; on a corner or pinch (automatic handles not in line) the other stays where it was, so the
  handles set by hand carry on from the automatic ones; LWin+drag: alone (broken); LWin+click on a
  point: aligned again, again: automatic; LWin+click on a tick: the corner becomes two points. LWin with a keyboard
  key still reaches Windows (Win+D, Win+Shift+S). R / E with one point selected turn / scale its handles (a rounded
  corner: E scales its roundness).
- Ticks: click selects, drag or wheel sets that side's roundness (both if even), X takes it off. Alt+X on a rounded
  corner makes it two points. LAlt or LWin with the wheel changes one side only (the side towards the pointer; D/S
  being drawn: the horizontal sides). LAlt and a quick tap of 1 / 2 / 3 / 4 / E / R puts that setting back as the
  object was made.
- Pictures: RButton menu modes Clip (default: the image on its points; with the aspect ratio free, corners dragged
  distort it), Mirror and Edge (the image stays in place; moving points shows mirrored tiles or edge pixels;
  switching to Clip bakes what shows). G draws a rectangle that becomes a picture of the screen under it when the
  click ends it (G while drawing S / D: the same, keeping its look); Space+G does it to the selected closed shape
  (squares and rectangles: Clip, other shapes: Mirror, see-through outside the shape). Ctrl+V pastes picture files,
  an image or a whole idek folder (merged) from the clipboard, else the copied points; P no longer pastes. CapsLock+P's
  picture has no border and sharp corners; pictures take border thickness only from pictures.
- Drawdoos made before this branch are not converted (they may look different or be discarded).

**Since 2026-12-02 (round 2 of the branch)**, where the rows above or below say otherwise, this holds:

- A point is curved or rounded, never both: setting its roundness sets its curvature to 0, setting its curvature
  takes its roundness off; either makes hand-set handles automatic again. The curvature stops at 0 on its way across
  and what the wheel's small steps leave near 0 is 0 (a curvature of 0.003 showed as 0.00 but kept a corner from
  rounding). D, S and G start sharp (curvature 0), so the wheel rounds them.
- LAlt with the wheel changes a point's incoming side (towards the point before it), LWin its outgoing side; D / S
  being drawn: LAlt the horizontal sides, LWin the vertical ones. A point inserted and dragged on keeps the handles
  LAlt or LWin gave it while it moves.
- Handles are drawn under the points. Selected and active points are fully opaque; every shown point has a pale
  purple ring (automatic handles) or a pale orange one (set by hand). A sharp point's handles (length 0) show as short
  stubs to pull out. On a handle's tip or a tick the pointer hides, the blue / green dots go, and it grows brighter.
- LWin+LButton, wherever it is: the selected points' hand-set handles aligned again (no longer "again: automatic").
  LWin+RButton, wherever it is: the selected points' curvature 0, their hand-set handles aligned. LAlt+drag on a
  tip: alone (broken), as LWin+drag. Ctrl+drag on a tip: held to the X or Y axis.
- Ticks: Shift+drag sets that side alone (the corner goes free), Ctrl+drag both sides alike (even); Shift / Ctrl
  before or after the press. RButton on a tick, a handle's tip or a point: its menu (even / free, roundness off, the
  corner as two points; align, automatic, a handle's length 0, sharp, smooth; on a point, for the selected points
  when it is one of them).
- 1, 2, 3, E, R tapped (let go within 250 ms, nothing moved): the bar stays, following the pointer, until a click
  (or Enter) confirms it; Esc cancels. 2 again: even / free (2 no longer switches them by itself); E again: X only
  (the pointer moves it left / right), again Y only, again both; 1, 3, R again: done. E held or tapped with Ctrl held:
  X only or Y only, by how the pointer moves (right / up: bigger).
- Notes at the top show 6 s at least (a key pressed after that hides them; the mouse does not), 12 s at most.
- Tab+Y: the selection swapped within the objects with a selected point. Ctrl+Shift+V: the copied points pasted where
  they were copied, on top. Space+M: the mirror menu (Duplicate on / off, the menu staying; X left-right or Y upside
  down, on the selected points' centre, the active point, or the pointer: 5 / 6 pressed with the pointer there).
- Space+C: a comment for the active point's object (Enter adds it, Shift+Enter a new line); comments show below the
  object's lowest point in the names' looks, stacked, three at most then "..."; Tab+C on / off; RButton on the object:
  delete them. Names and comments stay on the screen when their object is pushed off it.

**The tips bar (2026-12-02)**: while Drawdoo is on, a bar two lines high (22 px each) covers the bottom of the
screen under the pointer, taskbar included (its own window, left out of screen captures like the editing marks).
It shows the keys that matter now, the likeliest first, each in a slightly darker rounded section: keys as keycaps
(CapsLock is "Caps"), Lmouse / Mmouse / Rmouse as the top of a small mouse with that button lit, the wheel as the
same mouse with an up / down arrow; how a key is used as a dark circle with a letter (Q a quick press, H held, D
dragged; none for a plain key press); a text of at most 60 characters. What matters now: what the pointer is over
(a point, an end's or a curve's insert zone, a handle's tip, a tick) first, then what is selected, then the general
keys; while something is under way (creating, dragging, a bar, deleting, batch mode), only its keys; in a menu,
panel or text field, its keys; a leading key held with nothing under way (Space, Tab, Ctrl, Alt, Shift, vkC0, LWin,
F1, F2): only its combinations. When they do not all fit, the last section is "More on cheat sheet" (a click opens
the cheat sheet); clicks elsewhere on the bar do nothing. Menus, bars, text fields and the cheat sheet keep above it.
F3's menu (T) turns it on or off (remembered; on by default). Two lines, not three: laid out on a full-HD screen,
every context that needs "More" with two lines (the idle ones) needs it with three too, and every other context fits
in two, the readout below at its usual width (`tipsreport` in a replay script writes the numbers).

At the bar's right end (2026-12-26; the tips keep left of it):
- **The length of the curve**, in pixels, from the active point to the selected point of the same object farthest from
  it along the curve; nothing when no other point of that object is selected. The curve is the one drawn: rounded
  corners as their arcs (a rounded corner's point counts at the middle of its arc), an arrow to its tip. On a closed
  object each point is as far as the shorter way round, as Shift+LButton goes.
- **The colour under the pointer**: a square of it, its HSV ("210, 45, 80": hue 0 to 360, saturation and value 0 to
  100) and its RGB. F6's menu says what shows beside HSV (R RGB, T HEX, Y HSL, each on or off) and what **vkC0+C**
  copies as text (F HSV, G RGB, H HEX, J HSL); vkC0+C works whatever is under way and with the bar off too, and a note
  says what was copied. It is the colour programs and the drawing show there (`pixel.rs`): Drawdoo's points, menus and
  the bar itself are not in it (unless F6 puts the widgets in recordings), nor its veil, which makes white 254. Looked
  at as the pointer moves and ten times a second, on a thread of its own, since a copy of the screen waits for
  Windows' next frame (13 ms).

**Creating** (a press starts it, letting go ends it, Esc before that cancels; the wheel and Ctrl work while held)

| Key | Does |
| --- | --- |
| A or LButton | By where the pointer is: on a point (18 px, 16 px at an open object's ends; less between close points): drag to move the selected points (a point not selected yet is selected alone first). Near an open object's end (within 36 px): extend it from there; the new point and the end it grows from (a middle point now) get the curvature of the point before that end, so the line goes on as it was; the selection stays, the new point joins it. Near a curve (within 36 px): insert a point there, keeping the curve as it was as far as it can (its curvature and its neighbours' chosen again; on an open object the point is where the green dot was, on a closed one, whose points are corners outside the curve, it may go up to a quarter of the edge or 60 px away), and the pointer goes onto it; the wheel then sets its curvature. Elsewhere: a new point, or a line if you drag (a line the wheel never bent gets sharp ends, curvature 0, so extending it goes on sharp). Inside a closed shape whose points are all selected: drag it whole. New objects get their kind's defaults (F4) |
| Ctrl+LButton / Shift+LButton in an insert zone | Extend or insert with a sharp point (curvature 0) / a smooth one (curvature 1); on a point they still select (below). Ctrl+LButton elsewhere: a new line held to the X or Y axis while Ctrl is held (let go: free; again: held) |
| Space+A / Space+LButton | A new point or line wherever you are (no zones) |
| wheel (during A) | Bends the new segment: a middle point, to the left of the drawing direction for wheel up (up for a line drawn to the right), 4 % of the segment per notch. The same while extending, and while dragging an open object's end (its last segment). A point just inserted: its curvature (0.1 a notch) |
| Ctrl (pressed after the main key) | Keeps the new segment (or the moved points) on the X or Y axis; Ctrl that was part of the press (Ctrl+LButton) holds nothing until it is let go and pressed again |
| Space (pressed while drawing a new line, arrow, rectangle, square or free-hand line) | The new object follows the pointer instead of growing (the wheel still rounds a rectangle); let Space go and it grows again from there |
| 4 (while drawing a new line, arrow, rectangle or square) | Its corners switch between free and even (below) |
| 1 / 2 / 3 / E / R (tapped while drawing a new line, arrow, rectangle or square) | The wheel does that key's job on the whole new object instead: curvature of all its points / thickness, in proportion (×1.1 a notch) / hue (10° a notch; the padlock locked: saturation and value 80) / size about its centre (×1.06) / turn about its centre (5°, wheel up counterclockwise). On a line or arrow the pointer goes to the tip's new place and drawing goes on from there. The same key again: the wheel's usual job; another key: that key's job. Held while the wheel turns (rather than tapped): only for as long as it is held |
| Z | An arrow: press at the tail, let go at the head; the wheel bends it. Thickness: tail 5 %, middle 80 %, head 100 % of 4 px. The head's base curves in toward the tip (22 % of its length) and its three corners are a little rounded |
| D | A rectangle growing from its centre (rounded corners, even ones by default); wheel: rounder, all the way to a stadium (with free corners, 4: to an ellipse) |
| S | A square growing from its centre, as round as the last square (even corners); wheel up to a circle |
| Space+D / Space+S | The same, growing from the corner where you pressed |
| Q | Free-hand: drag; the stroke is smoothed (the hand's wobble, over about 6 px) and fitted to few points (within 4 px; corners kept sharp; 3 points at least, so a short stroke keeps its thick middle); thickness 1, 4, 1. This happens while you draw (2026-12-27): behind the pointer the line is already the finished one and stays as it is; only its last stretch (mostly 100 to 350 px) still follows the pointer, and is fitted on letting go. Its first point is thin from the start |

**Changing what is selected** (held popups: the bar follows the pointer sideways, letting go keeps the value, Esc puts
it back; the wheel moves along the bar; several different values show "Various" and all move by the same amount: the
pointer stops at the bar's end, and moving on only moves the values, until the last of them reaches that end)

| Key | Does |
| --- | --- |
| 1 (hold) | Curvature, -1 to 1: 1 smooth, 0 sharp, below 0 pinched: the point becomes a spike with its sides bowed in (a funnel). A closed shape's corner becomes a spike too (a square at -1 is a four-pointed star); on a straight run there is nothing to pinch. The bar's middle is 0 |
| 1 / 2 / 3 / E / R held with LButton (or A) down on points, or while extending or inserting | The wheel changes the selected points instead: curvature / thickness / the hue of their objects / size / turn about their centre (the point being extended or inserted stays under the pointer), for as long as the key is held (tapped: until tapped again). Pressed on a point and not dragged yet: it becomes a drag, so the change is one operation |
| 4 | Corners: the selected points switch between free and even (all even when one was free; one operation). Free: each side of a point rounds by its own length (a rectangle at curvature 1 is its ellipse). Even: both sides by the shorter one, so round corners look alike however long the sides are (a rectangle at curvature 1 is a stadium). New D and S shapes start even, everything else free (F4 can change that). With LButton held (points pressed, dragged, extended or inserted) or while drawing: the same, inside that operation |
| 2 (hold) | Thickness (1 to 30) |
| r (hold) / Tab+r | Rotate around their centre / around the active point (±180°, up = counterclockwise) |
| e (hold) / Tab+e | Spread from their centre / from the active point (÷3 to ×3). An object scaled whole keeps its shape (2026-12-27): its corners' roundness scales with it, here and wherever else an object is scaled (the wheel's E, a corner with the aspect ratio locked, with its parent, LAlt+E, Fit to screen); held to X or Y, each corner keeps the roundness its bar shows. Its thickness stays |
| vkC0+1 / vkC0+2 | The active point's curvature / thickness to all selected points |
| 3 | The colour panel, for the objects with a selected point (changes at once): a Line column (H, S, V, A sliders and fields, an eyedropper, DEFAULT: the kind's default colour) and, when one of them is a closed shape, an Inside column to its right (the same for the colour inside closed shapes; it starts see-through, alpha 0; alpha 0 again: nothing). S, V and A locked at 80, 80, 100 until the padlock is clicked (the inside's alpha is never locked; a new inside hue from see-through makes it opaque); the padlock stays as you leave it. The inside is drawn under the line, in every look (F5, F6 too) |
| Eyedropper (the pipette in a column) | The panel hides; a loupe beside the pointer shows the 15 x 15 pixels round it, the middle one framed, its colour written; a click takes that pixel's colour (the screen as you see it, drawings included); the arrow keys move the pointer one pixel; Esc or RButton: back to the panel |
| vkC0+3 | The active object's colour to the objects with a selected point |
| vkC0+C | The colour under the pointer copied as text (its HSV unless F6 says RGB, HEX or HSL; see the tips bar above) |
| vkC0+H | The selected points hidden (2026-12-27): their curves stay, but they show no marks, handles or ticks, nothing selects or deletes them (Ctrl+A, batch mode, a drag of X...), a line is not extended from a hidden end, and no point goes on (nor is a segment deleted) between two hidden ones. An object with every point hidden is out of the way: a press on it draws, Space-drag and Tab+A pass it by, a sticky one lets the pointer through; the menu inside a closed one still opens. With some hidden, what moves the whole object still moves them all. Pressed with no point selected: all hidden points back. No step of undo; the points say it themselves in the drawdoo (`hidden`), so it lasts over a restart |
| vkC0 (alone) | The align menu: points to the active one's X or Y, points to their average X or Y, objects to the active object's left, right, top or bottom |
| Tab+1 / Tab+2 | Objects with a selected point up / down the layer stack; a note says which layer they are on now (1 is the bottom) |
| Space (drag) | The object whose curve is nearest the pointer moves whole, whatever is selected (Space held, the pointer moved more than 8 px before any other key) |
| Space+Z | An open object becomes an arrow (its head at the end nearest the active point), or an arrow a line |
| F | Two open objects with an end selected each: joined (the name of the one with the active point). Otherwise the active point's object is closed, its points moved out (corners lie outside a closed curve) until each corner's arc passes where the open curve went through the point. Ctrl+F: closed with the points where they are (the curve moves in) |
| n or F2 / Space+N or Insert | Rename the active point's object / the file (typing in your keyboard layout, accents included). F2 waits while the magnifier is on (N renames) |
| F1 (alone) | The magnifier on / off (since 2026-12-04): a circle round the pointer, what is under it (programs and the drawing) enlarged, following the pointer; only a view (clicks and drawing happen at the pointer, the pixel under it framed). While it is on: F2 held + Wheel its size, F3 held + Wheel its zoom (F2's rename and F3's menu wait until it is off). Default 260 px across, 2.5 times (80 to 900 px, 1.25 to 12 times); its pixels stay square from 2 times on. Size and zoom are remembered (prefs.json `magnifier`); it goes off with Drawdoo. Drawn in the editing layer: left out of screen captures and recordings. Its copy of the screen is taken as the pointer moves and 25 times a second (`MAG_REFRESH`); the editing layer itself (points, menus) is not in it. F1 with Q / A / Z / S / D still chooses what an LButton drag draws |
| Tab+H | Points and handles show / hide while an object is being drawn (hidden at first; see "While an object is being drawn" above) |
| Tab+N | Names on / off. While on, every object with a selected point shows its name above it (and hides it when nothing of it is selected): in the drawing (so in recordings), the object's colour on a rounded box of the same hue, 80 % opaque, its value 40 away. Remembered between runs |
| F4 | Settings of new objects (see "Settings of new objects" below) |
| F5 | The looks, a menu (2026-12-04; F5 again closes it): D default (smooth strokes), G glitch pixels, S scribbles. Glitch pixels: the drawing becomes glitchy flat-colour pixels instead of smooth strokes: a pixel grid as wide as the stroke (3 px at least; a stroke no wider than a pixel is one pixel thick), some pixels in an offset colour (cyan, magenta, yellow on white), some stretched or turned, small ones sprinkled round a fifth of them, two to five pixels away (the glitter), see-through ones at the edges, a dark shadow under each. An arrow's head (its base, from barb to barb, twice as long as a smooth arrow's): finer pixels filling its outline, ringed by a dark pixel outline, a cyan and a magenta copy split off its sides, and the shaft's pixels calm near it. Points get room round them (the pixels under and 3 px round each shown point are left out: on your screen only, never while a recodoo records). Decided by a hash of each grid cell, so they stay put while an object stands still. Remembered between runs |
| F6 | What screen recordings, the magnifier and snips show, a menu in sections (2026-12-04; F6 again closes it; see "Recordings, the magnifier and snips"): 1 Record Mindoo, 2 Record Drawdoo; Q W E its objects, widgets, magnifier recorded; A S D the magnifier shows objects, widgets, Mindoo's widgets; Z X C V snips hold objects, widgets, magnifier, Mindoo's widgets; and the tips bar's colour (2026-12-26): R T Y RGB, HEX, HSL shown beside HSV, F G H J what vkC0+C copies (HSV, RGB, HEX, HSL). A switch keeps the menu open. Scribbles (F5's S): the drawing becomes a pencil sketch: faint, smooth tries a long way along the curve and one confident line along it (twice the weight, nearly opaque), every stroke tapered at both ends and varying in width, with a paper grain tied to the screen; thicker objects get more strokes, darker ones, and several confident passes; where the stroke thins (a free-hand line's ends, an arrow's tail) the bundle closes in and thins, down to a small point at thickness 1. An arrow's head is a V without a base, its corner one sharp, thick, pointed line. Remembered between runs |

**Selecting**: LButton a point (only it, unless it was selected already), Ctrl+LButton (in or out of the selection),
Shift+LButton (the points from the active one to it, the short way round, added), Ctrl+A (all), Alt+A or Alt+LButton
(on a point: that point only; elsewhere: none), Alt+Q (only the active object's selected points remain selected),
Tab+MButton (all of the objects with a selected point), Tab+LButton or Tab+A (every point of the object nearest the
pointer, and nothing else), Tab+wheel (grow / shrink along the objects).

**Deleting**: X, MButton or Delete deletes the selected points, or only the unselected point under the pointer (the
selection stays); keep it held and drag to delete every point the pointer crosses. With Space, the same for segments:
the one nearest the pointer, and every one the drag crosses; a point left without a segment goes too, and an open
object may split in two. A closed object cut open becomes an open one along the same curve. With Alt (Alt+X,
Alt+MButton, Alt+Delete) the points are dissolved instead: taken out with their neighbours still joined, whose curvature
is chosen again to keep the curve as close as it can to what it was. Shift+X held with the wheel: down dissolves the active object's least
useful point (the one whose going changes the curve least; the ends stay), one a notch; up brings the last one back
(never more than it had); pressed and let go without the wheel, nothing. One operation when let go.
A free-hand line stays smooth: its sharp corners are left as they are and its other points keep curvature 0.5 or more.

**Batch mode (C)**: a circle around the pointer (wheel: its size). Held: A select, Q deselect, X delete points, Alt
dissolve points, S delete segments, for everything the circle passes over. Only Esc (leaves batch mode only), C,
Ctrl+Z and Ctrl+Shift+Z work besides.

**Other**: Ctrl+Z / Ctrl+Shift+Z (or Ctrl+Y) undo / redo, Ctrl+C / Ctrl+V copy and paste the selected points (runs of
them become new objects, pasted centred on the pointer), F1 the magnifier (below), F3 a menu: open an idek, save it as
a new one, import an idek, drawdoos or pictures, the recent ideks (R: the 100 changed last, newest first; the wheel
scrolls; a click, or Up / Down and Enter, opens one; F1 until 2026-12-04), the tips bar (Windows dialogs; Drawdoo lets the keyboard and mouse go while one is open, its pins
too; since 2026-12-04 each dialog opens in front of Drawdoo's windows with the focus, and they stay below it).
RButton clicked (not dragged): a menu for the object under the pointer, or for the empty screen. While a menu is
open every key is Drawdoo's, so each item's letter chooses it (L and H too). Every menu's items have short labels, their
name and their state ("Clip (on)", "Aspect ratio: locked", "Tips bar: On", short key hints such as "(Tab+1)" kept);
what an item does shows in a tooltip beside the menu while the pointer is over it (since 2026-12-04).

**Every object's menu** (2026-12-03, as pictures had): *Aspect ratio: locked / free* (L; free at first): locked, a
dragged point (a corner) scales the whole object from the opposite side of its bounds, the dragged point leading (the
larger of its two stretches wins), instead of distorting it. *Parent new objects here: On / Off* (P): new objects
drawn on it become its children: their first point inside a closed shape's outline, or within an open object's bounds
(16 px round them); the topmost such object wins, then the topmost picture with it on (as before). In the file:
`lock_aspect` and `parent_here` on the object, written only when on (pictures keep theirs in `picture`).

The cheat sheet says what each key does without leaving room for two readings (for example Alt+Q: "Only the active
object's selected points remain selected").

Names: an object is named by what it was when made and its number in the file: point-1, line-2, arrow-3,
rectangle-4, ellipse-5, square-6, circle-7, free-8. An ellipse made smaller stays "ellipse".

## Round 7 (2026-12-01): ideks, pictures, parenting, settings of new objects

Naming: Drawdoo is the app; a drawdoo is a file of drawings.

**Ideks.** An idek is a folder in the drawdoos folder (`O:\Mindoos\Drawdoos\<idek>\`) holding drawdoos (`<name>.draw` +
`.draw.tcore`) and pictures (`pictures\`), with `_idek\id.json` naming the drawdoo that opens with it. New ideks are `idek-#####`
(`.last-idek-number`); a new one's folder appears with its first save, and an idek left with nothing goes. Space+N or
Insert: rename the drawdoo (D) or the idek (I). Import (F3): another idek's drawdoos' objects and pictures, drawdoo
files' objects (their pictures copied), picture files; imported objects get new numbers, their parent links kept. No
file is kept open: snapshots are written to a temporary file and moved over (written in place if a reader holds it).

**Pictures.** P pastes a clipboard image (PNG or bitmap) or picture files copied in Explorer: each a picture object (kind
"picture") at its pixel size (shrunk to fit 90 % of the screen), centred on the pointer, the file copied into the
idek's `pictures\`, and where it came from kept in `picture.source` (the copied file's path; for a copied image the
clipboard's FileNameW, the `<img src>` or SourceURL of copied web content, or UniformResourceLocatorW). A picture is a
rectangle with even corners (curvature 0.08) and a border (its colour, thickness); its image fills it under the border
in every look. Its padlocks (RButton): aspect ratio and rotation locked at first, scale and position free: corners
dragged resize it from the opposite corner (from its centre if its position is locked), moves and turns follow the
padlocks, its corners are never deleted alone. Parent new objects here: new objects drawn on it become its children.
Fit to screen (since 2026-12-04 as the aspect-ratio padlock says): locked, as large as fits the screen it is on (the
whole screen, taskbar included) keeping the ratio it is shown at, centred, touching two opposite edges; free, stretched
over the whole screen. Not turned; the other padlocks don't hold it back. Selectable off: Drawdoo acts as if it were not
there (clicks pass, Ctrl+A skips it, its points show only within their zone, where RButton brings its menu back);
turned on again, all its padlocks lock. The colour panel's Picture column: hue 0-1 (0.5 unchanged), saturation and
value 0-2 (1 unchanged), as Blender's Hue/Saturation/Value node, and opacity. In the drawdoo file: `picture` (file,
w, h, padlocks, hsv, opacity, source), looks_like "a picture (pictures/x.png, 800 x 600 pixels, from ...) shown ...",
and each child of a picture gets `derived.in_picture`: its points in the picture's own pixels (exact whatever the
picture's place, size and turn). CapsLock+D (CapsLock+P until 2026-12-03): the screen as a picture covering the
desktop, the bottom layer, not selectable, new objects parented to it.

**Parenting.** T: the objects with a selected point become children of the active point's object (centre to centre;
one parent each, never an object's own ancestor). A parent moved, turned or scaled whole takes its children along
exactly; a parent whose shape changed takes them by its centre. Alt+T: the selected objects lose their parent and
children. Tab+T: the dotted lines (editing layer only) on or off; grey, grey-green with bigger dots when the parent has
the active point. Files: `parent` on the child; `derived.parent_name`.

**Settings of new objects (F4).** A kind is what an object was created as. Stored per kind: rectangles, squares and
pictures: thickness and curvature (averages of all points), colour (and inside), corners (even when at least half
are); lines and free-hand lines: thickness of the ends and of the middle points, colour; arrows: start, middle and
head thickness and curvature, colour; points: nothing. "All points" counts as "middle points" across kinds; a setting
an object does not store is left. A new object starts from its kind's defaults; with 3 on for its kind (default on) it
copies the last altered or created object of its kind; with 4 on (default on) the last altered or created object of
any kind, as far as both store the setting (a picture that is not selectable is not counted). 1 / 2: the active
object's settings as its kind's defaults / every kind's (hover: a note when copying would overwrite them). The slider
varies each new colour from the kind's last colour. R twice: everything as Drawdoo came.

**Also.** The wheel while dragging several points (or one middle point): their curvature (one line end: its segment
bends). Ctrl pressed while drawing D or S: only the width or only the height changes (held to the axis from where Ctrl
went down). Align menu: Z centre of the selected objects on the active point, X on the active object's centre. Whole
objects never go more than half off the screen (their centre stays on it) when moved, turned, spread or aligned.
Recodoos: Mindoo looks for drawdoos in idek folders too, logs the active window's place and size whenever they change
(Drawdoo's own windows never count), and keeps Drawdoo's layers out of its window list.

## Files

All of them are in Umodo's file formats: JSON, with one object per line in files that only grow. Umodo-Core's folder
`formats/` has a page for each, with examples and schemas: `draw.md` (drawdoos), `track.md` (histories and records),
`kinds.md` (what Drawdoo notes down), `settings.md`, `idek.md`. Files of versions before that (`drawdoo-#####.json`,
`.ops.jsonl`, `events.jsonl`, `state.json`, `config.yaml`, `prefs.json`, `idek.json`) are not read any more, and stay as
they are.

In an idek's folder, `O:\Mindoos\Drawdoos\<idek>\` (another drawdoos folder: `folder` in the settings):

- `drawdoo-#####.draw`: the drawing now. Objects in layer order, each with its `id`, `name`, `points` (`[x, y]`, or an
  object if a point has more to say: width, curve, handles, even corners), color and fill (`#rrggbb`, `#rrggbbaa`), and
  `looks`: what it looks like ("a circle 120 across", "a stadium 400 x 160 (a rectangle with fully rounded ends)",
  ", filled", "centred at (812, 440)"), its area, center, size and length. `points-at`: the window and the UI Automation
  element under a closed shape's centre, an arrow's head, a line's ends and middle (looked up right after it was drawn
  or moved).
- `drawdoo-#####.draw.tcore`: its history, one line per step: when, who, what was done (drew, moved, deleted-points,
  colour ...), only what it changed, and the pointer's path for drags and free-hand lines. Undo and redo are steps too;
  "targets" steps (by `app:drawdoo`) say what an object points at.
- `pictures\`: the images of its pictures.
- `_idek\id.json`: which idek it is, and which drawdoo opens with it.

Another program, or an AI by hand, may change a drawdoo while it is open here. What it did is joined when Drawdoo saves
or opens the file, and becomes a step of the history ("unknown" if the other left none). Ctrl+Z takes back your own steps
first, and only what they changed. An object without an id or a name gets one. Drawdoo saves in the background, since a
disk that was asleep needs seconds to wake up.

Numbers: one more than the highest ever given (`.last-drawdoo-number`). A new file gets its number and file when its first
operation is saved; leaving a file with nothing on it deletes it, or moves it to `.deleted\` if it has a history.

`%LOCALAPPDATA%\Umodo\Drawdoo\`: `drawdoo.exe`, `drawdoo.log`, and

- `settings.json`: the settings that are different from how Drawdoo comes (below).
- `tracks\<device>\drawdoo\draw.view\<month>.jsonl`: what Drawdoo shows, a line whenever it changes: on, shown, the
  drawdoo, the folder, names, the look, a recording, and `covers`: the pictures that show now, each with its object, what
  it is ("screen": CapsLock & d's, only while Drawdoo is on, "snip", "picture"), its place on the screen and its image
  file; Mindoo's recodoo looks at the programs behind them. The last line is how it is now.
- `tracks\<device>\drawdoo\draw.selection\<month>.jsonl`: whenever the selection changes while Drawdoo is on (at most
  every 150 ms), which object has the active point (id, name, the point, counted from 0) and how many points of each
  object are selected. Mindoo uses it for "this shape".

### Settings

`settings.json` holds them under `set`: `{"umodo": "settings/1", "of": "drawdoo", "set": {"names": true, "zones/select": 18}}`.
It is read when Drawdoo starts, and written when F4, F5, F6 or a key changes something. A setting that can't be read is
named in `drawdoo.log`, and stays as it is in the file.

| Setting | What it is |
|---|---|
| `folder` | Where the ideks with drawdoos lie |
| `hide-for` | Programs that hide Drawdoo and turn it off while they are in front: `["Taskmgr.exe"]` |
| `look-up-targets` | Look up what shapes point at |
| `rehook-seconds` | How often the hooks are set again while Drawdoo is on: 5 |
| `names`, `parent-lines`, `tips` | Whether they are shown |
| `points-while-drawing` | Tab+H: points and handles show while an object is being drawn |
| `pointer-color/rgb`, `pointer-color/hex`, `pointer-color/hsl` | F6: how the tips bar writes the color under the pointer, besides HSV |
| `pointer-color/copy` | What vkC0+C copies: "hsv", "rgb", "hex" or "hsl" |
| `look` | "none", "glitch", "scribbles" |
| `color/locked` | The padlock of the color panel |
| `zones/select`, `zones/select-end`, `zones/extend`, `zones/curve`, `zones/show`, `zones/circle` | How near the pointer has to be, in pixels, to select a point, one at an open end, to extend, to insert on a curve, to show points; and the circle of the batch keys |
| `bar-height`, `handle-step` | The bars of the popups; how far one notch of the wheel moves a handle |
| `free/tolerance`, `free/smoothing` | Free-hand lines |
| `magnifier/size`, `magnifier/zoom` | F1 |
| `record/…`, `magnifier/…`, `snip/…` | F6: `drawdoo`, `objects`, `widgets`, `magnifier`, `mindoo` |
| `new/<kind>` | F4, per kind: `color`, `fill`, `width`, `width-ends`, `width-start`, `width-head`, `curve`, `curve-start`, `curve-head`, `roundness`, `even` |
| `new/vary`, `copies/any`, `copies/<kind>` | F4: vary the colors; whether the "copy" keys also set how new objects are |
| `keys/lmouse`, `keys/s-from-corner`, `keys/d-from-corner` | What an LButton drag draws; from where S and D draw |

## Recordings, the magnifier and snips (F6, 2026-12-04)

Every screen recorder (Mindoo's ffmpeg, OBS, Windows' own) copies the screen as Windows composes it: a window is in
all of them or in none (`SetWindowDisplayAffinity`, WDA_EXCLUDEFROMCAPTURE). So Drawdoo keeps what it shows in
windows of its own, each in or out of recordings as F6 says (`drawdoo_edit::capture`):

- **Objects**: the drawing window. **Widgets**: the editing window (points, handles, menus, toasts, the cheat sheet,
  parenting lines, and since this round the names and comments, which stay on it while Drawdoo is off) and the tips
  bar; what is hidden on the screen is hidden in recordings too (as the points and handles are while drawing: Tab+H). **Magnifier**: F1's magnifier, a window of its own,
  beside the pointer while it is recorded (on it, its window would be in the screen it copies: it would magnify
  itself).
- Defaults, as before the menu: objects recorded, widgets and magnifier not; the magnifier shows the objects; a snip
  is the screen alone; Mindoo's widgets out of recordings.
- **Record Drawdoo** off: none of Drawdoo's windows in recordings, and the items under it greyed and counted as off.
- **A switch takes effect from the next frame on**, recording or not: nothing pauses and what was recorded stays as it
  was (tested with Desktop Duplication: the editing marks left a running recording and came back with the switch).
- **The magnifier** copies the screen as recordings see it, then adds the objects and widgets recordings leave out if
  it is to show them. What is recorded can't be taken out of that copy, and a window left out of recordings can't be
  copied (`PrintWindow` gives black, tested): the menu greys those items, with "(recorded)" / "(not recorded)".
  Mindoo's widgets in the magnifier always follow Record Mindoo.
- **Snips** copy the screen without any of Drawdoo's windows (they step out of the screen copy for 80 ms, as before:
  a recording misses the recorded ones for that instant), then add the drawing, the widgets and the magnifier as F6
  says, never the snip's own frame and marks. Mindoo's widgets step into or out of the copy for that moment (Mindoo's
  command 33). A snip that starts a snip idek keeps the drawing that was open on the screen while it is drawn (its
  window's picture), so a snip can hold it.
- **Other programs** set and read these with command 30 (lParam = mask << 16 | values over the 11 bits, in the order
  record, rec_objects, rec_widgets, rec_magnifier, mag_objects, mag_widgets, mag_mindoo, snip_objects, snip_widgets,
  snip_magnifier, snip_mindoo; the answer: all 11 now, plus bit 15). Mindoo's recodoo menu has the same settings
  (its Recording button). Drawdoo asks Mindoo with its commands 31 (running, recorded) and sets Record Mindoo with 30.
- `G` (a picture of the screen under an object) and CapsLock & d leave all of Drawdoo's windows out, then put them
  back as set (until this round the drawing and editing windows came back *into* every copy afterwards: the editing
  marks were in recordings after the first G or snip).

## Mindoo

During a recodoo session (`C:\Users\Anon\speech2text-claude`, `python\recodoo\drawdoo.py`):
- The drawing window is in the screen recording; the points, menus and popups are not (they are in a window left out
  of screen capture). Since 2026-12-04 F6 (or Mindoo's recodoo menu) chooses: see "Recordings, the magnifier and
  snips". Plain strokes for the recording only while the drawing is recorded.
- The video never shows the artistic looks (F5, F6): `capture.py` asks Drawdoo's state with command 20 (a recodoo
  records) five times a second, and first waits until Drawdoo has drawn plain strokes (state bit 128) before the screen
  recorder starts. For 2.5 s after each ask Drawdoo shows plain strokes, to you too (a window cannot show you art and
  the recorder plain strokes without the plain ones showing under the art); command 21 after the recorder stopped
  brings the look back at once. Xplaindoo (later) will not send it, so its videos keep the look.
- `capture.py` asks Drawdoo for its state five times a second (`drawdoo.jsonl` in the session). Clicks while it is on
  are drawing ("dd": 1), with no UI Automation lookup. Drawdoo's keys never reach the capture (its hooks swallow them).
- `process.py` copies the session's operations (`drawdoo-ops.jsonl`), each file as it was when the session ended
  (`drawdoos\`, from `drawdoo.exe --describe <file> --until <ms> --out <file>`), writes `drawdoos.md` (the drawings
  and what they point at), adds ✏️ lines to the timeline, takes a frame as each shape is finished, and leaves the
  drawing clicks out. AI1 is told how to read them.
- "✏️ active: circle-4 (point 2 of 4)" timeline lines (and a list in `drawdoos.md`) say which drawing had the active
  point and when, from the `selection` events (the last one before the session too): the point marks are not in the
  recording, so this is how AI1 knows what "this shape" meant.

## How it works

- **Hooks** (`hooks.rs`): on a thread of their own. While on they swallow every key, button and wheel turn and hand
  them to the main thread; pointer moves pass (and are handed over too), except while a popup bar is held or a point
  is dragged: then moves are swallowed too and handed over as distances (in the hook the cursor is still where it was,
  and the move's point is not yet confined to the screen: `pt - GetCursorPos()`), and Drawdoo puts the pointer itself
  (on the bar, held at its end; on the dragged point's centre). A move let through just before that began can land
  after Drawdoo put the pointer, so it puts it back. Keys sent by other programs pass (AutoHotkey's
  Send). A key going up whose going down was swallowed is swallowed, even after Drawdoo went off; a key Windows holds
  down already passes, its repeats and its going up too (never half a key press: see "Never locked out"). If the main thread
  doesn't answer for 3 s, the hooks let everything through; a panic ends the process (which removes them). Hooks set
  last are called first, so they are set again on each activation, on AutoHotkey's hello (Master's auto-execute,
  `DD_Send(0)`, after each reload; again 0.5 s and 2 s later) and every 5 s while on.
- **Windows** (`layers.rs`): two layered windows over the whole desktop, never activated. The drawing window carries
  an alpha-1 veil while Drawdoo is on (the mouse goes to it; the cursor is a cross); otherwise it is click-through.
  For a UI Automation lookup the veil is click-through for a moment.
- **Drawing less** (the lag after the second round): the screen is drawn at most every 7 ms; a pointer moving over
  empty screen draws nothing (only near unselected points, which grow and shrink with its distance); the drawing
  layer has its own version (`draw_version`), so selecting points no longer redraws every stroke (unless names are
  on); the cheat sheet is laid out once. A layer is drawn before it is shown (CapsLock & g no longer flashes the
  previous file).
- **Drawing** (`render.rs`, Skia on the processor): each stroke is one path, the union of its sample circles and the
  hulls between them (a see-through stroke is not darker where it crosses itself), with a thin edge: value 30 around
  objects of value 50 or more, 70 around darker ones, same hue and saturation. Everything that doesn't change during
  a gesture is kept as a picture; only the changed part is drawn again.
- **Commands**: message 0x8541 to the window of class `Drawdoo` (0 hello, 1 on/off, 2/3 CapsLock & h down/up, 4 new
  file, 5 on, 6 off, 7 hide, 8 show, 9 quit, 10 the state as the reply, 11 the cheat sheet, 12 glitch on, 13 the
  looks off, 14 glitch switched, 15 scribbles on, 16 scribbles switched, 20 a recodoo records (the state as the
  reply; plain strokes for 2.5 s), 21 the recording ended, 22 a recodoo's recording changed, 23 the screen as a picture
  under everything (CapsLock & d), 24 the snip, the RButton down (LWin & RButton), 25 its RButton let go); the state
  goes to AutoHotkey as 0x8542 (bits: 1 on, 2 shown, 4 peeking, 8 has objects, 16 glitch, 32 names, 64 scribbles, 128
  plain strokes shown for a recording, 256 pictures cover something: `covers` in `draw.view`). 30 what recordings, the magnifier and snips show (lParam mask << 16 | values;
  answered at once: see "Recordings, the magnifier and snips"). 90 (`--test` only): the main thread stops for lparam ms (the guard's test);
  91 / 92 (`--test` only): the hooks go as if Windows had removed them (92: and can't be set again).
  `drawdoo.exe --cmd N [--ahk L]` hands N (and lparam L) to the running one.
- **The guard** (`guard.rs`, a thread of its own): Task Manager in front, another virtual desktop (from the registry,
  told of each change), the main thread silent for 3 s: the layers cloaked (`DWMWA_CLOAK`); the emergency key
  (`RegisterHotKey`, with and without a Windows key, and the hooks while they swallow Ctrl / Shift / Alt); input going
  by the hooks while on (`GetLastInputInfo` newer than their last call for 1.5 s): set again, then off.

## Building and testing

```
cargo test --workspace                           # geometry, glitch pixels, scribbles, every gesture (183 tests)
pwsh -File install.ps1                           # release build, install, restart
target\release\drawdoo.exe --replay script.txt --shots <dir> --dir <data> --app-dir <dir>
```

`--replay` feeds a script to the editor without the hooks (`drag L 200 200 500 200`, `down d` / `up d`, `wheel 3`,
`circle q 600 750 120`, `key 3`, `key f5`, `press L`, `type text`, `delta 0 -40`, `cheat`, `artistic` (glitch switched),
`scribbles` (switched), `recording on` / `recording off`, `shot name`, `cursorshot name 1.5`,
`lookups`, `wait 300`, `clipboard on`: snips and *Copy image* reach the real clipboard, off otherwise) and saves both layers over
four backgrounds. `--test` makes the hooks take only input marked 0x0D0DD00D (the user's own keys and clicks pass).
`DRAWDOO_DEBUG=1` logs the pointer's relative moves and warps, and the keys and buttons handed over, to drawdoo.log.
Testing the installed one live with marked input (`SendInput` with `dwExtraInfo` 0x0D0DD00D): `SetCursorPos` moves
reach no low-level hook (move with `SendInput`, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE, or Drawdoo learns the place
only from the next button); the editing and pins layers are left out of screen captures (menus, points, the veil
never show in a screenshot: check the log, the tracks and the drawdoo file instead); `--replay` with `down ctrl`,
`key v`, `up ctrl` pastes what is on the clipboard (put it back afterwards). The eyedropper copies the screen with
BitBlt without CAPTUREBLT (layered windows come along on a composed desktop; CAPTUREBLT can make the pointer
flicker); `DRAWDOO_CAPTUREBLT=1` adds it. Replay keys also take `up`, `down`, `left`, `right` and `4`.
`tools\clipboard_test.py` checks snips, *Copy image* and pasting against the real clipboard (saved and put back).
The emergency key in a test: `--test` with `DRAWDOO_EMERGENCY_SCOPE=<folder>` ends only programs in that folder (a
copy of ping.exe named AutoHotkeyDummy.exe stands in for AutoHotkey). Keys sent in one burst through AutoHotkey's
remaps can leave Ctrl / Shift / Alt down for Windows: pause between them and check `GetAsyncKeyState` afterwards.

Not done yet: one pair of windows per screen (one pair covers the whole desktop now; sizes follow the scale of the
screen under the pointer), taking the focus when a program run as administrator is in front
(its keys don't reach the hooks; the mouse still works), an input method for Chinese or Japanese in rename fields.
