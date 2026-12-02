//! Drawdoo's core: everything but the operating system and the pixels.
//!
//! - `geom`: the shape model as plain math. Closed objects have their points
//!   outside the curve (each corner one conic arc, so a rectangle at full
//!   curvature is its exact ellipse); open objects have their points on the
//!   curve. Flattening, stroke outlines, arrow heads, free-hand fitting, and
//!   turning a cut closed curve into on-curve points.
//! - `model`: files, objects and points, and how objects split, join and open.
//! - `ops`: the history as operations with the objects before and after.
//! - `editor`: every key and gesture of the plan (`N-ALL\UMOD\Drawdoo.md`),
//!   fed with input events, giving back what to show and what the host must do.
//! - `describe`: what an object looks like, in words, for the AI reading it.
//! - `glitch`: the glitch look's pixels (F5: flat-colour boxes with glitches).
//! - `scribble`: the scribbles look's pencil strokes (F6).
//! - `tips`: the tips bar's hints (the keys that matter now).
//!
//! Coordinates are physical screen pixels (or the pixels of an image, later);
//! sizes from the plan are full-HD pixels, multiplied by the screen's scale.

pub mod describe;
pub mod editor;
pub mod geom;
pub mod glitch;
pub mod model;
pub mod ops;
pub mod scribble;
pub mod stored;
pub mod tips;
