//! The RP2350 on the v3 board: its pins, clocks, and the parts of the chip that the pager uses.
//! Register numbers are from the RP2350 datasheet.
#![no_std]

mod flash;
mod usb;

use board::{In, InputQueue, Inputs, Line, Out, Port, Ring, Sensors, Switches, Wave};
use chip::{Block, Slot};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

// SAFETY: each is where the datasheet puts that part, and none is ever given an address.
mod regs {
    use super::Block;
    pub const CLOCKS: Block = unsafe { Block::new(0x4001_0000) };
    pub const RESETS: Block = unsafe { Block::new(0x4002_0000) };
    pub const PIN_USES: Block = unsafe { Block::new(0x4002_8000) };
    pub const PADS: Block = unsafe { Block::new(0x4003_8000) };
    pub const CRYSTAL: Block = unsafe { Block::new(0x4004_8000) };
    /// Makes a fast clock from the crystal's.
    pub const PLL: Block = unsafe { Block::new(0x4005_0000) };
    pub const SERIAL: Block = unsafe { Block::new(0x4007_0000) };
    pub const ADC: Block = unsafe { Block::new(0x400A_0000) };
    /// Slice 5 of the PWM.
    pub const PIEZO_WAVE: Block = unsafe { Block::new(0x400A_8000 + 5 * 0x14) };
    /// Slice 3.
    pub const LIGHT_WAVE: Block = unsafe { Block::new(0x400A_8000 + 3 * 0x14) };
    pub const RANDOM: Block = unsafe { Block::new(0x400F_0000) };
    pub const PINS: Block = unsafe { Block::new(0xD000_0000) };
}
use regs::*;

/// The crystal. The serial port and the ADC run from it.
const CRYSTAL_HZ: u32 = 12_000_000;
/// The processor, and what it is rated for.
const HZ: u32 = 150_000_000;
/// The PWM counts this many a second. It cannot count far enough for a low note at full speed.
const WAVE_HZ: u32 = HZ / WAVE_DIVIDE;
const WAVE_DIVIDE: u32 = 10;
const TICK: u32 = HZ / 1000;

/// Of the backlight. Pulses a second. Too many to see or to hear.
const LIGHT_HZ: u32 = 25_000;

/// A pin, by its GPIO number. See docs/rp2350-connections.md.
#[derive(Clone, Copy)]
struct Pin(u32);

mod pins {
    use super::Pin;
    /// To the GPS. Left alone, so the chip does not power the module through it.
    pub const GPS_IN: Pin = Pin(0);
    pub const GPS_DATA: Pin = Pin(1);
    /// Low runs the GPS.
    pub const GPS_OFF: Pin = Pin(2);
    /// Never driven high.
    pub const GPS_RESET: Pin = Pin(3);
    pub const DATA: Pin = Pin(4);
    pub const CLOCK: Pin = Pin(5);
    pub const KNOB_A: Pin = Pin(6);
    pub const KNOB_B: Pin = Pin(7);
    pub const KNOB_PRESS: Pin = Pin(8);
    pub const BACK: Pin = Pin(9);
    pub const MOTOR: Pin = Pin(10);
    pub const PIEZO: Pin = Pin(11);
    pub const SPI_IN: Pin = Pin(12);
    pub const RADIO_SELECT: Pin = Pin(13);
    pub const SPI_CLOCK: Pin = Pin(14);
    pub const SPI_OUT: Pin = Pin(15);
    pub const RADIO_RESET: Pin = Pin(16);
    pub const RADIO_BUSY: Pin = Pin(17);
    pub const RADIO_SIGNAL: Pin = Pin(18);
    pub const LCD_SELECT: Pin = Pin(19);
    pub const LCD_DATA: Pin = Pin(20);
    pub const LCD_RESET: Pin = Pin(21);
    pub const BACKLIGHT: Pin = Pin(22);
    pub const CELL: Pin = Pin(26);
    pub const USB: Pin = Pin(27);
}

