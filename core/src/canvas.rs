//! The 128 × 64 picture, and drawing on it.
//!
//! Anything drawn outside the picture is ignored, so callers may let things hang over an edge.

use crate::font;

pub const WIDTH: i32 = 128;
pub const HEIGHT: i32 = 64;
pub const BYTES: usize = (WIDTH * HEIGHT / 8) as usize;
/// The solid bar with a title in it.
pub const HEADER_H: i32 = 9;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Small,
    Tall,
}

impl Font {
    pub const fn height(self) -> i32 {
        match self {
            Font::Small => 7,
            Font::Tall => 8,
        }
    }
}

/// A one-colour picture in the screen's own format. A set bit is ink.
pub struct Picture {
    pub width: i32,
    pub height: i32,
    pub bits: &'static [u8],
}

impl Picture {
    pub fn ink(&self, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return false;
        }
        self.bits[((y >> 3) * self.width + x) as usize] & (1 << (y & 7)) != 0
    }
}

/// The edge of the pager that is at the top, named as when the screen is wide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Top,
    Left,
    Right,
}

/// 8 bands of 128 bytes. Each byte is 8 stacked pixels, with the top one in the lowest bit.
///
/// The bytes are always as the screen wants them. With the left or right edge up, everything is
/// drawn on a page 64 wide and 128 high, and turned on its way into the bytes.
#[derive(Clone)]
pub struct Canvas(pub [u8; BYTES], Edge);

/// Whether they look the same on the screen.
impl PartialEq for Canvas {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Canvas {
    pub const fn new() -> Canvas {
        Self::with_up(Edge::Top)
    }

    pub const fn with_up(up: Edge) -> Canvas {
        Canvas([0; BYTES], up)
    }

    pub fn up(&self) -> Edge {
        self.1
    }

    pub fn is_tall(&self) -> bool {
        self.1 != Edge::Top
    }

    pub fn width(&self) -> i32 {
        if self.is_tall() { HEIGHT } else { WIDTH }
    }

    pub fn height(&self) -> i32 {
        if self.is_tall() { WIDTH } else { HEIGHT }
    }

    /// The same screen, for someone who holds it with another edge up.
    pub fn seen_from(&self, up: Edge) -> Canvas {
        Canvas(self.0, up)
    }

    pub fn clear(&mut self) {
        self.0.fill(0);
    }

    fn spot(&self, x: i32, y: i32) -> Option<(usize, u8)> {
        let (x, y) = match self.1 {
            Edge::Top => (x, y),
            Edge::Left => (y, HEIGHT - 1 - x),
            Edge::Right => (WIDTH - 1 - y, x),
        };
        let inside = (0..WIDTH).contains(&x) && (0..HEIGHT).contains(&y);
        inside.then(|| (((y >> 3) * WIDTH + x) as usize, 1 << (y & 7)))
    }

    pub fn get(&self, x: i32, y: i32) -> bool {
        self.spot(x, y).is_some_and(|(i, bit)| self.0[i] & bit != 0)
    }

    pub fn put(&mut self, x: i32, y: i32, on: bool) {
        if let Some((i, bit)) = self.spot(x, y) {
            if on {
                self.0[i] |= bit;
            } else {
                self.0[i] &= !bit;
            }
        }
    }

    pub fn set(&mut self, x: i32, y: i32) {
        self.put(x, y, true);
    }

    pub fn invert(&mut self, x: i32, y: i32, w: i32, h: i32) {
        for yy in y..y + h {
            for xx in x..x + w {
                if let Some((i, bit)) = self.spot(xx, yy) {
                    self.0[i] ^= bit;
                }
            }
        }
    }

    pub fn invert_all(&mut self) {
        self.0.iter_mut().for_each(|b| *b = !*b);
    }

