//! The SX1262 radio: 915 MHz LoRa, listening whenever it is not sending.

use crate::machine::Machine;
use crate::port::{In, Out, Port};
use beeper::hal::{Frame, Received};
use beeper::util::elapsed;

const NORMAL_DBM: i8 = 21;
/// For pairing, so only a pager held close can hear.
const WHISPER_DBM: i8 = -9;
const SEND_LIMIT_MS: u32 = 1000;
const LONGEST: usize = beeper::hal::FRAME_MAX;

const STANDBY: &[u8] = &[0x80, 0x00];
const LISTEN: &[u8] = &[0x82, 0xFF, 0xFF, 0xFF];
const TRANSMIT: &[u8] = &[0x83, 0x00, 0x00, 0x00];
const CLEAR_FLAGS: &[u8] = &[0x02, 0xFF, 0xFF];
const GET_FLAGS: u8 = 0x12;

const SENT: u16 = 0x0001;
const HEARD: u16 = 0x0002;
const DAMAGED: u16 = 0x0040;

/// In order. Each is a command and what goes with it.
const SETUP: [&[u8]; 14] = [
    STANDBY,
    // Its crystal is powered from one of its own pins: 1.8 V, and 10 ms to start.
    &[0x97, 0x02, 0x00, 0x02, 0x80],
    // The simple regulator, the antenna switch, and all calibrations.
    &[0x96, 0x00],
    &[0x9D, 0x01],
    &[0x89, 0x7F],
    // LoRa, at 915 MHz, calibrated for that band.
    &[0x8A, 0x01],
    &[0x86, 0x39, 0x30, 0x00, 0x00],
    &[0x98, 0xE1, 0xE9],
    // The amplifier, a low power until something is sent, and where frames go in its memory.
    &[0x95, 0x04, 0x07, 0x00, 0x01],
    &[0x8E, WHISPER_DBM as u8, 0x04],
    &[0x8F, 0x00, 0x00],
    // Spreading 7, 125 kHz, coding 4/5.
    &[0x8B, 0x07, 0x04, 0x01, 0x00],
    &packet_shape(0xFF),
    // Which flags it raises: sent, heard, and damaged.
    &[0x08, 0x00, 0x43, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
];

/// 64 symbols of preamble, the length sent along, and a checksum. Every pager must listen for at
/// least as long a preamble as the others send.
const fn packet_shape(len: u8) -> [u8; 7] {
    [0x8C, 0x00, 0x40, 0x00, len, 0x01, 0x00]
}

/// The radio stayed busy. Nothing can be done but try again later.
#[derive(Debug)]
pub(crate) struct Stuck;

pub(crate) struct Radio {
    ok: bool,
    /// Frames that arrived with a bad checksum, for the wire test.
    pub damaged: u32,
}

impl Radio {
    pub fn start<P: Port>(m: &mut Machine<P>) -> Radio {
        m.port.set(Out::RadioReset, false);
        m.pause_us(200);
        m.port.set(Out::RadioReset, true);
        let mut set_up = || {
            wait_idle(m, 100_000)?;
            SETUP.iter().try_for_each(|bytes| write(m, bytes))
        };
        let ok = set_up().is_ok();
        if ok {
            listen(m);
        }
        Radio { ok, damaged: 0 }
    }

    /// Waits until it has gone out. Returns whether it did.
    pub fn send<P: Port>(&mut self, m: &mut Machine<P>, frame: &[u8], whisper: bool) -> bool {
        if !self.ok || frame.is_empty() {
            return false;
        }
        let frame = &frame[..frame.len().min(LONGEST)];
        wake(m);
        let sent = transmit(m, frame, if whisper { WHISPER_DBM } else { NORMAL_DBM });
        // Back to hearing frames of any length.
        let _ = write(m, CLEAR_FLAGS);
        let _ = write(m, &packet_shape(0xFF));
        listen(m);
        sent.unwrap_or(false)
    }

    pub fn receive<P: Port>(&mut self, m: &mut Machine<P>) -> Option<Received> {
        if !self.ok || m.port.get(In::RadioBusy) {
            return None;
        }
        let flags = flags(m).ok()?;
        if flags & (HEARD | DAMAGED) == 0 {
            return None;
        }
        self.damaged = self.damaged.saturating_add((flags & DAMAGED != 0) as u32);
        let got = if flags & DAMAGED == 0 { read_frame(m) } else { Ok(None) };
        let _ = write(m, CLEAR_FLAGS);
        listen(m);
        got.ok().flatten()
    }
}

fn select<P: Port>(m: &mut Machine<P>) {
    m.port.set(Out::LcdSelect, true);
    m.port.set(Out::RadioSelect, false);
}

fn deselect<P: Port>(m: &mut Machine<P>) {
    m.port.set(Out::RadioSelect, true);
}

fn wait_idle<P: Port>(m: &mut Machine<P>, limit_us: u32) -> Result<(), Stuck> {
    let mut watch = m.watch();
    while m.port.get(In::RadioBusy) {
        m.service();
        if m.has_passed(&mut watch, limit_us) {
            return Err(Stuck);
        }
    }
    Ok(())
}

/// A command and then more bytes, all in one go.
fn write_with<P: Port>(m: &mut Machine<P>, bytes: &[u8], more: &[u8]) -> Result<(), Stuck> {
    wait_idle(m, 20_000)?;
    select(m);
    for &byte in bytes.iter().chain(more) {
        m.spi(byte);
    }
    deselect(m);
    // It says it is busy as late as 600 ns after this. Asking sooner would look idle.
    m.pause_us(2);
    wait_idle(m, 100_000)
}

fn write<P: Port>(m: &mut Machine<P>, bytes: &[u8]) -> Result<(), Stuck> {
    write_with(m, bytes, &[])
}

/// `bytes` ends with the filler that comes before an answer.
fn read<P: Port>(m: &mut Machine<P>, bytes: &[u8], out: &mut [u8]) -> Result<(), Stuck> {
    wait_idle(m, 20_000)?;
    select(m);
    for &byte in bytes {
        m.spi(byte);
    }
    for byte in out {
        *byte = m.spi(0);
    }
    deselect(m);
    Ok(())
}

fn flags<P: Port>(m: &mut Machine<P>) -> Result<u16, Stuck> {
    let mut out = [0; 2];
    read(m, &[GET_FLAGS, 0], &mut out)?;
    Ok(u16::from_be_bytes(out))
}

/// Selecting it wakes it from a rest.
fn wake<P: Port>(m: &mut Machine<P>) {
    if m.port.get(In::RadioBusy) {
        select(m);
        m.pause_us(1);
        deselect(m);
        let _ = wait_idle(m, 30_000);
    }
}

fn listen<P: Port>(m: &mut Machine<P>) {
    wake(m);
    if write(m, STANDBY).is_ok() {
        let _ = write(m, LISTEN);
    }
}

fn transmit<P: Port>(m: &mut Machine<P>, frame: &[u8], dbm: i8) -> Result<bool, Stuck> {
    write(m, STANDBY)?;
    write(m, &[0x8E, dbm as u8, 0x04])?;
    write(m, &packet_shape(frame.len() as u8))?;
    write_with(m, &[0x0E, 0x00], frame)?;
    write(m, CLEAR_FLAGS)?;
    write(m, TRANSMIT)?;
    let start = m.now();
    while elapsed(m.now(), start) <= SEND_LIMIT_MS {
        m.service();
        if flags(m).unwrap_or(0) & SENT != 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

fn read_frame<P: Port>(m: &mut Machine<P>) -> Result<Option<Received>, Stuck> {
    let mut at = [0; 2];
    read(m, &[0x13, 0], &mut at)?;
    let [len, start] = at;
    if !(1..=LONGEST).contains(&(len as usize)) {
        return Ok(None);
    }
    let mut bytes = [0; LONGEST];
    let bytes = &mut bytes[..len as usize];
    read(m, &[0x1E, start, 0], bytes)?;
    let mut strength = [0; 3];
    read(m, &[0x14, 0], &mut strength)?;
    // It counts down in halves of a dBm.
    let strength = (-(strength[0] as i32) / 2) as i8;
    Ok(Some(Received { frame: Frame::new(bytes), strength, at: m.now() }))
}

/// What a working radio holds at this address after a reset, for the wire test.
pub(crate) fn sync_word<P: Port>(m: &mut Machine<P>) -> Option<u16> {
    let mut out = [0; 2];
    read(m, &[0x1D, 0x07, 0x40, 0], &mut out).ok()?;
    Some(u16::from_be_bytes(out))
}