const PAD_READ: u32 = 1 << 6;
const PAD_4_MA: u32 = 1 << 4;
const PAD_PULL_UP: u32 = 1 << 3;
/// Nothing digital at all.
const PAD_ANALOG: u32 = 1 << 7;
/// What a pin can be connected to.
const USE_SERIAL: u32 = 2;
const USE_WAVE: u32 = 4;
const USE_PROGRAM: u32 = 5;

impl Pin {
    fn put(self, high: bool) {
        PINS.at(if high { 0x18 } else { 0x20 }).write(1 << self.0);
    }

    fn get(self) -> bool {
        PINS.at(0x04).has(1 << self.0)
    }

    /// Whether it drives the pin, or lets go.
    fn hold(self, on: bool) {
        PINS.at(if on { 0x38 } else { 0x40 }).write(1 << self.0);
    }

    fn set_up(self, pad: u32, what: u32) {
        PADS.at(4 + 4 * self.0).write(pad);
        PIN_USES.at(4 + 8 * self.0).write(what);
    }

    fn drive(self, high: bool) {
        self.put(high);
        self.hold(true);
        self.set_up(PAD_READ | PAD_4_MA, USE_PROGRAM);
    }

    fn listen(self, pull: u32) {
        self.hold(false);
        self.set_up(PAD_READ | pull, USE_PROGRAM);
    }
}

static INPUTS: InputQueue = InputQueue::new();
static SWITCHES: Slot<Inputs> = Slot::new(Inputs::new());
static READY: AtomicBool = AtomicBool::new(false);
static NOW: AtomicU32 = AtomicU32::new(0);
static GPS_IN: Ring<512> = Ring::new();

static USB: Slot<usb::Usb> = Slot::new(usb::Usb::new());
/// How many times in a row the plug was looked at and not there.
static UNPLUGGED: AtomicU32 = AtomicU32::new(0);
/// The computer has asked for a restart.
static RESTART: AtomicBool = AtomicBool::new(false);
static NOTHING_TO_LOSE: AtomicBool = AtomicBool::new(false);

/// Restarts as the `RP2350` drive if the computer has asked. Call it between turns of the main
/// loop: a restart in the middle of a save loses everything that was saved.
pub fn restart_if_asked() {
    if RESTART.load(Ordering::Relaxed) {
        restart();
    }
}

/// For a program that never saves. It can be restarted at any moment.
pub fn restart_any_time() {
    NOTHING_TO_LOSE.store(true, Ordering::Relaxed);
}

fn restart() -> ! {
    chip::without_interrupts(|| {
        flash::restart_as_drive();
        // It takes a hundredth of a second.
        loop {
            chip::spin(1000);
        }
    })
}

/// USB, a thousand times a second.
fn tick_usb() {
    /// Longer than the slowest save. The main loop is stuck if it has not restarted by then.
    const STUCK_MS: u32 = 15_000;
    static WAITED: AtomicU32 = AtomicU32::new(0);
    // SAFETY: only this interrupt uses it, but for `start`, which is done before `READY`, and
    // `fault`, after which there are no more interrupts.
    let usb = unsafe { USB.get() };
    if UNPLUGGED.load(Ordering::Relaxed) >= 5 {
        usb.stop();
    } else {
        usb.start();
    }
    if usb.poll() {
        RESTART.store(true, Ordering::Relaxed);
    }
    if RESTART.load(Ordering::Relaxed) {
        let waited = WAITED.load(Ordering::Relaxed) + 1;
        WAITED.store(waited, Ordering::Relaxed);
        if waited > STUCK_MS || NOTHING_TO_LOSE.load(Ordering::Relaxed) {
            restart();
        }
    }
}

/// Called a thousand times a second.
pub fn tick() {
    let now = NOW.load(Ordering::Relaxed).wrapping_add(1);
    NOW.store(now, Ordering::Relaxed);
    if READY.load(Ordering::Acquire) {
        const EMPTY: u32 = 1 << 4;
        while !SERIAL.at(0x18).has(EMPTY) {
            GPS_IN.push(SERIAL.at(0x00).read() as u8);
        }
        let switches = Switches {
            a: pins::KNOB_A.get(),
            b: pins::KNOB_B.get(),
            press: pins::KNOB_PRESS.get(),
            back: pins::BACK.get(),
        };
        // SAFETY: only this interrupt uses it, and it does not interrupt itself.
        unsafe { SWITCHES.get() }.sample(now, switches, &INPUTS);
        tick_usb();
    }
}

