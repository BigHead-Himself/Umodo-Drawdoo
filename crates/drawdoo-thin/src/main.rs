//! drawdoo-thin (research, 2026-12-04): Drawdoo as a thin app of the core, over its standard input and output.
//!
//! The core hands it input events (it owns no hooks and no windows); Drawdoo's editor (drawdoo-edit) runs on its
//! own copy of the drawdoo; every object an event changed goes to the core as canonical shapes (`canon`):
//! `Preview` while a gesture is under way, `Put` when it ends (with `commit` when the editor saved). Its point
//! marks go as an `Overlay` of meshes it makes itself (so their colours are Drawdoo's, not the core's). After
//! each event it says `Done`. A `Snapshot` from the core (at the start, or to resync) replaces its copy:
//! objects come back from their shapes' `ext` (`canon::restore`); shapes another app made are counted, left to
//! the core to draw.
//!
//! Test hooks: the character U+F8FF freezes it for 3 s; U+F8FE makes it panic (dies).

use draw_core::mesh::{Mesh, Tex, rgba8};
use draw_core::model::{Doc, Id, Space};
use draw_core::service::{FromApp, InputEv, MenuItem, PROTOCOL, ToApp, wire};
use drawdoo_edit::canon;
use drawdoo_edit::editor::{Art, Btn, Config, Editor, Effect, Input, PointState};
use drawdoo_edit::model::Object;
use std::collections::HashMap;
use std::io::{BufReader, BufWriter, Write};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

struct App {
    doc: String,
    editor: Option<Editor>,
    /// Objects as last sent with `Put`.
    sent: HashMap<Id, Object>,
    order: Vec<Id>,
    overlay_key: u64,
    foreign: usize,
}

fn input_of(ev: InputEv) -> Option<Input> {
    Some(match ev {
        InputEv::Key { vk, down } => Input::Key { vk, down },
        InputEv::Button { b, down } => Input::Button {
            b: match b {
                1 => Btn::R,
                2 => Btn::M,
                3 => Btn::X1,
                4 => Btn::X2,
                _ => Btn::L,
            },
            down,
        },
        InputEv::Move { x, y } => Input::Move { x, y },
        InputEv::Wheel { notches } => Input::Wheel { notches },
        InputEv::Char(c) => Input::Char(c),
    })
}

/// The ids of an object's shapes (its curve, and its arrow head's).
fn shape_ids(o: &Object) -> [Id; 2] {
    [o.id, canon::head_id(o.id)]
}

/// A disc as a triangle fan.
fn disc(m: &mut Mesh, c: [f64; 2], r: f64, col: [f32; 4]) {
    let c8 = rgba8([col[0] * col[3], col[1] * col[3], col[2] * col[3], col[3]]);
    let centre = m.v([c[0] as f32, c[1] as f32], c8);
    let n = 14;
    let first = m.vertices.len() as u32;
    for k in 0..n {
        let a = k as f64 / n as f64 * std::f64::consts::TAU;
        m.v([(c[0] + r * a.cos()) as f32, (c[1] + r * a.sin()) as f32], c8);
    }
    for k in 0..n as u32 {
        m.tri(centre, first + k, first + (k + 1) % n as u32);
    }
}

impl App {
    fn snapshot(&mut self, doc: String, drawing: draw_core::shape::Drawing) {
        let mut d = Doc::new(1, doc.clone(), now_ms(), Space::default());
        self.foreign = 0;
        for s in &drawing.shapes {
            match canon::restore(s) {
                Some(o) => d.objects.push(o),
                None => {
                    if s.ext.get("drawdoo").is_none() && !s.name.ends_with("(head)") {
                        self.foreign += 1;
                    }
                }
            }
        }
        let max_o = d.objects.iter().map(|o| o.id).max().unwrap_or(0);
        let max_p = d.objects.iter().flat_map(|o| o.points.iter().map(|p| p.id)).max().unwrap_or(0);
        d.ids.next_object = max_o + 1;
        d.ids.next_point = max_p + 1;
        self.sent = d.objects.iter().map(|o| (o.id, o.clone())).collect();
        self.order = d.objects.iter().flat_map(shape_ids).collect();
        let mut e = Editor::new(d, Vec::new(), Config::default());
        e.now = now_ms();
        self.editor = Some(e);
        self.doc = doc;
    }

