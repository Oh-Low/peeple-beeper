//! The whole pager, and one step of it.

use crate::contacts::{Contacts, Identity};
use crate::hal::{Hal, Note, STORAGE_BYTES};
use crate::radio::locate::Locate;
use crate::radio::message::Messages;
use crate::radio::pair::Pairing;
use crate::store;
use crate::ui::Ui;

/// Who this pager is, who it knows, and what it is doing with the radio.
pub struct Link {
    pub us: Identity,
    pub contacts: Contacts,
    pub pairing: Pairing,
    pub messages: Messages,
    pub locate: Locate,
}

impl Link {
    const fn new() -> Self {
        Link {
            us: Identity::new(),
            contacts: Contacts::new(),
            pairing: Pairing::new(),
            messages: Messages::new(),
            locate: Locate::new(),
        }
    }
}

pub struct Beeper {
    pub link: Link,
    pub ui: Ui,
    started: bool,
    /// Of what is in memory now, so it is written only when something changed.
    saved_hash: u32,
    scratch: [u8; STORAGE_BYTES],
}

impl Beeper {
    /// Large, so keep it in a `static` or on the heap.
    pub const fn new() -> Self {
        Beeper {
            link: Link::new(),
            ui: Ui::new(),
            started: false,
            saved_hash: 0,
            scratch: [0; STORAGE_BYTES],
        }
    }

    /// One step. Nothing in it waits for a person or for another pager.
    pub fn tick(&mut self, hal: &mut dyn Hal) {
        if !self.started {
            self.started = true;
            self.load(hal);
        }
        let Beeper { link, ui, .. } = self;
        link.us.ensure(hal);
        link.locate.tick_gps(hal);

        let mut notice = false;
        if link.pairing.is_open() {
            link.pairing.tick(&link.us, &mut link.contacts, hal);
            if !link.pairing.is_open() && link.pairing.error.is_none() {
                ui.finish_pairing();
            }
        } else {
            notice = Self::tick_radio(link, ui, hal);
        }
        ui.tick(link, hal);
        notice |= ui.tick_tracking(link, hal);

        // What was pressed was meant for the screen before the notice.
        if !notice {
            ui.input(link, hal);
        }
        ui.tick_after_input(hal);
        ui.render(link, hal);
        self.save(hal);
    }

    /// Returns whether a page arrived.
    fn tick_radio(link: &mut Link, ui: &mut Ui, hal: &mut dyn Hal) -> bool {
        let Link { us, contacts, messages, locate, .. } = link;
        let mut arrived = false;
        locate.replied = false;
        while let Some(heard) = hal.receive() {
            locate.receive(us, contacts, hal, &heard);
            if let Some(page) = messages.receive(us, contacts, hal, &heard) {
                ui.receive_page(hal, &page);
                arrived = true;
            }
        }
        if !locate.is_busy() && !locate.replied {
            messages.tick(us, contacts, hal);
        }
        messages.relay.tick(hal);
        locate.tick(us, contacts, hal);
        arrived
    }

    fn load(&mut self, hal: &mut dyn Hal) {
        let n = hal.load(&mut self.scratch).min(STORAGE_BYTES);
        let bytes = &self.scratch[..n];
        if store::decode(bytes, &mut self.link, &mut self.ui) {
            self.saved_hash = store::hash(bytes);
            self.ui.light.wake(hal);
        }
    }

    fn save(&mut self, hal: &mut dyn Hal) {
        let Some(n) = store::encode(&self.link, &mut self.ui, &mut self.scratch) else { return };
        let bytes = &self.scratch[..n];
        let hash = store::hash(bytes);
        if hash != self.saved_hash && hal.save(bytes) {
            self.saved_hash = hash;
        }
    }

    /// Forgets everything, as if new.
    pub fn reset(&mut self, hal: &mut dyn Hal) {
        self.link.pairing.close(hal);
        // Constants are copied straight into place. Made here, they would not fit on the stack of
        // the smaller board.
        self.link = const { Link::new() };
        self.ui = const { Ui::new() };
        self.started = true;
        self.saved_hash = 0;
        hal.save(&[]);
        hal.vibe(0);
        hal.tone(Note::B7, 0);
    }
}
