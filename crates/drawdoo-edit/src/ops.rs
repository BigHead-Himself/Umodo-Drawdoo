//! The history of a drawdoo as an append-only list of steps. One gesture is
//! one step: what was done, when (Unix ms, Mindoo's clock), and every
//! object it touched as it was before and after (None: not there), plus the
//! layer order when it changed and, for drags and free-hand lines, the path of
//! the pointer. Undo and redo are steps too ("undo" of step 41), so the history
//! also tells what was taken back.
//!
//! The steps and their file (`<name>.draw.tcore`) are draw-core's (`draw_core::ops`,
//! re-exported here); the undo and redo stacks are Drawdoo's.

pub use draw_core::ops::*;

use crate::model::{Doc, Id, Object};
use std::collections::HashMap;

/// The steps of the open drawdoo and its undo and redo stacks.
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
        let (undo, redo) = stacks(&ops);
        History { flushed: ops.len(), ops, undo, redo }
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

    /// Takes the last edit back; the history gets an "undo" step.
    pub fn undo(&mut self, doc: &mut Doc, t: i64) -> Option<String> {
        let i = self.undo.pop()?;
        let (op, (changes, order)) = (&self.ops[i], self.ops[i].back());
        let step = Op { t, action: "undo".into(), note: format!("undid: {}", op.note), of: Some(op.seq), changes, order, ..Op::default() };
        self.redo.push(i);
        Some(self.does(doc, step))
    }

    pub fn redo(&mut self, doc: &mut Doc, t: i64) -> Option<String> {
        let i = self.redo.pop()?;
        let op = &self.ops[i];
        let step = Op { t, action: "redo".into(), note: format!("redid: {}", op.note), of: Some(op.seq), changes: op.changes.clone(), order: op.order.clone(), ..Op::default() };
        self.undo.push(i);
        Some(self.does(doc, step))
    }

    /// Does what a step says. Points that are hidden now stay so, and the others are seen: hiding them is no step that is
    /// taken back.
    fn does(&mut self, doc: &mut Doc, mut step: Op) -> String {
        for c in &mut step.changes {
            let (Some(now), Some(o)) = (doc.get(c.id), &mut c.after) else { continue };
            if now.points.iter().chain(&o.points).any(|p| p.hidden) {
                let now: HashMap<Id, bool> = now.points.iter().map(|p| (p.id, p.hidden)).collect();
                o.points.iter_mut().for_each(|p| p.hidden = now.get(&p.id).copied().unwrap_or(p.hidden));
            }
        }
        let to: Vec<(Id, Option<Object>)> = step.changes.iter().map(|c| (c.id, c.after.clone())).collect();
        doc.apply(&to, step.order.as_ref().map(|o| o[1].as_slice()));
        step.seq = self.next_seq(doc);
        (doc.last_seq, doc.modified) = (step.seq, step.t);
        let note = step.note.clone();
        self.ops.push(step);
        note
    }

    /// The steps not yet written to the file.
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
        let mut doc = Doc::new("drawdoo-00001".into(), 0, Space::default());
        let mut h = History::default();
        let before = doc.objects.clone();
        doc.objects.push(Object::new(1, Kind::Circle, 1));
        let (changes, order) = diff(&before, &doc.objects);
        h.push(&mut doc, Op { t: 1, action: "drew".into(), note: "drew circle-1".into(), changes, order, ..Op::default() });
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
