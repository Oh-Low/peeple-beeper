//! What the games draw their panels and banners with.

use crate::canvas::{width, Canvas, WIDTH};

/// With two cut corners, filled in.
pub fn draw_frame(c: &mut Canvas, (left, right): (i32, i32), (top, bottom): (i32, i32), cut: i32) {
    c.hline(left + cut, top, right - left - cut + 1);
    c.line(left + cut, top, left, top + cut);
    c.vline(left, top + cut, bottom - top - cut + 1);
    c.hline(left, bottom, right - left - cut + 1);
    c.line(right - cut, bottom, right, bottom - cut);
    c.vline(right, top, bottom - top - cut + 1);
    for i in 0..cut {
        c.hline(left, top + i, cut - i - 1);
        c.hline(right - i + 1, bottom - cut + 1 + i, i);
    }
}

pub static RIGHT: [&str; 5] = ["##..", ".##.", "..##", ".##.", "##.."];

/// Slanted, from the left edge to where the list ends.
pub fn draw_stripes(c: &mut Canvas, y: i32) {
    for x in (0..58).step_by(6) {
        for row in 0..7 {
            c.hline(x + 6 - row, y + row, 3);
        }
    }
    c.erase(60, y, 6, 7);
}

/// A solid bar with a cut corner, over what is drawn there.
pub fn draw_bar(c: &mut Canvas, y: i32) {
    for row in 0..11 {
        c.invert(1, y + row, 59 - (row - 7).max(0), 1);
    }
}

/// The words at twice the size, leaning to the right, on a bar that leans too. 23 high.
pub fn banner(c: &mut Canvas, top: i32, words: &[&str]) {
    const GAP: i32 = 5;
    const H: i32 = 23;
    let mut name = Canvas::new();
    let mut w = 0;
    for (i, word) in words.iter().enumerate() {
        w += if i > 0 { GAP } else { 0 };
        name.tall(w, 0, word);
        w += width(word);
    }
    let left = (WIDTH - 2 * w - 6) / 2;
    for (x, y) in (0..w).flat_map(|x| (0..9).map(move |y| (x, y))) {
        if name.get(x, y) {
            for row in [2 * y, 2 * y + 1] {
                c.hline(left + 2 * x + 6 - row / 3, top + 4 + row, 2);
            }
        }
    }
    for row in 0..H {
        let lean = (H - 1 - row) / 3;
        c.invert(lean, top + row, WIDTH - 7, 1);
    }
}

/// So many digits, the last of them tenths. The last one ends just before `right`.
pub fn readout(c: &mut Canvas, right: i32, y: i32, places: i32, tenths: u32) {
    let mut left = tenths;
    let mut x = right - DIGIT_W;
    for place in 0..places {
        if place > 1 && left == 0 {
            // Not lit, but still there.
            draw_digit(c, x, y, 8);
            for (dx, dy) in (0..DIGIT_W).flat_map(|dx| (0..19).map(move |dy| (dx, dy))) {
                if dx % 2 != 0 || dy % 2 != 0 {
                    c.put(x + dx, y + dy, false);
                }
            }
        } else {
            draw_digit(c, x, y, left % 10);
        }
        left /= 10;
        x -= DIGIT_W + 2;
        if place == 0 {
            x -= 3;
            c.rows(x + DIGIT_W + 1, y + 16, &["###", "###", "###"]);
        }
    }
}

const DIGIT_W: i32 = 11;

/// Seven segments, each with slanted ends. 19 high.
fn draw_digit(c: &mut Canvas, x: i32, y: i32, n: u32) {
    // From the lowest bit: top, top right, bottom right, bottom, bottom left, top left, middle.
    const LIT: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
    let lit = |segment: u8| LIT[n as usize] >> segment & 1 != 0;
    for i in 0..3 {
        let across = |c: &mut Canvas, y: i32, inset: i32| c.hline(x + 1 + inset, y, 9 - 2 * inset);
        let down = |c: &mut Canvas, x: i32, y: i32| c.vline(x, y + i, 8 - 2 * i);
        if lit(0) {
            across(c, y + i, i);
        }
        if lit(3) {
            across(c, y + 18 - i, i);
        }
        if lit(6) {
            across(c, y + 8 + i, (i - 1).abs() + 1);
        }
        for (segment, x, y) in
            [(1, x + 10 - i, y + 1), (2, x + 10 - i, y + 10), (4, x + i, y + 10), (5, x + i, y + 1)]
        {
            if lit(segment) {
                down(c, x, y);
            }
        }
    }
}

/// The sine of so many hundredths of a turn, times 256.
pub fn turn_of(hundredths: i32) -> i32 {
    const QUARTER: [i32; 26] = [
        0, 16, 32, 48, 64, 79, 94, 109, 123, 137, 150, 163, 175, 187, 197, 207, 216, 224, 232, 238, 243, 248, 251, 254, 255, 256,
    ];
    let n = hundredths.rem_euclid(100);
    let half = n % 50;
    let size = QUARTER[half.min(50 - half) as usize];
    if n < 50 { size } else { -size }
}
