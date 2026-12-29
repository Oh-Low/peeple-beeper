//! Sending pages until they are acknowledged, and receiving them once.

use super::attempt::{Attempt, Next, Plan};
use super::crypto::{ack_mac, ack_ok, open, seal};
use super::frames::{Kind, Mac, MessageId, Nonce, Packet, PageBody, Route, Sealed, HOPS};
use super::relay::Relay;
use crate::contacts::{Contacts, Identity, NodeId};
use crate::hal::{Hal, Received};
use crate::util::{Body, Name};

const REMEMBERED: usize = 24;
const KINDS: (Kind, Kind) = (Kind::Page, Kind::PageAck);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Idle,
    Sending,
    Delivered,
    Failed,
}

/// A page that has just arrived.
#[derive(Clone, Copy)]
pub struct Page {
    pub from: Name,
    pub text: Body,
    pub strength: i8,
    pub at: u32,
    pub mascot: Option<u8>,
}

struct Outgoing {
    to: NodeId,
    id: MessageId,
    text: Body,
    mascot: u8,
}

pub struct Messages {
    pub status: Status,
    attempt: Attempt,
    out: Outgoing,
    /// How strongly the other pager heard the last delivered page.
    pub heard_at: Option<i8>,
    pub relay: Relay,
    /// Sender and message id, oldest first, so a repeat is not shown again.
    received: [(NodeId, MessageId); REMEMBERED],
    received_n: usize,
}

impl Messages {
    pub const fn new() -> Self {
        Messages {
            status: Status::Idle,
            attempt: Attempt::idle(Plan::Page),
            out: Outgoing { to: [0; 8], id: [0; 8], text: Body::EMPTY, mascot: 0 },
            heard_at: None,
            relay: Relay::new(),
            received: [([0; 8], [0; 8]); REMEMBERED],
            received_n: 0,
        }
    }

    pub fn is_sending(&self) -> bool {
        self.status == Status::Sending
    }

    /// The try it is on, and how many there are.
    pub fn progress(&self) -> (u8, u8) {
        (self.attempt.made(), self.attempt.tries())
    }

    pub fn first_wait_over(&self, now: u32) -> bool {
        self.attempt.first_wait_over(now)
    }

    /// Starts sending and returns the message id. `again` is the id from an earlier send, so a
    /// pager that already has the message does not show it twice.
    pub fn send(
        &mut self,
        hal: &mut dyn Hal,
        contacts: &Contacts,
        to: &NodeId,
        text: Body,
        mascot: u8,
        again: Option<MessageId>,
    ) -> Option<MessageId> {
        if self.is_sending() || contacts.find(to).is_none() {
            return None;
        }
        let id = again.unwrap_or_else(|| {
            let mut id = MessageId::default();
            hal.random(&mut id);
            id
        });
        self.out = Outgoing { to: *to, id, text, mascot };
        self.status = Status::Sending;
        self.heard_at = None;
        self.attempt = Attempt::start(Plan::Page);
        Some(id)
    }

    /// An answer that comes later is ignored.
    pub fn cancel(&mut self) {
        if self.is_sending() {
            self.attempt.stop();
            self.status = Status::Idle;
        }
    }

    /// Reports a finished send once.
    pub fn take_result(&mut self) -> Option<Status> {
        let done = matches!(self.status, Status::Delivered | Status::Failed);
        done.then(|| core::mem::replace(&mut self.status, Status::Idle))
    }

    pub fn tick(&mut self, us: &Identity, contacts: &Contacts, hal: &mut dyn Hal) {
        if !self.is_sending() {
            return;
        }
        let sent = match self.attempt.next(hal.now()) {
            Next::Wait => return,
            Next::Send => self.transmit(us, contacts, hal),
            Next::GiveUp => None,
        };
        if sent.is_none() {
            self.attempt.stop();
            self.status = Status::Failed;
        }
    }

