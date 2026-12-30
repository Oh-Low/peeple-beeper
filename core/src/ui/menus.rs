//! The main menu, the Peeple menu, and adding a contact.

use super::chrome::{framed, framed_width, lines, picture_half, time_text, Time};
use super::{clock, find, Go, Screen, Ui};
use crate::beeper::Link;
use crate::canvas::{width, Canvas, Font, Picture, WIDTH};
use crate::hal::{Battery, Hal};
use crate::art;
use crate::mascots;
use crate::radio::pair::PairError;
use crate::util::{text, Text};
use core::cmp::Ordering;

pub const COMPOSE: usize = 0;
pub const INBOX: usize = 1;
pub const OUTBOX: usize = 2;
pub const PEEPLE: usize = 3;
pub const BEEPLE: usize = 4;
pub const SETTINGS: usize = 5;
pub const MAIN_ROWS: usize = 6;

pub const LOCATE: usize = 0;
pub const ADD: usize = 1;
pub const TRACKS: usize = 2;
pub const PEEPLE_ROWS: usize = 3;

const HALF: i32 = WIDTH / 2;

type Label = Text<40>;

impl Ui {
    pub(super) fn press_menu(&mut self) -> Go {
        match self.sel {
            COMPOSE => self.go(Screen::PickContact, 0),
            INBOX => self.go(Screen::Inbox, 0),
            OUTBOX => self.go(Screen::Outbox, 0),
            PEEPLE => self.go(Screen::Peeple, LOCATE),
            BEEPLE => self.open_beeple(),
            _ => self.open_settings(),
        }
        Go::In
    }

    pub(super) fn press_peeple(&mut self, link: &mut Link, hal: &mut dyn Hal) -> Go {
        match self.sel {
            LOCATE => self.open_locate_list(link),
            ADD => {
                link.pairing.start(&mut link.us, self.mascot as u8, hal);
                self.go(Screen::Pair, 0);
            }
            _ => self.go(Screen::Tracks, 0),
        }
        Go::In
    }

    pub(super) fn draw_menu(&self, c: &mut Canvas, link: &Link, hal: &mut dyn Hal) {
        let inbox = match self.inbox.len() {
            0 => text!("Inbox"),
            n => text!("Inbox ({n})"),
        };
        let outbox = if link.messages.is_sending() { "Outbox (*)" } else { "Outbox" };
        let plain = |s: &str| Label::new(s);
        let (compose, outbox) = (plain("Compose"), plain(outbox));
        let (peeple, beeple, settings) = (plain("Peeple"), plain("Beeple"), plain("Settings"));
        self.draw_side_menu(c, hal, &[compose, inbox, outbox, peeple, beeple, settings]);
    }

    pub(super) fn draw_peeple(&self, c: &mut Canvas, link: &Link, hal: &mut dyn Hal) {
        let tracks = match find::who_can_see(&link.locate, hal.now()).count() {
            _ if link.locate.open => text!("Tracks (all)"),
            0 => text!("Tracks"),
            n => text!("Tracks ({n})"),
        };
        self.draw_side_menu(c, hal, &[text!("Locate"), text!("Add"), tracks]);
    }

    fn draw_side_menu(&self, c: &mut Canvas, hal: &mut dyn Hal, labels: &[Label]) {
        // The raised row is one higher where there is room.
        let (top, pitch, up) = if self.show_status { (11, 8, 0) } else { (2, 10, 1) };
        if self.show_status {
            draw_status(c, clock::local(hal, self.zone).time, hal.battery());
        }
        for (i, label) in labels.iter().enumerate() {
            let y = top + i as i32 * pitch;
            match i.cmp(&self.sel) {
                Ordering::Less => c.tall(4, y, label),
                Ordering::Equal => {
                    // Wide enough to keep the cut corner off the last letter.
                    draw_raised(c, y - up, 4 + width(label) + 4);
                    c.tall(4, y - up + 2, label);
                }
                // The raised row takes more room.
                Ordering::Greater => c.tall(4, y - up + 13 - pitch, label),
            }
        }
        draw_framed(c, mascots::ALL[self.mascot].picture);
    }
}

/// The outline of a bar with its bottom right corner cut, and a shadow below it and to its right.
/// There is room inside for a line of the tall font.
fn draw_raised(c: &mut Canvas, y: i32, right: i32) {
    const LEFT: i32 = 1;
    const H: i32 = 10;
    const CUT: i32 = 4;
    let end = right - 1;
    c.hline(LEFT, y, right - LEFT);
    c.vline(LEFT, y, H);
    c.hline(LEFT, y + H, right - CUT - LEFT);
    c.vline(end, y, H - CUT + 1);
    c.hline(LEFT + 1, y + H + 1, right - CUT - LEFT);
    c.vline(right, y + 1, H - CUT + 1);
    for (dx, dy) in [(0, 0), (1, 0), (1, 1)] {
        c.line(end + dx, y + H - CUT + dy, end - CUT + dx, y + H + dy);
    }
}

/// The time and the battery, each in a frame, side by side.
fn draw_status(c: &mut Canvas, time: Time, battery: Option<Battery>) {
    /// Between the shadow of one frame and the next. Any more and the time left to charge would
    /// touch the mascot's frame.
    const GAP: i32 = 1;
    let mut left = 1;
    for s in [time_text(time), battery_text(battery)] {
        framed(c, left, 0, s);
        left += framed_width(s) + GAP;
    }
}

