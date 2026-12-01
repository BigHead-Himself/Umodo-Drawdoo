//! Drawdoo's files. They live in idexes: an idex is a folder (in the
//! drawdoos folder, `dir`) holding the files of one piece of work: its
//! drawdoos (each a snapshot `<name>.json`, the current state with what each
//! object looks like, for the AI reading it, and a log `<name>.ops.jsonl`,
//! every operation, append-only) and its pictures (`pictures\`), with
//! `idex.json` naming the drawdoo open in it. Drawdoos are numbered like
//! recodoos: one more than the highest ever given (`.last-drawdoo-number`, in
//! `dir`), never used twice; idexes likewise (`idex-#####`,
//! `.last-idex-number`). `events.jsonl` (in `dir`) says when Drawdoo was
//! active, shown, and which file was open: what Mindoo's recodoo processing
//! reads.
//!
//! Nothing is kept open: a snapshot is written to a temporary file and moved
//! over the old one (other programs can read it at any time; if one holds it
//! open so it cannot be replaced, it is written in place, and failing that
//! again the save is tried again later), and the log is opened, appended to and
//! closed.

use drawdoo_core::model::{Doc, Space};
use drawdoo_core::ops::{History, Op};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct Store {
    /// The drawdoos folder: the idexes, events.jsonl, the counters.
    pub dir: PathBuf,
    /// The idex open now (a folder in `dir`; made when its first drawdoo is first saved).
    pub idex: PathBuf,
}

/// An idex in the recent idexes menu (F1).
#[derive(Clone, Debug)]
pub struct Recent {
    pub name: String,
    pub path: PathBuf,
    pub modified: std::time::SystemTime,
    pub objects: usize,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct Entry {
    pub number: u64,
    pub name: String,
    pub path: PathBuf,
}

/// Whether a file name is a drawdoo's snapshot (not its log, not a manifest or state file).
fn is_snapshot(fname: &str) -> bool {
    fname.ends_with(".json") && !fname.ends_with(".ops.json") && fname != "state.json" && fname != "idex.json"
}

/// A name made safe for a Windows file or folder.
pub fn clean_name(wanted: &str) -> String {
    let mut clean: String = wanted.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { '-' } else { c }).collect();
    clean = clean.trim().trim_end_matches('.').to_string();
    clean
}

fn modified(p: &Path) -> Option<std::time::SystemTime> {
    fs::metadata(p).ok()?.modified().ok()
}

impl Store {
    /// The drawdoos folder (made if missing); drawdoos left there by earlier versions each get an idex of
    /// their own. No idex is open yet (`open_idex` or `new_idex`).
    pub fn new(dir: PathBuf) -> Result<Store, String> {
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut s = Store { idex: dir.join("idex-00000"), dir };
        s.migrate();
        Ok(s)
    }

