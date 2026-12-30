//! Waiting for a bite, and hooking it in time. The fight itself is in [`super::pond`].

use super::panel::{draw_bar, draw_stripes, RIGHT};
use super::pond::{self, Catch, Pond, Temper, DROP_MS};
use super::sign;
use crate::canvas::{width, Canvas, HEIGHT, WIDTH};
use crate::hal::{roll, Hal};
use crate::sketches;
use crate::util::{elapsed, reached};

const BITE_MS: u32 = 350;
/// 3 to 15 seconds.
const WAIT_MIN_MS: u32 = 3000;
const WAIT_SPAN_MS: u32 = 12001;

enum Phase {
    Off,
    /// The opening page.
    Title,
    Calm { bite_at: u32 },
    Bite { since: u32 },
    Fight(Pond),
    Caught { fish: Catch, since: u32 },
}

pub struct Fishing {
    phase: Phase,
    pub temper: &'static Temper,
}

impl Fishing {
    pub const fn new() -> Self {
        Fishing { phase: Phase::Off, temper: &pond::CALM }
    }

    pub fn playing(&self) -> bool {
        !matches!(self.phase, Phase::Off)
    }

    pub fn is_on_title(&self) -> bool {
        matches!(self.phase, Phase::Title)
    }

    pub fn show_title(&mut self) {
        self.phase = Phase::Title;
    }

    /// Goes up one level. False when there is none, so the game is to be left.
    pub fn back(&mut self, hal: &mut dyn Hal) -> bool {
        if self.is_on_title() {
            return false;
        }
        hal.vibe(0);
        self.show_title();
        true
    }

    pub fn fighting(&self) -> bool {
        matches!(self.phase, Phase::Fight(_))
    }

    pub fn start(&mut self, hal: &mut dyn Hal) {
        let wait = WAIT_MIN_MS + roll(hal, WAIT_SPAN_MS);
        self.phase = Phase::Calm { bite_at: hal.now().wrapping_add(wait) };
    }

    pub fn stop(&mut self, hal: &mut dyn Hal) {
        self.dismiss();
        hal.vibe(0);
    }

    /// Leaves the motor alone, for when a notice has just started it.
    pub fn dismiss(&mut self) {
        self.phase = Phase::Off;
    }

    pub fn press(&mut self, hal: &mut dyn Hal) {
        match self.phase {
            Phase::Title => self.start(hal),
            Phase::Bite { .. } => {
                hal.vibe(0);
                self.phase = Phase::Fight(Pond::new(self.temper, hal));
            }
            Phase::Caught { since, .. } if elapsed(hal.now(), since) >= DROP_MS => self.start(hal),
            _ => {}
        }
    }

    pub fn tick(&mut self, hal: &mut dyn Hal) {
        let now = hal.now();
        match &mut self.phase {
            Phase::Calm { bite_at } if reached(now, *bite_at) => {
                let (since, late) = (*bite_at, elapsed(now, *bite_at));
                if late >= BITE_MS {
                    self.start(hal);
                } else {
                    self.phase = Phase::Bite { since };
                    hal.vibe((BITE_MS - late) as u16);
                }
            }
            Phase::Fight(pond) => {
                if let Some(fish) = pond.tick(hal) {
                    self.phase = Phase::Caught { fish, since: now };
                }
            }
            _ => {}
        }
    }

    /// Ends a bite nobody hooked. Runs after presses are read, so a press in time counts.
    pub fn expire(&mut self, hal: &mut dyn Hal) {
        if let Phase::Bite { since } = self.phase {
            if elapsed(hal.now(), since) >= BITE_MS {
                hal.vibe(0);
                self.start(hal);
            }
        }
    }

