//! A text that is being written, with the keys that every text field of Umodo knows.

use crate::editor::vk;
use std::ops::Range;

/// The text, the caret, and the other end of what is selected. Both count characters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Written {
    pub text: String,
    pub caret: usize,
    pub from: usize,
    /// How it was before each change, the last one last, and what was undone.
    was: Vec<State>,
    undone: Vec<State>,
    /// Characters are being typed one after the other: they are undone together, word by word.
    typing: bool,
}

type State = (String, usize, usize);

/// What a key has done.
#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    /// It isn't a key of text fields.
    Nothing,
    Moved,
    Changed,
    /// This goes to the clipboard.
    Copied(String),
    /// What is on the clipboard has to come here, with [`Written::put`].
    Paste,
}

impl Written {
    /// All of it is selected: the first character that is typed replaces it.
    pub fn new(text: &str) -> Written {
        Written { text: text.into(), caret: text.chars().count(), ..Default::default() }
    }

    fn long(&self) -> usize {
        self.text.chars().count()
    }

    fn byte(&self, n: usize) -> usize {
        self.text.char_indices().nth(n).map_or(self.text.len(), |c| c.0)
    }

    pub fn chosen(&self) -> Range<usize> {
        self.caret.min(self.from)..self.caret.max(self.from)
    }

    /// What is selected.
    pub fn picked(&self) -> String {
        let r = self.chosen();
        self.text[self.byte(r.start)..self.byte(r.end)].into()
    }

    fn keep(&mut self) {
        self.was.push((self.text.clone(), self.caret, self.from));
        self.undone.clear();
        self.typing = false;
    }

    fn take_out(&mut self, r: Range<usize>) {
        let b = self.byte(r.start)..self.byte(r.end);
        self.text.replace_range(b, "");
        (self.caret, self.from) = (r.start, r.start);
    }

    /// Writes this at the caret, in place of what is selected.
    pub fn put(&mut self, s: &str) {
        let mut c = s.chars();
        let one = c.next().filter(|_| c.next().is_none());
        if !(self.typing && one.is_some() && self.chosen().is_empty()) {
            self.keep();
        }
        self.typing = one.is_some_and(|c| !c.is_whitespace());
        self.take_out(self.chosen());
        let at = self.byte(self.caret);
        self.text.insert_str(at, s);
        self.caret += s.chars().count();
        self.from = self.caret;
    }

    /// The caret goes there. `more`: what is between is selected.
    pub fn go(&mut self, to: usize, more: bool) {
        self.typing = false;
        self.caret = to.min(self.long());
        if !more {
            self.from = self.caret;
        }
    }

    /// Selects the word that this character is in.
    pub fn word_at(&mut self, n: usize) {
        self.go(n + 1, false);
        self.from = self.word(true);
        self.caret = self.from;
        self.caret = self.word(false);
        self.typing = false;
    }

    /// Where a word begins before the caret, or ends after it.
    fn word(&self, back: bool) -> usize {
        let c: Vec<char> = self.text.chars().collect();
        let of_word = |c: char| c.is_alphanumeric() || c == '_';
        let mut n = self.caret.min(c.len());
        for inside in [false, true] {
            while if back { n > 0 && of_word(c[n - 1]) == inside } else { n < c.len() && of_word(c[n]) == inside } {
                n = if back { n - 1 } else { n + 1 };
            }
        }
        n
    }

    /// Where each line begins and ends.
    fn lines(&self) -> Vec<Range<usize>> {
        let mut at = 0;
        self.text
            .split('\n')
            .map(|l| {
                let r = at..at + l.chars().count();
                at = r.end + 1;
                r
            })
            .collect()
    }

    fn row(&self, n: usize) -> usize {
        self.lines().iter().rposition(|l| l.start <= n).unwrap_or(0)
    }

    /// Does what a key does in a text field.
    pub fn key(&mut self, k: u16, ctrl: bool, shift: bool) -> Did {
        let (some, lines) = (!self.chosen().is_empty(), self.lines());
        let row = self.row(self.caret);
        let along = self.caret - lines[row].start;
        let to = match k {
            vk::LEFT if ctrl => self.word(true),
            vk::LEFT if some && !shift => self.chosen().start,
            vk::LEFT => self.caret.saturating_sub(1),
            vk::RIGHT if ctrl => self.word(false),
            vk::RIGHT if some && !shift => self.chosen().end,
            vk::RIGHT => self.caret + 1,
            vk::HOME => if ctrl { 0 } else { lines[row].start },
            vk::END => if ctrl { self.long() } else { lines[row].end },
            vk::UP => if row == 0 { 0 } else { (lines[row - 1].start + along).min(lines[row - 1].end) },
            vk::DOWN => lines.get(row + 1).map_or(self.long(), |l| (l.start + along).min(l.end)),
            vk::A if ctrl => {
                self.go(self.long(), false);
                self.from = 0;
                return Did::Moved;
            }
            vk::C | vk::X if ctrl && some => {
                let s = self.picked();
                if k == vk::X {
                    self.keep();
                    self.take_out(self.chosen());
                }
                return Did::Copied(s);
            }
            vk::V if ctrl => return Did::Paste,
            vk::Z | vk::Y if ctrl => {
                let again = k == vk::Y || shift;
                let Some(s) = (if again { &mut self.undone } else { &mut self.was }).pop() else { return Did::Moved };
                let now = (std::mem::replace(&mut self.text, s.0), self.caret, self.from);
                if again { &mut self.was } else { &mut self.undone }.push(now);
                (self.caret, self.from, self.typing) = (s.1, s.2, false);
                return Did::Changed;
            }
            vk::BACK | vk::DELETE => {
                let r = match (some, k) {
                    (true, _) => self.chosen(),
                    (_, vk::BACK) => (if ctrl { self.word(true) } else { self.caret.saturating_sub(1) })..self.caret,
                    _ => self.caret..(if ctrl { self.word(false) } else { (self.caret + 1).min(self.long()) }),
                };
                if r.is_empty() {
                    return Did::Moved;
                }
                self.keep();
                self.take_out(r);
                return Did::Changed;
            }
            _ => return Did::Nothing,
        };
        self.go(to, shift);
        Did::Moved
    }

