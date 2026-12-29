//! Messages: writing, sending, reading, and the notice when one arrives.

use super::chrome::{self, time_text, Time, LIST_PITCH, LIST_ROWS, LIST_Y, RIGHT};
use super::clock::Stamp;
use super::editor::Pressed;
use super::{menus, Go, Screen, Ui};
use crate::art;
use crate::beeper::Link;
use crate::canvas::{clip, width, wrap, Canvas, Font, HEIGHT, WIDTH};
use crate::contacts::NodeId;
use crate::hal::Hal;
use crate::radio::frames::MessageId;
use crate::radio::message::{Page, Status};
use crate::util::{elapsed, text, Body, Name, Text};

/// In the inbox, and again in the outbox.
pub const KEPT_MAX: usize = 256;
const FLASH_MS: u32 = 400;

#[derive(Clone, Copy)]
pub struct Received {
    pub from: Name,
    pub text: Body,
    pub strength: i8,
    pub at: u32,
    pub when: Stamp,
    /// For the notice only. Not saved.
    pub mascot: Option<u8>,
}

impl Received {
    pub const BLANK: Received = Received {
        from: Name::EMPTY,
        text: Body::EMPTY,
        strength: 0,
        at: 0,
        when: Stamp::UNKNOWN,
        mascot: None,
    };
}

/// These numbers are saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum State {
    Sending = 0,
    Delivered = 1,
    Failed = 2,
}

#[derive(Clone, Copy)]
pub struct Sent {
    pub to: NodeId,
    pub name: Name,
    pub text: Body,
    pub state: State,
    pub when: Stamp,
    pub delivered: Time,
    /// How strongly the other pager heard it.
    pub strength: Option<i8>,
    /// `None` on one saved before ids were kept.
    pub id: Option<MessageId>,
}

impl Sent {
    pub const BLANK: Sent = Sent {
        to: [0; 8],
        name: Name::EMPTY,
        text: Body::EMPTY,
        state: State::Failed,
        when: Stamp::UNKNOWN,
        delivered: None,
        strength: None,
        id: None,
    };
}

impl Ui {
    // --- Writing ---

    pub(super) fn press_contact(&mut self, link: &Link) -> Go {
        if let Some(contact) = link.contacts.get(self.sel) {
            self.compose_to = contact.id;
            self.go(Screen::PickMessage, 0);
        }
        // It is the other half of the same page, so nothing slides.
        Go::Stay
    }

    pub(super) fn press_message(&mut self, link: &mut Link, hal: &mut dyn Hal) -> Go {
        match self.quick.get(self.sel) {
            Some(text) => {
                self.send_new(link, hal, text);
                Go::Stay
            }
            None => {
                self.screen = Screen::WriteMessage;
                self.editor.open("", 79, true);
                Go::In
            }
        }
    }

    pub(super) fn press_write(&mut self, link: &mut Link, hal: &mut dyn Hal) -> Go {
        let text = self.editor.text();
        match self.editor.press() {
            Pressed::Typed => {}
            Pressed::Save => {
                if self.quick.add(text) {
                    hal.vibe(80);
                }
            }
            Pressed::Done if text.is_empty() => {
                self.go(Screen::PickMessage, self.quick.len());
                return Go::Out;
            }
            Pressed::Done => self.send_new(link, hal, text),
        }
        Go::Stay
    }

    // --- Sending ---

    fn send_new(&mut self, link: &mut Link, hal: &mut dyn Hal, text: Body) {
        let to = self.compose_to;
        let Some((name, id)) = self.send(link, hal, to, text, None) else { return };
        self.outbox.push(Sent {
            to,
            name,
            text,
            state: State::Sending,
            when: Stamp::now(hal, self.zone),
            id: Some(id),
            ..Sent::BLANK
        });
    }

    /// Sends a failed message again. It moves to the top.
    fn send_again(&mut self, link: &mut Link, hal: &mut dyn Hal, at: usize) {
        let Sent { to, text, id, .. } = self.outbox[at];
        let Some((_, id)) = self.send(link, hal, to, text, id) else { return };
        self.outbox.promote(at);
        let row = &mut self.outbox[0];
        *row = Sent { state: State::Sending, delivered: None, strength: None, id: Some(id), ..*row };
    }

