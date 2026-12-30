//! A serial port over USB, for one purpose: when the computer sets it to 1200 baud, the pager
//! restarts as the `RP2350` drive, ready for new firmware. Nothing else is sent or received.
//!
//! It is polled from the tick, so it answers even if the main program is stuck.

use crate::wake;
use chip::Block;

// SAFETY: each is where the datasheet puts that part. The only addresses given to the hardware are
// of places in its own memory.
const PLL: Block = unsafe { Block::new(0x4005_8000) };
const MEMORY: Block = unsafe { Block::new(0x5010_0000) };
const USB: Block = unsafe { Block::new(0x5011_0000) };
/// The same registers, where writing a 1 clears the bit.
const USB_CLEAR: Block = unsafe { Block::new(0x5011_3000) };

const ADDRESS: u32 = 0x00;
const CONTROL: u32 = 0x40;
const LINK: u32 = 0x4C;
const STATUS: u32 = 0x50;
const FINISHED: u32 = 0x58;
const REFUSE: u32 = 0x68;
const WIRING: u32 = 0x74;
const POWER: u32 = 0x78;

const BUS_RESET: u32 = 1 << 19;
const ASKED: u32 = 1 << 17;
const PULL_UP: u32 = 1 << 16;

/// In the hardware's memory: what to do with the packet going out, the one coming in, and the
/// packet itself.
const OUTGOING: u32 = 0x80;
const INCOMING: u32 = 0x84;
const PACKET: u32 = 0x100;
const PACKET_BYTES: usize = 64;

const FULL: u32 = 1 << 15;
/// Packets alternate between two kinds, so that a lost one is noticed.
const ODD: u32 = 1 << 13;
const STALL: u32 = 1 << 11;
const READY: u32 = 1 << 10;

/// The speed that asks for a restart, as Arduino boards do.
const RESTART_BAUD: u32 = 1200;

/// These numbers are set aside for testing by pid.codes. A pager that is sold needs its own.
const DEVICE: [u8; 18] = [18, 1, 0, 2, 2, 0, 0, 64, 0x09, 0x12, 0x01, 0x00, 0, 1, 1, 2, 3, 1];

#[rustfmt::skip]
const LAYOUT: [u8; 67] = [
    // Two parts, from the USB plug, 500 mA at most. The charger takes that much.
    9, 2, 67, 0, 2, 1, 0, 0x80, 250,
    // The first controls a serial port, and says that its speed can be set.
    9, 4, 0, 0, 1, 2, 2, 0, 0,
    5, 0x24, 0, 0x10, 0x01,
    5, 0x24, 1, 0, 1,
    4, 0x24, 2, 2,
    5, 0x24, 6, 0, 1,
    7, 5, 0x81, 3, 8, 0, 16,
    // The second is the data, which is never used.
    9, 4, 1, 0, 2, 10, 0, 0, 0,
    7, 5, 0x02, 2, 64, 0, 0,
    7, 5, 0x82, 2, 64, 0, 0,
];

const ENGLISH: [u8; 4] = [4, 3, 0x09, 0x04];
const MAKER: [u8; 14] = text(b"Peeple");
const NAME: [u8; 14] = text(b"Beeper");
/// A Mac names the port after this: `/dev/cu.usbmodemBEEPER1`.
const SERIAL: [u8; 14] = text(b"BEEPER");

const fn text<const N: usize>(letters: &[u8]) -> [u8; N] {
    assert!(N == 2 + 2 * letters.len());
    let mut out = [0; N];
    out[0] = N as u8;
    out[1] = 3;
    let mut i = 0;
    while i < letters.len() {
        out[2 + 2 * i] = letters[i];
        i += 1;
    }
    out
}

/// What the computer asks.
#[derive(Clone, Copy)]
struct Question {
    kind: u8,
    what: u8,
    value: u16,
    len: u16,
}