    /// The line that the caret is in, and what stands before it there.
    pub fn place(&self) -> (usize, String) {
        let (row, lines) = (self.row(self.caret), self.lines());
        (row, self.text[self.byte(lines[row].start)..self.byte(self.caret)].into())
    }

    /// What is selected, line by line: which line, what stands before it there, and the selected part.
    pub fn marked(&self) -> Vec<(usize, String, String)> {
        let r = self.chosen();
        let of = |a: usize, b: usize| self.text[self.byte(a)..self.byte(b)].to_string();
        let all = self.lines().into_iter().enumerate().filter(|(_, l)| l.start < r.end && l.end >= r.start && !r.is_empty());
        all.map(|(n, l)| (n, of(l.start, r.start.clamp(l.start, l.end)), of(r.start.max(l.start), r.end.min(l.end)))).collect()
    }

    /// The character at a place: `x` from where its line begins. `wide` says how wide a text is.
    pub fn at(&self, row: usize, x: f64, wide: &dyn Fn(&str) -> f64) -> usize {
        let lines = self.lines();
        let l = &lines[row.min(lines.len() - 1)];
        let start = self.byte(l.start);
        let end = |n: usize| wide(&self.text[start..self.byte(n)]);
        // Half of a character belongs to the one before.
        (l.start..l.end).find(|n| (end(*n) + end(n + 1)) / 2.0 > x).unwrap_or(l.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_jumped_over_selected_and_deleted() {
        let mut w = Written::new("the red, lamp_post");
        w.go(0, false);
        w.key(vk::RIGHT, true, false);
        w.key(vk::RIGHT, true, false);
        assert_eq!((w.caret, w.from), (7, 7));
        w.key(vk::RIGHT, true, true);
        assert_eq!(w.picked(), ", lamp_post");
        w.key(vk::LEFT, true, false);
        assert_eq!((w.caret, w.from), (9, 9));
        w.key(vk::LEFT, true, true);
        w.key(vk::LEFT, true, true);
        assert_eq!(w.picked(), "the red, ");
        // Without Shift, an arrow goes to the end of what was selected.
        w.key(vk::RIGHT, false, false);
        assert_eq!((w.caret, w.from), (9, 9));
        assert_eq!(w.key(vk::BACK, true, false), Did::Changed);
        assert_eq!(w.text, "the lamp_post");
        w.key(vk::DELETE, true, false);
        assert_eq!(w.text, "the ");
        w.key(vk::Z, true, false);
        w.key(vk::Z, true, false);
        assert_eq!(w.text, "the red, lamp_post");
        w.key(vk::Y, true, false);
        assert_eq!(w.text, "the lamp_post");
        w.word_at(6);
        assert_eq!(w.picked(), "lamp_post");
    }

    #[test]
    fn typing_replaces_what_is_selected_and_is_undone_in_words() {
        let mut w = Written::new("old");
        for c in "ä new".chars() {
            w.put(&c.to_string());
        }
        assert_eq!(w.text, "ä new");
        w.key(vk::Z, true, false);
        assert_eq!(w.text, "ä ");
        w.key(vk::Z, true, false);
        w.key(vk::Z, true, false);
        assert_eq!((w.text.as_str(), w.picked().as_str()), ("old", "old"));
        assert_eq!(w.key(vk::X, true, false), Did::Copied("old".into()));
        assert_eq!((w.key(vk::C, true, false), w.key(vk::V, true, false), w.text.as_str()), (Did::Nothing, Did::Paste, ""));
    }

    #[test]
    fn lines_have_their_own_home_and_end() {
        let mut w = Written::new("one\ntwenty\nsix");
        w.go(8, false);
        assert_eq!(w.place(), (1, "twen".into()));
        w.key(vk::UP, false, false);
        assert_eq!(w.caret, 3);
        w.key(vk::DOWN, false, false);
        w.key(vk::HOME, false, true);
        assert_eq!(w.marked(), [(1, "".into(), "twe".into())]);
        w.key(vk::END, true, false);
        w.go(1, true);
        assert_eq!(w.marked(), [(0, "o".into(), "ne".into()), (1, "".into(), "twenty".into()), (2, "".into(), "six".into())]);
        assert_eq!(w.at(1, 20.0, &|s| s.len() as f64 * 10.0), 6);
        assert_eq!(w.at(1, 500.0, &|s| s.len() as f64 * 10.0), 10);
    }
}
