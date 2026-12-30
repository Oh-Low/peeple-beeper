//! Asking where someone is, answering when asked, and running the GPS.

use super::attempt::{Attempt, Next, Plan};
use super::crypto::{open, request_mac, request_ok, seal, Key};
use super::frames::{Kind, Mac, Nonce, Packet, Route, Sealed, HOPS, LOCATION_BODY};
use super::relay::Relay;
use crate::contacts::{Contacts, Identity, NodeId};
use crate::gps::{self, Offset};
use crate::hal::{Fix, Hal, Received};
use crate::util::{elapsed, reached};

const KINDS: (Kind, Kind) = (Kind::LocationRequest, Kind::Location);

/// GPS listens this often, for up to this long.
const SAMPLE_EVERY_MS: u32 = 30 * 60 * 1000;
const LISTEN_MS: u32 = 60 * 1000;
/// How long a position of this pager counts as where it is now.
const FRESH_MS: u32 = 2 * 60 * 1000;
/// From being asked to telling the owner. It leaves time to find a position.
pub const ALERT_MS: u32 = 5_000;
/// From being asked to answering, when tracking is open.
const OPEN_REPLY_MS: u32 = 7_000;
/// At most one warning in this time for each person who asks.
const WARN_EVERY_MS: u32 = 12_000;
/// How long Allow lasts.
const ALLOW_MS: u32 = 30 * 60 * 1000;
pub const GRANTS_MAX: usize = 8;
/// The one being shown, and 8 waiting behind it.
const ASKS_MAX: usize = 9;

const HAS_FIX: u8 = 1;
const REFUSED: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Idle,
    Sending,
    Found,
    /// They have never had a position.
    NoSky,
    NoReply,
    Denied,
}

/// A position, and the UTC time it was taken if that was known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimedFix {
    pub fix: Fix,
    pub hour: u8,
    pub minute: u8,
}

/// Someone who may locate this pager without asking.
#[derive(Clone, Copy)]
pub struct Grant {
    pub id: NodeId,
    pub until: u32,
}

#[derive(Clone, Copy)]
struct Ask {
    id: NodeId,
    nonce: Nonce,
}

/// Something to do at a set time for one person.
#[derive(Clone, Copy)]
struct Due {
    ask: Ask,
    at: u32,
}

pub enum Distance {
    Unknown(&'static str),
    Found(Offset),
}

pub struct Locate {
    pub status: Status,
    target: NodeId,
    attempt: Attempt,
    /// The last position they sent.
    pub theirs: Option<TimedFix>,

    /// The last position of this pager. Saved.
    pub ours: Option<TimedFix>,
    ours_at: Option<u32>,
    /// When GPS last had a chance to find itself, whether or not it did.
    looked_at: Option<u32>,
    /// Time outside that has not been counted yet.
    outside_ms: u32,
    /// Since when GPS has been on for a scheduled look.
    listening: Option<u32>,
    listen_at: u32,
    /// GPS is on because someone is asking.
    hunting: bool,

    /// Answer any contact without asking the owner. Saved.
    pub open: bool,
    reply: Option<Due>,
    warning: Option<Due>,
    /// The person last warned about, and until when to stay quiet about them.
    warned: Option<(NodeId, u32)>,
    show_warning: bool,

    asks: [Ask; ASKS_MAX],
    asks_n: usize,
    ask_at: u32,
    ask_ready: bool,
    grants: [Option<Grant>; GRANTS_MAX],

    relay: Relay,
    /// A reply went out during this step, so a page should wait.
    pub replied: bool,
}

impl Locate {
    pub const fn new() -> Self {
        Locate {
            status: Status::Idle,
            target: [0; 8],
            attempt: Attempt::idle(Plan::Locate),
            theirs: None,
            ours: None,
            ours_at: None,
            looked_at: None,
            outside_ms: 0,
            listening: None,
            listen_at: 0,
            hunting: false,
            open: false,
            reply: None,
            warning: None,
            warned: None,
            show_warning: false,
            asks: [Ask { id: [0; 8], nonce: [0; 8] }; ASKS_MAX],
            asks_n: 0,
            ask_at: 0,
            ask_ready: false,
            grants: [None; GRANTS_MAX],
            relay: Relay::new(),
            replied: false,
        }
    }

    // --- Asking ---

    pub fn is_busy(&self) -> bool {
        self.status == Status::Sending
    }

    pub fn first_wait_over(&self, now: u32) -> bool {
        self.attempt.first_wait_over(now)
    }

    pub fn target(&self) -> NodeId {
        self.target
    }

    fn begin(&mut self) {
        self.status = Status::Sending;
        self.attempt = Attempt::start(Plan::Locate);
    }