    fn transmit(&mut self, us: &Identity, contacts: &Contacts, hal: &mut dyn Hal) -> Option<()> {
        let key = &contacts.find(&self.out.to)?.key;
        let mut nonce = Nonce::default();
        hal.random(&mut nonce);
        let plain =
            PageBody { id: self.out.id, mascot: Some(self.out.mascot), text: self.out.text };
        let mut body = plain.to_sealed();
        let mac = seal(key, &nonce, body.bytes_mut());
        let route = Route { to: self.out.to, from: us.id(), nonce, hops: HOPS };
        self.attempt.sent(hal.now(), nonce);
        self.relay.mark(Kind::Page, &route.from, &nonce);
        hal.send(Packet::Page { route, body, mac }.encode().as_bytes());
        Some(())
    }

    /// Returns a page if this frame brought a new one.
    pub fn receive(
        &mut self,
        us: &Identity,
        contacts: &mut Contacts,
        hal: &mut dyn Hal,
        heard: &Received,
    ) -> Option<Page> {
        match Packet::decode(heard.frame.as_bytes())? {
            Packet::Page { route, body, mac } if route.to == us.id() => {
                self.receive_page(us, contacts, hal, heard, route, body, mac)
            }
            Packet::Page { route, .. } => {
                if route.from != us.id() {
                    self.relay.on_request(hal, KINDS, &route, &heard.frame);
                }
                None
            }
            Packet::PageAck { route, strength, mac } if route.to == us.id() => {
                self.receive_ack(us, contacts, &route, strength, &mac);
                None
            }
            Packet::PageAck { route, .. } => {
                self.relay.on_reply(hal, KINDS, &route, &heard.frame);
                None
            }
            _ => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn receive_page(
        &mut self,
        us: &Identity,
        contacts: &mut Contacts,
        hal: &mut dyn Hal,
        heard: &Received,
        route: Route,
        mut body: Sealed,
        mac: Mac,
    ) -> Option<Page> {
        let contact = *contacts.find(&route.from)?;
        if !open(&contact.key, &route.nonce, body.bytes_mut(), &mac) {
            return None;
        }
        let page = PageBody::from_plain(body.bytes_mut())?;
        if let Some(mascot) = page.mascot {
            contacts.set_mascot(&route.from, mascot);
        }
        // A repeat means our answer was lost, so it is answered again.
        self.acknowledge(us, hal, &contact.key, &route, heard.strength);
        self.is_new(route.from, page.id).then_some(Page {
            from: contact.name,
            text: page.text,
            strength: heard.strength,
            at: heard.at,
            mascot: page.mascot,
        })
    }

    fn is_new(&mut self, from: NodeId, id: MessageId) -> bool {
        if self.received[..self.received_n].contains(&(from, id)) {
            return false;
        }
        if self.received_n == REMEMBERED {
            self.received.rotate_left(1);
        } else {
            self.received_n += 1;
        }
        self.received[self.received_n - 1] = (from, id);
        true
    }

    fn acknowledge(
        &mut self,
        us: &Identity,
        hal: &mut dyn Hal,
        key: &super::crypto::Key,
        page: &Route,
        strength: i8,
    ) {
        let route = Route { to: page.from, from: us.id(), nonce: page.nonce, hops: HOPS };
        let mac = ack_mac(key, &page.nonce, strength);
        self.relay.mark(Kind::PageAck, &route.from, &route.nonce);
        hal.send(Packet::PageAck { route, strength, mac }.encode().as_bytes());
    }

    fn receive_ack(
        &mut self,
        us: &Identity,
        contacts: &Contacts,
        route: &Route,
        strength: i8,
        mac: &Mac,
    ) {
        if !self.is_sending() || !self.attempt.answered_by(route, &us.id(), &self.out.to) {
            return;
        }
        let Some(contact) = contacts.find(&self.out.to) else { return };
        if ack_ok(&contact.key, &route.nonce, strength, mac) {
            self.attempt.stop();
            self.heard_at = Some(strength);
            self.status = Status::Delivered;
        }
    }
}
