# Drawdoo feasibility tests (2026-11-29)

Throwaway research crate for the Drawdoo plan (`C:\WORKSPACE\N-ALL\UMOD\Drawdoo.md`). The evaluation that uses
these results is `C:\WORKSPACE\N-ALL\UMOD\Drawdoo - evaluation.md`. This crate is standalone: it is not a member
of the Umodo workspace.

Build it with the workspace's target folder, so the Skia that is already built there is used again:

```
cd C:\WORKSPACE\UMOD\tools\drawdoo-feasibility
set CARGO_TARGET_DIR=C:\WORKSPACE\UMOD\target
cargo build
..\..\target\debug\drawdoo-feasibility.exe [geom] [bench] [window] [input] [text]   (no argument: all)
```

The results go to `results\results.json`, and the pictures to `results\`.

| Test | What it checks |
|---|---|
| `geom` | The shape model, free-hand fitting, hit testing, how much of the screen the insert zones cover, and two pictures: `shapes.png` and `visibility.png`. In the model, a closed object's points are corners outside the curve, and each corner is one conic arc; an open object's points are on the curve. |
| `bench` | Drawing 60 objects with Skia on the processor, at full HD and 4K. |
| `window` | A full-screen see-through window (`UpdateLayeredWindow`): time per frame, for the whole screen and for a dirty part only. Whether Mindoo's screen recording (ddagrab, gdigrab) shows it, and whether a window hidden from capture is left out. Whether a nearly invisible veil (alpha 1/255) catches the mouse. |
| `input` | Drawdoo's low-level hooks against AutoHotkey's. It runs a separate test script (`results\ahk-hook-test.ahk`), not Master. It checks who sees a key first, swallowing, what happens after AutoHotkey reloads, and raw input (what Mindoo's capture uses) for swallowed keys and clicks. It only sends its own marked events, on key codes no keyboard has. A bottom hook stops all of them, so no program receives them, and the user's own input is never touched. |
| `text` | Typing with the user's layouts (US, US-International, ABNT2, dead keys included) from virtual keys, the way a hook would. |

Code: `src/geom.rs` (the model and fitting, no system code), `src/render.rs` (Skia), `src/win.rs` (Windows),
`src/main.rs` (the tests).
