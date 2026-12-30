//! Finding other people, and being found.

use super::chrome::{self, lines, time_text, Rows, Time};
use super::stats::{Stat, FOR_TRACK};
use super::{menus, Go, Screen, Ui};
use crate::art;
use crate::beeper::Link;
use crate::canvas::{width, Canvas, Font, Picture};
use crate::contacts::NodeId;
use crate::gps::Offset;
use crate::hal::Hal;
use crate::motion::{heading_octant, heading_of, pose, Pose};
use crate::radio::locate::{Distance, Grant, Locate, Status};
use crate::util::{elapsed, text, Body, Name, Text};

pub struct FindPage {
    /// The person being located.
    name: Name,
    /// The radio was still busy, so nothing was asked.
    radio_busy: bool,
    /// Since when the pager has been held flat and still.
    pub held_since: Option<u32>,
    /// It moved, so ask again once it is held still.
    moved: bool,
    /// Ask again once GPS is done listening.
    wait_for_gps: bool,
    /// The person locating this pager.
    tracker: Name,
    /// Who was reached last. They do not count again until they have been farther away.
    reached: Option<NodeId>,
}

/// Coming this close completes a track. Past the second, the same person can be reached again. The
/// room between them is for GPS to wander.
const REACHED_FT: i32 = 30;
const LEFT_FT: i32 = 60;

impl FindPage {
    pub const fn new() -> Self {
        FindPage {
            name: Name::EMPTY,
            radio_busy: false,
            held_since: None,
            moved: false,
            wait_for_gps: false,
            tracker: Name::EMPTY,
            reached: None,
        }
    }
}

/// Who can locate this pager without asking. None are listed while everyone can.
pub fn who_can_see(locate: &Locate, now: u32) -> impl Iterator<Item = Grant> + '_ {
    locate.grants(now).filter(|_| !locate.open)
}

fn name_of(link: &Link, id: &NodeId) -> Name {
    link.contacts.find(id).map_or(Name::new("contact"), |c| c.name)
}

impl Ui {
    // --- Finding ---

    pub(super) fn open_locate_list(&mut self, link: &Link) {
        self.find.radio_busy = false;
        self.find.moved = false;
        self.find.wait_for_gps = false;
        // The first row is Back, so start on the first person.
        self.go(Screen::Locate, !link.contacts.is_empty() as usize);
    }

    pub(super) fn press_locate(&mut self, link: &mut Link) -> Go {
        let Some(row) = self.sel.checked_sub(1) else {
            self.go(Screen::Peeple, menus::LOCATE);
            return Go::Out;
        };
        let Some(contact) = link.contacts.get(row) else { return Go::Stay };
        self.find.name = contact.name;
        self.find.radio_busy = !link.locate.start(&link.contacts, &contact.id);
        if self.find.radio_busy {
            self.screen = Screen::Located;
            Go::Stay
        } else {
            self.screen = Screen::Locating;
            Go::In
        }
    }

    pub(super) fn ask_again(&mut self, link: &mut Link) {
        let Link { locate, contacts, .. } = link;
        if locate.is_busy() {
            return;
        }
        if locate.status == Status::Found {
            if locate.refresh(contacts) {
                self.find.moved = false;
            }
            return;
        }
        // There is nothing to show yet, so start over. A busy radio never took the person, so
        // use the row.
        let row = self.sel.checked_sub(1).and_then(|row| contacts.get(row));
        let id = match (self.find.radio_busy, row) {
            (false, _) => locate.target(),
            (true, Some(contact)) => contact.id,
            (true, None) => return,
        };
        if locate.start(contacts, &id) {
            self.find.radio_busy = false;
            self.screen = Screen::Locating;
        }
    }

    pub(super) fn tick_locate(&mut self, link: &mut Link, hal: &mut dyn Hal) {
        if self.screen == Screen::Locating && !link.locate.is_busy() {
            self.screen = Screen::Located;
            self.find.held_since = None;
            self.find.moved = false;
            self.find.wait_for_gps = false;
        }
        if self.screen != Screen::Located || self.find.radio_busy {
            return;
        }
        self.count_track(&link.locate, hal);
        // After the pager has moved and is held still, take a new position and ask again.
        let Some(heading) = hal.heading() else { return };
        let Link { locate, contacts, .. } = link;
        let to = match locate.distance(hal) {
            Some(Distance::Found(to)) => to,
            _ => Offset { north: 0, east: 0 },
        };
        let pose = pose(&heading, to, hal.now(), &mut self.find.held_since);
        self.find.moved |= matches!(pose, Pose::Moving { .. });
        if locate.is_listening() {
            return;
        }
        if !core::mem::take(&mut self.find.wait_for_gps) {
            if !matches!(pose, Pose::Ready(_)) || !self.find.moved {
                return;
            }
            locate.capture(hal);
            if locate.is_listening() {
                self.find.wait_for_gps = true;
                return;
            }
        }
        if locate.refresh(contacts) {
            self.find.moved = false;
        }
    }