    pub fn draw(&self, c: &mut Canvas, now: u32) {
        match &self.phase {
            Phase::Fight(pond) => return pond.draw(c),
            Phase::Caught { fish, since } => return fish.draw(c, elapsed(now, *since)),
            _ => {}
        }
        const BOB: [i32; 16] = [0, 1, 2, 2, 2, 1, 0, -1, -2, -2, -2, -1, 0, 1, 1, 0];
        /// How far a bite pulls the bobber under.
        const PULL: i32 = 7;
        let biting = matches!(self.phase, Phase::Bite { .. });
        let bob = if biting { PULL } else { BOB[(now / 180 % 16) as usize] };
        draw_rings(c, 64, 38, now, biting);
        draw_line(c, bob);
        if biting {
            // The water closes around it.
            const EDGE: [i32; 5] = [0, 1, 3, 7, 14];
            let sunk = sketches::BOBBER.len() as i32 - PULL;
            c.rows(45, 8 + bob, &sketches::BOBBER[..sunk as usize]);
            for (row, inset) in (8 + bob + sunk - EDGE.len() as i32..).zip(EDGE) {
                c.erase(45, row, inset, 1);
                c.erase(45 + 38 - inset, row, inset, 1);
            }
        } else {
            c.rows(45, 8 + bob, &sketches::BOBBER);
            // Light on dark water, so a bite lights up the whole screen.
            c.invert_all();
        }
    }
}

// --- Drawing ---

/// `caught` is how many fish the chosen Beeple has.
pub fn draw_title(c: &mut Canvas, now: u32, caught: impl AsRef<[u8]>) {
    const ROW: i32 = 27;
    let caught = caught.as_ref();
    sign::draw(c, &sign::FISHING);
    c.small(5, ROW + 2, "start game");
    c.rows(53, ROW + 3, &RIGHT);
    draw_bar(c, ROW);
    c.small(5, 42, caught);
    c.small(5 + width(caught) + 3, 42, "caught");
    draw_stripes(c, 55);
    draw_float(c, now);
}

/// The bobber from the side, with a fish going by under it.
fn draw_float(c: &mut Canvas, now: u32) {
    const X: i32 = 76;
    const SURFACE: i32 = 47;
    const BOB: [i32; 8] = [0, 0, 1, 1, 1, 0, 0, -1];
    const CREST: [i32; 8] = [0, 0, -1, -1, -1, 0, 1, 1];
    let bob = BOB[(now / 300 % 8) as usize];
    c.rows(X, 26 + bob, &sketches::BOBBER);
    c.line(X + 10, 26 + bob, X + 5, 24);
    // It leans the same way as the stripes.
    let left = |y: i32| 70 - (y - SURFACE) / 2;
    for x in left(HEIGHT)..WIDTH {
        let top = SURFACE + CREST[((x as u32 + now / 150) % 8) as usize];
        // A light edge, since the bobber is as dark as the water.
        c.erase(x, top - 1, 1, HEIGHT - top + 1);
        (top..HEIGHT).filter(|&y| x >= left(y)).for_each(|y| c.set(x, y));
    }
    pond::draw_passing(c, now, (left(SURFACE), WIDTH), 56);
}