    /// Handles one input event; returns the messages it causes.
    fn input(&mut self, ev: InputEv) -> Vec<FromApp> {
        let mut out = Vec::new();
        let Some(e) = self.editor.as_mut() else { return out };
        if let InputEv::Char(c) = ev {
            if c == '\u{F8FF}' {
                std::thread::sleep(std::time::Duration::from_secs(3));
                return out;
            }
            if c == '\u{F8FE}' {
                panic!("test: Drawdoo crashes");
            }
        }
        let Some(inp) = input_of(ev) else { return out };
        e.now = now_ms();
        e.input(inp);
        let mut saved = false;
        for eff in e.effects.drain(..) {
            if eff == Effect::Saved {
                saved = true;
            }
        }
        // What changed since the last Put.
        let mut changed: Vec<&Object> = Vec::new();
        for o in &e.doc.objects {
            if self.sent.get(&o.id) != Some(o) {
                changed.push(o);
            }
        }
        let live: std::collections::HashSet<Id> = e.doc.objects.iter().map(|o| o.id).collect();
        let removed: Vec<Id> = self.sent.keys().filter(|id| !live.contains(id)).flat_map(|id| [*id, canon::head_id(*id)]).collect();
        let order: Vec<Id> = e.doc.objects.iter().flat_map(shape_ids).collect();
        let busy = e.busy() || e.creating();
        if std::env::var("DRAWDOO_THIN_DEBUG").is_ok() && !changed.is_empty() {
            for o in &changed {
                let prev = self.sent.get(&o.id);
                let why = match prev {
                    None => "new".to_string(),
                    Some(p) => {
                        let a = serde_json::to_string(p).unwrap_or_default();
                        let b = serde_json::to_string(o).unwrap_or_default();
                        let i = a.bytes().zip(b.bytes()).position(|(x, y)| x != y).unwrap_or(0);
                        format!("differs at {i}: {}", &b[i.saturating_sub(30)..(i + 30).min(b.len())])
                    }
                };
                eprintln!("send {} ({}): {why}", o.id, if busy { "preview" } else { "put" });
            }
        }
        if !changed.is_empty() || !removed.is_empty() || order != self.order {
            // Previews leave out Drawdoo's own model (ext): only kept shapes need it.
            let preview = busy && removed.is_empty();
            let shapes: Vec<_> = changed.iter().flat_map(|o| canon::shapes(o, 1.0, !preview, None)).collect();
            if preview {
                out.push(FromApp::Preview { doc: self.doc.clone(), shapes });
            } else {
                let order_msg = if order != self.order { Some(order.clone()) } else { None };
                let commit = if saved { e.history.ops.last().map(|op| op.note.clone()).or(Some("changed".into())) } else { None };
                out.push(FromApp::Put { doc: self.doc.clone(), shapes, removed, order: order_msg, commit });
                for o in changed {
                    self.sent.insert(o.id, o.clone());
                }
                self.sent.retain(|id, _| live.contains(id));
                self.order = order;
            }
        }
        // Point marks: every point of the active object, and points near the pointer.
        let mut marks: Vec<([f64; 2], f64, u8)> = Vec::new();
        if let Some(a) = e.active().and_then(|id| e.doc.get(id)) {
            for p in &a.points {
                let st = match e.point_state(p.id) {
                    PointState::Active => 2,
                    PointState::Selected => 1,
                    _ => 0,
                };
                marks.push(([p.x, p.y], 8.0, st));
            }
        }
        for (_, p, d) in e.near_points() {
            marks.push(([p.x, p.y], d / 2.0, 0));
        }
        let mut h: u64 = 1469598103934665603;
        for (p, r, st) in &marks {
            for v in [p[0], p[1], *r, *st as f64] {
                h = (h ^ v.to_bits()).wrapping_mul(1099511628211);
            }
        }
        if h != self.overlay_key {
            self.overlay_key = h;
            let mut m = Mesh::new(Tex::None);
            for (p, r, st) in &marks {
                disc(&mut m, *p, r + 1.0, [0.1, 0.1, 0.1, 0.9]);
                let col = match st {
                    2 => [1.0, 0.95, 0.6, 1.0],
                    1 => [0.85, 0.85, 0.85, 1.0],
                    _ => [0.6, 0.6, 0.6, 0.8],
                };
                disc(&mut m, *p, *r, col);
            }
            out.push(FromApp::Overlay { meshes: if m.is_empty() { Vec::new() } else { vec![m] } });
        }
        out
    }
}

