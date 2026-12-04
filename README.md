# Umodo-Drawdoo

**Drawdoo**, a main app of [Umodo](https://github.com/BigHead-Himself/Umodo-Core): first-party, its own process.
Draw points, lines, arrows, shapes, free-hand lines and pictures over the screen with the keyboard and mouse, saved as
drawdoos an AI can read (Mindoo's recodoos use them).

| Folder | What |
|---|---|
| `crates/drawdoo` | The Windows program: hooks, see-through windows, Skia drawing, files, UI Automation lookups. Its README is the manual. |
| `crates/drawdoo-edit` | How drawdoos are drawn and edited by hand: geometry, gestures, undo and redo, looks, the descriptions for an AI reader. No Windows code, no Skia. |
| `tools/` | The feasibility tests before it, and explorations. |
| `install.ps1` | Release build, installed as `%LOCALAPPDATA%\Umodo\Drawdoo\drawdoo.exe` (AutoHotkey starts it there). |

The drawdoo data, its log and its files are **draw-core**, a core service in Umodo-Core (`crates/draw-core`), which
other apps use to read and write drawdoos too. Drawdoo pins a release of it in `Cargo.toml`
(`tag = "draw-core-v<version>"`); to work on both at once, point `draw-core` at a local checkout of Umodo-Core for a
while (`path = "C:/WORKSPACE/UMOD/crates/draw-core"`), then pin the new tag.
To move the pin, change the tag in `Cargo.toml` and draw-core's commit in `Cargo.lock` by hand, then build
with `--locked`: `cargo update -p draw-core` also re-resolved `syn` here once (2026-12-03) and broke Skia's build.

```
cargo test --workspace
pwsh -File install.ps1 [-NoBuild] [-NoStart]
```

draw-core is fetched from the private Umodo-Core repository with git itself (`.cargo/config.toml`,
`git-fetch-with-cli`), so it uses your GitHub login.

History: built 2026-11-29 in the Umodo repository (`crates/drawdoo`, `crates/drawdoo-core`); moved here with its
history on 2026-12-03, when its data and files became draw-core.

BigHead™ name and images © BigHead-Himself, all rights reserved.
