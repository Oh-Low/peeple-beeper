//! The knob and Back, read from a timer interrupt a thousand times a second.

use beeper::hal::Knob;
use beeper::util::elapsed;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};

const DEBOUNCE_MS: u32 = 20;
/// Steps of the two switches in one click of the knob.
const STEPS_PER_CLICK: i8 = 4;

/// Bytes from an interrupt to the main loop. One side pushes and the other pops.
pub struct Ring<const N: usize> {
    bytes: [AtomicU8; N],
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl<const N: usize> Ring<N> {
    pub const fn new() -> Self {
        Ring {
            bytes: [const { AtomicU8::new(0) }; N],
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    /// Drops the byte if there is no room.
    pub fn push(&self, byte: u8) {
        let head = self.head.load(Ordering::Relaxed);
        let next = (head + 1) % N;
        if next != self.tail.load(Ordering::Acquire) {
            self.bytes[head].store(byte, Ordering::Relaxed);
            self.head.store(next, Ordering::Release);
        }
    }

    pub fn pop(&self) -> Option<u8> {
        let tail = self.tail.load(Ordering::Relaxed);
        if tail == self.head.load(Ordering::Acquire) {
            return None;
        }
        let byte = self.bytes[tail].load(Ordering::Relaxed);
        self.tail.store((tail + 1) % N, Ordering::Release);
        Some(byte)
    }
}

impl<const N: usize> Default for Ring<N> {
    fn default() -> Self {
        Self::new()
    }
}

/// What was done, until the main loop takes it.
pub struct InputQueue {
    knob: Ring<8>,
    back: AtomicBool,
}

impl InputQueue {
    pub const fn new() -> Self {
        InputQueue { knob: Ring::new(), back: AtomicBool::new(false) }
    }

    fn push(&self, event: Knob) {
        self.knob.push(event as u8);
    }

    pub fn knob(&self) -> Option<Knob> {
        let events = [Knob::Clockwise, Knob::CounterClockwise, Knob::Press, Knob::Release];
        let event = self.knob.pop()?;
        events.into_iter().find(|&e| e as u8 == event)
    }

    pub fn back(&self) -> bool {
        self.back.swap(false, Ordering::Relaxed)
    }
}

impl Default for InputQueue {
    fn default() -> Self {
        Self::new()
    }
}

/// How the pins read now. True is high, which is open.
#[derive(Clone, Copy)]
pub struct Switches {
    pub a: bool,
    pub b: bool,
    pub press: bool,
    pub back: bool,
}

/// A switch bounces, so a change counts once it has lasted a while.
struct Button {
    raw: bool,
    down: bool,
    since: u32,
}

impl Button {
    /// `Some` when it was just pressed or let go.
    fn sample(&mut self, down: bool, now: u32) -> Option<bool> {
        if down != self.raw {
            self.raw = down;
            self.since = now;
        }
        if self.down == self.raw || elapsed(now, self.since) < DEBOUNCE_MS {
            return None;
        }
        self.down = down;
        Some(down)
    }
}

/// Belongs to the interrupt.
pub struct Inputs {
    knob: Option<u8>,
    steps: i8,
    press: Button,
    back: Button,
}

impl Inputs {
    pub const fn new() -> Self {
        const UP: Button = Button { raw: false, down: false, since: 0 };
        Inputs { knob: None, steps: 0, press: UP, back: UP }
    }

    pub fn sample(&mut self, now: u32, s: Switches, out: &InputQueue) {
        // For each way the two switches can go from one reading to the next.
        const STEP: [i8; 16] = [0, -1, 1, 0, 1, 0, 0, -1, -1, 0, 0, 1, 0, 1, -1, 0];
        let knob = (s.a as u8) << 1 | s.b as u8;
        if self.knob.is_none() {
            // Whatever is already held was not just pressed.
            self.press = Button { raw: !s.press, down: !s.press, since: now };
            self.back = Button { raw: !s.back, down: !s.back, since: now };
        }
        let before = self.knob.replace(knob).unwrap_or(knob);
        self.steps += STEP[(before << 2 | knob) as usize];
        if self.steps.abs() >= STEPS_PER_CLICK {
            out.push(if self.steps > 0 { Knob::Clockwise } else { Knob::CounterClockwise });
            self.steps = 0;
        }
        match self.press.sample(!s.press, now) {
            Some(true) => out.push(Knob::Press),
            Some(false) => out.push(Knob::Release),
            None => {}
        }
        if self.back.sample(!s.back, now) == Some(true) {
            out.back.store(true, Ordering::Relaxed);
        }
    }
}

impl Default for Inputs {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(states: &[(bool, bool)]) -> Option<Knob> {
        let (mut inputs, out) = (Inputs::new(), InputQueue::new());
        for (now, &(a, b)) in states.iter().enumerate() {
            inputs.sample(now as u32, Switches { a, b, press: true, back: true }, &out);
        }
        let event = out.knob();
        assert_eq!(out.knob(), None);
        event
    }

    #[test]
    fn four_steps_are_one_click() {
        let (h, l) = (true, false);
        assert_eq!(feed(&[(h, h), (l, h), (l, l), (h, l), (h, h)]), Some(Knob::Clockwise));
        assert_eq!(feed(&[(h, h), (h, l), (l, l), (l, h), (h, h)]), Some(Knob::CounterClockwise));
        assert_eq!(feed(&[(h, h), (h, l), (h, h), (h, l), (h, h)]), None);
    }

    #[test]
    fn a_bounce_is_one_press() {
        let (mut inputs, out) = (Inputs::new(), InputQueue::new());
        for now in 0..200 {
            let closed = (50..150).contains(&now) && !matches!(now, 52 | 55 | 57);
            let s = Switches { a: true, b: true, press: !closed, back: !closed };
            inputs.sample(now, s, &out);
        }
        assert_eq!([out.knob(), out.knob(), out.knob()], [Some(Knob::Press), Some(Knob::Release), None]);
        assert!(out.back() && !out.back());
    }
}
