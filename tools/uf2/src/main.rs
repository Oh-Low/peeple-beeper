//! `uf2 PROGRAM OUT.uf2` packs a built program (an ELF file) into the file that is dragged onto a
//! board's drive.

use std::process::ExitCode;

const PIECE: usize = 256;

struct Chip {
    flash: u32,
    family: u32,
    ram_end: u32,
}

/// Told apart by where their programs start.
const CHIPS: [Chip; 2] = [
    // The nRF52840 on the Feather, above its bootloader.
    Chip { flash: 0x0002_6000, family: 0xADA5_2840, ram_end: 0x2004_0000 },
    // The RP2350, running as a secure ARM.
    Chip { flash: 0x1000_0000, family: 0xE48B_FF59, ram_end: 0x2008_2000 },
];

fn half(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?) as usize)
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// What goes in the flash, and where it starts.
fn image(elf: &[u8]) -> Option<(u32, Vec<u8>)> {
    const LOADED: u32 = 1;
    if !elf.starts_with(b"\x7FELF\x01\x01") {
        return None;
    }
    let (table, size, count) = (word(elf, 28)? as usize, half(elf, 42)?, half(elf, 44)?);
    let mut parts = vec![];
    for at in (0..count).map(|i| table + i * size) {
        let (from, len) = (word(elf, at + 4)? as usize, word(elf, at + 16)? as usize);
        if word(elf, at)? == LOADED && len > 0 {
            parts.push((word(elf, at + 12)?, elf.get(from..from + len)?));
        }
    }
    let start = parts.iter().map(|&(to, _)| to).min()?;
    let mut image = vec![];
    for (to, bytes) in parts {
        let to = (to - start) as usize;
        // Far apart means that something was put in RAM, and nothing would load it.
        if to > 16 << 20 {
            return None;
        }
        image.resize(image.len().max(to + bytes.len()), 0);
        image[to..to + bytes.len()].copy_from_slice(bytes);
    }
    Some((start, image))
}

fn pack(start: u32, image: &[u8]) -> Result<Vec<u8>, String> {
    let chip = CHIPS
        .iter()
        .find(|chip| chip.flash == start)
        .ok_or(format!("no board has programs at {start:#x}"))?;
    // A board given a bad start would need its bootloader to be saved by hand.
    let stack = word(image, 0).ok_or("the program is empty")?;
    let first = word(image, 4).ok_or("the program is empty")?;
    if !(0x2000_0000..=chip.ram_end).contains(&stack) {
        return Err(format!("the stack would be at {stack:#x}, which is not in RAM"));
    }
    if first & 1 == 0 || !(start..start + image.len() as u32).contains(&(first & !1)) {
        return Err(format!("it would start at {first:#x}, which is not in the program"));
    }

    let pieces = image.chunks(PIECE);
    let count = pieces.len() as u32;
    let mut out = vec![];
    for (i, piece) in (0..).zip(pieces) {
        let at = start + i * PIECE as u32;
        let head =
            [0x0A32_4655, 0x9E5D_5157, 0x2000, at, PIECE as u32, i, count, chip.family];
        let mut block = [0; 512];
        for (place, value) in block.as_chunks_mut::<4>().0.iter_mut().zip(head) {
            place.copy_from_slice(&u32::to_le_bytes(value));
        }
        block[32..32 + PIECE].fill(0xFF);
        block[32..32 + piece.len()].copy_from_slice(piece);
        block[508..].copy_from_slice(&0x0AB1_6F30u32.to_le_bytes());
        out.extend(block);
    }
    Ok(out)
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to] = &args[..] else { return Err("usage: uf2 PROGRAM OUT.uf2".into()) };
    let elf = std::fs::read(from).map_err(|e| format!("{from}: {e}"))?;
    let (start, image) = image(&elf).ok_or(format!("{from} is not a program for a board"))?;
    let packed = pack(start, &image)?;
    std::fs::write(to, packed).map_err(|e| format!("{to}: {e}"))?;
    println!("{to}: {} KB of flash", image.len().div_ceil(1024));
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("uf2: {why}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_start_is_refused() {
        let image = |stack: u32, first: u32| {
            [stack.to_le_bytes(), first.to_le_bytes(), [0; 4]].concat()
        };
        let flash = 0x1000_0000;
        assert_eq!(pack(flash, &image(0x2008_0000, flash + 9)).unwrap().len(), 512);
        assert!(pack(flash, &image(0x3000_0000, flash + 9)).is_err());
        assert!(pack(flash, &image(0x2008_0000, flash + 8)).is_err());
        assert!(pack(flash, &image(0x2008_0000, flash + 99)).is_err());
        assert!(pack(0, &image(0x2008_0000, 9)).is_err());
    }
}
