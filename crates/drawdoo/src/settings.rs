//! Drawdoo's settings, kept in `settings.json` in its folder (`settings/1`, one of Umodo's file formats): only those that
//! are different from how they come. Changes made in Drawdoo (F4, F6, Space+N ...) are written there at once; those made
//! in the file are read when it starts. The README lists them all.

use draw_core::form::{color_text, read_color};
use drawdoo_edit::capture::Capture;
use drawdoo_edit::editor::{Art, Config, Defaults, Editor, Group, Magnifier, Stored};
use drawdoo_edit::readout::{ColorFormat, Readout};
use drawdoo_edit::stored::Make;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use umodo_formats::doc::{Access, File};
use umodo_formats::types::own;

/// What is kept between runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Where the drawdoos are kept.
    pub folder: String,
    pub select_radius: f64,
    pub select_radius_end: f64,
    pub extend_zone: f64,
    pub curve_zone: f64,
    pub show_zone: f64,
    pub handle_step: f64,
    pub bar_height: f64,
    pub batch_radius: f64,
    pub fit_tolerance: f64,
    pub free_smoothing: f64,
    /// Seconds between setting the hooks again while active.
    pub rehook_seconds: f64,
    /// Look up what shapes point at (window, UI element).
    pub targets: bool,
    /// While one of these programs is the window in front, Drawdoo hides and turns off (Task Manager always does).
    pub hide_for: Vec<String>,
    pub names: bool,
    pub look: Art,
    pub color_locked: bool,
    pub parent_lines: bool,
    /// Tab+H.
    pub draw_points: bool,
    pub tips: bool,
    /// How the tips bar writes the color under the pointer, and what vkC0+C copies.
    pub readout: Readout,
    pub magnifier: Magnifier,
    pub capture: Capture,
    pub defaults: Defaults,
}

impl Default for Settings {
    fn default() -> Settings {
        let c = Config::default();
        let folder = if Path::new(r"O:\Mindoos").is_dir() {
            "O:/Mindoos/Drawdoos".to_string()
        } else {
            std::env::var("USERPROFILE").map(|h| format!("{}/Documents/Drawdoos", h.replace('\\', "/"))).unwrap_or_else(|_| "C:/Drawdoos".into())
        };
        Settings {
            folder,
            select_radius: c.select_radius,
            select_radius_end: c.select_radius_end,
            extend_zone: c.extend_zone,
            curve_zone: c.curve_zone,
            show_zone: c.show_zone,
            handle_step: c.handle_step,
            bar_height: c.bar_height,
            batch_radius: c.batch_radius,
            fit_tolerance: c.fit_tolerance,
            free_smoothing: c.free_smoothing,
            rehook_seconds: 5.0,
            targets: true,
            hide_for: vec!["Taskmgr.exe".into()],
            names: false,
            look: Art::None,
            color_locked: true,
            parent_lines: true,
            draw_points: false,
            tips: true,
            readout: Readout::default(),
            magnifier: Magnifier::default(),
            capture: Capture::default(),
            defaults: Defaults::factory(c.thickness, c.arrow_thickness, c.free_thickness, c.free_end_thickness, c.rect_curvature),
        }
    }
}

/// A setting's value in the file. `read` leaves it as it is and says no if the file holds something else there.
trait Kept {
    fn read(&mut self, v: &Value) -> bool;
    fn write(&self) -> Value;
}

fn take<T>(to: &mut T, v: Option<T>) -> bool {
    let Some(v) = v else { return false };
    *to = v;
    true
}

impl Kept for f64 {
    fn read(&mut self, v: &Value) -> bool {
        take(self, v.as_f64().filter(|x| x.is_finite() && *x >= 0.0))
    }
    fn write(&self) -> Value {
        json!(self)
    }
}

impl Kept for bool {
    fn read(&mut self, v: &Value) -> bool {
        take(self, v.as_bool())
    }
    fn write(&self) -> Value {
        json!(self)
    }
}

impl Kept for String {
    fn read(&mut self, v: &Value) -> bool {
        take(self, v.as_str().filter(|s| !s.is_empty()).map(Into::into))
    }
    fn write(&self) -> Value {
        json!(self)
    }
}