    /// One send at a time. A new one takes over from the one in progress.
    fn send(
        &mut self,
        link: &mut Link,
        hal: &mut dyn Hal,
        to: NodeId,
        text: Body,
        again: Option<MessageId>,
    ) -> Option<(Name, MessageId)> {
        let name = link.contacts.find(&to)?.name;
        self.cancel_send(link);
        let mascot = self.mascot as u8;
        let id = link.messages.send(hal, &link.contacts, &to, text, mascot, again)?;
        self.sending_to = name;
        self.heard_at = None;
        self.go(Screen::Sending, 0);
        Some((name, id))
    }

    /// The row keeps its message and can be sent again.
    fn cancel_send(&mut self, link: &mut Link) {
        if link.messages.is_sending() {
            link.messages.cancel();
            if let Some(row) = self.sending_row() {
                row.state = State::Failed;
            }
        }
    }

    fn sending_row(&mut self) -> Option<&mut Sent> {
        self.outbox.iter_mut().find(|m| m.state == State::Sending)
    }

    pub(super) fn tick_send(&mut self, link: &mut Link, hal: &mut dyn Hal) {
        // A send screen under a notice keeps up, so it is right when it comes back.
        let under_notice = self.held.is_some();
        let screen = self.held.as_mut().map_or(&mut self.screen, |place| &mut place.screen);
        if *screen == Screen::Sending && link.messages.first_wait_over(hal.now()) {
            *screen = Screen::NotFound;
        }
        let Some(status) = link.messages.take_result() else { return };
        if status == Status::Failed {
            if *screen == Screen::Sending {
                *screen = Screen::NotFound;
            }
            if let Some(row) = self.sending_row() {
                row.state = State::Failed;
            }
            return;
        }

        let show = if under_notice {
            matches!(*screen, Screen::Sending | Screen::NotFound)
        } else {
            // These would lose what the owner is doing.
            !matches!(*screen, Screen::Pair | Screen::EditName | Screen::WriteMessage)
        };
        let left = *screen;
        if show {
            *screen = Screen::Sent;
        }
        self.heard_at = link.messages.heard_at;
        let (time, strength) = (Stamp::now(hal, self.zone).time, self.heard_at);
        if let Some(row) = self.sending_row() {
            *row = Sent { state: State::Delivered, delivered: time, strength, ..*row };
        }
        if show && !under_notice {
            if left == Screen::Settings {
                self.settings.stop_tests(hal);
            } else if left == Screen::Beeple {
                self.stop_games(hal);
            }
        }
    }

    /// The send screens end in the outbox, after any message that came in meanwhile.
    pub(super) fn leave_send(&mut self, now: u32) {
        self.go(Screen::Outbox, 0);
        if self.waiting > 0 {
            self.show_alert(now);
        }
    }

    // --- Arriving ---

    pub fn receive_page(&mut self, hal: &mut dyn Hal, page: &Page) {
        // A send screen or a tracking notice stays up, and so does a message being read.
        let busy = matches!(self.screen, Screen::Sending | Screen::AskTrack | Screen::Tracked);
        if !busy && !(self.screen == Screen::Read && self.held.is_some()) {
            self.show_alert(hal.now());
        }
        self.inbox.push(Received {
            from: page.from,
            text: page.text,
            strength: page.strength,
            at: page.at,
            when: Stamp::now(hal, self.zone),
            mascot: page.mascot,
        });
        self.waiting = (self.waiting + 1).min(KEPT_MAX);

        // A new row went in above, so follow the one that was picked.
        let last = self.inbox.len() - 1;
        let follow = |row: &mut usize| *row = (*row + 1).min(last);
        if let Some(place) = &mut self.held {
            match place.screen {
                Screen::Inbox => follow(&mut place.sel),
                Screen::Read => follow(&mut place.reading),
                _ => {}
            }
            if self.screen == Screen::Read {
                follow(&mut self.reading);
            }
        }
        self.announce(hal);
    }

    pub(super) fn show_alert(&mut self, now: u32) {
        self.hold();
        self.screen = Screen::Alert;
        self.flash_at = now;
    }

    pub(super) fn clear_alert(&mut self, now: u32) {
        if self.waiting > 0 {
            self.waiting -= 1;
            self.cleared += 1;
        }
        self.leave_notice(now);
    }

    // --- Reading ---

    pub(super) fn press_inbox(&mut self) -> Go {
        if self.sel >= self.inbox.len() {
            return Go::Stay;
        }
        self.reading = self.sel;
        self.screen = Screen::Read;
        Go::In
    }

