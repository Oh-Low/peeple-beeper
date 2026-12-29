//! Who this pager is, who it knows, and the messages it keeps ready to send.

use crate::hal::Hal;
use crate::radio::crypto::Key;
use crate::util::{Body, Name, Newest};

/// A pager's identity, made at random the first time it runs.
pub type NodeId = [u8; 8];

pub const CONTACTS_MAX: usize = 256;
pub const SAVED_MAX: usize = 16;

/// Used in place of an empty name: the last four hex digits of the id.
pub fn fallback_name(id: &NodeId) -> Name {
    let hex = |n: u8| b"0123456789abcdef"[n as usize];
    Name::new([hex(id[6] >> 4), hex(id[6] & 15), hex(id[7] >> 4), hex(id[7] & 15)])
}

pub struct Identity {
    /// `None` until the first step after a fresh start.
    pub id: Option<NodeId>,
    name: Name,
}

impl Identity {
    pub const fn new() -> Self {
        Identity { id: None, name: Name::EMPTY }
    }

    pub fn ensure(&mut self, hal: &mut dyn Hal) -> NodeId {
        if self.id.is_none() {
            let mut id = NodeId::default();
            hal.random(&mut id);
            self.id = Some(id);
        }
        self.id()
    }

    /// Zero before there is an id.
    pub fn id(&self) -> NodeId {
        self.id.unwrap_or_default()
    }

    /// The name others see.
    pub fn name(&self) -> Name {
        match &self.id {
            Some(id) if self.name.is_empty() => fallback_name(id),
            _ => self.name,
        }
    }

    /// The name as typed, which may be empty.
    pub fn chosen_name(&self) -> Name {
        self.name
    }

    /// Characters that cannot be shown are left out.
    pub fn set_name(&mut self, name: impl AsRef<[u8]>) {
        self.name = Name::EMPTY;
        name.as_ref()
            .iter()
            .filter(|b| (32..=126).contains(*b))
            .for_each(|&b| self.name.push(b));
    }
}

#[derive(Clone, Copy)]
pub struct Contact {
    pub id: NodeId,
    pub name: Name,
    pub key: Key,
    pub paired_at: u32,
    /// Their mascot, once a hello or a message has said.
    pub mascot: Option<u8>,
}

impl Contact {
    const BLANK: Contact =
        Contact { id: [0; 8], name: Name::EMPTY, key: [0; 16], paired_at: 0, mascot: None };
}

impl Contact {
    fn named(mut self) -> Contact {
        if self.name.is_empty() {
            self.name = fallback_name(&self.id);
        }
        self
    }
}

pub struct BookFull;

/// Newest first.
pub struct Contacts {
    rows: Newest<Contact, CONTACTS_MAX>,
}

impl Contacts {
    pub const fn new() -> Self {
        Contacts { rows: Newest::new(Contact::BLANK) }
    }

    pub fn clear(&mut self) {
        self.rows.clear();
    }

    pub fn position(&self, id: &NodeId) -> Option<usize> {
        self.rows.iter().position(|c| c.id == *id)
    }

    pub fn find(&self, id: &NodeId) -> Option<&Contact> {
        self.rows.iter().find(|c| c.id == *id)
    }

    /// Replaces a contact with the same id in place. A new one goes first.
    pub fn save(&mut self, c: Contact) -> Result<(), BookFull> {
        let c = c.named();
        match self.position(&c.id) {
            Some(i) => self.rows[i] = c,
            None if self.rows.is_full() => return Err(BookFull),
            None => self.rows.push(c),
        }
        Ok(())
    }

    /// For loading saved contacts in order.
    pub fn push_oldest(&mut self, c: Contact) {
        self.rows.push_oldest(c.named());
    }

    pub fn set_mascot(&mut self, id: &NodeId, mascot: u8) {
        if let Some(i) = self.position(id) {
            self.rows[i].mascot = Some(mascot);
        }
    }

    pub fn remove(&mut self, id: &NodeId) -> bool {
        let at = self.position(id);
        at.map(|i| self.rows.remove(i)).is_some()
    }
}

impl core::ops::Deref for Contacts {
    type Target = [Contact];
    fn deref(&self) -> &[Contact] {
        &self.rows
    }
}

const BUILT_IN: [&str; 6] =
    ["On my way", "Running late", "Yes", "No", "Where are you?", "Call me"];

/// Messages kept ready to send: saved ones, newest first, then the built-in ones.
pub struct QuickMessages {
    pub saved: Newest<Body, SAVED_MAX>,
}

impl QuickMessages {
    pub const fn new() -> Self {
        QuickMessages { saved: Newest::new(Body::EMPTY) }
    }

    pub fn len(&self) -> usize {
        self.saved.len() + BUILT_IN.len()
    }

    pub fn get(&self, at: usize) -> Option<Body> {
        let built_in = || BUILT_IN.get(at - self.saved.len()).map(Body::new);
        self.saved.get(at).copied().or_else(built_in)
    }

    /// Saving one that is already saved moves it to the top. Returns false for an empty message.
    pub fn add(&mut self, text: Body) -> bool {
        let text = text.trimmed();
        if text.is_empty() {
            return false;
        }
        if BUILT_IN.iter().any(|b| b.as_bytes() == text.as_bytes()) {
            return true;
        }
        match self.saved.iter().position(|s| *s == text) {
            Some(at) => self.saved.promote(at),
            None => self.saved.push(text),
        }
        true
    }
}