    pub fn erase(&mut self, x: i32, y: i32, w: i32, h: i32) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.put(xx, yy, false);
            }
        }
    }

    pub fn hline(&mut self, x: i32, y: i32, w: i32) {
        (x..x + w).for_each(|x| self.set(x, y));
    }

    pub fn vline(&mut self, x: i32, y: i32, h: i32) {
        (y..y + h).for_each(|y| self.set(x, y));
    }

    pub fn frame(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.hline(x, y, w);
        self.hline(x, y + h - 1, w);
        self.vline(x, y, h);
        self.vline(x + w - 1, y, h);
    }

    pub fn line(&mut self, mut x0: i32, mut y0: i32, x1: i32, y1: i32) {
        let (dx, dy) = ((x1 - x0).abs(), (y1 - y0).abs());
        let sx = if x1 < x0 { -1 } else { 1 };
        let sy = if y1 < y0 { -1 } else { 1 };
        let mut err = dx - dy;
        loop {
            self.set(x0, y0);
            if x0 == x1 && y0 == y1 {
                return;
            }
            let e2 = err * 2;
            if e2 > -dy {
                err -= dy;
                x0 += sx;
            }
            if e2 < dx {
                err += dx;
                y0 += sy;
            }
        }
    }

    pub fn disc(&mut self, cx: i32, cy: i32, rx: i32, ry: i32, on: bool) {
        for y in -ry..=ry {
            for x in -rx..=rx {
                if x * x * ry * ry + y * y * rx * rx <= rx * rx * ry * ry {
                    self.put(cx + x, cy + y, on);
                }
            }
        }
    }

    /// A picture typed as rows of text. `#` is ink.
    pub fn rows(&mut self, x: i32, y: i32, rows: &[&str]) {
        for (row, line) in rows.iter().enumerate() {
            for (col, c) in line.bytes().enumerate() {
                if c == b'#' {
                    self.set(x + col as i32, y + row as i32);
                }
            }
        }
    }

    /// Adds the ink of a picture and leaves its paper see-through.
    pub fn picture(&mut self, p: &Picture, x: i32, y: i32) {
        self.picture_flipped(p, x, y, false, false);
    }

    pub fn picture_flipped(&mut self, p: &Picture, x: i32, y: i32, flip_x: bool, flip_y: bool) {
        for yy in 0..p.height {
            for xx in 0..p.width {
                let sx = if flip_x { p.width - 1 - xx } else { xx };
                let sy = if flip_y { p.height - 1 - yy } else { yy };
                if p.ink(sx, sy) {
                    self.set(x + xx, y + yy);
                }
            }
        }
    }

    /// Fills a box with the middle of a picture, paper included.
    pub fn picture_boxed(&mut self, p: &Picture, x: i32, y: i32, w: i32, h: i32) {
        let (vw, vh) = (p.width.min(w), p.height.min(h));
        let (sx, sy) = ((p.width - vw) / 2, (p.height - vh) / 2);
        let (ox, oy) = (x + (w - vw) / 2, y + (h - vh) / 2);
        for yy in 0..vh {
            for xx in 0..vw {
                self.put(ox + xx, oy + yy, p.ink(sx + xx, sy + yy));
            }
        }
    }

    pub fn text(&mut self, font: Font, x: i32, y: i32, s: impl AsRef<[u8]>) {
        let mut cx = x;
        for c in chars(s.as_ref()) {
            if cx >= self.width() {
                return;
            }
            for (dx, col) in columns(c, font).iter().enumerate() {
                for dy in 0..font.height() {
                    if col & (1 << dy) != 0 {
                        self.set(cx + dx as i32, y + dy);
                    }
                }
            }
            cx += advance(c);
        }
    }

    pub fn small(&mut self, x: i32, y: i32, s: impl AsRef<[u8]>) {
        self.text(Font::Small, x, y, s);
    }

    pub fn tall(&mut self, x: i32, y: i32, s: impl AsRef<[u8]>) {
        self.text(Font::Tall, x, y, s);
    }

    /// Ends one pixel before `right`.
    pub fn small_right(&mut self, right: i32, y: i32, s: impl AsRef<[u8]>) {
        let s = s.as_ref();
        self.small(right - width(s), y, s);
    }

    pub fn tall_centered(&mut self, y: i32, s: impl AsRef<[u8]>) {
        let s = s.as_ref();
        self.tall(((self.width() - width(s)) / 2).max(0), y, s);
    }

    /// Text that does not fit in `max` pixels is cut short and ends in a dot.
    pub fn text_clipped(&mut self, font: Font, x: i32, y: i32, s: impl AsRef<[u8]>, max: i32) {
        let (shown, dot) = clip(s.as_ref(), max);
        self.text(font, x, y, shown);
        self.text(font, x + width(shown), y, dot);
    }

    pub fn small_clipped(&mut self, x: i32, y: i32, s: impl AsRef<[u8]>, max: i32) {
        self.text_clipped(Font::Small, x, y, s, max);
    }

    pub fn tall_clipped(&mut self, x: i32, y: i32, s: impl AsRef<[u8]>, max: i32) {
        self.text_clipped(Font::Tall, x, y, s, max);
    }

    /// A solid bar across the top with a title in it.
    pub fn header(&mut self, title: impl AsRef<[u8]>) {
        self.tall(4, 1, fit(title.as_ref(), self.width() - 6));
        self.invert(0, 0, self.width(), HEADER_H);
    }

    /// `self` becomes the view part way between two screens. A positive `shift` moves left. All of
    /// them have the same edge up.
    pub fn slide(&mut self, from: &Canvas, to: &Canvas, shift: i32) {
        self.1 = to.1;
        if self.is_tall() {
            return self.slide_tall(from, to, shift);
        }
        let w = WIDTH as usize;
        let s = (shift.unsigned_abs() as usize).min(w);
        for ((d, f), t) in
            self.0.chunks_mut(w).zip(from.0.chunks(w)).zip(to.0.chunks(w))
        {
            if shift >= 0 {
                d[..w - s].copy_from_slice(&f[s..]);
                d[w - s..].copy_from_slice(&t[..s]);
            } else {
                d[..s].copy_from_slice(&t[w - s..]);
                d[s..].copy_from_slice(&f[..w - s]);
            }
        }
    }
}

