//! Two pagers held together become contacts.
//!
//! Each side sends a hello, then an acknowledgment once it has heard the other, then a leave once
//! the other has acknowledged it. A leave is what saves the contact.

use super::crypto::{confirmation, pair_key, Confirm, OneTime};
use super::frames::{Agreement, Hello, Packet};
use crate::contacts::{Contact, Contacts, Identity};
use crate::hal::{Frame, Hal};
use crate::util::elapsed;

const WINDOW_MS: u32 = 20_000;
const BURST_MS: u32 = 400;
/// Weaker than this is not held close enough.
const CLOSE_DBM: i8 = -45;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairError {
    Timeout,
    BookFull,
    /// The other pager finished before we were sure of it.
    TryAgain,
}

struct Peer {
    hello: Hello,
    /// As it came over the air, for the confirmation.
    raw: Frame,
    /// They have shown that they heard us too.
    has_us: bool,
}

struct Session {
    since: u32,
    last_burst: Option<u32>,
    one_time: OneTime,
    hello: Frame,
    peer: Option<Peer>,
    strength: Option<i8>,
}

impl Session {
    fn confirm(&self) -> Option<Confirm> {
        let peer = self.peer.as_ref()?;
        Some(confirmation(self.hello.as_bytes(), peer.raw.as_bytes()))
    }

    fn agreement(&self, us: &Identity) -> Option<Agreement> {
        let to = self.peer.as_ref()?.hello.id;
        Some(Agreement { from: us.id(), to, confirm: self.confirm()? })
    }

    fn send_ack(&self, us: &Identity, hal: &mut dyn Hal) {
        if let Some(a) = self.agreement(us) {
            hal.send(Packet::HelloAck(a).encode().as_bytes());
        }
    }

    fn send_leave(&self, us: &Identity, hal: &mut dyn Hal) {
        if let Some(a) = self.agreement(us) {
            hal.send(Packet::PairLeave(a).encode().as_bytes());
        }
    }

    fn burst(&mut self, us: &Identity, hal: &mut dyn Hal) {
        hal.send(self.hello.as_bytes());
        self.send_ack(us, hal);
        if self.peer.as_ref().is_some_and(|p| p.has_us) {
            self.send_leave(us, hal);
        }
        self.last_burst = Some(hal.now());
    }

    /// Whether this came from the pager we heard, about the same two hellos.
    fn agrees(&self, us: &Identity, a: &Agreement) -> bool {
        a.to == us.id()
            && self.peer.as_ref().is_some_and(|p| p.hello.id == a.from)
            && self.confirm() == Some(a.confirm)
    }

    fn hear_hello(&mut self, us: &Identity, hal: &mut dyn Hal, hello: Hello, raw: Frame) {
        if hello.id == us.id() {
            return;
        }
        let known = |p: &Peer| {
            p.has_us && p.hello.id == hello.id && p.hello.one_time == hello.one_time
        };
        let has_us = self.peer.as_ref().is_some_and(known);
        self.peer = Some(Peer { hello, raw, has_us });
        self.send_ack(us, hal);
    }
}

pub struct Pairing {
    session: Option<Session>,
    pub error: Option<PairError>,
}

impl Pairing {
    pub const fn new() -> Self {
        Pairing { session: None, error: None }
    }

    pub fn is_open(&self) -> bool {
        self.session.is_some()
    }

    /// Of the last frame heard close by.
    pub fn strength(&self) -> Option<i8> {
        self.session.as_ref()?.strength
    }

    /// 0 when closed.
    pub fn left_ms(&self, now: u32) -> u32 {
        let since = self.session.as_ref().map(|s| s.since);
        since.map_or(0, |since| WINDOW_MS.saturating_sub(elapsed(now, since)))
    }

    pub fn start(&mut self, us: &mut Identity, mascot: u8, hal: &mut dyn Hal) {
        us.ensure(hal);
        self.error = None;
        hal.set_whisper(true);
        hal.set_continuous(true);

        let mut hello = Hello {
            id: us.id(),
            one_time: [0; 32],
            nonce: [0; 8],
            name: us.name(),
            mascot: Some(mascot),
        };
        hal.random(&mut hello.one_time);
        hal.random(&mut hello.nonce);
        self.session = Some(Session {
            since: hal.now(),
            last_burst: None,
            one_time: hello.one_time,
            hello: Packet::Hello(hello).encode(),
            peer: None,
            strength: None,
        });
        hal.vibe(80);
    }

    pub fn close(&mut self, hal: &mut dyn Hal) {
        hal.set_whisper(false);
        hal.set_continuous(false);
        self.session = None;
    }

    /// The owner gave up.
    pub fn cancel(&mut self, hal: &mut dyn Hal) {
        self.close(hal);
        self.error = None;
    }

    fn fail(&mut self, error: PairError, hal: &mut dyn Hal) {
        self.close(hal);
        self.error = Some(error);
    }

    pub fn tick(&mut self, us: &Identity, contacts: &mut Contacts, hal: &mut dyn Hal) {
        if !self.is_open() {
            return;
        }
        let now = hal.now();
        if self.left_ms(now) == 0 {
            self.fail(PairError::Timeout, hal);
            return;
        }
        // Everything waiting is read before the burst, since a new hello can undo what an
        // earlier acknowledgment proved.
        while let Some(heard) = hal.receive() {
            if heard.strength < CLOSE_DBM {
                continue;
            }
            // Once closed, the rest of the queue is still emptied.
            let Some(session) = &mut self.session else { continue };
            session.strength = Some(heard.strength);
            match Packet::decode(heard.frame.as_bytes()) {
                Some(Packet::Hello(h)) => session.hear_hello(us, hal, h, heard.frame),
                Some(Packet::HelloAck(a)) if session.agrees(us, &a) => {
                    if let Some(peer) = &mut session.peer {
                        peer.has_us = true;
                    }
                }
                Some(Packet::PairLeave(a)) if a.to == us.id() => {
                    self.hear_leave(us, contacts, hal, &a)
                }
                _ => {}
            }
        }
        if let Some(session) = &mut self.session {
            if session.last_burst.is_none_or(|at| elapsed(now, at) >= BURST_MS) {
                session.burst(us, hal);
            }
        }
    }

    fn hear_leave(
        &mut self,
        us: &Identity,
        contacts: &mut Contacts,
        hal: &mut dyn Hal,
        leave: &Agreement,
    ) {
        let Some(session) = &self.session else { return };
        let Some(peer) = session.peer.as_ref().filter(|p| p.has_us) else {
            self.fail(PairError::TryAgain, hal);
            return;
        };
        if !session.agrees(us, leave) {
            return;
        }
        session.send_leave(us, hal);
        let contact = Contact {
            id: peer.hello.id,
            name: peer.hello.name,
            key: pair_key(&us.id(), &session.one_time, &peer.hello.id, &peer.hello.one_time),
            paired_at: hal.now(),
            mascot: peer.hello.mascot,
        };
        if contacts.save(contact).is_err() {
            self.fail(PairError::BookFull, hal);
            return;
        }
        self.close(hal);
        hal.vibe(200);
    }
}