    pub(super) fn press_read(&mut self, now: u32) -> Go {
        if self.held.is_some() {
            self.clear_alert(now);
        } else {
            self.go(Screen::Inbox, self.reading);
        }
        Go::Out
    }

    pub(super) fn press_outbox(&mut self, link: &mut Link, hal: &mut dyn Hal) -> Go {
        match self.outbox.get(self.sel).map(|m| m.state) {
            None => Go::Stay,
            Some(State::Failed) => {
                self.send_again(link, hal, self.sel);
                Go::Stay
            }
            Some(_) => {
                self.reading = self.sel;
                self.screen = Screen::ReadSent;
                Go::In
            }
        }
    }

    pub(super) fn press_read_sent(&mut self, link: &mut Link, hal: &mut dyn Hal) -> Go {
        match self.outbox.get(self.reading).map(|m| m.state) {
            Some(State::Failed) => self.send_again(link, hal, self.reading),
            Some(State::Sending) => self.cancel_send(link),
            _ => {
                self.go(Screen::Outbox, self.reading);
                return Go::Out;
            }
        }
        Go::Stay
    }

    // --- Drawing ---

    pub(super) fn draw_inbox(&self, c: &mut Canvas, time: Time) {
        chrome::page(c, "INBOX", time);
        if self.inbox.is_empty() {
            c.small(2, LIST_Y, "no pages");
        }
        chrome::list(c, self.inbox.len(), self.sel, LIST_ROWS, |c, i, y| {
            let m = &self.inbox[i];
            c.small_clipped(2, y, m.from, 39);
            c.small(43, y, time_text(m.when.time));
            c.small_clipped(64, y, m.text, 61);
        });
    }

    pub(super) fn draw_outbox(&self, c: &mut Canvas, link: &Link, time: Time, now: u32) {
        chrome::page(c, "OUTBOX", time);
        if self.outbox.is_empty() {
            c.small(2, LIST_Y, "no pages");
        }
        chrome::list(c, self.outbox.len(), self.sel, LIST_ROWS, |c, i, y| {
            let m = &self.outbox[i];
            c.small_clipped(2, y, m.name, 40);
            match m.state {
                State::Failed => c.small(44, y, "Fail"),
                State::Sending if link.messages.first_wait_over(now) => c.small(44, y, "Retry"),
                State::Sending => c.small(44, y, "Send"),
                State::Delivered => c.small(44, y, time_text(m.when.time)),
            }
            c.small_clipped(66, y, m.text, 59);
        });
    }

    pub(super) fn draw_read(&self, c: &mut Canvas, time: Time) {
        let Some(m) = self.inbox.get(self.reading) else { return self.draw_inbox(c, time) };
        let title = text!("INBOX {}/{}", self.reading + 1, self.inbox.len());
        chrome::page(c, title, time);
        draw_message(c, m.from, &m.when, m.text, "", text!("{} dBm", m.strength));
    }

    pub(super) fn draw_read_sent(&self, c: &mut Canvas, link: &Link, time: Time) {
        let Some(m) = self.outbox.get(self.reading) else {
            return self.draw_outbox(c, link, time, 0);
        };
        let (left, right) = match m.state {
            State::Sending => {
                let (at, of) = link.messages.progress();
                (text!("try {at}/{of}"), text!("press to cancel"))
            }
            State::Failed => (text!("Fail"), text!("press to retry")),
            State::Delivered => (
                text!("delivered {}", time_text(m.delivered)),
                m.strength.map_or(Text::EMPTY, |dbm| text!("{dbm} dBm")),
            ),
        };
        let title = text!("OUTBOX {}/{}", self.reading + 1, self.outbox.len());
        chrome::page(c, title, time);
        draw_message(c, m.name, &m.when, m.text, left, right);
    }

