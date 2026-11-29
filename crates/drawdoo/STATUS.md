# Drawdoo: status and handoff

Started 2026-11-29 (persist-m). The user's request: "I've added decisions to `C:\WORKSPACE\N-ALL\UMOD\Drawdoo - evaluation.md`
in parenthesis. Proceed with making Drawdoo now and wire it up to recodoos from Mindoo."

Branch `drawdoo` of `C:\WORKSPACE\UMOD` (from `prototype-flexible-ui`). Not mine, leave alone: the modified `STATUS.md` (a
table reformat), `.obsidian/`, `Untitled.md`, `tools/bench-*`.

## Plan of work

1. `crates/drawdoo-core`: geometry (from `tools/drawdoo-feasibility`), model (`cut` / `join`), ops + history (undo/redo
   as ops), editor (every key of the plan + the decisions), describe (derived fields). **Written, compiling now.**
2. `crates/drawdoo` (Windows): hook thread (swallow while active; CapsLock and keys while it is held pass to AHK;
   ups of swallowed downs swallowed; watchdog; re-hook every few seconds and on AHK's hello), two layered windows
   (drawing = recorded, with the alpha-1 veil while active; editing = WDA_EXCLUDEFROMCAPTURE, click-through), Skia
   render with base + dirty rects, store (folder, numbering `.last-drawdoo-number`, snapshot + `.ops.jsonl`,
   events.jsonl, state.json), message window class `Drawdoo` (msg 0x8541 commands, 0x8542 state to AHK), UIA
   targets (worker thread; veil click-through during the lookup).
3. Mindoo (`C:\Users\Anon\speech2text-claude`): capture.py polls Drawdoo's state (drawdoo.jsonl in the session,
   no UIA lookups at clicks while active), process.py adds ✏️ timeline lines, frames at stroke ends, copies the
   session's ops + snapshots, AI1 prompt section.
4. AHK: back up, comment out the 9 CapsLock & d/f/g bindings ("; Commented for implementing Drawdoo."), Master
   CapsLock & d/f/g + OnMessage(0x8542) + DD_Send(0) hello; DD_* in Functions; check with /iLib; reload via WMI.
5. Tests, README, memory, commit + push the branch.

## Decisions taken without asking (tell the user)

- Data folder: `O:\Mindoos\Drawdoos` (config `%LOCALAPPDATA%\Umodo\Drawdoo\config.yaml`); exe installed to
  `%LOCALAPPDATA%\Umodo\Drawdoo\drawdoo.exe`.
- Curve insert zone 28 px (decision said 24-32); extremity zone stays 70 px; selection zone min(16, 40 % of the
  distance to the neighbour), at least 3 px.
- Space+A always starts a new object (ignores selection zones too).
- Handle emulation: wheel up = to the left of the drawing direction, 4 % of the segment per notch.
- Rotation: up = counterclockwise. "Align ... on X axis" = the points get the same X (as Blender).
- New D/S/ellipse shapes: all 4 corners selected (drag inside moves them); lines, arrows, free lines: only the
  last point selected.
- Arrow preset base 4 px: tail max(1, 5 %), middle 80 %, head 100 %. Space+Z on a 2-point line adds a middle point.
- Point deletion splits open objects; leftovers stay as lone points. Space+X drops points left without a segment.
  Batch S keeps middle points, drops extremities (closed objects' corners left alone are dropped).
- Closed -> open: arcs become on-curve points ~15 degrees apart (exact within a pixel); open -> closed (F) keeps
  the points as corners.
- Empty files: deleted when moving to another file if they never had an operation; with history but no objects
  they move to `.deleted\` (Mindoo may still need their log).
