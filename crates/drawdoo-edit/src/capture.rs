//! What screen recordings, F1's magnifier and the snips show of Drawdoo (and of Mindoo): F6's menu, and Mindoo's
//! recodoo menu, which sets them through Drawdoo's command 30 (2026-12-04).
//!
//! How each one works (the host, drawdoo\src\main.rs):
//! - Recordings: every recorder (Mindoo's, OBS, Windows' own) copies the screen as Windows composes it, so a window
//!   is in all of them or in none (`SetWindowDisplayAffinity`, WDA_EXCLUDEFROMCAPTURE). Drawdoo's objects, its
//!   widgets (points, handles, menus, names, comments, parenting lines, the tips bar) and its magnifier are each in
//!   windows of their own, in or out of recordings as set here; Mindoo does the same with its own widgets. A switch
//!   takes effect from the next frame on, recording or not: nothing pauses, and what was recorded stays as it was.
//! - The magnifier copies the screen the same way, so it sees what recordings see, and Drawdoo adds its own objects
//!   and widgets that recordings leave out when they are to show in it. What recordings show can't be taken out of
//!   the copy, and a window left out of recordings can't be copied (`PrintWindow` gives black; tested 2026-12-04):
//!   those items are fixed by the recording settings (`mag_forced`).
//! - Snips copy the screen without any of Drawdoo's windows (they are left out for that moment, as before), then add
//!   the objects, widgets and magnifier wanted; Mindoo is asked to show or hide its widgets for that moment.
//!
//! "Record Drawdoo" off leaves Drawdoo out of everything: the items under it are greyed and count as off.

use serde::{Deserialize, Serialize};

/// The settings (kept in prefs.json as "capture"). Defaults: as Drawdoo was before the menu (objects recorded,
/// widgets and magnifier not; the magnifier shows the objects; snips are the screen alone).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Capture {
    pub record: bool,
    pub rec_objects: bool,
    pub rec_widgets: bool,
    pub rec_magnifier: bool,
    pub mag_objects: bool,
    pub mag_widgets: bool,
    pub mag_mindoo: bool,
    pub snip_objects: bool,
    pub snip_widgets: bool,
    pub snip_magnifier: bool,
    pub snip_mindoo: bool,
}

impl Default for Capture {
    fn default() -> Capture {
        Capture {
            record: true,
            rec_objects: true,
            rec_widgets: false,
            rec_magnifier: false,
            mag_objects: true,
            mag_widgets: false,
            mag_mindoo: false,
            snip_objects: false,
            snip_widgets: false,
            snip_magnifier: false,
            snip_mindoo: false,
        }
    }
}

/// The bits of command 30 (and of its answer), in this order.
pub const BITS: [&str; 11] = [
    "record",
    "rec_objects",
    "rec_widgets",
    "rec_magnifier",
    "mag_objects",
    "mag_widgets",
    "mag_mindoo",
    "snip_objects",
    "snip_widgets",
    "snip_magnifier",
    "snip_mindoo",
];

impl Capture {
    fn fields(&mut self) -> [&mut bool; 11] {
        [
            &mut self.record,
            &mut self.rec_objects,
            &mut self.rec_widgets,
            &mut self.rec_magnifier,
            &mut self.mag_objects,
            &mut self.mag_widgets,
            &mut self.mag_mindoo,
            &mut self.snip_objects,
            &mut self.snip_widgets,
            &mut self.snip_magnifier,
            &mut self.snip_mindoo,
        ]
    }

    pub fn bits(&self) -> u32 {
        let mut c = *self;
        c.fields().iter().enumerate().fold(0, |b, (i, f)| b | ((**f as u32) << i))
    }

    /// The bits in `mask` set from `values` (command 30: lParam = mask << 16 | values).
    pub fn set_bits(&mut self, mask: u32, values: u32) {
        for (i, f) in self.fields().into_iter().enumerate() {
            if mask & (1 << i) != 0 {
                *f = values & (1 << i) != 0;
            }
        }
    }