    fn count_track(&mut self, locate: &Locate, hal: &mut dyn Hal) {
        let Some(feet) = locate.feet_now(hal) else { return };
        let who = Some(locate.target());
        if feet <= REACHED_FT && self.find.reached != who {
            self.find.reached = who;
            self.stats.add(hal.now(), self.mascot, Stat::Tracked, 1);
            self.stats.befriend(hal.now(), self.mascot, FOR_TRACK);
        } else if feet > LEFT_FT && self.find.reached == who {
            self.find.reached = None;
        }
    }

    // --- Being found ---

    /// Returns true when a question or a warning just took the screen.
    pub fn tick_tracking(&mut self, link: &mut Link, hal: &mut dyn Hal) -> bool {
        if link.locate.asking().is_some() {
            if self.screen == Screen::AskTrack {
                return false;
            }
            self.hold();
            // Start on Deny, and drop presses meant for the screen before.
            self.go(Screen::AskTrack, 1);
            self.announce(hal);
            super::drop_turns(hal);
            while hal.back() {}
            return true;
        }
        let Some(id) = link.locate.take_warning() else { return false };
        self.find.tracker = name_of(link, &id);
        if self.screen == Screen::Tracked {
            self.light.wake(hal);
            return false;
        }
        self.hold();
        self.go(Screen::Tracked, 0);
        self.announce(hal);
        true
    }

    pub(super) fn answer_tracking(&mut self, link: &mut Link, hal: &mut dyn Hal, allow: bool) {
        link.locate.decide(&link.us, &link.contacts, hal, allow);
        self.leave_notice(hal.now());
    }

    // --- Drawing ---

    pub(super) fn draw_locate_list(&self, c: &mut Canvas, link: &Link) {
        let visible = if c.is_tall() { 9 } else { 4 };
        c.header("LOCATE");
        let first = chrome::first_row(self.sel, visible);
        let rows = (first..link.contacts.len() + 1).zip((12..).step_by(12)).take(visible);
        for (i, y) in rows {
            match i.checked_sub(1) {
                None => c.tall(2, y, "< back"),
                Some(i) => c.tall_clipped(2, y, link.contacts[i].name, c.width() - 4),
            }
            if i == self.sel {
                c.invert(0, y - 1, c.width(), 10);
            }
        }
        if link.contacts.is_empty() {
            c.tall(14, 36, "pair first");
        }
    }

    pub(super) fn draw_locating(&self, c: &mut Canvas, link: &Link, now: u32) {
        draw_tracking(c);
        if link.locate.first_wait_over(now) {
            tracking_line(c, 19, text!("{} FOUND!", self.find.name));
            tracking_line(c, 29, "ASKING NICELY");
        } else {
            tracking_line(c, 19, link.us.name());
            tracking_line(c, 29, "LOOKING");
            tracking_line(c, 38, text!("FOR {}", self.find.name));
        }
    }

    pub(super) fn draw_located(&mut self, c: &mut Canvas, link: &Link, hal: &mut dyn Hal) {
        let title = self.find.name;
        if self.find.radio_busy {
            c.header(title);
            c.tall(2, 20, "radio busy");
            return;
        }
        let locate = &link.locate;
        if locate.status == Status::Denied {
            draw_tracking(c);
            tracking_line(c, 19, "DENIED.");
            tracking_line(c, 29, "THIS IS");
            tracking_line(c, 39, "devastating.");
            return;
        }

        let distance = locate.distance(hal);
        if let Some(Distance::Found(to)) = distance {
            // There is no direction to someone in the same place.
            let heading = to.octant().and_then(|_| hal.heading());
            if let Some(mut h) = heading {
                h.degrees = heading_of(c.up(), h.degrees);
                match pose(&h, to, hal.now(), &mut self.find.held_since) {
                    Pose::Ready(octant) => {
                        let line = if locate.is_busy() {
                            text!("asking again")
                        } else {
                            text!("You're looking: {}", FACING[heading_octant(h.degrees) as usize])
                        };
                        return draw_arrow(c, to, octant.unwrap_or(0), line);
                    }
                    Pose::Settling => c.tall_centered(28, "do not move"),
                    Pose::Moving { hold_flat, hold_still } => {
                        if hold_flat {
                            c.tall_centered(if hold_still { 20 } else { 28 }, "hold flat");
                        }
                        if hold_still {
                            c.tall_centered(if hold_flat { 32 } else { 28 }, "hold still");
                        }
                    }
                }
            }
        }
        c.header(title);
        match distance {
            Some(Distance::Found(to)) => c.tall_centered(44, distance_text(to, "ft")),
            Some(Distance::Unknown(why)) => c.tall_centered(44, why),
            None => {}
        }
        if locate.is_busy() {
            c.tall_centered(54, "asking again");
        } else if let Some(theirs) = locate.theirs {
            let known = theirs.hour < 24 && theirs.minute < 60;
            let local = (theirs.hour as i32 + self.zone as i32).rem_euclid(24) as u8;
            let time = time_text(known.then_some((local, theirs.minute)));
            c.tall_centered(54, text!("Last Loc : {time}"));
        }
    }

