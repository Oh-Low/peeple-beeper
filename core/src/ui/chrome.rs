//! Drawing shared by several screens.

use crate::canvas::{width, Canvas, Font, WIDTH};
use crate::util::{text, Text};

/// The right end of most rows of text.
pub const RIGHT: i32 = 124;

/// Lists in the small font, under a title.
pub const LIST_Y: i32 = 16;
pub const LIST_PITCH: i32 = 8;
pub const LIST_ROWS: usize = 6;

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

/// The title bar and the time of day.
pub fn title_and_time(c: &mut Canvas, s: impl AsRef<[u8]>, time: Time) {
    title(c, s);
    c.small(107, 3, time_text(time));
}

/// The top of a page: the title bar, the time, and a rule under them.
pub fn page(c: &mut Canvas, s: impl AsRef<[u8]>, time: Time) {
    title_and_time(c, s, time);
    c.hline(1, 13, 90);
}

/// The first row to show so that the chosen one is in view.
pub fn first_row(sel: usize, visible: usize) -> usize {
    (sel + 1).saturating_sub(visible)
}

/// Draws the rows of a list that are in view, and marks the chosen one.
pub fn list(
    c: &mut Canvas,
    len: usize,
    sel: usize,
    visible: usize,
    mut row: impl FnMut(&mut Canvas, usize, i32),
) {
    let first = first_row(sel, visible);
    for (i, y) in (first..len).zip((LIST_Y..).step_by(LIST_PITCH as usize)).take(visible) {
        row(c, i, y);
        if i == sel {
            c.invert(0, y - 1, WIDTH, LIST_PITCH);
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
