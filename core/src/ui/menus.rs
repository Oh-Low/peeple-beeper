//! The main menu, the Peeple menu, and adding a contact.

use super::chrome::{invert_cut, lines, picture_half, time_text};
use super::{clock, find, Go, Screen, Ui};
use crate::beeper::Link;
use crate::canvas::{width, Canvas, Font, WIDTH};
use crate::hal::{Battery, Hal};
use crate::mascots;
use crate::radio::pair::PairError;
use crate::util::{text, Text};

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
        let (top, pitch) = if self.show_status { (12, 8) } else { (4, 10) };
        if self.show_status {
            c.tall(4, 1, time_text(clock::local(hal, self.zone).time));
            draw_battery(c, hal.battery());
        }
        for (i, label) in labels.iter().enumerate() {
            let y = top + i as i32 * pitch;
            c.tall(4, y, label);
            if i == self.sel {
                invert_cut(c, 1, y - 1, HALF - 2, pitch);
            }
        }
        draw_mascot(c, self.mascot);
    }
}

fn draw_battery(c: &mut Canvas, battery: Option<Battery>) {
    let right = HALF - 2;
    let level = match battery {
        None => text!("--"),
        Some(Battery { percent, charging: true, minutes: minutes @ 1.. }) => {
            // The small font makes room for the time left.
            let s = match minutes {
                60.. => text!("{percent}% {}h", (minutes + 30) / 60),
                _ => text!("{percent}% {minutes}m"),
            };
            return c.small_right(right, 2, s);
        }
        Some(b) => text!("{}%", b.percent),
    };
    c.tall(right - width(level), 1, level);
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