    pub fn start(&mut self, contacts: &Contacts, id: &NodeId) -> bool {
        if self.is_busy() || contacts.find(id).is_none() {
            return false;
        }
        self.theirs = None;
        self.target = *id;
        self.begin();
        true
    }

    /// Asks the same person again. Their last position is kept if there is no answer.
    pub fn refresh(&mut self, contacts: &Contacts) -> bool {
        let can = self.status != Status::Idle
            && !self.is_busy()
            && contacts.find(&self.target).is_some();
        if can {
            self.begin();
        }
        can
    }

    pub fn stop(&mut self) {
        self.attempt.stop();
        self.status = Status::Idle;
    }

    fn tick_request(&mut self, us: &Identity, contacts: &Contacts, hal: &mut dyn Hal) {
        if !self.is_busy() {
            return;
        }
        let contact = contacts.find(&self.target);
        match (self.attempt.next(hal.now()), contact) {
            (Next::Wait, _) => {}
            (Next::Send, Some(contact)) => {
                let mut nonce = Nonce::default();
                hal.random(&mut nonce);
                let route = Route { to: self.target, from: us.id(), nonce, hops: HOPS };
                let mac = request_mac(&contact.key, &nonce);
                self.attempt.sent(hal.now(), nonce);
                self.relay.mark(Kind::LocationRequest, &route.from, &nonce);
                hal.send(Packet::LocationRequest { route, mac }.encode().as_bytes());
            }
            _ => {
                self.attempt.stop();
                self.status =
                    if self.theirs.is_some() { Status::Found } else { Status::NoReply };
            }
        }
    }

    fn receive_answer(
        &mut self,
        us: &Identity,
        contacts: &Contacts,
        route: &Route,
        mut body: Sealed,
        mac: &Mac,
    ) {
        if !self.is_busy() || !self.attempt.answered_by(route, &us.id(), &self.target) {
            return;
        }
        let Some(contact) = contacts.find(&self.target) else { return };
        if !open(&contact.key, &route.nonce, body.bytes_mut(), mac) {
            return;
        }
        self.attempt.stop();
        let b = body.bytes_mut();
        if b[0] & REFUSED != 0 {
            self.status = Status::Denied;
            return;
        }
        if b[0] & HAS_FIX != 0 {
            let number = |at: usize| i32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
            let fix = Fix { lat: number(1), lon: number(5) };
            self.theirs = Some(TimedFix { fix, hour: b[9], minute: b[10] });
        }
        self.status = if self.theirs.is_some() { Status::Found } else { Status::NoSky };
    }

    /// How far away they are, or why that is not known. `None` before there is anything to say.
    pub fn distance(&self, hal: &mut dyn Hal) -> Option<Distance> {
        let Some(theirs) = self.theirs else {
            return match self.status {
                Status::NoReply => Some(Distance::Unknown("no reply")),
                Status::NoSky => Some(Distance::Unknown("no sky")),
                _ => None,
            };
        };
        Some(match hal.gps_fix().or(self.ours.map(|o| o.fix)) {
            Some(ours) => Distance::Found(gps::offset(ours, theirs.fix)),
            None => Distance::Unknown("no own fix"),
        })
    }

    /// How many feet away they are, if this pager's own position is new.
    pub fn feet_now(&self, hal: &mut dyn Hal) -> Option<i32> {
        let fresh = self.ours_at.is_some_and(|at| elapsed(hal.now(), at) < FRESH_MS);
        match self.distance(hal) {
            Some(Distance::Found(to)) if fresh && self.status == Status::Found => {
                Some(to.distance())
            }
            _ => None,
        }
    }

    // --- Being asked ---

    fn answer(&mut self, us: &Identity, key: &Key, hal: &mut dyn Hal, ask: &Ask, refuse: bool) {
        let mut plain = [0; LOCATION_BODY];
        if refuse {
            plain[0] = REFUSED;
        } else {
            self.note_fix(hal);
            if let Some(ours) = self.ours {
                plain[0] = HAS_FIX;
                plain[1..5].copy_from_slice(&ours.fix.lat.to_le_bytes());
                plain[5..9].copy_from_slice(&ours.fix.lon.to_le_bytes());
                plain[9] = ours.hour;
                plain[10] = ours.minute;
            }
        }
        let mac = seal(key, &ask.nonce, &mut plain);
        let route = Route { to: ask.id, from: us.id(), nonce: ask.nonce, hops: HOPS };
        self.relay.mark(Kind::Location, &route.from, &route.nonce);
        let packet = Packet::Location { route, body: Sealed::new(&plain), mac };
        hal.send(packet.encode().as_bytes());
        self.replied = true;
    }

