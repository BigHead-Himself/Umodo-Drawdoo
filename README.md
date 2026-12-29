# Umodo-Drawdoo

**Drawdoo**, a main app of [Umodo](https://github.com/BigHead-Himself/Umodo-Core): first-party, its own process.
Draw points, lines, arrows, shapes, free-hand lines and pictures over the screen with the keyboard and mouse, saved as
drawdoos an AI can read (Mindoo's recodoos use them).

| Folder | What |
|---|---|
| `crates/drawdoo` | The Windows program: hooks, see-through windows, Skia drawing, files, UI Automation lookups. Its README is the manual. |
| `crates/drawdoo-edit` | How drawdoos are drawn and edited by hand: geometry, gestures, undo and redo, looks, the descriptions for an AI reader. No Windows code, no Skia. |
| `crates/drawdoo-app` | Drawdoo as a main app of Umodo (`umodo-drawdoo.exe`): the areas Board, Boards and Recordings in Umodo's windows, with the same editor, on every system. It starts `drawdoo.exe`, which draws over the whole screen, on Windows only. |
| `tools/` | The feasibility tests before it, and explorations. |
| `install.ps1` | Release build, installed as `%LOCALAPPDATA%\Umodo\Drawdoo\drawdoo.exe` (AutoHotkey starts it there). |

The drawdoo data, its log and its files are **draw-core**, a core service in Umodo-Core (`crates/draw-core`), which
other apps use to read and write drawdoos too. The file formats themselves, shared by all of Umodo, are its crate
`umodo-formats`, described in its folder `formats/`. Drawdoo pins one commit for both in `Cargo.toml` (`rev`). To work on
both repositories at once, without changing any file:

```
cargo --config 'patch."https://github.com/BigHead-Himself/Umodo-Core".draw-core.path="<Umodo-Core>/crates/draw-core"' --config 'patch."https://github.com/BigHead-Himself/Umodo-Core".umodo-formats.path="<Umodo-Core>/crates/umodo-formats"' build
```

To move the pin, change the commit in `Cargo.toml` and at both crates in `Cargo.lock` by hand, then build with
`--locked`: `cargo update -p draw-core` also re-resolved `syn` here (2026-12-03, and again 2026-12-26) and broke Skia's
build, which needs `bindgen` with `syn 3`.

```
cargo test --workspace
pwsh -File install.ps1 [-NoBuild] [-NoStart]
```

draw-core is fetched from the private Umodo-Core repository with git itself (`.cargo/config.toml`,
`git-fetch-with-cli`), so it uses your GitHub login.

History: built 2026-11-29 in the Umodo repository (`crates/drawdoo`, `crates/drawdoo-core`); moved here with its
history on 2026-12-03, when its data and files became draw-core.

BigHead™ name and images © BigHead-Himself, all rights reserved.

## In Umodo

`pack.ps1 -To <main folder> -Pack <umodo-pack.exe>` puts the app into Umodo's main folder
(`packages/apps/main/drawdoo/<version>`), with `drawdoo.exe` beside it. Without that program, a Drawdoo that is
installed on its own is used for free mode.

- A board is a drawdoo, a page of notes and what was recorded about it. A drawdoo opens in a pane, a window or a box of a
  space, and Umodo's menus, hotkeys and doos reach all of its commands.
- Drawdoos of a home are in `your-stuff/Base/Drawdoos`; the settings of the app have more folders.
- Known gaps: free mode's own switches can't be seen from Umodo yet, there is no context for "something is drawn just
  now", and free mode is only there on Windows.
