//! Saves, in the top 128 KB of the flash, and restarting to replace the program in the rest of it.
//! The chip's own ROM knows how to do both.
//!
//! The program runs from the same flash, and it cannot be read while it is written. So the part
//! that writes runs from RAM, with interrupts off, and touches nothing else.

const FLASH: u32 = 0x1000_0000;
const STORE: u32 = 0x001E_0000;
const STORE_BYTES: u32 = 128 * 1024;
const PAGE: usize = 256;
const SECTOR: u32 = 4096;

type Plain = unsafe extern "C" fn();
type Erase = unsafe extern "C" fn(at: u32, count: usize, block: u32, command: u8);
type Program = unsafe extern "C" fn(at: u32, bytes: *const u8, count: usize);

/// What the ROM can do.
#[derive(Clone, Copy)]
pub struct Rom {
    connect: Plain,
    stop_reading: Plain,
    erase: Erase,
    program: Program,
    forget: Plain,
}

/// How the flash is read. The ROM finds the fastest way that works when the chip starts, but leaves
/// a very slow one after an erase or a write.
struct Reading {
    timing: u32,
    shape: u32,
    command: u32,
    pads: [u32; 6],
}

const TIMING: *mut u32 = 0x400D_000C as *mut u32;
const SHAPE: *mut u32 = 0x400D_0010 as *mut u32;
const COMMAND: *mut u32 = 0x400D_0014 as *mut u32;
/// The six pins between the processor and the flash.
const FLASH_PADS: *mut u32 = 0x4004_0004 as *mut u32;

impl Reading {
    fn now() -> Reading {
        // SAFETY: these are registers, and reading them changes nothing.
        unsafe {
            Reading {
                timing: TIMING.read_volatile(),
                shape: SHAPE.read_volatile(),
                command: COMMAND.read_volatile(),
                pads: core::array::from_fn(|i| FLASH_PADS.add(i).read_volatile()),
            }
        }
    }
}

enum Job<'a> {
    Erase,
    Write(&'a [u8; PAGE]),
}

/// Copies out of the store.
pub fn read(at: u32, out: &mut [u8]) {
    assert!(at as usize + out.len() <= STORE_BYTES as usize);
    let from = (FLASH + STORE + at) as usize as *const u8;
    for (i, byte) in out.iter_mut().enumerate() {
        // SAFETY: inside the store, by the check above. Volatile, because saving changes it
        // without the compiler knowing.
        *byte = unsafe { from.add(i).read_volatile() };
    }
}

type Lookup = unsafe extern "C" fn(code: u32, mask: u32) -> usize;

/// Finds one of the ROM's functions by its two-letter name, or 0.
///
/// # Safety
///
/// Only on an RP2350.
unsafe fn find(name: [u8; 2]) -> usize {
    /// For ARM, in secure mode.
    const KIND: u32 = 4;
    // SAFETY: the ROM keeps the address of its lookup function here.
    unsafe {
        let at = core::hint::black_box(0x16usize) as *const u16;
        let lookup: Lookup = core::mem::transmute(at.read_volatile() as usize);
        lookup(u16::from_le_bytes(name) as u32, KIND)
    }
}

/// Restarts the chip as a drive, in about 10 ms. It does what holding BOOTSEL does.
pub fn restart_as_drive() {
    type Restart = unsafe extern "C" fn(how: u32, wait_ms: u32, a: u32, b: u32) -> i32;
    const AS_DRIVE: u32 = 2;
    // SAFETY: the function has the shape the datasheet says, and 0 is `None`. Nothing runs after
    // the restart that could miss what was in memory.
    unsafe {
        if let Some(restart) = core::mem::transmute::<usize, Option<Restart>>(find(*b"RB")) {
            restart(AS_DRIVE, 10, 0, 0);
        }
    }
}

impl Rom {
    /// Looks the functions up by their two-letter names.
    ///
    /// # Safety
    ///
    /// Only on an RP2350, and only once.
    pub unsafe fn find() -> Option<Rom> {
        // SAFETY: a lookup gives the address of a function that has the shape the datasheet says,
        // or 0, which is `None`.
        unsafe {
            let plain = |name| core::mem::transmute::<usize, Option<Plain>>(find(name));
            Some(Rom {
                connect: plain(*b"IF")?,
                stop_reading: plain(*b"EX")?,
                erase: core::mem::transmute::<usize, Option<Erase>>(find(*b"RE"))?,
                program: core::mem::transmute::<usize, Option<Program>>(find(*b"RP"))?,
                forget: plain(*b"FC")?,
            })
        }
    }

    pub fn erase(&mut self, at: u32) -> bool {
        let ok = at.is_multiple_of(SECTOR) && at < STORE_BYTES;
        if ok {
            self.run(at, Job::Erase);
        }
        ok
    }

    pub fn write(&mut self, at: u32, bytes: &[u8]) -> bool {
        let ok = (at as usize).is_multiple_of(PAGE) && at < STORE_BYTES && bytes.len() <= PAGE;
        if ok {
            let mut page = [0xFF; PAGE];
            page[..bytes.len()].copy_from_slice(bytes);
            self.run(at, Job::Write(&page));
        }
        ok
    }

    fn run(&self, at: u32, job: Job) {
        let page = match job {
            Job::Erase => core::ptr::null(),
            Job::Write(page) => page.as_ptr(),
        };
        // Through a pointer that the compiler cannot see into, since RAM is too far from flash
        // for an ordinary call.
        let busy: unsafe extern "C" fn(&Rom, &Reading, u32, *const u8) = core::hint::black_box(while_busy);
        // Both on the stack, which is in RAM.
        let (rom, reading) = (*self, Reading::now());
        // SAFETY: `at` is inside the store. The functions, the page, and `while_busy` are all in
        // ROM or RAM, and with interrupts off nothing else runs.
        chip::without_interrupts(|| unsafe { busy(&rom, &reading, STORE + at, page) });
    }
}

/// Erases 4 KB, or writes a page if there is one. Nothing here may be in flash, so it only calls
/// the ROM: no checks that could panic, and no loops that could become a call to `memcpy`.
#[cfg_attr(target_os = "none", link_section = ".ram_code")]
#[inline(never)]
unsafe extern "C" fn while_busy(rom: &Rom, reading: &Reading, at: u32, page: *const u8) {
    // SAFETY: promised by `run`.
    unsafe {
        (rom.connect)();
        (rom.stop_reading)();
        if page.is_null() {
            (rom.erase)(at, SECTOR as usize, 1 << 16, 0xD8);
        } else {
            (rom.program)(at, page, PAGE);
        }
        (rom.forget)();
        // Written out, since a loop could become a call.
        FLASH_PADS.write_volatile(reading.pads[0]);
        FLASH_PADS.add(1).write_volatile(reading.pads[1]);
        FLASH_PADS.add(2).write_volatile(reading.pads[2]);
        FLASH_PADS.add(3).write_volatile(reading.pads[3]);
        FLASH_PADS.add(4).write_volatile(reading.pads[4]);
        FLASH_PADS.add(5).write_volatile(reading.pads[5]);
        TIMING.write_volatile(reading.timing);
        SHAPE.write_volatile(reading.shape);
        COMMAND.write_volatile(reading.command);
        // So that the last of them has arrived before the next instruction comes from flash.
        COMMAND.read_volatile();
    }
}
