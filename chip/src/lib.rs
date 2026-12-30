//! What the two ARM chips have in common: how they start, and how to reach a register.
#![no_std]

use core::cell::UnsafeCell;

/// The registers of one part of the chip.
#[derive(Clone, Copy)]
pub struct Block(u32);

/// One register.
#[derive(Clone, Copy)]
pub struct Reg(u32);

impl Block {
    /// # Safety
    ///
    /// `base` is where a part's registers start, and nothing is reached through it but registers.
    /// Writing them must not break memory: any address given to the hardware has to stay good
    /// for as long as the hardware uses it.
    pub const unsafe fn new(base: u32) -> Self {
        Block(base)
    }

    pub const fn at(self, offset: u32) -> Reg {
        Reg(self.0 + offset)
    }
}

impl Reg {
    pub fn read(self) -> u32 {
        // SAFETY: whoever made the block promised that this is a register.
        unsafe { (self.0 as usize as *const u32).read_volatile() }
    }

    pub fn write(self, value: u32) {
        // SAFETY: as above.
        unsafe { (self.0 as usize as *mut u32).write_volatile(value) }
    }

    pub fn set_bits(self, bits: u32) {
        self.write(self.read() | bits);
    }

    pub fn clear_bits(self, bits: u32) {
        self.write(self.read() & !bits);
    }

    pub fn has(self, bits: u32) -> bool {
        self.read() & bits == bits
    }

    /// Gives up after a million tries. Returns whether it happened.
    pub fn wait_for(self, bits: u32) -> bool {
        (0..1_000_000).any(|_| self.has(bits))
    }
}

/// Something with one user, who has to say so.
pub struct Slot<T>(UnsafeCell<T>);

// SAFETY: `get` leaves it to the caller that only one place uses it at a time.
unsafe impl<T> Sync for Slot<T> {}

impl<T> Slot<T> {
    pub const fn new(value: T) -> Self {
        Slot(UnsafeCell::new(value))
    }

    /// # Safety
    ///
    /// Nothing else may be using what an earlier call gave out.
    #[allow(clippy::mut_from_ref)]
    pub unsafe fn get(&self) -> &mut T {
        // SAFETY: promised by the caller.
        unsafe { &mut *self.0.get() }
    }

    pub const fn as_ptr(&self) -> *mut T {
        self.0.get()
    }
}

/// Finishes every write before going on.
pub fn barrier() {
    #[cfg(target_arch = "arm")]
    // SAFETY: only waits.
    unsafe {
        core::arch::asm!("dsb", options(nostack, preserves_flags))
    }
}

/// Stops the processor until the next interrupt, which saves power.
pub fn rest() {
    #[cfg(target_arch = "arm")]
    // SAFETY: only waits.
    unsafe {
        core::arch::asm!("wfi", options(nomem, nostack, preserves_flags))
    }
}

/// Runs `f` with interrupts off. Do not use it inside itself.
#[inline(always)]
pub fn without_interrupts<R>(f: impl FnOnce() -> R) -> R {
    #[cfg(target_arch = "arm")]
    // SAFETY: they come back on below.
    unsafe {
        core::arch::asm!("cpsid i", options(nostack, preserves_flags))
    }
    let result = f();
    #[cfg(target_arch = "arm")]
    // SAFETY: the pager never turns them off in any other way.
    unsafe {
        core::arch::asm!("cpsie i", options(nostack, preserves_flags))
    }
    result
}

// SAFETY: the same on every ARM of this kind, from the architecture manual.
const SYSTICK: Block = unsafe { Block::new(0xE000_E010) };
const COUNT: Reg = SYSTICK.at(8);

/// Calls `tick` each time `cycles` pass.
pub fn start_tick(cycles: u32) {
    SYSTICK.at(4).write(cycles - 1);
    COUNT.write(0);
    SYSTICK.at(0).write(7);
}

/// Counts up to `cycles` and starts over. `cycles` is what [`start_tick`] was given.
pub fn tick_count(cycles: u32) -> u32 {
    cycles - 1 - COUNT.read()
}

/// Waits for about `n` turns of an empty loop, for before the clocks run.
pub fn spin(n: u32) {
    for _ in 0..n {
        core::hint::spin_loop();
    }
}

/// The table the chip starts from, and what runs before `main`. Each program defines `main`,
/// `tick`, and `fault`.
#[cfg(target_arch = "arm")]
#[macro_export]
macro_rules! startup {
    (interrupts: $count:literal) => {
        core::arch::global_asm!(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../chip/src/start.s")), count = const $count);
    };
}