    /// Flips one setting by its bit (the menus).
    pub fn toggle(&mut self, bit: usize) {
        if let Some(f) = self.fields().into_iter().nth(bit) {
            *f = !*f;
        }
    }

    pub fn get(&self, bit: usize) -> bool {
        self.bits() & (1 << bit) != 0
    }

    // --- what each one comes to ---------------------------------------------------------------------------

    pub fn objects_recorded(&self) -> bool {
        self.record && self.rec_objects
    }

    pub fn widgets_recorded(&self) -> bool {
        self.record && self.rec_widgets
    }

    pub fn magnifier_recorded(&self) -> bool {
        self.record && self.rec_magnifier
    }

    /// Whether the magnifier shows Drawdoo's objects (recorded ones always: they are in the screen it copies).
    pub fn mag_shows_objects(&self) -> bool {
        self.record && (self.rec_objects || self.mag_objects)
    }

    pub fn mag_shows_widgets(&self) -> bool {
        self.record && (self.rec_widgets || self.mag_widgets)
    }

    /// The magnifier items the recording settings decide: (bit, the value they make it) for the objects and the
    /// widgets while recorded, and Mindoo's widgets always (`mindoo`: Mindoo runs, and its widgets are recorded).
    pub fn mag_forced(&self, bit: usize, mindoo: Option<bool>) -> Option<bool> {
        match bit {
            4 if self.objects_recorded() => Some(true),
            5 if self.widgets_recorded() => Some(true),
            6 => Some(mindoo.unwrap_or(false)),
            _ => None,
        }
    }

    pub fn snip_objects(&self) -> bool {
        self.record && self.snip_objects
    }

    pub fn snip_widgets(&self) -> bool {
        self.record && self.snip_widgets
    }

    pub fn snip_magnifier(&self) -> bool {
        self.record && self.snip_magnifier
    }

    pub fn snip_mindoo(&self) -> bool {
        self.record && self.snip_mindoo
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_go_and_come_back() {
        let c = Capture::default();
        assert_eq!(c.bits(), 0b000_0001_0011);
        let mut d = Capture { record: false, ..Default::default() };
        d.set_bits(c.bits() | (1 << 10), c.bits() | (1 << 10));
        assert!(d.record && d.snip_mindoo && d.rec_objects && !d.rec_widgets);
        // Only the masked bits change.
        let mut e = Capture::default();
        e.set_bits(1 << 2, u32::MAX);
        assert!(e.rec_widgets && e.rec_objects && !e.rec_magnifier);
        e.toggle(2);
        assert!(!e.rec_widgets);
        assert!(e.get(1) && !e.get(2));
    }

    #[test]
    fn record_drawdoo_off_turns_the_rest_off() {
        let c = Capture { record: false, snip_objects: true, mag_widgets: true, ..Default::default() };
        assert!(!c.objects_recorded() && !c.mag_shows_objects() && !c.mag_shows_widgets() && !c.snip_objects());
    }

    #[test]
    fn recorded_things_are_always_in_the_magnifier() {
        let c = Capture { mag_objects: false, ..Default::default() };
        assert!(c.mag_shows_objects());
        assert_eq!(c.mag_forced(4, None), Some(true));
        assert_eq!(c.mag_forced(5, None), None);
        assert_eq!(c.mag_forced(6, Some(true)), Some(true));
        let w = Capture { rec_objects: false, mag_objects: false, ..Default::default() };
        assert!(!w.mag_shows_objects());
        assert_eq!(w.mag_forced(4, None), None);
    }

    #[test]
    fn old_prefs_read_as_the_defaults() {
        let c: Capture = serde_json::from_str("{\"rec_widgets\": true}").unwrap();
        assert!(c.rec_widgets && c.record && c.rec_objects && c.mag_objects);
    }
}