impl Canvas {
    /// Sideways on a tall page is up or down in the bytes, so this moves whole columns of them.
    fn slide_tall(&mut self, from: &Canvas, to: &Canvas, shift: i32) {
        let w = WIDTH as usize;
        let column = |c: &Canvas, x: usize| {
            u64::from_le_bytes(core::array::from_fn(|band| c.0[band * w + x]))
        };
        let s = shift.unsigned_abs().min(HEIGHT as u32);
        let rest = HEIGHT as u32 - s;
        // The left of the page is the top of the bytes with the right edge up.
        let to_top = (shift >= 0) == (to.1 == Edge::Right);
        for x in 0..w {
            let (f, t) = (column(from, x), column(to, x));
            let bits = if to_top {
                f.checked_shr(s).unwrap_or(0) | t.checked_shl(rest).unwrap_or(0)
            } else {
                f.checked_shl(s).unwrap_or(0) | t.checked_shr(rest).unwrap_or(0)
            };
            for (band, byte) in bits.to_le_bytes().into_iter().enumerate() {
                self.0[band * w + x] = byte;
            }
        }
    }
}

/// A box in which one picture pushes another out sideways.
pub struct Pane {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Canvas {
    /// As [`Canvas::slide`], inside a box only.
    pub fn slide_pane(&mut self, pane: &Pane, from: &Canvas, to: &Canvas, shift: i32) {
        for x in 0..pane.w {
            let sx = x + shift;
            let (src, sx) = if (0..pane.w).contains(&sx) {
                (from, sx)
            } else {
                (to, sx.rem_euclid(pane.w))
            };
            for y in pane.y..pane.y + pane.h {
                self.put(pane.x + x, y, src.get(pane.x + sx, y));
            }
        }
    }
}

impl Default for Canvas {
    fn default() -> Self {
        Self::new()
    }
}

// --- Characters ---

const HEART: u32 = 0x2665;
const GEAR: u32 = 0x2699;

/// Decodes UTF-8 and gives each character with the offset just past it. A byte that is not valid
/// UTF-8 counts as one character, since text from the radio may be anything.
struct Chars<'a> {
    s: &'a [u8],
    at: usize,
}

impl Iterator for Chars<'_> {
    type Item = (u32, usize);

    fn next(&mut self) -> Option<(u32, usize)> {
        let s = &self.s[self.at..];
        let first = *s.first()? as u32;
        let more = |i: usize| s.get(i).filter(|&&b| b & 0xc0 == 0x80).map(|&b| (b & 0x3f) as u32);
        let (lead, extra) = match first {
            0xc0..=0xdf => (first & 0x1f, 1),
            0xe0..=0xef => (first & 0x0f, 2),
            0xf0..=0xf7 => (first & 0x07, 3),
            _ => (first, 0),
        };
        let (c, n) = match (1..=extra).try_fold(lead, |c, i| more(i).map(|b| c << 6 | b)) {
            Some(c) => (c, extra + 1),
            None => (first, 1),
        };
        self.at += n;
        Some((c, self.at))
    }
}

fn chars(s: &[u8]) -> impl Iterator<Item = u32> + '_ {
    Chars { s, at: 0 }.map(|(c, _)| c)
}

fn advance(c: u32) -> i32 {
    match c {
        32..=126 => font::ADVANCE[c as usize - 32] as i32,
        _ => 6,
    }
}