    fn receive_request(
        &mut self,
        us: &Identity,
        contacts: &Contacts,
        hal: &mut dyn Hal,
        route: &Route,
        mac: &Mac,
    ) {
        let Some(contact) = contacts.find(&route.from) else { return };
        if !request_ok(&contact.key, &route.nonce, mac) {
            return;
        }
        let ask = Ask { id: route.from, nonce: route.nonce };
        if self.open {
            self.queue_reply(hal, ask);
        } else if self.grants(hal.now()).any(|g| g.id == ask.id) {
            self.answer(us, &contact.key, hal, &ask, false);
        } else {
            self.queue_ask(hal, ask);
        }
    }

    fn queue_reply(&mut self, hal: &mut dyn Hal, ask: Ask) {
        let now = hal.now();
        match &mut self.reply {
            // One at a time. They will ask again.
            Some(due) if due.ask.id != ask.id => return,
            Some(due) => {
                due.ask.nonce = ask.nonce;
                self.hunt(hal);
                return;
            }
            None => self.reply = Some(Due { ask, at: now.wrapping_add(OPEN_REPLY_MS) }),
        }
        self.hunt(hal);
        if !self.warned_lately(&ask.id, now) {
            self.warning = Some(Due { ask, at: now.wrapping_add(ALERT_MS) });
        }
    }

    fn queue_ask(&mut self, hal: &mut dyn Hal, ask: Ask) {
        let first = self.asks_n == 0;
        if let Some(known) = self.asks[..self.asks_n].iter_mut().find(|a| a.id == ask.id) {
            known.nonce = ask.nonce;
        } else if self.asks_n < ASKS_MAX {
            self.asks[self.asks_n] = ask;
            self.asks_n += 1;
        }
        self.hunt(hal);
        if first {
            self.next_ask(hal.now());
        }
    }

    fn next_ask(&mut self, now: u32) {
        self.ask_ready = false;
        self.ask_at = now.wrapping_add(ALERT_MS);
    }

    fn warned_lately(&self, id: &NodeId, now: u32) -> bool {
        self.warned.is_some_and(|(who, until)| who == *id && !reached(now, until))
    }

    /// The person waiting for an answer, once it is time to show them.
    pub fn asking(&self) -> Option<NodeId> {
        (self.asks_n > 0 && self.ask_ready).then(|| self.asks[0].id)
    }

    /// Answers the person being shown.
    pub fn decide(&mut self, us: &Identity, contacts: &Contacts, hal: &mut dyn Hal, allow: bool) {
        if self.asks_n == 0 {
            return;
        }
        let now = hal.now();
        let ask = self.asks[0];
        self.asks[..self.asks_n].rotate_left(1);
        self.asks_n -= 1;
        if let Some(contact) = contacts.find(&ask.id) {
            self.answer(us, &contact.key, hal, &ask, !allow);
            if allow {
                self.grant(ask.id, now);
            }
        }
        if self.asks_n > 0 {
            self.next_ask(now);
        } else if self.reply.is_none() {
            self.hunt_over(hal);
        }
    }

    /// The person who is locating this pager. Reported once.
    pub fn take_warning(&mut self) -> Option<NodeId> {
        core::mem::take(&mut self.show_warning).then_some(self.warned?.0)
    }

    fn grant(&mut self, id: NodeId, now: u32) {
        let grant = Some(Grant { id, until: now.wrapping_add(ALLOW_MS) });
        let slot = self
            .grants
            .iter()
            .position(|g| g.is_some_and(|g| g.id == id))
            .or_else(|| self.grants.iter().position(|g| g.is_none()))
            .or_else(|| {
                let left = |g: &Option<Grant>| g.map_or(0, |g| elapsed(g.until, now));
                (0..GRANTS_MAX).min_by_key(|&i| left(&self.grants[i]))
            });
        self.grants[slot.unwrap_or(0)] = grant;
    }

    /// Who may locate this pager without asking.
    pub fn grants(&self, now: u32) -> impl Iterator<Item = Grant> + '_ {
        self.grants.iter().flatten().filter(move |g| !reached(now, g.until)).copied()
    }

    pub fn revoke(&mut self, id: &NodeId) {
        self.grants.iter_mut().filter(|g| g.is_some_and(|g| g.id == *id)).for_each(|g| *g = None);
    }

    // --- Radio ---