/// Blinks the backlight forever. For when nothing else can be trusted. New firmware can still be
/// put on over USB, if that had started.
pub fn fault() -> ! {
    /// Slow to blink if the clocks never sped up.
    const BLINK: u32 = 5_000_000;
    const LOOKS: u32 = 100;
    chip::without_interrupts(|| {
        // SAFETY: with interrupts off, and nothing to go back to, nobody else is using it.
        let usb = unsafe { USB.get() };
        let mut lit = false;
        loop {
            lit = !lit;
            // Takes the pin back from the pulses.
            pins::BACKLIGHT.drive(lit);
            for _ in 0..LOOKS {
                chip::spin(BLINK / LOOKS);
                if usb.poll() {
                    flash::restart_as_drive();
                }
            }
        }
    })
}

/// Everything a program needs around its `fn(Chip) -> !`.
#[macro_export]
macro_rules! program {
    ($run:ident) => {
        chip::startup!(interrupts: 52);

        /// The chip looks for this in the first 4 KB. It says: a program, for this chip's ARM.
        #[used]
        #[link_section = ".image_def"]
        static IMAGE_DEF: [u32; 5] =
            [0xFFFF_DED3, 0x1021_0142, 0x0000_01FF, 0x0000_0000, 0xAB12_3579];

        #[no_mangle]
        extern "C" fn main() -> ! {
            // SAFETY: this is the start of the program, and it comes here once.
            $run(unsafe { $crate::Chip::start() })
        }

        #[no_mangle]
        extern "C" fn tick() {
            $crate::tick();
        }

        #[no_mangle]
        extern "C" fn fault() -> ! {
            $crate::fault()
        }

        #[panic_handler]
        fn panic(_: &core::panic::PanicInfo) -> ! {
            $crate::fault()
        }
    };
}

pub struct Chip {
    buzzing: bool,
    /// How bright the backlight looks, in percent.
    bright: u32,
    adc_ok: bool,
    /// Random bytes made and not yet used.
    random: [u8; 24],
    random_left: usize,
    random_failed: u8,
    flash: Option<flash::Rom>,
}

impl Chip {
    /// # Safety
    ///
    /// Call it once. The chip has one of everything.
    pub unsafe fn start() -> Chip {
        const PIN_PARTS: u32 = 1 << 6 | 1 << 9;
        wake(PIN_PARTS);
        // Before the clocks, so a lit but blank screen says that they are what failed.
        pins::BACKLIGHT.drive(true);
        chip::start_tick(TICK);
        start_clocks();
        set_up_pins();
        start_gps();
        // SAFETY: the tick leaves it alone until `READY`.
        unsafe { USB.get() }.start();
        READY.store(true, Ordering::Release);
        ADC.at(0).write(1);
        let mut chip = Chip {
            buzzing: false,
            // Until the pager says otherwise, and for the wire test.
            bright: 50,
            adc_ok: ADC.at(0).wait_for(ADC_DONE),
            random: [0; 24],
            random_left: 0,
            random_failed: 0,
            // SAFETY: the caller promises that this is the only one.
            flash: unsafe { flash::Rom::find() },
        };
        chip.set(Out::Motor, false);
        chip.backlight(true);
        chip
    }

    /// Runs the motor and waits, for the wire test.
    pub fn buzz_motor(&mut self, ms: u32) {
        let start = self.now();
        pins::MOTOR.put(true);
        while self.now().wrapping_sub(start) < ms {}
        pins::MOTOR.put(false);
    }

    /// One reading of an analog pin, in thousandths of a volt.
    fn analog_mv(&mut self, channel: u32) -> Option<i32> {
        if !self.adc_ok {
            return None;
        }
        ADC.at(0).write(1 | 1 << 2 | channel << 12);
        let raw = ADC.at(0).wait_for(ADC_DONE).then(|| ADC.at(4).read() & 0xFFF)?;
        Some((raw * 3300 / 4095) as i32)
    }

