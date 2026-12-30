//! Typing with a knob.

use super::chrome::{self, Time};
use crate::canvas::{ink_width, width, Canvas, Font};
use crate::util::{Body, Text};

/// The keys left of the rule, by row.
const LEFT: [(&str, Key); 4] =
    [("SPACE", Key::Char(b' ')), ("SAVE", Key::Save), ("DEL", Key::Delete), ("OK", Key::Done)];
/// The letters come in order of how common they are.
const RIGHT: [&str; 4] =
    ["ETAOINSRHDLUC", "MFYWGPBVKXQJZ", "1234567890", ".,?!'@#$%^&*()-_+=/"];
const ROW_Y: [i32; 4] = [33, 41, 49, 57];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Char(u8),
    Save,
    Delete,
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pressed {
    Typed,
    Save,
    Done,
}

pub struct Editor {
    draft: Body,
    max: usize,
    /// Which key the knob is on.
    at: usize,
    caret: usize,
    can_save: bool,
}

impl Editor {
    pub const fn new() -> Self {
        Editor { draft: Body::EMPTY, max: 1, at: 0, caret: 0, can_save: false }
    }

    pub fn open(&mut self, start: impl AsRef<[u8]>, max: usize, can_save: bool) {
        let draft = Body::new(start);
        *self = Editor { draft, max, at: 0, caret: draft.len(), can_save };
        self.go_to_e();
    }

    /// What was typed, without spaces at the end.
    pub fn text(&self) -> Body {
        self.draft.trimmed()
    }

    /// Keys in the order the knob meets them: up the left column, then along each row. Turning
    /// left from E reaches Space first.
    fn keys(&self) -> impl Iterator<Item = (usize, Key)> {
        let can_save = self.can_save;
        let left = (0..4).rev().map(|row| (row, LEFT[row].1));
        let right = (0..4).flat_map(|row| RIGHT[row].bytes().map(move |b| (row, Key::Char(b))));
        left.filter(move |(_, key)| can_save || *key != Key::Save).chain(right)
    }

    fn left_keys(&self) -> usize {
        3 + self.can_save as usize
    }

    fn go_to_e(&mut self) {
        self.at = self.left_keys();
    }

    pub fn turn(&mut self, dir: i32) {
        self.at = (self.at as i32 + dir).rem_euclid(self.keys().count() as i32) as usize;
    }

    pub fn press(&mut self) -> Pressed {
        match self.keys().nth(self.at) {
            Some((_, Key::Save)) => return Pressed::Save,
            Some((_, Key::Done)) => return Pressed::Done,
            Some((_, Key::Delete)) => self.delete(),
            Some((_, Key::Char(b))) => {
                self.insert(b);
                if b.is_ascii_alphabetic() {
                    self.go_to_e();
                }
            }
            None => {}
        }
        Pressed::Typed
    }

    /// Also for typing on a computer's keyboard at the bench.
    pub fn insert(&mut self, b: u8) {
        if self.draft.len() < self.max && (32..=126).contains(&b) {
            self.draft.insert(self.caret, b);
            self.caret += 1;
        }
    }

    pub fn delete(&mut self) {
        if self.caret > 0 {
            self.caret -= 1;
            self.draft.remove(self.caret);
        }
    }

    pub fn draw(&self, c: &mut Canvas, title: &str, time: Time) {
        let top = chrome::page(c, title, time);
        if c.is_tall() {
            return self.draw_tall(c, top);
        }
        self.draw_draft(c);
        c.hline(1, 25, 90);

        let mut right_x = [34; 4];
        for (i, (row, key)) in self.keys().enumerate() {
            let y = ROW_Y[row];
            let (x, w) = if i < self.left_keys() {
                let label = LEFT[row].0;
                c.small(4, y, label);
                (3, width(label) + 2)
            } else {
                let Key::Char(b) = key else { continue };
                let (x, w) = (right_x[row], ink_width(b));
                c.small(x, y, [b]);
                right_x[row] += w + 2;
                (x, w)
            };
            if i == self.at {
                c.invert(x, y - 1, w, Font::Small.height() + 1);
            }
        }
        c.vline(30, 32, 32);
    }

    /// The draft on several lines, and under it the keys in the order the knob meets them.
    fn draw_tall(&self, c: &mut Canvas, top: i32) {
        const X: i32 = 2;
        const ROOM: i32 = 60;
        const KEYS_Y: i32 = 56;
        let draft = self.draft.as_bytes();
        let rows = (KEYS_Y - 4 - top) / 8;

        // Once to find the caret, and again to draw the lines around it.
        let mut caret = (0, 0, 0);
        for draw in [false, true] {
            let first = (caret.1 - rows + 1).max(0);
            let (mut x, mut row) = (0, 0);
            for i in 0..=draft.len() {
                let w = draft.get(i).map_or(4, |&b| width([b]));
                if x + w > ROOM {
                    (x, row) = (0, row + 1);
                }
                if i == self.caret {
                    caret = (x, row, w);
                }
                if draw && i < draft.len() && (first..first + rows).contains(&row) {
                    c.small(X + x, top + (row - first) * 8, [draft[i]]);
                }
                x += w;
            }
            if draw {
                let (x, row, w) = caret;
                c.invert(X + x, top + (row - first) * 8, w, Font::Small.height());
            }
        }
        c.hline(1, KEYS_Y - 4, 62);

        let (mut x, mut y, mut group) = (X, KEYS_Y, LEFT.len());
        for (i, (row, key)) in self.keys().enumerate() {
            let control = i < self.left_keys();
            let (label, w) = match key {
                Key::Char(b) if !control => ([b], ink_width(b)),
                _ => ([0], width(LEFT[row].0) - 1),
            };
            // Letters, digits, and signs each start a line, and so does one that is full. The two
            // rows of letters run together.
            let kind = if control { 0 } else { row.max(1) };
            if group != kind && i > 0 || x + w > X + ROOM {
                (x, y) = (X, y + if group == 0 && kind != 0 { 11 } else { 8 });
            }
            group = kind;
            if control {
                c.small(x, y, LEFT[row].0);
            } else {
                c.small(x, y, label);
            }
            if i == self.at {
                c.invert(x - 1, y - 1, w + 2, Font::Small.height() + 1);
            }
            x += w + if control { 6 } else { 2 };
        }
    }

    /// Long text scrolls so that the caret stays in view.
    fn draw_draft(&self, c: &mut Canvas) {
        const X: i32 = 4;
        const ROOM: i32 = chrome::RIGHT - X + 1;
        let draft = self.draft.as_bytes();
        let caret_w = draft.get(self.caret).map_or(4, |&b| width([b]));
        let before = &draft[..self.caret];
        let start = (0..self.caret)
            .find(|&start| width(&before[start..]) + caret_w <= ROOM)
            .unwrap_or(self.caret);

        let mut shown = Text::<39>::EMPTY;
        let mut x = X;
        for &b in &draft[start..] {
            x += width([b]);
            if x > X + ROOM {
                break;
            }
            shown.push(b);
        }
        c.small(X, 17, shown);
        let caret_x = X + width(&before[start..]);
        if caret_x < chrome::RIGHT {
            c.invert(caret_x, 17, caret_w, Font::Small.height());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_goes_back_to_e() {
        let mut e = Editor::new();
        e.open("", 15, false);
        e.press();
        e.turn(1);
        e.press();
        e.press();
        assert_eq!(e.text(), Body::new("ETE"));
        e.turn(-1);
        e.press();
        assert_eq!(e.text(), Body::new("ETE"), "a space at the end is dropped");
    }
}
