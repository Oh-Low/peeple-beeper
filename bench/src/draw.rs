//! Where everything goes in the window, and drawing it.

use crate::sdl::{Color, Rect, Window};
use beeper::canvas::{width, Canvas, Edge, Font, HEIGHT, WIDTH};
use beeper::gps::fix_at;
use sim::{Field, Unit, UNITS_MAX};

/// Window points for each dot of a pager's screen.
const DOT: i32 = 3;
/// The labels are in the pager's own font, at this many points a dot.
const LETTER: i32 = 2;

const SCREEN_W: i32 = WIDTH * DOT;
const SCREEN_H: i32 = HEIGHT * DOT;
const COLUMN_W: i32 = SCREEN_W + 24;
const TOP_BAR: i32 = 36;
const PAD: i32 = 6;
const COMPASS: i32 = 28;
const COMPASS_GAP: i32 = 4;
const COMPASS_H: i32 = COMPASS * 3 + COMPASS_GAP * 2;
const LINE: i32 = 16;
const BUTTON_H: i32 = 22;
const PANEL_H: i32 = PAD + COMPASS_H + 6 + LINE * 2 + 6 + BUTTON_H + 4 + BUTTON_H + PAD;
const ROW_H: i32 = SCREEN_H + PANEL_H + 8;

pub const START_SIZE: (i32, i32) = (COLUMN_W * 3 + 24, TOP_BAR + ROW_H);
pub const SMALLEST: (i32, i32) = (COLUMN_W + 24, TOP_BAR + SCREEN_H);

const BACKGROUND: Color = (31, 31, 31);
const PAPER: Color = (207, 212, 192);
const INK: Color = (28, 34, 24);
const FOCUS: Color = (230, 191, 51);
const WHITE: Color = (255, 255, 255);

/// What a click can land on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Add,
    Remove,
    Screen(usize),
    /// East and north, in steps.
    Move(usize, i32, i32),
    Tip(usize),
    Shake(usize),
    Sky(usize),
    Sample(usize),
    /// Onto its side, or back.
    Turn(usize),
    /// Which way, in steps.
    Face(usize, i32),
    /// The rest of the panel under a pager.
    Panel(usize),
}

pub struct Layout {
    columns: i32,
    scroll: i32,
    /// Some pager is on its side, so every row has room for that.
    tall: bool,
}

/// How a pager is seen in the window.
fn edge_up(unit: &Unit) -> Edge {
    unit.machine.up.unwrap_or(Edge::Top)
}

pub fn is_on_side(unit: &Unit) -> bool {
    edge_up(unit) != Edge::Top
}

const ADD: Rect = Rect::new(12, 6, 72, 24);
const REMOVE: Rect = Rect::new(90, 6, 88, 24);

impl Layout {
    /// As many pagers across as fit. The rest go on the next row.
    pub fn new(window_w: i32, scroll: i32, tall: bool) -> Layout {
        Layout { columns: (window_w / COLUMN_W).max(1), scroll, tall }
    }

    fn screen_h(&self) -> i32 {
        if self.tall { SCREEN_W } else { SCREEN_H }
    }

    pub fn row_h(&self) -> i32 {
        ROW_H - SCREEN_H + self.screen_h()
    }

    pub fn height(&self, units: usize) -> i32 {
        TOP_BAR + (units as i32 + self.columns - 1) / self.columns * self.row_h()
    }

    fn screen(&self, i: usize) -> Rect {
        let i = i as i32;
        let x = 12 + i % self.columns * COLUMN_W;
        Rect::new(x, TOP_BAR + i / self.columns * self.row_h() - self.scroll, SCREEN_W, self.screen_h())
    }

    fn panel(&self, i: usize) -> Rect {
        let s = self.screen(i);
        Rect::new(s.x, s.y + s.h, s.w, PANEL_H)
    }

    fn facing_y(&self, i: usize) -> i32 {
        self.panel(i).y + PANEL_H - PAD - BUTTON_H
    }