impl Kept for Vec<String> {
    fn read(&mut self, v: &Value) -> bool {
        take(self, v.as_array().and_then(|l| l.iter().map(|x| x.as_str().map(Into::into)).collect()))
    }
    fn write(&self) -> Value {
        json!(self)
    }
}

impl Kept for Art {
    fn read(&mut self, v: &Value) -> bool {
        take(self, v.as_str().filter(|w| ["none", "glitch", "scribbles"].contains(w)).map(Art::from_word))
    }
    fn write(&self) -> Value {
        self.word().into()
    }
}

const MAKES: [(Make, &str); 5] = [(Make::Line, "line"), (Make::Free, "free"), (Make::Arrow, "arrow"), (Make::Square, "square"), (Make::Rect, "rectangle")];

impl Kept for Make {
    fn read(&mut self, v: &Value) -> bool {
        take(self, MAKES.iter().find(|m| v == m.1).map(|m| m.0))
    }
    fn write(&self) -> Value {
        MAKES.iter().find(|m| m.0 == *self).map_or(Value::Null, |m| m.1.into())
    }
}

impl Kept for ColorFormat {
    fn read(&mut self, v: &Value) -> bool {
        take(self, ColorFormat::ALL.into_iter().find(|f| v.as_str().is_some_and(|w| f.label().eq_ignore_ascii_case(w))))
    }
    fn write(&self) -> Value {
        self.label().to_lowercase().into()
    }
}

/// How new objects of a kind are, in the words of the drawdoo file.
impl Kept for Stored {
    fn read(&mut self, v: &Value) -> bool {
        let Some(m) = v.as_object() else { return false };
        let color = |k: &str| m.get(k).and_then(|c| read_color(c.as_str()?));
        let n = |k: &str| m.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite());
        self.overlay(&Stored {
            color: color("color"),
            fill: color("fill"),
            thick_mid: n("width"),
            thick_ends: n("width-ends"),
            thick_start: n("width-start"),
            thick_head: n("width-head"),
            curv_mid: n("curve"),
            curv_start: n("curve-start"),
            curv_head: n("curve-head"),
            round: n("roundness"),
            even: m.get("even").and_then(|x| x.as_bool()),
        });
        true
    }
    fn write(&self) -> Value {
        let mut m = Map::new();
        let mut put = |k: &str, v: Option<Value>| drop(v.map(|v| m.insert(k.into(), v)));
        put("color", self.color.map(|c| color_text(c).into()));
        put("fill", self.fill.map(|c| color_text(c).into()));
        for (k, n) in [("width", self.thick_mid), ("width-ends", self.thick_ends), ("width-start", self.thick_start), ("width-head", self.thick_head), ("curve", self.curv_mid), ("curve-start", self.curv_start), ("curve-head", self.curv_head), ("roundness", self.round)] {
            put(k, n.map(|n| json!((n * 1000.0).round() / 1000.0)));
        }
        put("even", self.even.map(Value::from));
        m.into()
    }
}