    fn make_random(&mut self) -> bool {
        // If it never fills, stop waiting for it.
        if self.random_failed >= 3 {
            return false;
        }
        RANDOM.at(0x108).write(0xFFFF_FFFF);
        RANDOM.at(0x10C).write(0);
        // One sample every 21 us. They are not random enough any closer.
        RANDOM.at(0x130).write(256 * (HZ / CRYSTAL_HZ));
        RANDOM.at(0x12C).write(1);
        let start = self.now();
        while !RANDOM.at(0x110).has(1) {
            if self.now().wrapping_sub(start) > 20 {
                RANDOM.at(0x12C).write(0);
                self.random_failed += 1;
                return false;
            }
        }
        for (word, bytes) in (0..).zip(self.random.as_chunks_mut::<4>().0) {
            *bytes = RANDOM.at(0x114 + 4 * word).read().to_le_bytes();
        }
        RANDOM.at(0x12C).write(0);
        RANDOM.at(0x108).write(0xFFFF_FFFF);
        self.random_left = self.random.len();
        true
    }

    /// From the noise in a reading, and when it finishes.
    fn noise(&mut self) -> u8 {
        let mut mix: u32 = 0;
        for _ in 0..8 {
            self.analog_mv(0);
            mix = mix.rotate_left(3) ^ self.ticks() ^ ADC.at(4).read();
        }
        mix.to_le_bytes().into_iter().fold(0, |a, b| a ^ b)
    }
}

const ADC_DONE: u32 = 1 << 8;

/// Takes parts of the chip out of reset.
fn wake(parts: u32) {
    RESETS.at(0).clear_bits(parts);
    RESETS.at(8).wait_for(parts);
}

fn start_clocks() {
    // About 1 ms for the crystal to start, and what range it is in.
    CRYSTAL.at(0x0C).write(47);
    CRYSTAL.at(0x00).write(0x00FA_BAA0);
    if CRYSTAL.at(0x04).wait_for(1 << 31) {
        // First the reference, then the system. Only the one bit of the second may change:
        // writing the rest of it while it is in use hung an earlier wire test.
        CLOCKS.at(0x30).write(2);
        if CLOCKS.at(0x38).wait_for(1 << 2) {
            CLOCKS.at(0x3C).clear_bits(1);
            CLOCKS.at(0x44).wait_for(1);
        }
    }
    // The serial port and the ADC: off, then the crystal, then on.
    CLOCKS.at(0x48).write(0);
    CLOCKS.at(0x6C).write(0);
    chip::spin(100);
    CLOCKS.at(0x48).write(1 << 11 | 4 << 5);
    CLOCKS.at(0x6C).write(1 << 11 | 3 << 5);
    // The ADC, PWM, random numbers, and serial port.
    wake(1 << 0 | 1 << 16 | 1 << 25 | 1 << 26);
    speed_up();
}

/// Makes a fast clock from the crystal's 12 MHz: that many times faster, then divided twice.
/// Returns whether it runs.
fn start_clock(pll: Block, part: u32, times: u32, divide: (u32, u32)) -> bool {
    const LOCKED: u32 = 1 << 31;
    RESETS.at(0).set_bits(part);
    wake(part);
    pll.at(0x00).write(1);
    pll.at(0x08).write(times);
    // On, all but the dividers after it.
    pll.at(0x04).clear_bits(1 << 5 | 1 << 0);
    if !pll.at(0x00).wait_for(LOCKED) {
        return false;
    }
    pll.at(0x0C).write(divide.0 << 16 | divide.1 << 12);
    pll.at(0x04).clear_bits(1 << 3);
    true
}

/// Up to 150 MHz.
fn speed_up() {
    if !start_clock(PLL, 1 << 14, 125, (5, 2)) {
        fault();
    }
    // Choose it while the processor is still on the crystal, and only then change over.
    CLOCKS.at(0x3C).clear_bits(0b111 << 5);
    CLOCKS.at(0x3C).set_bits(1);
    if !CLOCKS.at(0x44).wait_for(1 << 1) {
        fault();
    }
}