fn battery_text(battery: Option<Battery>) -> Label {
    match battery {
        None => text!("--"),
        // There is no room for the time after three digits.
        Some(Battery { percent: percent @ ..=99, charging: true, minutes: minutes @ 1.. }) => {
            match minutes {
                60.. => text!("{percent}% {}h", (minutes + 30) / 60),
                // A space would put it against the mascot's frame.
                10.. => text!("{percent}%{minutes}m"),
                _ => text!("{percent}% {minutes}m"),
            }
        }
        Some(b) => text!("{}%", b.percent),
    }
}

/// Fills the half of the page for pictures.
pub fn draw_mascot(c: &mut Canvas, mascot: usize) {
    let (x, y) = picture_half(c);
    c.picture_boxed(mascots::ALL[mascot].picture, x, y, HALF, HALF);
}

/// The picture of a mascot, with its ink centered in the frame. It shows only inside the inner line.
fn draw_framed(c: &mut Canvas, p: &Picture) {
    /// Left empty at the right edge of a wide page.
    const MARGIN: i32 = 2;
    const MIDDLE: i32 = HALF / 2;
    let (mut left, top) = picture_half(c);
    // A tall page has no room to spare. A wide one has some for a wider frame.
    let extra = if c.is_tall() { 0 } else { 2 };
    if !c.is_tall() {
        left -= MARGIN + extra;
    }
    // The middle column is repeated to make it wider.
    let frame = |x: i32, y: i32| {
        let x = if x > MIDDLE { (x - extra).max(MIDDLE) } else { x };
        art::BEEPLE_FRAME.ink(x, y)
    };
    // Inside is from the middle out to the first ink, sideways and then along each column.
    let inside = |ink: &dyn Fn(i32) -> bool| {
        let first = (0..MIDDLE).rev().find(|&n| ink(n)).map_or(0, |n| n + 1);
        (first, (MIDDLE..HALF + extra).find(|&n| ink(n)).unwrap_or(HALF))
    };
    let across = inside(&|x| frame(x, MIDDLE));
    let down = inside(&|y| frame(MIDDLE, y));
    // How far to move the ink of the picture to put as much space before it as after it.
    let column = |x: i32| (0..p.height).any(|y| p.ink(x, y));
    let row = |y: i32| (0..p.width).any(|x| p.ink(x, y));
    let dx = centering(across, p.width, column);
    let dy = centering(down, p.height, row);
    for x in 0..HALF + extra {
        let (from, to) = if (across.0..across.1).contains(&x) {
            inside(&|y| frame(x, y))
        } else {
            (HALF, HALF)
        };
        for y in 0..HALF {
            let ink = if (from..to).contains(&y) {
                p.ink(x - dx, y - dy)
            } else {
                frame(x, y)
            };
            c.put(left + x, top + y, ink);
        }
    }
}

fn centering(room: (i32, i32), size: i32, has_ink: impl Fn(i32) -> bool) -> i32 {
    let first = (0..size).find(|&n| has_ink(n)).unwrap_or(0);
    let end = (0..size).rev().find(|&n| has_ink(n)).map_or(size, |n| n + 1);
    (room.0 + room.1 - first - end).div_euclid(2)
}

pub fn draw_pair(c: &mut Canvas, link: &Link, now: u32) {
    c.header("ADD");
    c.tall(2, 16, text!("{}s", link.pairing.left_ms(now).div_ceil(1000)));
    let after = lines(c, Font::Tall, 2, 28, "hold together", 2) + 3;
    if let Some(dbm) = link.pairing.strength() {
        c.tall(2, after, text!("{dbm} dBm"));
    }
    let error = match link.pairing.error {
        Some(PairError::Timeout) => "timeout",
        Some(PairError::BookFull) => "book full",
        Some(PairError::TryAgain) => "ERROR: Try again",
        None => return,
    };
    lines(c, Font::Tall, 2, after + 12, error, 2);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Edge;

    #[test]
    fn every_beeple_fits_its_frame_with_a_white_border() {
        let nobody = Picture { width: 0, height: 0, bits: &[] };
        for mascot in &mascots::ALL {
            let p = mascot.picture;
            for up in [Edge::Top, Edge::Left] {
                let (mut c, mut alone) = (Canvas::with_up(up), Canvas::with_up(up));
                draw_framed(&mut c, p);
                draw_framed(&mut alone, &nobody);
                let dots = || (0..c.height()).flat_map(|y| (0..c.width()).map(move |x| (x, y)));
                let ink: Vec<_> = dots().filter(|&(x, y)| c.get(x, y) && !alone.get(x, y)).collect();
                let all = (0..p.height).flat_map(|y| (0..p.width).map(move |x| (x, y)));
                assert_eq!(ink.len(), all.filter(|&(x, y)| p.ink(x, y)).count(), "{}", mascot.name);
                let touches = |&(x, y): &(i32, i32)| {
                    (-1..=1).any(|dy| (-1..=1).any(|dx| alone.get(x + dx, y + dy)))
                };
                assert!(!ink.iter().any(touches), "{} touches its frame", mascot.name);
            }
        }
    }
}