    pub(super) fn draw_ask_track(&self, c: &mut Canvas, link: &Link) {
        c.header("TRACK?");
        let name = link.locate.asking().map_or(Name::new("contact"), |id| name_of(link, &id));
        lines(c, Font::Tall, 2, 16, name, 2);
        // A long name takes two lines on a tall page.
        let allow = if c.is_tall() { 40 } else { 32 };
        c.tall(2, allow, "Allow");
        c.tall(2, allow + 12, "Deny");
        c.invert(0, allow - 1 + if self.sel == 0 { 0 } else { 12 }, c.width(), 10);
    }

    pub(super) fn draw_tracked(&self, c: &mut Canvas) {
        c.header("TRACKED");
        let after = lines(c, Font::Tall, 2, 20, self.find.tracker, 2);
        lines(c, Font::Tall, 2, after + 7, "is locating you", 2);
    }

    pub(super) fn draw_tracks(&mut self, c: &mut Canvas, link: &Link, time: Time, now: u32) {
        let top = chrome::page(c, "TRACKS", time);
        // Each part is a line on a wide page. A tall one breaks them where it needs to.
        let mut say = |parts: &[&str]| {
            let mut all = Body::EMPTY;
            for part in parts {
                if !all.is_empty() {
                    all.push(if c.is_tall() { b' ' } else { b'\n' });
                }
                part.bytes().for_each(|b| all.push(b));
            }
            lines(c, Font::Small, 2, top, all, 6);
        };
        if link.locate.open {
            return say(&["Tracking is open.", "All your contacts", "can see you."]);
        }
        let n = who_can_see(&link.locate, now).count();
        if n == 0 {
            return say(&["Nobody can see you", "without asking."]);
        }
        // One can end while the list is open.
        self.sel = self.sel.min(n - 1);
        let rows = Rows::below(c, top, 2);
        // The last line is for the hint.
        let rows = Rows { visible: rows.visible - 1, ..rows };
        let right = c.width() - 4;
        chrome::list(c, rows, n, self.sel, |c, i, y| {
            let Some(grant) = who_can_see(&link.locate, now).nth(i) else { return };
            let left = text!("{} min", elapsed(grant.until, now).div_ceil(60_000));
            let name = name_of(link, &grant.id);
            if c.is_tall() {
                c.small_clipped(2, y, name, right - 2);
                return c.small_right(right, y + 8, left);
            }
            c.small_right(right, y, left);
            c.small_clipped(2, y, name, right - width(left) - 6);
        });
        c.small(2, c.height() - 7, "press to stop");
    }
}

// --- The tracking page ---

const FACING: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

fn draw_tracking(c: &mut Canvas) {
    chrome::title(c, "TRACKING");
    let (x, y) = chrome::picture_half(c);
    c.picture(&art::SPIDER, x + 1, y + 10);
}

fn tracking_line(c: &mut Canvas, y: i32, s: impl AsRef<[u8]>) {
    c.small_clipped(6, y, s, 58);
}

fn distance_text(to: Offset, feet: &str) -> Text<40> {
    match to.distance() {
        ft @ 1000.. => {
            let tenths = (ft * 10 + 2640) / 5280;
            text!("{}.{} mi", tenths / 10, tenths % 10)
        }
        ft => text!("{ft} {feet}"),
    }
}

fn draw_arrow(c: &mut Canvas, to: Offset, octant: i32, line: Text<40>) {
    draw_tracking(c);
    c.small_clipped(16, 20, distance_text(to, "FT"), 48);
    let (p, x, y, flip_x, flip_y): (&Picture, _, _, _, _) = match octant {
        0 => (&art::ARROW_UP, 21, 30, false, false),
        1 => (&art::ARROW_UP_RIGHT, 21, 31, false, false),
        2 => (&art::ARROW_RIGHT, 20, 33, false, false),
        3 => (&art::ARROW_DOWN_RIGHT, 21, 32, false, false),
        4 => (&art::ARROW_UP, 21, 30, false, true),
        5 => (&art::ARROW_DOWN_RIGHT, 21, 32, true, false),
        6 => (&art::ARROW_RIGHT, 20, 33, true, false),
        _ => (&art::ARROW_UP_RIGHT, 21, 31, true, false),
    };
    c.picture_flipped(p, x, y, flip_x, flip_y);
    if c.is_tall() {
        lines(c, Font::Small, 2, 57, line, 2);
    } else {
        c.small_clipped(2, 57, line, 124);
    }
}
