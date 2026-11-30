//! Drawdoo's files: one snapshot per drawdoo (`<name>.json`, the current
//! state with what each object looks like, for the AI reading it) and its log
//! (`<name>.ops.jsonl`, every operation, append-only), numbered like
//! recodoos: one more than the highest ever given (`.last-drawdoo-number`),
//! never used twice. `events.jsonl` says when Drawdoo was active, shown, and
//! which file was open: what Mindoo's recodoo processing reads.

use drawdoo_core::model::{Doc, Space};
use drawdoo_core::ops::{History, Op};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct Store {
    pub dir: PathBuf,
}

/// A file in the recent files menu (F1).
#[derive(Clone, Debug)]
pub struct Recent {
    pub name: String,
    pub path: PathBuf,
    pub modified: std::time::SystemTime,
    pub objects: usize,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub number: u64,
    pub name: String,
    pub path: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> Result<Store, String> {
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Store { dir })
    }

    pub fn snapshot_path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.json"))
    }
    pub fn ops_path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.ops.jsonl"))
    }

    /// The drawdoos in the order they were made.
    pub fn list(&self) -> Vec<Entry> {
        let mut out = Vec::new();
        let Ok(rd) = fs::read_dir(&self.dir) else { return out };
        for e in rd.flatten() {
            let p = e.path();
            let Some(fname) = p.file_name().and_then(|n| n.to_str()) else { continue };
            if !fname.ends_with(".json") || fname.ends_with(".ops.json") || fname == "state.json" {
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

    /// The most recently changed drawdoos, newest first, at most `limit` (only those files are read).
    pub fn recent(&self, limit: usize) -> Vec<Recent> {
        let Ok(rd) = fs::read_dir(&self.dir) else { return Vec::new() };
        let mut all: Vec<(std::time::SystemTime, PathBuf)> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let fname = p.file_name()?.to_str()?.to_string();
                if !fname.ends_with(".json") || fname.ends_with(".ops.json") || fname == "state.json" {
                    return None;
                }
                Some((e.metadata().ok()?.modified().ok()?, p))
            })
            .collect();
        all.sort_by(|a, b| b.0.cmp(&a.0));
        let mut out = Vec::new();
        for (modified, path) in all {
            if out.len() >= limit {
                break;
            }
            let Ok(text) = fs::read_to_string(&path) else { continue };
            let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
            let (Some(_), Some(name)) = (v.get("number").and_then(|n| n.as_u64()), v.get("name").and_then(|n| n.as_str())) else { continue };
            let objects = v.get("objects").and_then(|o| o.as_array()).map(|a| a.len()).unwrap_or(0);
            out.push(Recent { name: name.to_string(), path, modified, objects });
        }
        out
    }

    pub fn load(&self, path: &Path) -> Result<(Doc, Vec<Op>), String> {
        let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let doc: Doc = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut ops = Vec::new();
        if let Ok(t) = fs::read_to_string(self.ops_path(&doc.name)) {
            for line in t.lines() {
                if let Ok(op) = serde_json::from_str::<Op>(line) {
                    ops.push(op);
                }
            }
        }
        Ok((doc, ops))
    }

    /// One more than the highest number ever given (kept in .last-drawdoo-number).
    pub fn next_number(&self) -> u64 {
        let counter = self.dir.join(".last-drawdoo-number");
        let mut top = fs::read_to_string(&counter).ok().and_then(|t| t.trim().parse::<u64>().ok()).unwrap_or(0);
        for e in self.list() {
            top = top.max(e.number);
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
        let path = self.snapshot_path(&doc.name);
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(&snap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Insert: the file's new name, made safe for Windows and not taken.
    pub fn rename(&self, doc: &Doc, wanted: &str) -> Result<String, String> {
        let mut clean: String = wanted.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { '-' } else { c }).collect();
        clean = clean.trim().trim_end_matches('.').to_string();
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

    /// Leaving a file: one that never had an operation goes; one with a
    /// history but nothing left on it moves to .deleted (Mindoo may still
    /// want its log).
    pub fn leave(&self, doc: &Doc, history: &History) {
        if doc.number == 0 || !doc.objects.is_empty() {
            return;
        }
        let (snap, ops) = (self.snapshot_path(&doc.name), self.ops_path(&doc.name));
        if history.ops.is_empty() {
            let _ = fs::remove_file(snap);
            let _ = fs::remove_file(ops);
            return;
        }
        let bin = self.dir.join(".deleted");
        let _ = fs::create_dir_all(&bin);
        for p in [snap, ops] {
            if let Some(n) = p.file_name() {
                let _ = fs::rename(&p, bin.join(n));
            }
        }
    }

    /// A line in events.jsonl.
    pub fn event(&self, t: i64, ev: &str, doc: &Doc, extra: Value) {
        let mut rec = json!({"t": t, "ev": ev, "file": if doc.number == 0 { Value::Null } else { json!(doc.name) }, "objects": doc.objects.len()});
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
