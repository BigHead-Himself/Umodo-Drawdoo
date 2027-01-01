//! What of Drawdoo and Mindoo shows in recordings of the screen, in snips, and in the magnifier. The program of free mode
//! keeps what is Drawdoo's, and the one that records keeps whether Mindoo's windows are recorded.

use crate::free;
use drawdoo_edit::capture::{BITS, Capture};
use umodo_sdk::color::theme;
use umodo_sdk::node::Group;
use umodo_sdk::parts::{seg, toggle};
use umodo_sdk::ui::Ui;

/// All switches of Drawdoo's.
const ALL: usize = (1 << BITS.len()) - 1;

/// What the two programs say. None: that one doesn't run.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Now {
    pub drawdoo: Option<Capture>,
    /// Recordings show Mindoo's windows.
    pub mindoo: Option<bool>,
}

impl Now {
    pub fn ask() -> Now {
        let read = |bits: usize| {
            let mut c = Capture::default();
            c.set_bits(ALL as u32, bits as u32);
            c
        };
        Now { drawdoo: free::ask(free::cmd::CAPTURE, 0).map(read), mindoo: free::mindoo(free::cmd::MINDOO_RECORDED, 0).filter(|a| a & 1 != 0).map(|a| a & 2 != 0) }
    }

    /// Hands over what is different from `was`. It holds from the next picture on, also in a recording that runs.
    fn tell(&self, was: &Now) {
        if let (Some(new), Some(old)) = (self.drawdoo, was.drawdoo) {
            let (new, changed) = (new.bits() as usize, (new.bits() ^ old.bits()) as usize);
            if changed != 0 {
                let _ = free::ask(free::cmd::CAPTURE, (changed << 16 | new & ALL) as isize);
            }
        }
        if let Some(on) = self.mindoo.filter(|_| self.mindoo != was.mindoo) {
            let _ = free::mindoo(free::cmd::RECORD_MINDOO, on as isize);
        }
    }
}

/// The table, and what is above it if something doesn't run. It says what is chosen for Drawdoo, as far as free mode runs.
pub fn show(ui: &mut Ui) -> Option<Capture> {
    let mut now = Now::ask();
    let was = now;
    if now.drawdoo.is_none() {
        ui.faint(if free::there() { "Free mode doesn't run, so nothing of Drawdoo can be recorded now." } else { "Free mode, and with it recordings of it, are only there on Windows so far." });
        ui.add_space(4.0);
    }
    table(ui, &mut now);
    now.tell(&was);
    // Another program can change it too, such as free mode's own menu.
    ui.ctx().request_repaint_after_secs(0.5);
    now.drawdoo
}

/// Whether Mindoo's windows are recorded: a switch of Mindoo's, beside those of `BITS`.
const MINDOO: &str = "mindoo";

const COLUMNS: [(&str, &str, &str); 4] = [
    ("Drawdoo", "objects", "What is drawn"),
    ("Drawdoo", "widgets", "Points, handles, menus, names, comments and the tips bar, as they show on the screen"),
    ("Drawdoo", "magnifier", "What is under the pointer, larger (F1)"),
    ("Mindoo", "windows", "Its window beside the mouse, what was opened from it, and its tooltips"),
];

const ROWS: [(&str, &str, &str, [&str; 4]); 3] = [
    ("video", "Recordings", "Recordings of the screen, made with any program", ["rec_objects", "rec_widgets", "rec_magnifier", MINDOO]),
    ("crop", "Snips", "Pieces that are cut out of the screen", ["snip_objects", "snip_widgets", "snip_magnifier", "snip_mindoo"]),
    ("search", "The magnifier shows", "It copies the screen as recordings see it. What is recorded is always in it", ["mag_objects", "mag_widgets", "", "mag_mindoo"]),
];

/// The hues of the two apps, as their tabs have them.
const HUES: [f32; 2] = [265.0, 330.0];

/// Why a switch can't be used now.
fn why(now: &Now, name: &str) -> &'static str {
    let of_mindoo = name.ends_with(MINDOO);
    match now.drawdoo {
        _ if of_mindoo && now.mindoo.is_none() => "The program of Mindoo that records doesn't run",
        _ if name == "mag_mindoo" => "As in recordings: the magnifier copies the screen as they see it",
        None => "Free mode doesn't run",
        Some(c) if !c.record && !of_mindoo => "Nothing of Drawdoo is recorded",
        Some(_) => "It is recorded, so it is in what the magnifier copies",
    }
}

const NAMES: f32 = 150.0;
const ONE: f32 = 72.0;
const TOP: f32 = 28.0;
const HEADS: f32 = 40.0;
const ROW: f32 = 28.0;

fn cell(ui: &mut Ui, wide: f32, high: f32, f: impl FnOnce(&mut Ui)) {
    ui.group(Group::default().how("center").wide(wide).high(high), f);
}