    pub fn receive(
        &mut self,
        us: &Identity,
        contacts: &Contacts,
        hal: &mut dyn Hal,
        heard: &Received,
    ) {
        match Packet::decode(heard.frame.as_bytes()) {
            Some(Packet::LocationRequest { route, mac }) => {
                if route.to == us.id() {
                    self.receive_request(us, contacts, hal, &route, &mac);
                } else if route.from != us.id() {
                    self.relay.on_request(hal, KINDS, &route, &heard.frame);
                }
            }
            Some(Packet::Location { route, body, mac }) => {
                if route.to == us.id() {
                    self.receive_answer(us, contacts, &route, body, &mac);
                } else if route.from != us.id() {
                    self.relay.on_reply(hal, KINDS, &route, &heard.frame);
                }
            }
            _ => {}
        }
    }

    pub fn tick(&mut self, us: &Identity, contacts: &Contacts, hal: &mut dyn Hal) {
        let now = hal.now();
        // Cleared when it ends, or it would look live again half way round the clock.
        for g in &mut self.grants {
            if g.is_some_and(|g| reached(now, g.until)) {
                *g = None;
            }
        }
        self.tick_request(us, contacts, hal);
        self.relay.tick(hal);

        if self.hunting {
            self.note_fix(hal);
        }
        if self.asks_n > 0 && reached(now, self.ask_at) {
            self.ask_ready = true;
        }
        if let Some(due) = self.warning.filter(|d| reached(now, d.at)) {
            self.warning = None;
            if !self.warned_lately(&due.ask.id, now) {
                self.warned = Some((due.ask.id, now.wrapping_add(WARN_EVERY_MS)));
                self.show_warning = true;
            }
        }
        if let Some(due) = self.reply.filter(|d| reached(now, d.at)) {
            self.reply = None;
            if let Some(contact) = contacts.find(&due.ask.id) {
                self.answer(us, &contact.key, hal, &due.ask, false);
            }
            if self.asks_n == 0 {
                self.hunt_over(hal);
            }
        }
    }

    // --- GPS ---

    fn note_fix(&mut self, hal: &mut dyn Hal) -> bool {
        let Some(fix) = hal.gps_fix() else { return false };
        let (hour, minute) = hal.clock().time.unwrap_or((255, 255));
        self.ours = Some(TimedFix { fix, hour, minute });
        self.ours_at = Some(hal.now());
        true
    }

    /// A position means the pager was outside since the last look. No look is credited with more
    /// than the time between two scheduled ones.
    fn note_look(&mut self, hal: &mut dyn Hal) {
        let now = hal.now();
        let since = self.looked_at.replace(now).map_or(0, |at| elapsed(now, at));
        if hal.gps_fix().is_some() {
            self.outside_ms += since.min(SAMPLE_EVERY_MS);
        }
    }

    /// Whole minutes outside since this was last asked.
    pub fn take_outside_minutes(&mut self) -> u32 {
        let minutes = self.outside_ms / 60_000;
        self.outside_ms %= 60_000;
        minutes
    }

    fn hunt(&mut self, hal: &mut dyn Hal) {
        if !self.hunting {
            self.hunting = true;
            hal.gps_power(true);
        }
    }

    fn hunt_over(&mut self, hal: &mut dyn Hal) {
        self.hunting = false;
        self.rest(hal);
    }

    /// Turns GPS off until the next look. Before the first position ever it stays on, because
    /// turning it off would start the search over.
    fn rest(&mut self, hal: &mut dyn Hal) {
        self.note_look(hal);
        self.listening = None;
        self.listen_at = hal.now();
        if self.ours.is_some() {
            hal.gps_power(false);
            self.listen_at = self.listen_at.wrapping_add(SAMPLE_EVERY_MS);
        }
    }

    pub fn is_listening(&self) -> bool {
        self.listening.is_some()
    }

    fn listen(&mut self, hal: &mut dyn Hal) {
        self.listening = Some(hal.now());
        hal.gps_power(true);
    }

    /// Looks for a position now and does not wait for the next scheduled time.
    pub fn listen_soon(&mut self, now: u32) {
        if !self.is_listening() {
            self.listen_at = now;
        }
    }

    /// Takes a position now, for when the pager has just been held still.
    pub fn capture(&mut self, hal: &mut dyn Hal) {
        if self.is_listening() || self.hunting {
            return;
        }
        self.listen(hal);
        if self.note_fix(hal) {
            self.note_look(hal);
            self.listening = None;
            hal.gps_power(false);
        }
    }

    pub fn tick_gps(&mut self, hal: &mut dyn Hal) {
        let now = hal.now();
        if self.hunting {
            self.note_fix(hal);
            return;
        }
        if let Some(since) = self.listening {
            if !self.note_fix(hal) && elapsed(now, since) < LISTEN_MS {
                return;
            }
            self.rest(hal);
        }
        if reached(now, self.listen_at) {
            self.listen(hal);
        }
    }
}