    pub(super) fn draw_compose(&self, c: &mut Canvas, link: &Link, time: Time, messages: bool) {
        chrome::page(c, "COMPOSE", time);
        let who = if messages {
            link.contacts.position(&self.compose_to).unwrap_or(0)
        } else {
            self.sel
        };
        let rows = || (LIST_Y..).step_by(LIST_PITCH as usize).take(LIST_ROWS);
        if link.contacts.is_empty() {
            c.small(2, LIST_Y, "pair first");
        }
        let first = chrome::first_row(who, LIST_ROWS);
        for (i, y) in (first..link.contacts.len()).zip(rows()) {
            c.small_clipped(2, y, link.contacts[i].name, 41);
            if i == who {
                c.invert(0, y - 1, 44, LIST_PITCH);
            }
        }

        // The last row is always for writing one.
        let quick = self.quick.len();
        let visible = LIST_ROWS - 1;
        let first = if messages && self.sel < quick {
            chrome::first_row(self.sel, visible)
        } else {
            0
        };
        let shown = (first..quick).take(visible).chain([quick]);
        for (i, y) in shown.zip(rows()) {
            match self.quick.get(i) {
                Some(text) => c.small_clipped(56, y, text, 69),
                None => c.small(56, y, "Custom"),
            }
            if messages && i == self.sel {
                c.invert(49, y - 1, WIDTH - 49, LIST_PITCH);
            }
        }
        c.vline(46, LIST_Y, HEIGHT - LIST_Y);
        c.vline(47, LIST_Y, HEIGHT - LIST_Y);
    }

    pub(super) fn draw_sending(&self, c: &mut Canvas) {
        menus::draw_mascot(c, self.mascot);
        chrome::title(c, "SENDING");
        match self.screen {
            Screen::Sent => {
                status_line(c, 30, "BEEP");
                status_line(c, 40, "SUCCESS!");
                if let Some(dbm) = self.heard_at {
                    status_line(c, 49, text!("{dbm} dBm"));
                }
            }
            Screen::NotFound => {
                status_line(c, 30, "CAN'T FIND");
                status_line(c, 40, "WILL TRY");
                status_line(c, 49, "AGAIN!");
            }
            _ => {
                status_line(c, 30, self.sending_to);
                status_line(c, 40, "SEARCHING");
            }
        }
    }

    pub(super) fn draw_alert(&self, c: &mut Canvas, now: u32) {
        let message = self.waiting.checked_sub(1).and_then(|row| self.inbox.get(row));
        let total = self.cleared + self.waiting;
        let title = match total {
            0 | 1 => text!("NEW BEEP"),
            _ => text!("BEEP {}/{total}", self.cleared + 1),
        };
        match message.and_then(|m| m.mascot) {
            Some(mascot) => {
                menus::draw_mascot(c, mascot as usize);
                chrome::title(c, title);
            }
            None => {
                chrome::title(c, title);
                c.picture(&art::SPIDER, 65, 10);
                // The thread it hangs from.
                c.vline(95, 0, 10);
                c.vline(96, 0, 10);
            }
        }
        c.hline(0, 14, 44);
        c.hline(0, 24, 55);
        if let Some(m) = message {
            c.small_clipped(3, 17, m.from, 26);
            c.small(32, 17, time_text(m.when.time));
            draw_lines(c, 3, 29, m.text, 60);
        }
        if elapsed(now, self.flash_at) < FLASH_MS {
            c.invert_all();
        }
    }
}

fn draw_lines(c: &mut Canvas, x: i32, y: i32, text: Body, max: i32) {
    let mut lines: [&[u8]; 4] = [b""; 4];
    let n = wrap(text.as_bytes(), max, &mut lines);
    for (line, y) in lines[..n].iter().zip((y..).step_by(8)) {
        c.small(x, y, line);
    }
}

/// One open message: who and when, all of the text, then a line about the radio.
fn draw_message(
    c: &mut Canvas,
    who: Name,
    when: &Stamp,
    body: Body,
    left: impl AsRef<[u8]>,
    right: impl AsRef<[u8]>,
) {
    let time = time_text(when.time);
    let when = match when.month_day {
        Some((month, day)) => text!("{month}/{day} {time}"),
        None => time,
    };
    c.small_right(RIGHT, 16, when);
    c.small_clipped(2, 16, who, RIGHT - width(when) - 6);
    c.hline(1, 24, RIGHT);
    draw_lines(c, 2, 26, body, RIGHT - 2);
    c.small(2, 57, left);
    c.small_right(RIGHT, 57, right);
}

/// Centered in the space left of the mascot.
fn status_line(c: &mut Canvas, y: i32, s: impl AsRef<[u8]>) {
    const ROOM: i32 = 58;
    let s = s.as_ref();
    let (shown, dot) = clip(s, ROOM);
    let x = 4 + (ROOM - width(shown) - width(dot)) / 2;
    c.text_clipped(Font::Small, x, y, s, ROOM);
}
