//! Drawing shared by several screens.
//!
//! With the pager on its side the page is 64 wide and 128 high. Screens with a picture put it under
//! the words, where a wide page has it on the right. Lists give each row two lines.

use crate::canvas::{width, wrap, Canvas, Font};
use crate::util::{text, Text};

/// The right end of most rows of text.
pub const RIGHT: i32 = 124;

/// Lists in the small font, under a title.
pub const LIST_Y: i32 = 16;
pub const LIST_PITCH: i32 = 8;
pub const LIST_ROWS: usize = 6;

/// Where the rows of a list go.
pub struct Rows {
    pub top: i32,
    pub pitch: i32,
    pub visible: usize,
}

impl Rows {
    pub const WIDE: Rows = Rows { top: LIST_Y, pitch: LIST_PITCH, visible: LIST_ROWS };

    /// From `top` to the bottom. On a tall page each row has this many lines.
    pub fn below(c: &Canvas, top: i32, lines: i32) -> Rows {
        if !c.is_tall() {
            return Rows::WIDE;
        }
        let pitch = lines * LIST_PITCH;
        Rows { top, pitch, visible: ((c.height() + 1 - top) / pitch) as usize }
    }
}

/// Where the half of the page with the picture starts.
pub fn picture_half(c: &Canvas) -> (i32, i32) {
    if c.is_tall() { (0, 64) } else { (64, 0) }
}

/// Breaks text into at most `max` lines that fit the page. Returns where the next would go.
pub fn lines(c: &mut Canvas, font: Font, x: i32, y: i32, s: impl AsRef<[u8]>, max: usize) -> i32 {
    let mut out: [&[u8]; 9] = [b""; 9];
    let max = max.min(out.len());
    let n = wrap(s.as_ref(), c.width() - 2 - x, &mut out[..max]);
    let pitch = font.height() + 1;
    for (line, y) in out[..n].iter().zip((y..).step_by(pitch as usize)) {
        c.text(font, x, y, line);
    }
    y + n as i32 * pitch
}

/// The slanted title bar, with three stripes after it.
pub fn title(c: &mut Canvas, s: impl AsRef<[u8]>) {
    c.small(11, 3, s);
    for y in 0..9 {
        let left = (6 - y).max(1);
        c.invert(left, 1 + y, 64 - left - y, 1);
    }
    for stripe in 0..3 {
        for y in 0..=7 - stripe {
            c.hline(66 - y + stripe * 5, 1 + y, 3);
        }
    }
}

pub type Time = Option<(u8, u8)>;

pub fn time_text(time: Time) -> Text<40> {
    match time {
        Some((hour, minute)) => text!("{hour:02}:{minute:02}"),
        None => text!("--:--"),
    }
}

/// The title bar and the time of day. Returns whether both fit on one line.
pub fn title_and_time(c: &mut Canvas, s: impl AsRef<[u8]>, time: Time) -> bool {
    let s = s.as_ref();
    if !c.is_tall() {
        title(c, s);
        framed_right(c, 1, time_text(time));
        return true;
    }
    let short = width(s) <= 31;
    if short {
        // A cut corner, since there is no room beside the time for a long slant.
        c.small(5, 3, s);
        for y in 0..9 {
            let left = (6 - y).max(1);
            c.invert(left, 1 + y, 38 - left - (y - 5).max(0), 1);
        }
    } else {
        title(c, s);
    }
    framed_right(c, if short { 1 } else { 11 }, time_text(time));
    short
}

/// How much room `framed` takes, with its shadow.
pub fn framed_width(s: impl AsRef<[u8]>) -> i32 {
    width(s) + 6
}

fn framed_right(c: &mut Canvas, y: i32, s: impl AsRef<[u8]>) {
    let s = s.as_ref();
    framed(c, c.width() - framed_width(s), y, s);
}

/// Small text in a thin frame with two corners cut as on a title bar, and a shadow below it and to
/// its right. It is 10 high.
pub fn framed(c: &mut Canvas, left: i32, y: i32, s: impl AsRef<[u8]>) {
    const CUT: i32 = 3;
    let s = s.as_ref();
    let bottom = y + 8;
    let right = left + framed_width(s) - 1;
    let last = right - 1;
    // It can go over a mascot.
    c.erase(left, y, framed_width(s), 10);
    c.small(left + 3, y + 1, s);
    c.hline(left + CUT, y, right - left - CUT);
    c.line(left + CUT, y, left, y + CUT);
    c.vline(left, y + CUT, 8 - CUT + 1);
    c.hline(left, bottom, right - left - CUT);
    c.line(last - CUT, bottom, last, bottom - CUT);
    c.vline(last, y, 8 - CUT + 1);

    c.hline(left + 1, bottom + 1, right - left - CUT);
    c.vline(right, y + 1, 8 - CUT + 1);
    // Twice, since two slanted lines side by side have holes between them.
    c.line(right - CUT, bottom, right, bottom - CUT);
    c.line(right - CUT, bottom + 1, right, bottom - CUT + 1);
}

/// The top of a page: the title bar, the time, and a rule under them. Returns where the rest of
/// the page starts.
pub fn page(c: &mut Canvas, s: impl AsRef<[u8]>, time: Time) -> i32 {
    let short = title_and_time(c, s, time);
    if short {
        c.hline(1, 13, if c.is_tall() { 45 } else { 90 });
        LIST_Y
    } else {
        c.hline(1, 16, 36);
        LIST_Y + 7
    }
}

/// The first row to show so that the chosen one is in view.
pub fn first_row(sel: usize, visible: usize) -> usize {
    (sel + 1).saturating_sub(visible)
}

/// Draws the rows of a list that are in view, and marks the chosen one.
pub fn list(
    c: &mut Canvas,
    rows: Rows,
    len: usize,
    sel: usize,
    mut row: impl FnMut(&mut Canvas, usize, i32),
) {
    let Rows { top, pitch, visible } = rows;
    let first = first_row(sel, visible);
    for (i, y) in (first..len).zip((top..).step_by(pitch as usize)).take(visible) {
        row(c, i, y);
        if i == sel {
            c.invert(0, y - 1, c.width(), pitch);
        }
    }
}

/// A solid bar with its bottom right corner cut at 45 degrees.
pub fn invert_cut(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
    for row in 0..h {
        c.invert(x, y + row, (w - row - 1).max(0), 1);
    }
}

/// Marks a label already drawn in the left half, with an arrow on each side.
pub fn mark(c: &mut Canvas, x: i32, y: i32, label: &str) {
    let w = width(label);
    c.invert(x, y, w, Font::Small.height());
    const LEFT: [&str; 5] = ["#", "##", "##", "##", "#"];
    const RIGHT: [&str; 5] = [".#", "##", "##", "##", ".#"];
    c.rows(x - 5, y + 1, &LEFT);
    c.rows(x + w + 2, y + 1, &RIGHT);
}