impl Question {
    fn from_words(a: u32, b: u32) -> Question {
        Question { kind: a as u8, what: (a >> 8) as u8, value: (a >> 16) as u16, len: (b >> 16) as u16 }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Answer {
    Send(&'static [u8]),
    SendSpeed,
    TakeSpeed,
    /// Agrees, with nothing to send.
    Yes,
    Address(u8),
    Configure,
    No,
}

fn answer(q: Question) -> Answer {
    match (q.kind, q.what) {
        (0x80, 6) => match (q.value >> 8, q.value & 0xFF) {
            (1, _) => Answer::Send(&DEVICE),
            (2, 0) => Answer::Send(&LAYOUT),
            (3, 0) => Answer::Send(&ENGLISH),
            (3, 1) => Answer::Send(&MAKER),
            (3, 2) => Answer::Send(&NAME),
            (3, 3) => Answer::Send(&SERIAL),
            _ => Answer::No,
        },
        // Nothing to report.
        (0x80..=0x82, 0) => Answer::Send(&[0, 0]),
        (0x80, 8) => Answer::Send(&[1]),
        (0x81, 10) => Answer::Send(&[0]),
        (0x00, 5) => Answer::Address(q.value as u8 & 0x7F),
        (0x00, 9) => Answer::Configure,
        (0x01, 11) | (0x00..=0x02, 1 | 3) => Answer::Yes,
        (0xA1, 0x21) => Answer::SendSpeed,
        (0x21, 0x20) if q.len == 7 => Answer::TakeSpeed,
        // Whether a program has the port open, and a break. Neither matters.
        (0x21, 0x22 | 0x23) => Answer::Yes,
        _ => Answer::No,
    }
}

/// The answer being sent, one packet at a time.
struct Sending {
    bytes: [u8; LAYOUT.len()],
    len: usize,
    at: usize,
    /// A packet that is not full ends the answer, so an answer that is shorter than what was asked
    /// for, and ends on a full one, needs an empty one after it.
    asked: usize,
    odd: bool,
    more: bool,
}

impl Sending {
    const fn nothing() -> Sending {
        Sending { bytes: [0; LAYOUT.len()], len: 0, at: 0, asked: 0, odd: true, more: false }
    }

    fn start(&mut self, bytes: &[u8], asked: u16) {
        self.asked = asked as usize;
        self.len = bytes.len().min(self.asked);
        self.bytes[..self.len].copy_from_slice(&bytes[..self.len]);
        (self.at, self.odd, self.more) = (0, true, true);
    }

    /// The next packet, and whether it is odd.
    fn next(&mut self) -> Option<(&[u8], bool)> {
        if !self.more {
            return None;
        }
        let from = self.at;
        self.at = self.len.min(from + PACKET_BYTES);
        self.more = self.at - from == PACKET_BYTES && self.at < self.asked;
        let odd = self.odd;
        self.odd = !odd;
        Some((&self.bytes[from..self.at], odd))
    }
}

/// What to do once the packet that is on its way has gone.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Then {
    Nothing,
    /// Take the computer's empty packet, which ends an answer.
    Finish,
    Address(u8),
    Restart,
}

pub struct Usb {
    on: bool,
    sending: Sending,
    then: Then,
    /// The next packet in is the speed.
    taking: bool,
    /// As the computer set it: the baud rate, and three more bytes.
    speed: [u8; 7],
}

impl Usb {
    pub const fn new() -> Usb {
        Usb {
            on: false,
            sending: Sending::nothing(),
            then: Then::Nothing,
            taking: false,
            speed: [0x80, 0x25, 0, 0, 0, 0, 8],
        }
    }

    /// Shows up on the computer. Without its clock it stays off, and the pager runs without it.
    pub fn start(&mut self) {
        const PART: u32 = 1 << 28;
        if self.on || !crate::start_clock(PLL, 1 << 15, 100, (5, 5)) {
            return;
        }
        const CLOCKS: Block = crate::regs::CLOCKS;
        CLOCKS.at(0x60).write(0);
        chip::spin(100);
        CLOCKS.at(0x64).write(1 << 16);
        CLOCKS.at(0x60).write(1 << 11);
        crate::regs::RESETS.at(0).set_bits(PART);
        wake(PART);
        for at in (0..0x180).step_by(4) {
            MEMORY.at(at).write(0);
        }
        USB.at(WIRING).write(1 << 3 | 1 << 0);
        // Always plugged in, as far as it knows.
        USB.at(POWER).write(1 << 3 | 1 << 2);
        USB.at(CONTROL).write(1);
        // Every packet of the first pair is reported.
        USB.at(LINK).write(1 << 29);
        self.forget();
        USB.at(LINK).set_bits(PULL_UP);
        self.on = true;
    }

    /// Off, to save the battery.
    pub fn stop(&mut self) {
        if self.on {
            self.on = false;
            crate::regs::RESETS.at(0).set_bits(1 << 28);
            crate::regs::CLOCKS.at(0x60).write(0);
            crate::regs::RESETS.at(0).set_bits(1 << 15);
        }
    }

    fn forget(&mut self) {
        MEMORY.at(OUTGOING).write(0);
        MEMORY.at(INCOMING).write(0);
        self.sending = Sending::nothing();
        self.then = Then::Nothing;
        self.taking = false;
    }

    /// Call it about every millisecond. Returns whether the computer wants the pager to restart.
    pub fn poll(&mut self) -> bool {
        if !self.on {
            return false;
        }
        let mut restart = false;
        if USB.at(STATUS).has(BUS_RESET) {
            USB_CLEAR.at(STATUS).write(BUS_RESET);
            USB_CLEAR.at(FINISHED).write(0xFFFF_FFFF);
            USB.at(ADDRESS).write(0);
            self.forget();
        }
        // What finished comes before a new question, since the question came after it.
        let finished = USB.at(FINISHED).read();
        if finished != 0 {
            USB_CLEAR.at(FINISHED).write(finished);
        }
        if finished & 1 != 0 && !self.send_next() {
            match core::mem::replace(&mut self.then, Then::Nothing) {
                Then::Nothing => {}
                Then::Finish => self.listen(),
                Then::Address(address) => USB.at(ADDRESS).write(address as u32),
                Then::Restart => restart = true,
            }
        }
        if finished & 2 != 0 && core::mem::replace(&mut self.taking, false) {
            let (a, b) = (MEMORY.at(PACKET).read(), MEMORY.at(PACKET + 4).read());
            self.speed[..4].copy_from_slice(&a.to_le_bytes());
            self.speed[4..].copy_from_slice(&b.to_le_bytes()[..3]);
            self.agree(if a == RESTART_BAUD { Then::Restart } else { Then::Nothing });
        }
        if USB.at(STATUS).has(ASKED) {
            USB_CLEAR.at(STATUS).write(ASKED);
            let q = Question::from_words(MEMORY.at(0).read(), MEMORY.at(4).read());
            self.forget();
            self.reply(q);
        }
        restart
    }

    fn reply(&mut self, q: Question) {
        match answer(q) {
            Answer::Send(bytes) => self.send(bytes, q.len),
            Answer::SendSpeed => {
                let speed = self.speed;
                self.send(&speed, q.len);
            }
            Answer::TakeSpeed => {
                self.taking = true;
                self.listen();
            }
            Answer::Yes => self.agree(Then::Nothing),
            Answer::Address(address) => self.agree(Then::Address(address)),
            Answer::Configure => {
                // The three that are never used: on, each with a place of its own, and never ready.
                const ON: u32 = 1 << 31 | 1 << 29;
                const BULK: u32 = 2 << 26;
                MEMORY.at(0x08).write(ON | 3 << 26 | 0x180);
                MEMORY.at(0x10).write(ON | BULK | 0x1C0);
                MEMORY.at(0x14).write(ON | BULK | 0x200);
                self.agree(Then::Nothing);
            }
            Answer::No => {
                USB.at(REFUSE).write(0b11);
                MEMORY.at(OUTGOING).write(STALL);
                MEMORY.at(INCOMING).write(STALL);
            }
        }
    }

    fn send(&mut self, bytes: &[u8], asked: u16) {
        self.sending.start(bytes, asked);
        self.then = Then::Finish;
        self.send_next();
    }

    /// An empty packet.
    fn agree(&mut self, then: Then) {
        self.sending.start(&[], 0);
        self.then = then;
        self.send_next();
    }

    fn send_next(&mut self) -> bool {
        let Some((packet, odd)) = self.sending.next() else { return false };
        for (at, piece) in (PACKET..).step_by(4).zip(packet.chunks(4)) {
            let mut word = [0; 4];
            word[..piece.len()].copy_from_slice(piece);
            MEMORY.at(at).write(u32::from_le_bytes(word));
        }
        hand_over(OUTGOING, FULL | if odd { ODD } else { 0 } | packet.len() as u32);
        true
    }

    fn listen(&mut self) {
        hand_over(INCOMING, ODD | PACKET_BYTES as u32);
    }
}

/// The hardware runs on a slower clock, so everything has to be there a little before it is told.
fn hand_over(at: u32, what: u32) {
    MEMORY.at(at).write(what);
    chip::barrier();
    chip::spin(20);
    MEMORY.at(at).write(what | READY);
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec;

    fn ask(kind: u8, what: u8, value: u16, len: u16) -> Answer {
        answer(Question { kind, what, value, len })
    }

    #[test]
    fn the_layout_adds_up() {
        let (mut at, mut parts, mut ends) = (0, 0, vec![]);
        while at < LAYOUT.len() {
            match LAYOUT[at + 1] {
                4 => parts += 1,
                5 => ends.push(LAYOUT[at + 2]),
                _ => {}
            }
            at += LAYOUT[at] as usize;
        }
        assert_eq!((at, parts), (LAYOUT[2] as usize, LAYOUT[4]));
        assert_eq!(ends, [0x81, 0x02, 0x82]);
        assert_eq!(DEVICE.len(), DEVICE[0] as usize);
        assert_eq!(SERIAL[..6], [14, 3, b'B', 0, b'E', 0]);
    }

    #[test]
    fn a_mac_gets_its_answers() {
        assert_eq!(ask(0x80, 6, 0x0100, 8), Answer::Send(&DEVICE));
        assert_eq!(ask(0x80, 6, 0x0200, 9), Answer::Send(&LAYOUT));
        assert_eq!(ask(0x80, 6, 0x0303, 255), Answer::Send(&SERIAL));
        // Only a fast device has one of these.
        assert_eq!(ask(0x80, 6, 0x0600, 10), Answer::No);
        assert_eq!(ask(0x00, 5, 9, 0), Answer::Address(9));
        assert_eq!(ask(0x00, 9, 1, 0), Answer::Configure);
        assert_eq!(ask(0x21, 0x20, 0, 7), Answer::TakeSpeed);
        assert_eq!(ask(0x21, 0x22, 3, 0), Answer::Yes);
        // A question as it comes off the wire.
        let q = Question::from_words(0x0100_0680, 0x0040_0000);
        assert_eq!((q.kind, q.what, q.value, q.len), (0x80, 6, 0x0100, 64));
    }

    #[test]
    fn answers_go_out_in_packets() {
        let packets = |bytes: &[u8], asked| {
            let mut s = Sending::nothing();
            s.start(bytes, asked);
            let mut out = vec![];
            while let Some((packet, odd)) = s.next() {
                out.push((packet.len(), odd));
            }
            out
        };
        assert_eq!(packets(&LAYOUT, 67), [(64, true), (3, false)]);
        assert_eq!(packets(&LAYOUT, 255), [(64, true), (3, false)]);
        assert_eq!(packets(&LAYOUT, 9), [(9, true)]);
        assert_eq!(packets(&LAYOUT, 64), [(64, true)]);
        assert_eq!(packets(&LAYOUT[..64], 255), [(64, true), (0, false)]);
        assert_eq!(packets(&[], 0), [(0, true)]);
    }
}
