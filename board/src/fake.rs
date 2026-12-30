//! A board with parts that answer on their pins, as the real ones do, to test the drivers.

use beeper::sound::Wave;
use crate::*;
use std::collections::{HashMap, VecDeque};

/// The bytes of one turn at being selected.
type Turn = Vec<u8>;

#[derive(Default)]
pub struct FakeRadio {
    registers: HashMap<u8, Vec<u8>>,
    pub commands: Vec<Turn>,
    pub sent: Vec<Vec<u8>>,
    pub flags: u16,
    pub buffer: Vec<u8>,
    pub incoming: Option<(Vec<u8>, u8)>,
    pub stuck: bool,
}

impl FakeRadio {
    /// The byte that goes out while byte `n` of `turn` comes in.
    fn answer(&self, turn: &[u8], n: usize) -> u8 {
        let (frame, strength) = self.incoming.clone().unwrap_or_default();
        let answer: Vec<u8> = match turn.first() {
            Some(0x12) => [&[0, 0][..], &self.flags.to_be_bytes()].concat(),
            Some(0x13) => vec![0, 0, frame.len() as u8, 0x80],
            Some(0x14) => vec![0, 0, strength, 0, 0],
            Some(0x1D) if turn[1..].starts_with(&[0x07, 0x40]) => vec![0, 0, 0, 0, 0x14, 0x24],
            Some(0x1E) if turn.get(1) == Some(&0x80) => [&[0, 0, 0][..], &frame].concat(),
            _ => vec![],
        };
        answer.get(n).copied().unwrap_or(0xAA)
    }

    fn finish(&mut self, turn: Turn) {
        match turn[..] {
            [0x02, _, _] => self.flags = 0,
            [0x0E, 0x00, ref bytes @ ..] => self.buffer = bytes.to_vec(),
            [0x83, 0, 0, 0] => {
                let len = self.registers[&0x8C][4] as usize;
                self.sent.push(self.buffer[..len].to_vec());
                self.flags |= 1;
            }
            _ => {}
        }
        // Questions are not worth noting.
        if turn.first().is_some_and(|c| !(0x10..0x20).contains(c)) {
            self.registers.insert(turn[0], turn.clone());
            self.commands.push(turn);
        }
    }
}

/// A chip on the two sensor lines.
struct FakeSensor {
    address: u8,
    memory: HashMap<u8, u8>,
}

#[derive(Default)]
struct Wires {
    data_low: bool,
    clock_low: bool,
    /// The chip is holding the data line down.
    answer_low: bool,
    bits: Vec<bool>,
    bytes: Vec<u8>,
    reading: Option<usize>,
    active: bool,
}

pub struct FakePort {
    pub time_us: std::cell::Cell<u32>,
    pins: HashMap<Out, bool>,
    shift_in: Vec<bool>,
    turn: Turn,
    bits_out: u8,
    pub glass: [u8; 1024],
    glass_at: (usize, usize),
    pub glass_commands: Vec<u8>,
    pub radio: FakeRadio,
    sensors: Vec<FakeSensor>,
    wires: Wires,
    pub gps: VecDeque<u8>,
    pub gps_on: bool,
    pub inputs: InputQueue,
    pub buzzes: Vec<(u32, Option<Wave>)>,
    pub cell: i32,
    pub store: Vec<u8>,
}

impl FakePort {
    /// What the tilt and compass sensors read from now on.
    pub fn sense(&mut self, tilt: [i32; 3], compass: [i32; 3]) {
        for (sensor, at, reading) in [(0, 0xA8, tilt), (1, 1, compass)] {
            let bytes = reading.map(|n| (n as i16).to_le_bytes());
            for (i, &byte) in bytes.as_flattened().iter().enumerate() {
                self.sensors[sensor].memory.insert(at + i as u8, byte);
            }
        }
    }

