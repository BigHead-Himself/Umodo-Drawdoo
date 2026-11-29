# Drawdoo: status

Built 2026-11-29 (persist-m session). The user's request: "I've added decisions to
`C:\WORKSPACE\N-ALL\UMOD\Drawdoo - evaluation.md` in parenthesis. Proceed with making Drawdoo now and wire it up to
recodoos from Mindoo." README.md here has every key, the files and how Mindoo uses them.

Branch `drawdoo` of `C:\WORKSPACE\UMOD` (from `prototype-flexible-ui`). Not mine, left alone: the modified `STATUS.md`
at the root (a table reformat), `.obsidian/`, `Untitled.md`, `tools/bench-*`.

## Done and tested

- `drawdoo-core`: 31 tests (geometry, cutting and joining, history, every gesture as input events).
- `drawdoo`: a replay test with screenshots of both layers (lines, extend + wheel, arrow, rectangle -> ellipse,
  square, free-hand, thickness popup, colour panel, align menu, hover dots, undo/redo, UI Automation targets); a live
  hook test in `--test` mode (marked A drew a point at the pointer, X deleted it, Ctrl+Z, Esc off and hidden).
- AutoHotkey (5 files backed up in `Other AHK\![Discard Line]\* [2026-11-29] [05-39-49-028].ahk`): the 9 app-specific
  CapsLock & d/f/g commented out, Drawdoo's keys in Master, DD_* in Functions, /iLib check passed, Master reloaded.
  Injected CapsLock & d / f / g went through AutoHotkey to a test instance: on/off, hide/show, peek, new file.
- Mindoo (backup `speech2text-claude\.old\2026-11-29 before drawdoo\`): `recodoo\drawdoo.py`, capture.py,
  process.py, prompts\recodoo-ai1.md, README. Tested on a synthetic session with real Drawdoo files.
- Installed: `%LOCALAPPDATA%\Umodo\Drawdoo\drawdoo.exe` (release), running; data in `O:\Mindoos\Drawdoos`.

## Not tested

- A real keyboard and mouse with Drawdoo on (the hooks were tested with marked, sent input; physical input takes the
  same path). A real recodoo session with drawings (the processing was tested on a synthetic one).
- Several screens, mixed scaling, a program run as administrator in front.

## Decisions taken without asking (the user should know)

- Curve insert zone 28 px (the decision said 24-32); extremity zone 70 px; selection zone min(16, 40 % of the
  distance to the neighbour), at least 3 px.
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

## Next

- One window pair per screen; names on screen (a toggle); focus fallback for administrator windows.
- Curator and Ideator hosting `drawdoo-core`.