fn columns(c: u32, font: Font) -> &'static [u8; 5] {
    match (c, font) {
        (32..=126, Font::Small) => &font::SMALL[c as usize - 32],
        (32..=126, Font::Tall) => &font::TALL[c as usize - 32],
        (HEART, Font::Small) => &[0x0c, 0x1e, 0x3c, 0x1e, 0x0c],
        (HEART, Font::Tall) => &[0x0e, 0x3f, 0x7e, 0x3f, 0x0e],
        (GEAR, _) => &[0x36, 0x6b, 0x3e, 0x6b, 0x36],
        _ => &[0x7f, 0x41, 0x41, 0x41, 0x7f],
    }
}

/// Pixels, the same in both fonts.
pub fn width(s: impl AsRef<[u8]>) -> i32 {
    chars(s.as_ref()).map(advance).sum()
}

/// The start of some text that fits in `max` pixels, and the dot to put after it if it was cut.
pub fn clip(s: &[u8], max: i32) -> (&[u8], &'static str) {
    if width(s) <= max {
        (s, "")
    } else {
        (fit(s, max - width(".")), ".")
    }
}

/// The start of some text that fits in `max` pixels.
pub fn fit(s: &[u8], max: i32) -> &[u8] {
    let (mut used, mut end) = (0, 0);
    for (c, next) in (Chars { s, at: 0 }) {
        used += advance(c);
        if used > max {
            break;
        }
        end = next;
    }
    &s[..end]
}

/// Columns up to the last one with ink in the small font. At least 1.
pub fn ink_width(c: u8) -> i32 {
    let last = columns(c as u32, Font::Small).iter().rposition(|&col| col != 0);
    last.map_or(1, |i| i as i32 + 1)
}

/// Breaks text into lines that fit `max` pixels, at spaces where it can. Returns how many lines
/// were filled. Text past the last line is dropped.
pub fn wrap<'a>(s: &'a [u8], max: i32, out: &mut [&'a [u8]]) -> usize {
    let mut n = 0;
    if s.is_empty() {
        return 0;
    }
    for mut rest in s.split(|&b| b == b'\n') {
        if rest.is_empty() && n < out.len() {
            out[n] = rest;
            n += 1;
        }
        while !rest.is_empty() && n < out.len() {
            let cut = line_end(rest, max);
            out[n] = &rest[..cut];
            n += 1;
            rest = &rest[cut..];
            rest = rest.strip_prefix(b" ").unwrap_or(rest);
        }
    }
    // A line break at the very end does not start another line.
    if s.ends_with(b"\n") && n > 0 && out[n - 1].is_empty() {
        n -= 1;
    }
    n
}

fn line_end(s: &[u8], max: i32) -> usize {
    let (mut px, mut fit, mut space) = (0, 0, 0);
    for (c, next) in (Chars { s, at: 0 }) {
        if fit > 0 && px + advance(c) > max {
            return if c == ' ' as u32 || space == 0 { fit } else { space };
        }
        px += advance(c);
        if c == ' ' as u32 {
            space = fit;
        }
        fit = next;
        if px > max {
            break;
        }
    }
    fit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dots(c: &Canvas) -> impl Iterator<Item = (i32, i32)> + '_ {
        (0..c.height()).flat_map(|y| (0..c.width()).map(move |x| (x, y))).filter(|&(x, y)| c.get(x, y))
    }

    #[test]
    fn a_tall_page_reads_the_right_way_up() {
        // Turned so that the left edge is up, the top left of the page is the bottom left.
        for (up, corner) in [(Edge::Left, (0, 63)), (Edge::Right, (127, 0))] {
            let mut c = Canvas::with_up(up);
            c.set(0, 0);
            assert_eq!(dots(&c.seen_from(Edge::Top)).collect::<Vec<_>>(), [corner]);
            // Off the page is off the screen.
            c.clear();
            c.hline(64, 5, 30);
            c.vline(5, 128, 30);
            assert_eq!(dots(&c).count(), 0);
        }
    }

    #[test]
    fn slides_move_the_same_way_whichever_edge_is_up() {
        for up in [Edge::Top, Edge::Left, Edge::Right] {
            let (mut from, mut to) = (Canvas::with_up(up), Canvas::with_up(up));
            from.small(3, 20, "FROM");
            to.small(9, 40, "TO");
            let w = from.width();
            for shift in [-w, -w / 2, -5, 0, 1, 20, w] {
                let mut c = Canvas::new();
                c.slide(&from, &to, shift);
                for y in 0..c.height() {
                    for x in 0..w {
                        let at = x + shift;
                        let page = if (0..w).contains(&at) { &from } else { &to };
                        assert_eq!(c.get(x, y), page.get(at.rem_euclid(w), y), "{up:?} {shift}");
                    }
                }
            }
        }
    }
}