fn set_up_pins() {
    use pins::*;
    for pin in [SPI_CLOCK, SPI_OUT, MOTOR, PIEZO, GPS_OFF] {
        pin.drive(false);
    }
    for pin in [LCD_SELECT, LCD_DATA, LCD_RESET, RADIO_SELECT, RADIO_RESET] {
        pin.drive(true);
    }
    for pin in [SPI_IN, RADIO_BUSY, RADIO_SIGNAL, KNOB_A, KNOB_B, KNOB_PRESS, BACK] {
        pin.listen(PAD_PULL_UP);
    }
    for pin in [DATA, CLOCK] {
        // To pull one low, it only has to be held.
        pin.put(false);
        pin.listen(PAD_PULL_UP);
    }
    for pin in [GPS_RESET, GPS_IN] {
        pin.listen(0);
    }
    for pin in [CELL, USB] {
        PADS.at(4 + 4 * pin.0).write(PAD_ANALOG);
    }
}

/// 9600 baud: 12 MHz / 16 / 9600 is 78 and 8/64.
fn start_gps() {
    pins::GPS_DATA.set_up(PAD_READ | PAD_PULL_UP, USE_SERIAL);
    SERIAL.at(0x30).write(0);
    SERIAL.at(0x24).write(78);
    SERIAL.at(0x28).write(8);
    SERIAL.at(0x2C).write(3 << 5 | 1 << 4);
    SERIAL.at(0x30).write(1 << 9 | 1);
}

impl Port for Chip {
    const NAME: &'static str = "RP2350";
    /// An SC7A20H and a QMC5883P. The compass has not been calibrated on this board.
    const SENSORS: Sensors = Sensors {
        tilt: board::Chip {
            address: 0x19,
            id: (0x0F, 0x11),
            setup: &[(0x20, 0x57), (0x23, 0x88)],
            readings: 0x28 | 0x80,
        },
        // Its X points at the left edge and its Y at the bottom.
        tilt_signs: [-1, -1, 1],
        compass: board::Chip {
            address: 0x2C,
            id: (0x00, 0x80),
            setup: &[(0x29, 0x06), (0x0B, 0x08), (0x0A, 0xCD)],
            readings: 0x01,
        },
        // Its X points at the top edge and its Y at the left.
        heading_axes: [1, 0],
        // From one board, on 2026-12-30.
        offset: (186, 614),
        turned: 0,
    };
    /// The radio takes up to 16 MHz. With what the program adds, this is a few.
    const SPI_HALF_TICKS: u32 = 10;
    /// Still the Feather's. This board has a larger battery and a faster charger.
    const MINUTES_TO_FULL: u32 = 360;
    const DATA_AT: u32 = 256;
    const TICKS_PER_US: u32 = HZ / 1_000_000;

    fn set(&mut self, pin: Out, high: bool) {
        match pin {
            Out::SpiClock => pins::SPI_CLOCK,
            Out::SpiOut => pins::SPI_OUT,
            Out::LcdSelect => pins::LCD_SELECT,
            Out::LcdData => pins::LCD_DATA,
            Out::LcdReset => pins::LCD_RESET,
            Out::RadioSelect => pins::RADIO_SELECT,
            Out::RadioReset => pins::RADIO_RESET,
            Out::Motor => pins::MOTOR,
        }
        .put(high);
    }

    fn get(&self, pin: In) -> bool {
        match pin {
            In::SpiIn => pins::SPI_IN,
            In::RadioBusy => pins::RADIO_BUSY,
            In::KnobA => pins::KNOB_A,
            In::KnobB => pins::KNOB_B,
            In::KnobPress => pins::KNOB_PRESS,
            In::Back => pins::BACK,
            In::GpsData => pins::GPS_DATA,
        }
        .get()
    }

    fn pull_low(&mut self, line: Line) {
        pin_of(line).hold(true);
    }

    fn let_go(&mut self, line: Line) {
        pin_of(line).hold(false);
    }

    fn line(&self, line: Line) -> bool {
        pin_of(line).get()
    }