    /// The buttons under a pager.
    fn buttons(&self, i: usize) -> [(Spot, Rect); 11] {
        let p = self.panel(i);
        let step = COMPASS + COMPASS_GAP;
        let (west, north) = (p.x + (p.w - COMPASS - step) / 2, p.y + PAD);
        let way = |x, y| Rect::new(x, y, COMPASS, COMPASS);

        let (switch_w, y) = ((p.w - 4 * 6) / 5, self.facing_y(i) - 4 - BUTTON_H);
        let switch = |n| Rect::new(p.x + n * (switch_w + 6), y, switch_w, BUTTON_H);

        const TURN_W: i32 = 28;
        const VALUE_W: i32 = 72;
        let left = p.x + (p.w - TURN_W * 2 - VALUE_W) / 2;
        let face = |x| Rect::new(x, self.facing_y(i), TURN_W, BUTTON_H);
        [
            (Spot::Move(i, 0, 1), way(west + step / 2, north)),
            (Spot::Move(i, -1, 0), way(west, north + step)),
            (Spot::Move(i, 1, 0), way(west + step, north + step)),
            (Spot::Move(i, 0, -1), way(west + step / 2, north + 2 * step)),
            (Spot::Tip(i), switch(0)),
            (Spot::Shake(i), switch(1)),
            (Spot::Sky(i), switch(2)),
            (Spot::Sample(i), switch(3)),
            (Spot::Turn(i), switch(4)),
            (Spot::Face(i, -1), face(left)),
            (Spot::Face(i, 1), face(left + TURN_W + VALUE_W)),
        ]
    }

    pub fn spot(&self, at: (i32, i32), units: usize) -> Option<Spot> {
        if at.1 < TOP_BAR {
            let top = [(Spot::Add, ADD), (Spot::Remove, REMOVE)];
            return top.iter().find(|(_, r)| r.has(at)).map(|(spot, _)| *spot);
        }
        (0..units).find_map(|i| {
            if self.screen(i).has(at) {
                return Some(Spot::Screen(i));
            }
            let button = self.buttons(i).into_iter().find(|(_, r)| r.has(at));
            button.map(|(spot, _)| spot).or(self.panel(i).has(at).then_some(Spot::Panel(i)))
        })
    }
}

pub fn draw(window: &Window, layout: &Layout, field: &Field, focus: usize) {
    window.begin();
    window.clear(BACKGROUND);
    for (i, unit) in field.units.iter().enumerate() {
        let up = edge_up(unit);
        let mut s = layout.screen(i);
        if is_on_side(unit) {
            s = Rect::new(s.x + (SCREEN_W - SCREEN_H) / 2, s.y, SCREEN_H, SCREEN_W);
        } else {
            s.h = SCREEN_H;
        }
        if unit.machine.motor_running() {
            s.x += if unit.machine.now / 32 % 2 == 0 { DOT } else { -DOT };
        }
        if i == focus {
            window.fill(&[Rect::new(s.x - 3, s.y - 3, s.w + 6, s.h + 6)], FOCUS);
            window.fill(&[Rect::new(s.x - 2, s.y - 2, s.w + 4, s.h + 4)], BACKGROUND);
        }
        draw_screen(window, s, &unit.machine.canvas.seen_from(up));
        draw_panel(window, layout, field, i);
    }
    // After the pagers, so a scrolled row passes under it.
    draw_top_bar(window, layout, field.units.len());
}

fn draw_screen(window: &Window, at: Rect, canvas: &Canvas) {
    window.fill(&[at], PAPER);
    let mut ink = Vec::new();
    for y in 0..canvas.height() {
        let mut x = 0;
        while x < canvas.width() {
            let from = x;
            while canvas.get(x, y) {
                x += 1;
            }
            if x > from {
                ink.push(Rect::new(at.x + from * DOT, at.y + y * DOT, (x - from) * DOT, DOT));
            }
            x += 1;
        }
    }
    window.fill(&ink, INK);
}

fn draw_panel(window: &Window, layout: &Layout, field: &Field, i: usize) {
    let unit = &field.units[i];
    let p = layout.panel(i);
    for (spot, at) in layout.buttons(i) {
        button(window, at, button_label(spot, unit), true);
    }

    let place = format!("{} E, {} N", unit.place.east, unit.place.north);
    let west = p.y + PAD + COMPASS + COMPASS_GAP;
    label(window, p.x, west + 6, &place, WHITE);

    let others = (0..field.units.len()).filter(|&j| j != i && field.strength(i, j).is_some());
    let heard: Vec<_> = others.map(|j| field.units[j].name.as_str()).collect();
    let heard = if heard.is_empty() { "nobody".into() } else { heard.join(",") };
    let lines = p.y + PAD + COMPASS_H + 6;
    label(window, p.x, lines, &format!("hears {heard}"), (210, 210, 210));
    label(window, p.x, lines + LINE, &sky_label(unit), (170, 170, 170));

    let degrees = unit.machine.heading_deg;
    let name = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][((degrees + 22) / 45 % 8) as usize];
    let facing = format!("{degrees} {name}");
    let x = p.x + (p.w - width(&facing) * LETTER) / 2;
    label(window, x, layout.facing_y(i) + 3, &facing, WHITE);
}