    pub fn new() -> Self {
        let sensor = |address, memory: &[(u8, u8)]| FakeSensor {
            address,
            memory: memory.iter().copied().collect(),
        };
        FakePort {
            time_us: 0.into(),
            pins: HashMap::new(),
            shift_in: vec![],
            turn: vec![],
            bits_out: 0,
            glass: [0x55; 1024],
            glass_at: (0, 0),
            glass_commands: vec![],
            radio: FakeRadio::default(),
            sensors: vec![
                // Flat and still: 16384 on Z.
                sensor(0x19, &[(0x0F, 0x11), (0xA8, 0), (0xAD, 0x40), (0xAC, 0)]),
                // 300 on both X and Y.
                sensor(0x2C, &[(0, 0x80), (1, 0x2C), (2, 1), (3, 0x2C), (4, 1)]),
            ],
            wires: Wires::default(),
            gps: VecDeque::new(),
            gps_on: true,
            inputs: InputQueue::new(),
            buzzes: vec![],
            cell: 3870,
            store: vec![0; 128 * 1024],
        }
    }

    fn is_high(&self, pin: Out) -> bool {
        self.pins.get(&pin).copied().unwrap_or(false)
    }

    fn spi_bit(&mut self) {
        self.shift_in.push(self.is_high(Out::SpiOut));
        if self.shift_in.len() == 8 {
            let byte = self.shift_in.drain(..).fold(0, |b, bit| b << 1 | bit as u8);
            let (radio, glass) = (!self.is_high(Out::RadioSelect), !self.is_high(Out::LcdSelect));
            assert!(radio != glass, "one part has to be selected, and only one");
            if radio {
                self.turn.push(byte);
            } else if self.is_high(Out::LcdData) {
                let (band, column) = &mut self.glass_at;
                self.glass[*band * 128 + *column] = byte;
                *column += 1;
            } else {
                match byte {
                    0xB0..=0xB7 => self.glass_at.0 = (byte & 7) as usize,
                    0x10 | 0x00 => self.glass_at.1 = 0,
                    _ => self.glass_commands.push(byte),
                }
            }
        }
    }

    fn move_wires(&mut self, data_low: bool, clock_low: bool) {
        let w = &mut self.wires;
        let (was_data, was_clock) = (w.data_low, w.clock_low);
        (w.data_low, w.clock_low) = (data_low, clock_low);
        if !clock_low && !was_clock && data_low != was_data {
            // Data moving while the clock is high starts and ends.
            *w = Wires { data_low, clock_low, active: data_low, ..Wires::default() };
            // The place set before a second start is kept.
            return;
        }
        if !w.active || clock_low == was_clock {
            return;
        }
        if !clock_low {
            w.bits.push(!data_low);
            return;
        }
        // The clock fell. The chip changes its answer now.
        match w.bits.len() {
            8 if w.reading.is_none() => {
                let byte = w.bits.iter().fold(0, |b, &bit| b << 1 | bit as u8);
                w.bytes.push(byte);
                let known = self.sensors.iter().any(|s| s.address == w.bytes[0] >> 1);
                w.answer_low = known;
                w.active = known;
                if !known {
                    // Nobody is here, so nobody pulls the line.
                    return;
                }
                if let [_, at, value] = w.bytes[..] {
                    let address = w.bytes[0] >> 1;
                    let s = self.sensors.iter_mut().find(|s| s.address == address).unwrap();
                    s.memory.insert(at, value);
                }
                if let [_, at] = w.bytes[..] {
                    PLACE.set(at);
                }
            }
            8 => w.answer_low = false,
            9 => {
                let more = !w.bits[8];
                w.bits.clear();
                w.answer_low = false;
                match w.reading {
                    None if w.bytes[0] & 1 == 1 => w.reading = Some(0),
                    Some(n) if more => w.reading = Some(n + 1),
                    Some(_) => w.active = false,
                    None => {}
                }
            }
            _ => {}
        }
        if let (Some(n), true) = (w.reading, w.bits.len() < 8 && w.active) {
            let s = self.sensors.iter().find(|s| s.address == w.bytes[0] >> 1).unwrap();
            let byte = s.memory.get(&(PLACE.get() + n as u8)).copied().unwrap_or(0);
            w.answer_low = byte >> (7 - w.bits.len()) & 1 == 0;
        }
    }
}

