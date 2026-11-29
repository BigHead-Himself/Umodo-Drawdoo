//! The history of a file as an append-only log of operations. One gesture is
//! one operation: what was done, when (Unix ms, Mindoo's clock), and every
//! object it touched as it was before and after (None: not there), plus the
//! layer order when it changed and, for drags and free-hand lines, the path of
//! the pointer. Undo and redo are operations too ("undo" of op 41), so the log
//! also tells what was taken back.

use crate::model::{Doc, Id, Object};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub id: Id,
    pub before: Option<Object>,
    pub after: Option<Object>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Op {
    pub seq: u64,
    pub t: i64,
    /// drew, extended, inserted, moved, deleted-points, deleted-segments,
    /// curvature, thickness, rotated, scaled, colour, layer, renamed, arrow,
    /// closed, joined, pasted, aligned, copied-curvature, copied-thickness,
    /// copied-colour; undo, redo; targets (what an object points at, found
    /// after it was drawn); file (renamed, opened).
    pub action: String,
    /// In words, for a reader: "drew circle-4".
    pub note: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<Change>,
    /// The layer order (bottom first) before and after, when it changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<[Vec<Id>; 2]>,
    /// The pointer during the gesture: x, y, ms since its start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<[f64; 3]>,
    /// For undo and redo: the operation taken back or done again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

impl Op {
    pub fn is_edit(&self) -> bool {
        !matches!(self.action.as_str(), "undo" | "redo" | "targets" | "file")
    }
}

/// The diff between the objects before and after a gesture.
pub fn diff(before: &[Object], after: &[Object]) -> (Vec<Change>, Option<[Vec<Id>; 2]>) {
    let mut changes = Vec::new();
    for b in before {
        match after.iter().find(|a| a.id == b.id) {
            Some(a) if a == b => {}
            Some(a) => changes.push(Change { id: b.id, before: Some(b.clone()), after: Some(a.clone()) }),
            None => changes.push(Change { id: b.id, before: Some(b.clone()), after: None }),
        }
    }
    for a in after {
        if !before.iter().any(|b| b.id == a.id) {
            changes.push(Change { id: a.id, before: None, after: Some(a.clone()) });
        }
    }
    let ob: Vec<Id> = before.iter().map(|o| o.id).collect();
    let oa: Vec<Id> = after.iter().map(|o| o.id).collect();
    let order = (ob != oa).then_some([ob, oa]);
    (changes, order)
}

/// The file as it was at time `until` (Unix ms): the operations after it
/// taken back, newest first. Returns how many were taken back.
pub fn rewind(doc: &mut Doc, ops: &[Op], until: i64) -> usize {
    let mut n = 0;
    for op in ops.iter().rev() {
        if op.t <= until {
            break;
        }
        if !op.changes.is_empty() || op.order.is_some() {
            let back: Vec<(Id, Option<Object>)> = op.changes.iter().map(|c| (c.id, c.before.clone())).collect();
            doc.apply(&back, op.order.as_ref().map(|o| o[0].as_slice()));
            n += 1;
        }
    }
    n
}

/// What each object pointed at by time `until`: the latest "targets" operation for it.
pub fn targets_until(ops: &[Op], until: i64) -> std::collections::HashMap<Id, serde_json::Value> {
    let mut out = std::collections::HashMap::new();
    for op in ops.iter().filter(|o| o.action == "targets" && o.t <= until) {
        if let Some(d) = &op.data {
            if let (Some(id), Some(t)) = (d.get("object").and_then(|x| x.as_u64()), d.get("targets")) {
                out.insert(id, t.clone());
            }
        }
    }
    out
}

/// The log of the open file and its undo and redo stacks.
#[derive(Clone, Debug, Default)]
pub struct History {
    pub ops: Vec<Op>,
    undo: Vec<usize>,
    redo: Vec<usize>,
    /// How many of `ops` are already in the file on disk.
    pub flushed: usize,
}

impl History {
    /// The history of a file read back: the undo and redo stacks as they were.
    pub fn from_ops(ops: Vec<Op>) -> History {
        let mut h = History { flushed: ops.len(), ..History::default() };
        for (i, op) in ops.iter().enumerate() {
            match op.action.as_str() {
                "undo" => {
                    if let Some(j) = h.undo.pop() {
                        h.redo.push(j);
                    }
                }
                "redo" => {
                    if let Some(j) = h.redo.pop() {
                        h.undo.push(j);
                    }
                }
                _ if op.is_edit() => {
                    h.undo.push(i);
                    h.redo.clear();
                }
                _ => {}
            }
        }
        h.ops = ops;
        h
    }

    pub fn next_seq(&self, doc: &Doc) -> u64 {
        doc.last_seq.max(self.ops.last().map(|o| o.seq).unwrap_or(0)) + 1
    }

    pub fn push(&mut self, doc: &mut Doc, mut op: Op) -> &Op {
        op.seq = self.next_seq(doc);
        doc.last_seq = op.seq;
        doc.modified = op.t;
        if op.is_edit() {
            self.undo.push(self.ops.len());
            self.redo.clear();
        }
        self.ops.push(op);
        self.ops.last().unwrap()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Takes the last edit back; the log gets an "undo" operation.
    pub fn undo(&mut self, doc: &mut Doc, t: i64) -> Option<String> {
        let i = self.undo.pop()?;
        let op = self.ops[i].clone();
        let back: Vec<(Id, Option<Object>)> = op.changes.iter().map(|c| (c.id, c.before.clone())).collect();
        doc.apply(&back, op.order.as_ref().map(|o| o[0].as_slice()));
        let swapped = op.changes.iter().map(|c| Change { id: c.id, before: c.after.clone(), after: c.before.clone() }).collect();
        let order = op.order.clone().map(|[b, a]| [a, b]);
        let note = format!("undid: {}", op.note);
        let entry = Op { seq: 0, t, action: "undo".into(), note: note.clone(), changes: swapped, order, path: Vec::new(), of: Some(op.seq), data: None };
        let seq = self.next_seq(doc);
        doc.last_seq = seq;
        doc.modified = t;
        self.ops.push(Op { seq, ..entry });
        self.redo.push(i);
        Some(note)
    }

    pub fn redo(&mut self, doc: &mut Doc, t: i64) -> Option<String> {
        let i = self.redo.pop()?;
        let op = self.ops[i].clone();
        let fwd: Vec<(Id, Option<Object>)> = op.changes.iter().map(|c| (c.id, c.after.clone())).collect();
        doc.apply(&fwd, op.order.as_ref().map(|o| o[1].as_slice()));
        let note = format!("redid: {}", op.note);
        let seq = self.next_seq(doc);
        doc.last_seq = seq;
        doc.modified = t;
        self.ops.push(Op { seq, t, action: "redo".into(), note: note.clone(), changes: op.changes.clone(), order: op.order.clone(), path: Vec::new(), of: Some(op.seq), data: None });
        self.undo.push(i);
        Some(note)
    }

    /// The operations not yet written to the file.
    pub fn unflushed(&self) -> &[Op] {
        &self.ops[self.flushed.min(self.ops.len())..]
    }
    pub fn mark_flushed(&mut self) {
        self.flushed = self.ops.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Kind, Object, Space};

    #[test]
    fn undo_and_redo_are_in_the_log_and_survive_a_reload() {
        let mut doc = Doc::new(1, "drawdoo-00001".into(), 0, Space::default());
        let mut h = History::default();
        let before = doc.objects.clone();
        doc.objects.push(Object::new(1, Kind::Circle, 1));
        let (changes, order) = diff(&before, &doc.objects);
        h.push(&mut doc, Op { seq: 0, t: 1, action: "drew".into(), note: "drew circle-1".into(), changes, order, path: vec![], of: None, data: None });
        assert_eq!(h.undo(&mut doc, 2).as_deref(), Some("undid: drew circle-1"));
        assert!(doc.objects.is_empty());
        let reloaded = History::from_ops(h.ops.clone());
        assert!(reloaded.can_redo() && !reloaded.can_undo());
        h.redo(&mut doc, 3);
        assert_eq!(doc.objects.len(), 1);
        assert_eq!(h.ops.iter().map(|o| o.action.as_str()).collect::<Vec<_>>(), vec!["drew", "undo", "redo"]);
        assert_eq!(h.ops[1].of, Some(1));
        assert_eq!(doc.last_seq, 3);
    }
}