/// A block for what belongs to each of the two, with a row for each of `ROWS`.
pub fn table(ui: &mut Ui, now: &mut Now) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.gap(0.0, 0.0);
            ui.add_space(TOP + HEADS + 8.0);
            for (icon, title, about, _) in &ROWS {
                ui.group(Group::default().how("row").wide(NAMES).high(ROW), |ui| drop(ui.ent(icon, title).tip(about)));
            }
        });
        seg().raised().tint(HUES[0]).show(ui, |ui| {
            ui.vertical(|ui| {
                ui.gap(0.0, 0.0);
                let mut record = now.drawdoo.is_some_and(|c| c.record);
                ui.group(Group::default().how("row").high(TOP), |ui| {
                    ui.add_enabled_ui(now.drawdoo.is_some(), |ui| {
                        let r = toggle::check(ui, &mut record, "Record Drawdoo");
                        r.tip(if now.drawdoo.is_some() { "All of Drawdoo in recordings, snips and the magnifier, as chosen below. Off: nothing of it" } else { why(now, "record") });
                    });
                });
                if let Some(c) = &mut now.drawdoo {
                    c.record = record;
                }
                columns(ui, now, 0..3, record);
            });
        });
        seg().raised().tint(HUES[1]).show(ui, |ui| {
            ui.vertical(|ui| {
                ui.gap(0.0, 0.0);
                cell(ui, ONE, TOP, |ui| drop(ui.label("Mindoo")));
                columns(ui, now, 3..4, now.mindoo.is_some());
            });
        });
    });
}

fn columns(ui: &mut Ui, now: &mut Now, which: std::ops::Range<usize>, on: bool) {
    let t = theme();
    ui.horizontal(|ui| {
        ui.gap(0.0, 0.0);
        for (of, what, about) in &COLUMNS[which.clone()] {
            cell(ui, ONE, HEADS, |ui| {
                ui.styled(of, t.small(), t.c.muted).tip(about);
                ui.styled(what, t.small(), if on { t.c.text } else { t.c.muted }).tip(about);
            });
        }
    });
    for (_, _, _, switches) in &ROWS {
        ui.horizontal(|ui| {
            ui.gap(0.0, 0.0);
            for name in &switches[which.clone()] {
                // The magnifier doesn't show itself.
                cell(ui, ONE, ROW, |ui| if name.is_empty() { drop(ui.styled("–", t.small(), t.c.faint)) } else { switch(ui, now, name) });
            }
        });
    }
}

fn switch(ui: &mut Ui, now: &mut Now, name: &str) {
    let (on, can) = now.shows(name);
    ui.add_enabled_ui(can, |ui| {
        let mut is = on;
        let r = ui.push_id(name, |ui| toggle::check(ui, &mut is, "")).inner;
        if r.changed() {
            now.turn(name, is);
        }
        if !can {
            r.tip(why(now, name));
        }
    });
}

impl Now {
    /// Whether this switch is on, and whether it can be used.
    pub fn shows(&self, name: &str) -> (bool, bool) {
        let Some(b) = BITS.iter().position(|b| *b == name) else { return (self.mindoo.unwrap_or(false), self.mindoo.is_some()) };
        let (on, can) = self.drawdoo.unwrap_or_default().shows(b, self.mindoo);
        (on && (self.drawdoo.is_some() || name == "mag_mindoo"), can && self.drawdoo.is_some())
    }

    /// Somebody has clicked it.
    pub fn turn(&mut self, name: &str, on: bool) {
        match BITS.iter().position(|b| *b == name) {
            Some(b) => if let Some(c) = &mut self.drawdoo { c.toggle(b) },
            None => self.mindoo = Some(on),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(record: bool, mindoo: Option<bool>) -> Now {
        Now { drawdoo: Some(Capture { record, rec_objects: false, rec_widgets: false, ..Default::default() }), mindoo }
    }

    fn usable(now: &Now) -> Vec<&'static str> {
        ROWS.iter().flat_map(|r| r.3).filter(|n| !n.is_empty() && now.shows(n).1).collect()
    }

    #[test]
    fn record_drawdoo_is_about_drawdoo_only() {
        assert_eq!(usable(&all(true, Some(false))), ["rec_objects", "rec_widgets", "rec_magnifier", MINDOO, "snip_objects", "snip_widgets", "snip_magnifier", "snip_mindoo", "mag_objects", "mag_widgets"]);
        assert_eq!(usable(&all(false, Some(false))), [MINDOO, "snip_mindoo"]);
        assert_eq!(usable(&all(true, None)).len(), 8);
        // Without free mode, there is still what is Mindoo's.
        assert_eq!(usable(&Now { drawdoo: None, mindoo: Some(true) }), [MINDOO]);
        assert!(usable(&Now::default()).is_empty());
    }

    #[test]
    fn each_switch_turns_only_itself() {
        for name in ROWS.iter().flat_map(|r| r.3).filter(|n| !n.is_empty()) {
            let was = all(true, Some(false));
            let (mut now, (on, can)) = (was, was.shows(name));
            if !can {
                continue;
            }
            now.turn(name, !on);
            assert_ne!(now, was, "{name}");
            match BITS.iter().position(|b| *b == name) {
                Some(b) => assert_eq!((now.drawdoo.unwrap().bits() ^ was.drawdoo.unwrap().bits(), now.mindoo), (1 << b, was.mindoo), "{name}"),
                None => assert_eq!((now.drawdoo, now.mindoo), (was.drawdoo, Some(true))),
            }
        }
    }
}
