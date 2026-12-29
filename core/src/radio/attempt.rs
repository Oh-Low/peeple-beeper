//! When to send something again, and when to give up.

use super::frames::{Nonce, Route};
use crate::contacts::NodeId;
use crate::util::reached;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    Page,
    Locate,
}

impl Plan {
    pub fn tries(self) -> u8 {
        match self {
            Plan::Page => 9,
            Plan::Locate => 4,
        }
    }

    /// How long to wait for an answer to a try, counting from 1.
    fn wait_ms(self, n: u8) -> u32 {
        match self {
            Plan::Page if n <= 3 => 10_000,
            Plan::Page => 60_000,
            Plan::Locate if n < self.tries() => 2_000,
            // The other pager looks for a position before it answers.
            Plan::Locate => 2_000 + super::locate::ALERT_MS,
        }
    }
}

#[derive(PartialEq, Eq)]
pub enum Next {
    Wait,
    Send,
    GiveUp,
}

/// One thing being sent until it is answered.
pub struct Attempt {
    plan: Plan,
    active: bool,
    /// One for each try so far. An answer to any of them counts.
    nonces: [Nonce; 9],
    made: u8,
    next_at: u32,
}

impl Attempt {
    pub const fn idle(plan: Plan) -> Self {
        Attempt { plan, active: false, nonces: [[0; 8]; 9], made: 0, next_at: 0 }
    }

    pub fn start(plan: Plan) -> Self {
        Attempt { active: true, ..Self::idle(plan) }
    }

    pub fn stop(&mut self) {
        self.active = false;
    }

    pub fn tries(&self) -> u8 {
        self.plan.tries()
    }

    /// Tries so far. 0 when nothing is being sent.
    pub fn made(&self) -> u8 {
        if self.active {
            self.made
        } else {
            0
        }
    }

    pub fn next(&self, now: u32) -> Next {
        // The first try goes out at once.
        if !self.active || (self.made > 0 && !reached(now, self.next_at)) {
            Next::Wait
        } else if self.made < self.tries() {
            Next::Send
        } else {
            Next::GiveUp
        }
    }

    pub fn sent(&mut self, now: u32, nonce: Nonce) {
        self.nonces[self.made as usize] = nonce;
        self.made += 1;
        self.next_at = now.wrapping_add(self.plan.wait_ms(self.made));
    }

    pub fn first_wait_over(&self, now: u32) -> bool {
        self.active && (self.made > 1 || self.made == 1 && reached(now, self.next_at))
    }

    /// Whether a frame answers this: from `peer`, to us, with the nonce of any try.
    pub fn answered_by(&self, route: &Route, us: &NodeId, peer: &NodeId) -> bool {
        self.active
            && route.to == *us
            && route.from == *peer
            && self.nonces[..self.made as usize].contains(&route.nonce)
    }
}