thread_local! {
    /// Where the next read starts. It outlasts the second start in a read.
    static PLACE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

impl Port for FakePort {
    const NAME: &'static str = "FAKE";
    const SENSORS: Sensors = Sensors {
        tilt: Chip { address: 0x19, id: (0x0F, 0x11), setup: &[(0x20, 0x57)], readings: 0xA8 },
        // These four are the RP2350 board's.
        tilt_signs: [-1, -1, 1],
        compass: Chip { address: 0x2C, id: (0, 0x80), setup: &[(0x0A, 0xCD)], readings: 1 },
        heading_axes: [1, 0],
        offset: (186, 614),
        turned: 0,
    };
    const SPI_HALF_TICKS: u32 = 0;
    const MINUTES_TO_FULL: u32 = 360;
    const DATA_AT: u32 = 256;
    const TICKS_PER_US: u32 = 1;

    fn set(&mut self, pin: Out, high: bool) {
        let was = self.pins.insert(pin, high).unwrap_or(false);
        match (pin, was, high) {
            (Out::SpiClock, false, true) => self.spi_bit(),
            (Out::SpiClock, true, false) if !self.is_high(Out::RadioSelect) => {
                self.bits_out = (self.bits_out + 1) % 8;
            }
            (Out::RadioSelect, true, false) => self.bits_out = 0,
            (Out::RadioSelect, false, true) if !self.turn.is_empty() => {
                let turn = std::mem::take(&mut self.turn);
                self.radio.finish(turn);
            }
            _ => {}
        }
    }

    fn get(&self, pin: In) -> bool {
        match pin {
            // The radio's bit is asked for after the clock rises, when the eighth has already
            // finished the byte.
            In::SpiIn if self.is_high(Out::RadioSelect) => true,
            In::SpiIn => {
                let whole = self.shift_in.is_empty();
                let n = self.turn.len() - whole as usize;
                self.radio.answer(&self.turn, n) >> (7 - self.bits_out) & 1 == 1
            }
            In::RadioBusy => self.radio.stuck,
            _ => true,
        }
    }

    fn pull_low(&mut self, line: Line) {
        let (d, c) = (self.wires.data_low, self.wires.clock_low);
        if line == Line::Data { self.move_wires(true, c) } else { self.move_wires(d, true) }
    }

    fn let_go(&mut self, line: Line) {
        let (d, c) = (self.wires.data_low, self.wires.clock_low);
        if line == Line::Data { self.move_wires(false, c) } else { self.move_wires(d, false) }
    }

    fn line(&self, line: Line) -> bool {
        match line {
            Line::Data => !self.wires.data_low && !self.wires.answer_low,
            Line::Clock => !self.wires.clock_low,
        }
    }

    fn ticks(&self) -> u32 {
        // Looking takes time.
        self.time_us.set(self.time_us.get() + 1);
        self.time_us.get()
    }

    fn now(&self) -> u32 {
        self.ticks() / 1000
    }

    fn gps_byte(&mut self) -> Option<u8> {
        self.gps.pop_front()
    }

    fn gps_power(&mut self, on: bool) {
        self.gps_on = on;
    }

    fn inputs(&self) -> &InputQueue {
        &self.inputs
    }

    fn random(&mut self, out: &mut [u8]) {
        out.fill(7);
    }

    fn buzz(&mut self, wave: Option<Wave>) {
        let now = self.now();
        self.buzzes.push((now, wave));
    }

    fn backlight(&mut self, _on: bool) {}

    fn cell_mv(&mut self) -> Option<i32> {
        Some(self.cell)
    }

    fn on_usb(&mut self) -> bool {
        false
    }

    fn store_read(&self, at: u32, out: &mut [u8]) {
        out.copy_from_slice(&self.store[at as usize..][..out.len()]);
    }

    fn store_erase(&mut self, at: u32) -> bool {
        self.store[at as usize..][..4096].fill(0xFF);
        // Real flash is slow at this.
        self.time_us.set(self.time_us.get() + 45_000);
        true
    }

    fn store_write(&mut self, at: u32, bytes: &[u8]) -> bool {
        for (cell, &byte) in self.store[at as usize..].iter_mut().zip(bytes) {
            assert_eq!(*cell, 0xFF, "written twice without erasing");
            *cell = byte;
        }
        true
    }
}