/// A rounded square, 127 across from the middle, starting near the right edge.
#[rustfmt::skip]
static RING: [(i32, i32); 115] = [
    (120, -70), (121, -66), (122, -62), (123, -58), (124, -54), (124, -49), (125, -45), (126, -40),
    (126, -34), (127, -28), (127, -22), (127, -14), (127, 0), (127, 14), (127, 22), (127, 28),
    (126, 34), (126, 40), (125, 45), (124, 49), (124, 54), (123, 58), (122, 62), (121, 66),
    (120, 70), (118, 73), (117, 77), (115, 80), (114, 83), (112, 86), (110, 89), (108, 92),
    (106, 95), (104, 97), (102, 100), (100, 102), (97, 104), (95, 106), (92, 108), (89, 110),
    (86, 112), (83, 114), (80, 115), (77, 117), (73, 118), (70, 120), (66, 121), (62, 122),
    (58, 123), (54, 124), (49, 124), (45, 125), (40, 126), (34, 126), (28, 127), (22, 127),
    (14, 127), (0, 127), (-14, 127), (-22, 127), (-28, 127), (-34, 126), (-40, 126), (-45, 125),
    (-49, 124), (-54, 124), (-58, 123), (-62, 122), (-66, 121), (-70, 120), (-73, 118), (-77, 117),
    (-80, 115), (-83, 114), (-86, 112), (-89, 110), (-92, 108), (-95, 106), (-97, 104), (-100, 102),
    (-102, 100), (-104, 97), (-106, 95), (-108, 92), (-110, 89), (-112, 86), (-114, 83), (-115, 80),
    (-117, 77), (-118, 73), (-120, 70), (-121, 66), (-122, 62), (-123, 58), (-124, 54), (-124, 49),
    (-125, 45), (-126, 40), (-126, 34), (-127, 28), (-127, 22), (-127, 14), (-127, 0), (-127, -14),
    (-127, -22), (-127, -28), (-126, -34), (-126, -40), (-125, -45), (-124, -49), (-124, -54), (-123, -58),
    (-122, -62), (-121, -66), (-120, -70),
];

/// A repeatable number that looks random.
fn hash(chunk: i32, by: u32, salt: i32, plus: u32) -> u32 {
    (chunk as u32).wrapping_mul(by).wrapping_add((salt as u32).wrapping_mul(plus)) >> 16
}

fn jag(chunk: i32, salt: i32) -> i32 {
    (hash(chunk, 1103515245, salt, 12345) % 5) as i32 - 2
}

/// Where a ring is left open.
fn is_open(i: i32, salt: i32) -> bool {
    matches!(-24 + 2 * i - (salt & 3) * 26, 22..=58 | 84..=96 | 122..=158)
}

fn draw_rings(c: &mut Canvas, cx: i32, cy: i32, now: u32, noisy: bool) {
    let age = (now / 90 % 48) as i32;
    for salt in 0..4 {
        let rx = 20 + (age + salt * 12) % 48;
        draw_ring(c, cx, cy, rx, rx * 5 / 12, noisy, salt);
    }
}

fn draw_ring(c: &mut Canvas, cx: i32, cy: i32, rx: i32, ry: i32, noisy: bool, salt: i32) {
    // The last points of the outer line, and of the inner line that thickens it.
    let (mut outer, mut inner) = (None, None);
    for (i, &(wx, wy)) in (0..).zip(&RING) {
        let chunk = i / 5;
        let gap = noisy && hash(chunk, 2246822519, salt, 12345) & 3 == 0;
        if gap || is_open(i, salt) {
            (outer, inner) = (None, None);
            continue;
        }
        let (jx, jy) = if noisy { (jag(chunk, salt), jag(chunk, salt + 1)) } else { (0, 0) };
        stroke(c, &mut outer, cx + wx * rx / 127 + jx, cy + wy * ry / 127 + jy);
        if hash((i + salt * 3) / 6, 1664525, salt, 1013904223) & 1 == 0 {
            stroke(c, &mut inner, cx + wx * (rx - 1) / 127 + jx, cy + wy * (ry - 1) / 127 + jy);
        } else {
            inner = None;
        }
    }
}

fn stroke(c: &mut Canvas, last: &mut Option<(i32, i32)>, x: i32, y: i32) {
    let (px, py) = last.unwrap_or((x, y));
    c.line(px, py, x, y);
    *last = Some((x, y));
}

fn draw_line(c: &mut Canvas, bob: i32) {
    let end_y = 8 + bob;
    for t in 0..=24 {
        let o = 24 - t;
        let x = (o * o * 42 + 2 * o * t * 48 + t * t * 58) / 576;
        let y = (2 * o * t * 5 + t * t * end_y) / 576;
        c.set(x, y);
        if t > 10 {
            c.set(x + 1, y);
        }
    }
}
