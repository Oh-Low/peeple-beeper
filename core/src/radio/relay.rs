//! Passing along frames meant for others.

use super::frames::{set_hops, Kind, Nonce, Route};
use crate::contacts::NodeId;
use crate::hal::{Frame, Hal};
use crate::util::reached;

const REMEMBERED: usize = 24;

#[derive(Clone, Copy)]
struct Seen {
    kind: Kind,
    from: NodeId,
    nonce: Nonce,
    /// When to repeat it, if it has not been repeated yet.
    due: Option<u32>,
    frame: Frame,
}

/// The last frames heard, so that each is repeated at most once.
pub struct Relay {
    /// Oldest first.
    seen: [Seen; REMEMBERED],
    len: usize,
}

impl Relay {
    pub const fn new() -> Self {
        let blank =
            Seen { kind: Kind::Page, from: [0; 8], nonce: [0; 8], due: None, frame: Frame::EMPTY };
        Relay { seen: [blank; REMEMBERED], len: 0 }
    }

    fn find(&mut self, kind: Kind, from: &NodeId, nonce: &Nonce) -> Option<&mut Seen> {
        self.seen[..self.len]
            .iter_mut()
            .find(|s| s.kind == kind && s.from == *from && s.nonce == *nonce)
    }

    fn insert(&mut self, kind: Kind, from: NodeId, nonce: Nonce) -> &mut Seen {
        if self.len == REMEMBERED {
            self.seen.rotate_left(1);
        } else {
            self.len += 1;
        }
        let last = &mut self.seen[self.len - 1];
        *last = Seen { kind, from, nonce, due: None, frame: Frame::EMPTY };
        last
    }

    /// Remembers a frame without repeating it, such as one of our own.
    pub fn mark(&mut self, kind: Kind, from: &NodeId, nonce: &Nonce) {
        if self.find(kind, from, nonce).is_none() {
            self.insert(kind, *from, *nonce);
        }
    }

    fn arm(&mut self, hal: &mut dyn Hal, kind: Kind, route: &Route, frame: &Frame) {
        if let Some(seen) = self.find(kind, &route.from, &route.nonce) {
            // Someone else just repeated it, so wait again.
            if seen.due.is_some() {
                seen.due = Some(deadline(hal));
            }
            return;
        }
        let seen = self.insert(kind, route.from, route.nonce);
        if route.hops > 1 {
            seen.frame = *frame;
            set_hops(&mut seen.frame, route.hops - 1);
            seen.due = Some(deadline(hal));
        }
    }

    pub fn on_request(
        &mut self,
        hal: &mut dyn Hal,
        (request, reply): (Kind, Kind),
        route: &Route,
        frame: &Frame,
    ) {
        // The reply came first, so the request has already arrived.
        if self.find(reply, &route.to, &route.nonce).is_some() {
            self.mark(request, &route.from, &route.nonce);
        } else {
            self.arm(hal, request, route, frame);
        }
    }

    pub fn on_reply(
        &mut self,
        hal: &mut dyn Hal,
        (request, reply): (Kind, Kind),
        route: &Route,
        frame: &Frame,
    ) {
        if let Some(waiting) = self.find(request, &route.to, &route.nonce) {
            waiting.due = None;
        }
        self.arm(hal, reply, route, frame);
    }

    /// Sends what is due.
    pub fn tick(&mut self, hal: &mut dyn Hal) {
        let now = hal.now();
        for seen in &mut self.seen[..self.len] {
            if seen.due.is_some_and(|at| reached(now, at)) {
                hal.send(seen.frame.as_bytes());
                seen.due = None;
            }
        }
    }
}

/// 80 to 400 ms from now. Random, so that several relays do not all speak at once.
fn deadline(hal: &mut dyn Hal) -> u32 {
    let mut b = [0; 2];
    hal.random(&mut b);
    hal.now().wrapping_add(80 + u16::from_be_bytes(b) as u32 % 321)
}
