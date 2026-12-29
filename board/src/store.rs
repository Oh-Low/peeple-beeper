//! What the pager saves, in the chip's own flash: a mark, the length, and then the data. A save
//! that was cut short has no mark, and reads as nothing saved.

use crate::machine::Machine;
use crate::port::Port;
use beeper::hal::STORAGE_BYTES;

const MARK: u32 = 0x5042_4E76;
const ERASED: u32 = 4096;
const WRITTEN: usize = 256;

pub(crate) fn load<P: Port>(m: &Machine<P>, out: &mut [u8]) -> usize {
    let word = |at| {
        let mut bytes = [0; 4];
        m.port.store_read(at, &mut bytes);
        u32::from_le_bytes(bytes)
    };
    let len = word(4) as usize;
    if word(0) != MARK || len > STORAGE_BYTES || len > out.len() {
        return 0;
    }
    m.port.store_read(P::DATA_AT, &mut out[..len]);
    len
}

/// Sounds and the motor still stop on time, since each step is short.
pub(crate) fn save<P: Port>(m: &mut Machine<P>, bytes: &[u8]) -> bool {
    if bytes.len() > STORAGE_BYTES {
        return false;
    }
    let mut ok = true;
    for at in (0..P::DATA_AT + bytes.len() as u32).step_by(ERASED as usize) {
        ok &= m.port.store_erase(at);
        m.service();
    }
    for (at, piece) in (P::DATA_AT..).step_by(WRITTEN).zip(bytes.chunks(WRITTEN)) {
        ok &= m.port.store_write(at, piece);
        m.service();
    }
    let mut head = [0; 8];
    head[..4].copy_from_slice(&MARK.to_le_bytes());
    head[4..].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
    ok && m.port.store_write(0, &head)
}