fn main() {
    let stdin = std::io::stdin();
    let mut rd = BufReader::with_capacity(1 << 16, stdin.lock());
    let stdout = std::io::stdout();
    let mut wr = BufWriter::with_capacity(1 << 16, stdout.lock());
    let _ = wire::write(&mut wr, &FromApp::Hello { protocol: PROTOCOL, app: "drawdoo".into() });
    let mut app = App { doc: String::new(), editor: None, sent: HashMap::new(), order: Vec::new(), overlay_key: 0, foreign: 0 };
    loop {
        let msg: ToApp = match wire::read(&mut rd) {
            Ok((m, _)) => m,
            Err(_) => break,
        };
        match msg {
            ToApp::Welcome { .. } => {}
            ToApp::Snapshot { doc, drawing, .. } => {
                app.snapshot(doc.clone(), drawing);
                let _ = wire::write(&mut wr, &FromApp::Open { doc });
                // What the core's Hotkeys and Menus apps do for Drawdoo: the keys it takes while it owns the
                // input (here one test key), and its looks menu (F5 today, drawn by Drawdoo itself).
                let _ = wire::write(&mut wr, &FromApp::Keys { vks: vec![0x97], text: false });
                let items = vec![
                    MenuItem { label: "Plain".into(), command: "look.none".into(), key: Some('d') },
                    MenuItem { label: "Glitch".into(), command: "look.glitch".into(), key: Some('g') },
                    MenuItem { label: "Scribbles".into(), command: "look.scribbles".into(), key: Some('s') },
                ];
                let _ = wire::write(&mut wr, &FromApp::Menu { id: "drawdoo.looks".into(), items });
            }
            ToApp::Command { seq, name } => {
                let t = Instant::now();
                if let Some(e) = app.editor.as_mut() {
                    match name.as_str() {
                        "look.none" => e.set_art(Art::None),
                        "look.glitch" => e.set_art(Art::Glitch),
                        "look.scribbles" => e.set_art(Art::Scribbles),
                        _ => {}
                    }
                }
                let us = t.elapsed().as_secs_f64() * 1e6;
                if wire::write(&mut wr, &FromApp::Done { seq, us }).is_err() {
                    return;
                }
            }
            ToApp::Input { seq, ev } => {
                let t = Instant::now();
                let msgs = app.input(ev);
                for m in &msgs {
                    if wire::write(&mut wr, m).is_err() {
                        return;
                    }
                }
                let us = t.elapsed().as_secs_f64() * 1e6;
                if wire::write(&mut wr, &FromApp::Done { seq, us }).is_err() {
                    return;
                }
                let _ = wr.flush();
            }
            ToApp::Changed { .. } => {
                // Another app's change: the core draws it; this research client does not edit others' shapes.
                app.foreign += 1;
            }
            ToApp::Rejected { what } => {
                eprintln!("rejected: {what}");
            }
        }
    }
}