    /// Drawdoos saved directly in the drawdoos folder (before idexes): each moves into an idex named
    /// after it.
    fn migrate(&mut self) {
        let Ok(rd) = fs::read_dir(&self.dir) else { return };
        let snaps: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(is_snapshot)).collect();
        for p in snaps {
            let Ok(text) = fs::read_to_string(&p) else { continue };
            let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
            let Some(name) = v.get("name").and_then(|n| n.as_str()).map(|n| n.to_string()) else { continue };
            if v.get("number").and_then(|n| n.as_u64()).is_none() {
                continue;
            }
            let mut folder = self.dir.join(clean_name(&name));
            let mut k = 2;
            while folder.exists() && !folder.join("idex.json").exists() {
                folder = self.dir.join(format!("{} ({k})", clean_name(&name)));
                k += 1;
            }
            if fs::create_dir_all(&folder).is_err() {
                continue;
            }
            let ops = self.dir.join(format!("{name}.ops.jsonl"));
            let _ = fs::rename(&p, folder.join(format!("{name}.json")));
            if ops.exists() {
                let _ = fs::rename(&ops, folder.join(format!("{name}.ops.jsonl")));
            }
            let created = v.get("created").and_then(|c| c.as_i64()).unwrap_or(0);
            let _ = fs::write(folder.join("idex.json"), serde_json::to_string_pretty(&json!({"format": 1, "name": folder.file_name().and_then(|n| n.to_str()).unwrap_or(""), "created": created, "drawdoo": name})).unwrap_or_default());
        }
    }

    /// The open idex's name (its folder's).
    pub fn idex_name(&self) -> String {
        self.idex.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string()
    }

    pub fn snapshot_path(&self, name: &str) -> PathBuf {
        self.idex.join(format!("{name}.json"))
    }
    pub fn ops_path(&self, name: &str) -> PathBuf {
        self.idex.join(format!("{name}.ops.jsonl"))
    }

    /// The idexes in the drawdoos folder.
    fn idex_folders(&self) -> Vec<PathBuf> {
        let Ok(rd) = fs::read_dir(&self.dir) else { return Vec::new() };
        rd.flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.join("idex.json").exists()).collect()
    }

    /// The drawdoos in a folder, in the order they were made.
    fn list_in(folder: &Path) -> Vec<Entry> {
        let mut out = Vec::new();
        let Ok(rd) = fs::read_dir(folder) else { return out };
        for e in rd.flatten() {
            let p = e.path();
            let Some(fname) = p.file_name().and_then(|n| n.to_str()) else { continue };
            if !is_snapshot(fname) {
                continue;
            }
            let Ok(text) = fs::read_to_string(&p) else { continue };
            let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
            if let (Some(number), Some(name)) = (v.get("number").and_then(|n| n.as_u64()), v.get("name").and_then(|n| n.as_str())) {
                out.push(Entry { number, name: name.to_string(), path: p });
            }
        }
        out.sort_by_key(|e| e.number);
        out
    }

    /// The idexes changed last (by their newest file), newest first, at most `limit`.
    pub fn recent(&self, limit: usize) -> Vec<Recent> {
        let mut all: Vec<(std::time::SystemTime, PathBuf)> = self
            .idex_folders()
            .into_iter()
            .map(|f| {
                let newest = fs::read_dir(&f).ok().into_iter().flatten().flatten().filter_map(|e| modified(&e.path())).max();
                (newest.or_else(|| modified(&f)).unwrap_or(std::time::UNIX_EPOCH), f)
            })
            .collect();
        all.sort_by(|a, b| b.0.cmp(&a.0));
        all.truncate(limit);
        all.into_iter()
            .map(|(m, f)| {
                let objects = Store::current_in(&f).and_then(|p| fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.get("objects").and_then(|o| o.as_array()).map(|a| a.len())).unwrap_or(0);
                Recent { name: f.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string(), path: f, modified: m, objects }
            })
            .collect()
    }

    /// The drawdoo an idex has open: the one its manifest names, else its newest.
    fn current_in(folder: &Path) -> Option<PathBuf> {
        let named = fs::read_to_string(folder.join("idex.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.get("drawdoo").and_then(|d| d.as_str()).map(|d| folder.join(format!("{d}.json"))));
        if let Some(p) = named.filter(|p| p.exists()) {
            return Some(p);
        }
        Store::list_in(folder).into_iter().max_by_key(|e| modified(&e.path)).map(|e| e.path)
    }

    /// Opens an idex: its drawdoo (None: it has none yet; start a new one).
    pub fn open_idex(&mut self, folder: &Path) -> Result<Option<(Doc, Vec<Op>)>, String> {
        if !folder.is_dir() {
            return Err(format!("{} is not a folder", folder.display()));
        }
        self.idex = folder.to_path_buf();
        match Store::current_in(folder) {
            Some(p) => self.load(&p).map(Some),
            None => Ok(None),
        }
    }

    /// A new idex (its folder is made when its drawdoo is first saved).
    pub fn new_idex(&mut self) {
        let counter = self.dir.join(".last-idex-number");
        let mut top = fs::read_to_string(&counter).ok().and_then(|t| t.trim().parse::<u64>().ok()).unwrap_or(0);
        for f in self.idex_folders() {
            if let Some(n) = f.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix("idex-")).and_then(|n| n.parse::<u64>().ok()) {
                top = top.max(n);
            }
        }
        let n = top + 1;
        let _ = fs::write(&counter, format!("{n}\n"));
        self.idex = self.dir.join(format!("idex-{n:05}"));
    }

    /// The idex's folder made (on its first save) with its manifest.
    fn ensure_idex(&self, doc: &Doc) -> Result<(), String> {
        if !self.idex.exists() {
            fs::create_dir_all(&self.idex).map_err(|e| format!("{}: {e}", self.idex.display()))?;
        }
        self.write_manifest(doc);
        Ok(())
    }

    /// idex.json: the idex's name, when it was made, the drawdoo open in it.
    fn write_manifest(&self, doc: &Doc) {
        let path = self.idex.join("idex.json");
        let old: Value = fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        if old.get("drawdoo").and_then(|d| d.as_str()) == Some(doc.name.as_str()) && old.get("name").and_then(|n| n.as_str()) == Some(self.idex_name().as_str()) {
            return;
        }
        let created = old.get("created").and_then(|c| c.as_i64()).unwrap_or(doc.created);
        let m = json!({"format": 1, "name": self.idex_name(), "created": created, "drawdoo": doc.name});
        let _ = fs::write(path, serde_json::to_string_pretty(&m).unwrap_or_default());
    }

    pub fn load(&self, path: &Path) -> Result<(Doc, Vec<Op>), String> {
        let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let doc: Doc = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut ops = Vec::new();
        let folder = path.parent().unwrap_or(&self.idex);
        if let Ok(t) = fs::read_to_string(folder.join(format!("{}.ops.jsonl", doc.name))) {
            for line in t.lines() {
                if let Ok(op) = serde_json::from_str::<Op>(line) {
                    ops.push(op);
                }
            }
        }
        Ok((doc, ops))
    }

    /// One more than the highest drawdoo number ever given (kept in .last-drawdoo-number).
    pub fn next_number(&self) -> u64 {
        let counter = self.dir.join(".last-drawdoo-number");
        let mut top = fs::read_to_string(&counter).ok().and_then(|t| t.trim().parse::<u64>().ok()).unwrap_or(0);
        for f in self.idex_folders().iter().chain(std::iter::once(&self.idex)) {
            for e in Store::list_in(f) {
                top = top.max(e.number);
            }
        }
        let n = top + 1;
        let _ = fs::write(&counter, format!("{n}\n"));
        n
    }

    /// A new, empty drawdoo (it gets its number and file when first saved).
    pub fn new_doc(&self, now: i64, space: Space) -> Doc {
        Doc::new(0, "new drawdoo".into(), now, space)
    }

    /// Writes what is new: the operations appended to the log, then the snapshot.
    pub fn save(&self, doc: &mut Doc, history: &mut History, targets: &HashMap<u64, Value>) -> Result<(), String> {
        if doc.number == 0 {
            if history.ops.is_empty() {
                return Ok(()); // still nothing to keep
            }
            doc.number = self.next_number();
            if doc.name == "new drawdoo" {
                doc.name = format!("drawdoo-{:05}", doc.number);
            }
        }
        self.ensure_idex(doc)?;
        let new = history.unflushed();
        if !new.is_empty() {
            let mut f = fs::OpenOptions::new().create(true).append(true).open(self.ops_path(&doc.name)).map_err(|e| e.to_string())?;
            let mut buf = String::new();
            for op in new {
                buf.push_str(&serde_json::to_string(op).map_err(|e| e.to_string())?);
                buf.push('\n');
            }
            f.write_all(buf.as_bytes()).map_err(|e| e.to_string())?;
            history.mark_flushed();
        }
        let snap = drawdoo_core::describe::snapshot(doc, targets);
        let text = serde_json::to_string_pretty(&snap).map_err(|e| e.to_string())?;
        let path = self.snapshot_path(&doc.name);
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, &text).map_err(|e| e.to_string())?;
        if let Err(e) = fs::rename(&tmp, &path) {
            // Another program holds the snapshot open: write it in place (readers that share writing see it).
            let _ = fs::remove_file(&tmp);
            fs::write(&path, &text).map_err(|e2| format!("{e}; {e2}"))?;
        }
        Ok(())
    }

    /// Insert / Space+N: the drawdoo's new name, made safe for Windows and not taken in its idex.
    pub fn rename(&self, doc: &Doc, wanted: &str) -> Result<String, String> {
        let clean = clean_name(wanted);
        if clean.is_empty() {
            return Err("an empty name".into());
        }
        let mut name = clean.clone();
        let mut k = 2;
        while name != doc.name && (self.snapshot_path(&name).exists() || self.ops_path(&name).exists()) {
            name = format!("{clean} ({k})");
            k += 1;
        }
        if doc.number != 0 {
            for (a, b) in [(self.snapshot_path(&doc.name), self.snapshot_path(&name)), (self.ops_path(&doc.name), self.ops_path(&name))] {
                if a.exists() {
                    fs::rename(&a, &b).map_err(|e| format!("{}: {e}", a.display()))?;
                }
            }
        }
        Ok(name)
    }

    /// Space+N: the idex's new name (its folder renamed; not one taken in the drawdoos folder).
    pub fn rename_idex(&mut self, wanted: &str, doc: &Doc) -> Result<String, String> {
        let clean = clean_name(wanted);
        if clean.is_empty() {
            return Err("an empty name".into());
        }
        let mut name = clean.clone();
        let mut k = 2;
        while name != self.idex_name() && self.dir.join(&name).exists() {
            name = format!("{clean} ({k})");
            k += 1;
        }
        let to = self.dir.join(&name);
        if self.idex.exists() && to != self.idex {
            fs::rename(&self.idex, &to).map_err(|e| format!("{}: {e}", self.idex.display()))?;
        }
        self.idex = to;
        if self.idex.exists() {
            self.write_manifest(doc);
        }
        Ok(name)
    }

    /// Save As: the idex copied whole into a new folder (`to`), which becomes the open one.
    pub fn save_idex_as(&mut self, to: &Path, doc: &Doc) -> Result<String, String> {
        if to.exists() && fs::read_dir(to).map(|mut d| d.next().is_some()).unwrap_or(false) {
            return Err(format!("{} is there already", to.display()));
        }
        fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
        if self.idex.exists() {
            copy_dir(&self.idex, to)?;
        }
        self.idex = to.to_path_buf();
        self.write_manifest(doc);
        Ok(self.idex_name())
    }

    /// A picture file copied into the idex's pictures folder (under a name not taken there): its path
    /// relative to the idex.
    pub fn add_picture(&self, src: &Path, doc: &Doc) -> Result<String, String> {
        self.ensure_idex(doc)?;
        let folder = self.idex.join("pictures");
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let stem = clean_name(src.file_stem().and_then(|n| n.to_str()).unwrap_or("picture"));
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
        let mut name = format!("{stem}.{ext}");
        let mut k = 2;
        while folder.join(&name).exists() {
            name = format!("{stem} ({k}).{ext}");
            k += 1;
        }
        fs::copy(src, folder.join(&name)).map_err(|e| format!("{}: {e}", src.display()))?;
        Ok(format!("pictures/{name}"))
    }

    /// Picture bytes (a clipboard image, a screenshot) saved into the idex's pictures folder as `stem`.png.
    pub fn add_picture_bytes(&self, png: &[u8], stem: &str, doc: &Doc) -> Result<String, String> {
        self.ensure_idex(doc)?;
        let folder = self.idex.join("pictures");
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let stem = clean_name(stem);
        let mut name = format!("{stem}.png");
        let mut k = 2;
        while folder.join(&name).exists() {
            name = format!("{stem} ({k}).png");
            k += 1;
        }
        fs::write(folder.join(&name), png).map_err(|e| e.to_string())?;
        Ok(format!("pictures/{name}"))
    }

    /// Leaving a drawdoo: one that never had an operation goes; one with a history but nothing left on it
    /// moves to .deleted (Mindoo may still want its log). An idex left with nothing else goes too.
    pub fn leave(&self, doc: &Doc, history: &History) {
        if doc.number != 0 && doc.objects.is_empty() {
            let (snap, ops) = (self.snapshot_path(&doc.name), self.ops_path(&doc.name));
            if history.ops.is_empty() {
                let _ = fs::remove_file(snap);
                let _ = fs::remove_file(ops);
            } else {
                let bin = self.dir.join(".deleted");
                let _ = fs::create_dir_all(&bin);
                for p in [snap, ops] {
                    if let Some(n) = p.file_name() {
                        let _ = fs::rename(&p, bin.join(n));
                    }
                }
            }
        }
        // An idex with nothing but its manifest (and an empty pictures folder) goes.
        if self.idex.is_dir() {
            let left: Vec<PathBuf> = fs::read_dir(&self.idex).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default();
            let empty = left.iter().all(|p| {
                let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                n == "idex.json" || (p.is_dir() && fs::read_dir(p).map(|mut d| d.next().is_none()).unwrap_or(false))
            });
            if empty {
                let _ = fs::remove_dir_all(&self.idex);
            }
        }
    }

    /// A line in events.jsonl.
    pub fn event(&self, t: i64, ev: &str, doc: &Doc, extra: Value) {
        let mut rec = json!({"t": t, "ev": ev, "file": if doc.number == 0 { Value::Null } else { json!(doc.name) }, "idex": self.idex_name(), "objects": doc.objects.len()});
        if let (Some(o), Some(e)) = (rec.as_object_mut(), extra.as_object()) {
            for (k, v) in e {
                o.insert(k.clone(), v.clone());
            }
        }
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(self.dir.join("events.jsonl")) {
            let _ = writeln!(f, "{rec}");
        }
    }
}

/// A folder's files and subfolders copied into another.
fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    for e in fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        let dest = to.join(e.file_name());
        if p.is_dir() {
            fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
            copy_dir(&p, &dest)?;
        } else {
            fs::copy(&p, &dest).map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    Ok(())
}
