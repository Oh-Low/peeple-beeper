//! The main menu, the Peeple menu, and adding a contact.

use super::chrome::{lines, picture_half, time_text, Time};
use super::{clock, find, Go, Screen, Ui};
use crate::beeper::Link;
use crate::canvas::{width, Canvas, Font, WIDTH};
use crate::hal::{Battery, Hal};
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
        draw_mascot(c, self.mascot);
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
    /// Between the shadow of one frame and the next.
    const GAP: i32 = 2;
    let mut left = 1;
    for s in [time_text(time), battery_text(battery)] {
        let right = left + width(s) + 5;
        c.small(left + 3, 1, s);
        draw_plaque(c, left, right);
        left = right + 1 + GAP;
    }
}

/// A thin frame from `left` up to `right`, with two corners cut as on a title bar,
/// and a shadow below it and to its right.
fn draw_plaque(c: &mut Canvas, left: i32, right: i32) {
    const BOTTOM: i32 = 8;
    const CUT: i32 = 3;
    let last = right - 1;
    c.hline(left + CUT, 0, right - left - CUT);
    c.line(left + CUT, 0, left, CUT);
    c.vline(left, CUT, BOTTOM - CUT + 1);
    c.hline(left, BOTTOM, right - left - CUT);
    c.line(last - CUT, BOTTOM, last, BOTTOM - CUT);
    c.vline(last, 0, BOTTOM - CUT + 1);

    c.hline(left + 1, BOTTOM + 1, right - left - CUT);
    c.vline(right, 1, BOTTOM - CUT + 1);
    // Twice, since two slanted lines side by side have holes between them.
    c.line(right - CUT, BOTTOM, right, BOTTOM - CUT);
    c.line(right - CUT, BOTTOM + 1, right, BOTTOM - CUT + 1);
}

fn battery_text(battery: Option<Battery>) -> Label {
    match battery {
        None => text!("--"),
        // There is no room for the time after three digits.
        Some(Battery { percent: percent @ ..=99, charging: true, minutes: minutes @ 1.. }) => {
            match minutes {
                60.. => text!("{percent}% {}h", (minutes + 30) / 60),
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