/// Every setting, with its name in the file.
fn each(s: &mut Settings, f: &mut dyn FnMut(&str, &mut dyn Kept)) {
    f("folder", &mut s.folder);
    f("hide-for", &mut s.hide_for);
    f("look-up-targets", &mut s.targets);
    f("rehook-seconds", &mut s.rehook_seconds);
    f("names", &mut s.names);
    f("look", &mut s.look);
    f("parent-lines", &mut s.parent_lines);
    f("points-while-drawing", &mut s.draw_points);
    f("tips", &mut s.tips);
    f("pointer-color/rgb", &mut s.readout.rgb);
    f("pointer-color/hex", &mut s.readout.hex);
    f("pointer-color/hsl", &mut s.readout.hsl);
    f("pointer-color/copy", &mut s.readout.copy);
    f("color/locked", &mut s.color_locked);
    f("zones/select", &mut s.select_radius);
    f("zones/select-end", &mut s.select_radius_end);
    f("zones/extend", &mut s.extend_zone);
    f("zones/curve", &mut s.curve_zone);
    f("zones/show", &mut s.show_zone);
    f("zones/circle", &mut s.batch_radius);
    f("bar-height", &mut s.bar_height);
    f("handle-step", &mut s.handle_step);
    f("free/tolerance", &mut s.fit_tolerance);
    f("free/smoothing", &mut s.free_smoothing);
    f("magnifier/size", &mut s.magnifier.size);
    f("magnifier/zoom", &mut s.magnifier.zoom);
    let c = &mut s.capture;
    f("record/drawdoo", &mut c.record);
    f("record/objects", &mut c.rec_objects);
    f("record/widgets", &mut c.rec_widgets);
    f("record/magnifier", &mut c.rec_magnifier);
    f("magnifier/objects", &mut c.mag_objects);
    f("magnifier/widgets", &mut c.mag_widgets);
    f("magnifier/mindoo", &mut c.mag_mindoo);
    f("snip/objects", &mut c.snip_objects);
    f("snip/widgets", &mut c.snip_widgets);
    f("snip/magnifier", &mut c.snip_magnifier);
    f("snip/mindoo", &mut c.snip_mindoo);
    let d = &mut s.defaults;
    f("keys/lmouse", &mut d.lmouse);
    f("keys/s-from-corner", &mut d.s_flip);
    f("keys/d-from-corner", &mut d.d_flip);
    f("new/vary", &mut d.vary);
    f("copies/any", &mut d.copy_any);
    for g in Group::ALL {
        f(&format!("new/{}", g.word()), d.kinds.entry(g.word().into()).or_default());
        f(&format!("copies/{}", g.word()), d.copy_kind.entry(g.word().into()).or_insert(true));
    }
}

impl Settings {
    /// As Drawdoo runs with them now.
    pub fn now(&self, e: &Editor) -> Settings {
        Settings {
            names: e.names,
            look: e.art,
            color_locked: e.color_locked,
            parent_lines: e.parent_lines,
            draw_points: e.draw_points,
            tips: e.tips,
            readout: e.readout,
            magnifier: Magnifier { on: false, ..e.mag },
            capture: e.capture,
            defaults: e.defaults.clone(),
            ..self.clone()
        }
    }

    /// Those that the editor has, given to it.
    pub fn give(&self, e: &mut Editor) {
        (e.names, e.art, e.color_locked, e.parent_lines, e.capture) = (self.names, self.look, self.color_locked, self.parent_lines, self.capture);
        (e.draw_points, e.readout) = (self.draw_points, self.readout);
        e.set_defaults(self.defaults.clone());
        e.set_tips(self.tips);
        e.mag = self.magnifier.clamped();
    }

    pub fn editor(&self) -> Config {
        Config {
            select_radius: self.select_radius,
            select_radius_end: self.select_radius_end,
            extend_zone: self.extend_zone,
            curve_zone: self.curve_zone,
            show_zone: self.show_zone,
            handle_step: self.handle_step,
            bar_height: self.bar_height,
            batch_radius: self.batch_radius,
            fit_tolerance: self.fit_tolerance,
            free_smoothing: self.free_smoothing,
            ..Config::default()
        }
    }

    pub fn dir(&self) -> PathBuf {
        PathBuf::from(self.folder.replace('/', "\\"))
    }
}

/// The file they are kept in.
pub struct Keeper {
    path: PathBuf,
    file: File<own::Settings>,
}

impl Keeper {
    /// Reads the settings of the app folder. The second list: what is wrong in the file.
    pub fn open(app_dir: &Path) -> (Keeper, Settings, Vec<String>) {
        let path = app_dir.join("settings.json");
        let mut wrong = vec![];
        let file = File::<own::Settings>::load(&path).unwrap_or_else(|e| {
            let mut f = File::new(own::Settings { of: "drawdoo".into(), ..Default::default() });
            f.data.head.about = Some("Only the settings that are different from how Drawdoo comes. Its README lists all of them. Read when Drawdoo starts, and written when something is changed in it.".into());
            if path.exists() {
                wrong.push(format!("settings.json: {e}"));
                f.access = Access::Look("it can't be read".into());
            }
            f
        });
        wrong.extend(file.problems().iter().map(|p| format!("settings.json: {}: {}", p.at, p.say)));
        let mut s = Settings::default();
        each(&mut s, &mut |name, k| {
            if let Some(v) = file.data.set.get(name) {
                if !k.read(v) {
                    wrong.push(format!("settings.json: {name} can't be {v}"));
                }
            }
        });
        let mut k = Keeper { path, file };
        if !k.path.exists() {
            wrong.extend(k.keep(&s).err());
        }
        (k, s, wrong)
    }