fn button_label(spot: Spot, unit: &Unit) -> &'static str {
    match spot {
        Spot::Move(_, 0, 1) => "N",
        Spot::Move(_, 0, _) => "S",
        Spot::Move(_, 1, _) => "E",
        Spot::Move(..) => "W",
        Spot::Tip(_) if unit.machine.tilt_deg > 20 => "tipped",
        Spot::Tip(_) => "flat",
        Spot::Shake(_) if unit.machine.still => "still",
        Spot::Shake(_) => "moving",
        Spot::Sky(_) if unit.sky => "sky",
        Spot::Sky(_) => "no sky",
        Spot::Sample(_) => "sample",
        Spot::Turn(_) => "turn",
        Spot::Face(_, -1) => "-",
        Spot::Face(..) => "+",
        Spot::Add | Spot::Remove | Spot::Screen(_) | Spot::Panel(_) => "",
    }
}

/// Degrees and minutes, as a GPS writes them.
fn sky_label(unit: &Unit) -> String {
    if !unit.sky {
        return "no sky".into();
    }
    let fix = fix_at(unit.place);
    let part = |n: i32, digits: usize, plus, minus| {
        let (n, side) = (n.unsigned_abs(), if n < 0 { minus } else { plus });
        let (degrees, minutes, rest) = (n / 600_000, n % 600_000 / 10_000, n % 10_000);
        format!("{degrees:0digits$}{minutes:02}.{rest:04} {side}")
    };
    format!("{}    {}", part(fix.lat, 2, 'N', 'S'), part(fix.lon, 3, 'E', 'W'))
}

/// How far the rows can scroll. 0 when they all fit.
pub fn scroll_max(layout: &Layout, units: usize, window_h: i32) -> i32 {
    (layout.height(units) - window_h).max(0)
}

fn draw_top_bar(window: &Window, layout: &Layout, units: usize) {
    let (w, h) = window.size();
    let max = scroll_max(layout, units, h);
    window.fill(&[Rect::new(0, 0, w, TOP_BAR - 4)], BACKGROUND);
    button(window, ADD, "+ add", units < UNITS_MAX);
    button(window, REMOVE, "- remove", units > 1);
    let mut help = "click LCD to focus    scroll LCD = knob    N W E S move    Shift = 25 ft    Esc = back"
        .to_string();
    if max > 0 {
        help += "    scroll here = more beepers";
        let track = h - TOP_BAR;
        let thumb = track * track / (track + max);
        let y = TOP_BAR + (track - thumb) * layout.scroll / max;
        window.fill(&[Rect::new(w - 7, y, 5, thumb)], (110, 110, 110));
    }
    label(window, 190, 10, &help, WHITE);
}

fn button(window: &Window, at: Rect, text: &str, enabled: bool) {
    let (back, front) = if enabled { (58, 255) } else { (40, 120) };
    window.fill(&[at], (back, back, back));
    let x = at.x + (at.w - (width(text) - 1) * LETTER) / 2;
    let y = at.y + (at.h - 7 * LETTER) / 2;
    label(window, x, y, text, (front, front, front));
}

fn label(window: &Window, x: i32, y: i32, text: &str, color: Color) {
    let mut dots = Vec::new();
    let mut left = x;
    // A piece at a time, since a canvas is only as wide as a pager's screen.
    for letter in text.bytes() {
        let mut canvas = Canvas::new();
        canvas.text(Font::Tall, 0, 0, [letter]);
        for (cx, cy) in (0..8).flat_map(|cx| (0..9).map(move |cy| (cx, cy))) {
            if canvas.get(cx, cy) {
                dots.push(Rect::new(left + cx * LETTER, y + cy * LETTER, LETTER, LETTER));
            }
        }
        left += width([letter]) * LETTER;
    }
    window.fill(&dots, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_button_can_be_clicked() {
        for tall in [true, false] {
            let layout = Layout::new(START_SIZE.0, 0, tall);
            for i in 0..5 {
                for (spot, at) in layout.buttons(i) {
                    assert_eq!(layout.spot((at.x + 1, at.y + 1), 5), Some(spot));
                    assert_eq!(layout.spot((at.x + at.w - 1, at.y + at.h - 1), 5), Some(spot));
                }
            }
        }
        let layout = Layout::new(START_SIZE.0, 0, false);
        assert_eq!(layout.spot((ADD.x, ADD.y), 5), Some(Spot::Add));
        assert_eq!(layout.spot((20, TOP_BAR + 5), 5), Some(Spot::Screen(0)));
    }
}