    fn ticks(&self) -> u32 {
        chip::tick_count(TICK)
    }

    fn ticks_between(from: u32, to: u32) -> u32 {
        if to >= from { to - from } else { to + TICK - from }
    }

    fn now(&self) -> u32 {
        NOW.load(Ordering::Relaxed)
    }

    fn gps_byte(&mut self) -> Option<u8> {
        GPS_IN.pop()
    }

    fn gps_power(&mut self, on: bool) {
        pins::GPS_OFF.drive(!on);
    }

    fn inputs(&self) -> &InputQueue {
        &INPUTS
    }

    fn random(&mut self, out: &mut [u8]) {
        for byte in out {
            let mut made = 0;
            if self.random_left > 0 || self.make_random() {
                self.random_left -= 1;
                made = self.random[self.random_left];
            }
            *byte = made ^ self.noise();
        }
    }

    fn buzz(&mut self, wave: Option<Wave>) {
        const ON: u32 = 0x00;
        let Some(Wave { hz, width }) = wave else {
            self.buzzing = false;
            PIEZO_WAVE.at(ON).write(0);
            pins::PIEZO.drive(false);
            return;
        };
        let last = (WAVE_HZ / hz.max(1) as u32 - 1).clamp(40, 65535);
        // While it sounds only the length and the width change. Stopping it would click.
        PIEZO_WAVE.at(0x10).write(last);
        PIEZO_WAVE.at(0x0C).write(((last + 1) * width as u32 / 1000) << 16);
        if !self.buzzing {
            self.buzzing = true;
            PIEZO_WAVE.at(0x04).write(WAVE_DIVIDE << 4);
            PIEZO_WAVE.at(0x08).write(0);
            PIEZO_WAVE.at(ON).write(1);
            pins::PIEZO.set_up(PAD_READ | PAD_4_MA, USE_WAVE);
        }
    }

    fn backlight(&mut self, on: bool) {
        // Counted at full speed, so that each percent is a different length.
        const PULSE: u32 = HZ / LIGHT_HZ;
        // 80 ns. Much less than this and the transistor would hardly turn on.
        const LEAST: u32 = PULSE / 500;
        if !on {
            pins::BACKLIGHT.drive(false);
            LIGHT_WAVE.at(0x00).write(0);
            return;
        }
        LIGHT_WAVE.at(0x04).write(1 << 4);
        LIGHT_WAVE.at(0x10).write(PULSE - 1);
        // To the eye, a quarter of the light is about half as bright.
        let on_for = LEAST + (PULSE - LEAST) * self.bright * self.bright / 10_000;
        LIGHT_WAVE.at(0x0C).write(on_for);
        LIGHT_WAVE.at(0x00).write(1);
        pins::BACKLIGHT.set_up(PAD_READ | PAD_4_MA, USE_WAVE);
    }

    fn brightness(&mut self, percent: u8) {
        self.bright = percent.min(100) as u32;
    }

    /// The pin gets half the battery.
    fn cell_mv(&mut self) -> Option<i32> {
        Some(self.analog_mv(0)? * 2)
    }

    fn on_usb(&mut self) -> bool {
        // With no reading it could still be plugged in, so USB stays as it is.
        let Some(mv) = self.analog_mv(1) else { return false };
        let on = mv > 1500;
        let missed = if on { 0 } else { UNPLUGGED.load(Ordering::Relaxed).saturating_add(1) };
        UNPLUGGED.store(missed, Ordering::Relaxed);
        on
    }

    fn store_read(&self, at: u32, out: &mut [u8]) {
        flash::read(at, out);
    }

    fn store_erase(&mut self, at: u32) -> bool {
        self.flash.as_mut().is_some_and(|flash| flash.erase(at))
    }

    fn store_write(&mut self, at: u32, bytes: &[u8]) -> bool {
        self.flash.as_mut().is_some_and(|flash| flash.write(at, bytes))
    }
}

fn pin_of(line: Line) -> Pin {
    match line {
        Line::Data => pins::DATA,
        Line::Clock => pins::CLOCK,
    }
}
