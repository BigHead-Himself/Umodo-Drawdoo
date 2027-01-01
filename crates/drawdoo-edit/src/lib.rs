//! Drawdoo's editing: everything but the operating system and the pixels. (Until 2026-12-03 `drawdoo-core`,
//! in the Umodo repository; the drawdoo data and files then went to the core service draw-core, in
//! Umodo-Core, which this crate builds on.)
//!
//! - `geom` (draw-core's): the shape model as plain math. Closed objects have their points
//!   outside the curve (each corner one conic arc, so a rectangle at full
//!   curvature is its exact ellipse); open objects have their points on the
//!   curve. Flattening, stroke outlines, arrow heads, free-hand fitting, and
//!   turning a cut closed curve into on-curve points.
//! - `model`: files, objects and points (draw-core's data), and how objects split, join and open.
//! - `ops`: the history as operations with the objects before and after (draw-core's records), undo and redo.
//! - `editor`: every key and gesture of the plan (`N-ALL\UMOD\Drawdoo.md`),
//!   fed with input events, giving back what to show and what the host must do.
//! - `capture`: what recordings, the magnifier and snips show of Drawdoo and Mindoo (F6).
//! - `describe`: what an object looks like, in words, for the AI reading it.
//! - `glitch`: the glitch look's pixels (F5: flat-colour boxes with glitches).
//! - `readout`: the colour under the pointer and the length of the curve, at the tips bar's right end (F6).
//! - `store`: the files of the drawdoo that is open, and of its space.
//! - `scribble`: the scribbles look's pencil strokes (F6).
//! - `tips`: the tips bar's hints (the keys that matter now).
//! - `written`: the keys of text fields.
//!
//! Coordinates are physical screen pixels (or the pixels of an image, later);
//! sizes from the plan are full-HD pixels, multiplied by the screen's scale.

pub mod capture;
pub mod describe;
pub mod editor;
pub mod freehand;
/// The curves are draw-core's: every app draws drawdoos with them.
pub use draw_core::geom;
pub mod glitch;
pub mod keys;
pub mod lend;
pub mod model;
pub mod ops;
pub mod readout;
pub mod scribble;
pub mod store;
pub mod stored;
pub mod tips;
pub mod tools;
pub mod written;