    /// Writes them down.
    pub fn keep(&mut self, s: &Settings) -> Result<(), String> {
        if let Access::Look(why) = &self.file.access {
            return Err(format!("{}: {why}", self.path.display()));
        }
        let mut came = Map::new();
        each(&mut Settings::default(), &mut |name, k| drop(came.insert(name.into(), k.write())));
        let set = &mut self.file.data.set;
        each(&mut s.clone(), &mut |name, k| {
            let v = k.write();
            if came.get(name) == Some(&v) {
                set.shift_remove(name);
            } else if set.get(name).is_none_or(|old| !same(old, &v)) {
                set.insert(name.into(), v);
            }
        });
        self.file.save(&self.path).map(drop)
    }
}

/// 18 is 18.0.
fn same(a: &Value, b: &Value) -> bool {
    a == b || a.as_f64().is_some() && a.as_f64() == b.as_f64()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_different_is_in_the_file_and_it_comes_back() {
        let d = std::env::temp_dir().join(format!("drawdoo-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let read = || serde_json::from_str::<Value>(&std::fs::read_to_string(d.join("settings.json")).unwrap()).unwrap();
        let (mut k, mut s, wrong) = Keeper::open(&d);
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!((&read()["umodo"], &read()["of"], read().get("set")), (&json!("settings/1"), &json!("drawdoo"), None));
        s.names = true;
        s.look = Art::Scribbles;
        s.capture.rec_widgets = true;
        s.magnifier.zoom = 4.0;
        s.draw_points = true;
        s.readout = Readout { hex: true, copy: ColorFormat::Hsl, ..s.readout };
        s.defaults.lmouse = Make::Arrow;
        s.defaults.copy_kind.insert("line".into(), false);
        s.defaults.kinds.get_mut("line").unwrap().color = Some([0.0, 100.0, 100.0, 100.0]);
        k.keep(&s).unwrap();
        assert_eq!(
            read()["set"],
            json!({"names": true, "look": "scribbles", "points-while-drawing": true, "pointer-color/hex": true, "pointer-color/copy": "hsl", "magnifier/zoom": 4, "record/widgets": true, "keys/lmouse": "arrow", "new/line": {"color": "#ff0000", "width": 2, "width-ends": 2}, "copies/line": false})
        );
        let (_, back, wrong) = Keeper::open(&d);
        assert!(wrong.is_empty() && back == s, "{wrong:?}");
        // Written by hand, with a mistake and with a setting that this version doesn't know.
        let text = std::fs::read_to_string(d.join("settings.json")).unwrap();
        std::fs::write(d.join("settings.json"), text.replace("\"names\": true", "\"names\": \"often\", \"zones/select\": 20, \"later\": [1]")).unwrap();
        let (mut k, mut s, wrong) = Keeper::open(&d);
        assert_eq!((wrong.len(), s.names, s.select_radius), (1, false, 20.0), "{wrong:?}");
        s.look = Art::None;
        k.keep(&s).unwrap();
        let v = read()["set"].clone();
        assert!(v["later"] == json!([1]) && v["zones/select"] == 20 && v.get("names").is_none() && v.get("look").is_none(), "{v}");
        // One that can't be read is left alone.
        std::fs::write(d.join("settings.json"), "names: true").unwrap();
        let (mut k, s, wrong) = Keeper::open(&d);
        assert_eq!((wrong.len(), k.keep(&s).is_err()), (1, true));
        assert_eq!(std::fs::read_to_string(d.join("settings.json")).unwrap(), "names: true");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
