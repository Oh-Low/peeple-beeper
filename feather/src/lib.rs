//! The Feather nRF52840: its pins, clocks, and the parts of the chip that the pager uses. Register
//! numbers are from the nRF52840 product specification.
#![no_std]

use board::{In, InputQueue, Inputs, Line, Out, Port, Sensors, Switches, Wave};
use chip::{barrier, Block, Reg, Slot};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

// SAFETY: each is where the product specification puts that part. The two that are given
// addresses, SERIAL and ADC, only ever get those of statics.
mod regs {
    use super::Block;
    pub const CLOCK: Block = unsafe { Block::new(0x4000_0000) };
    pub const SERIAL: Block = unsafe { Block::new(0x4000_2000) };
    pub const PIN_TASKS: Block = unsafe { Block::new(0x4000_6000) };
    pub const ADC: Block = unsafe { Block::new(0x4000_7000) };
    pub const TIMER: Block = unsafe { Block::new(0x4000_A000) };
    pub const RTC: Block = unsafe { Block::new(0x4000_B000) };
    pub const RANDOM: Block = unsafe { Block::new(0x4000_D000) };
    pub const FLASH_CONTROL: Block = unsafe { Block::new(0x4001_E000) };
    pub const LINKS: Block = unsafe { Block::new(0x4001_F000) };
    pub const SETTINGS: Block = unsafe { Block::new(0x1000_1000) };
    pub const PORT_0: Block = unsafe { Block::new(0x5000_0000) };
    pub const PORT_1: Block = unsafe { Block::new(0x5000_0300) };
    pub const CYCLES: Block = unsafe { Block::new(0xE000_1000) };
    pub const SYSTEM: Block = unsafe { Block::new(0xE000_E000) };
}
use regs::*;

const MHZ: u32 = 64;

/// A pin, by the port and number the chip knows it by.
#[derive(Clone, Copy)]
struct Pin(Block, u32);

const OUTPUT: u32 = 1;
/// An input with no reader, for analog.
const ANALOG: u32 = 1 << 1;
const INPUT: u32 = 0;
const PULLED_UP: u32 = 0xC;
/// Pulls low, and otherwise lets go.
const ONLY_LOW: u32 = 6 << 8;

impl Pin {
    fn put(self, high: bool) {
        self.0.at(if high { 0x508 } else { 0x50C }).write(1 << self.1);
    }

    fn get(self) -> bool {
        self.0.at(0x510).has(1 << self.1)
    }

    fn set_up(self, how: u32) {
        self.0.at(0x700 + 4 * self.1).write(how);
    }

    fn drive(self, high: bool) {
        self.put(high);
        self.set_up(OUTPUT);
    }
}

/// See docs/breadboard-assembly.md. The names on the board are beside each.
mod pins {
    use super::{Pin, PORT_0, PORT_1};
    pub const SPI_CLOCK: Pin = Pin(PORT_0, 14); // SCK
    pub const SPI_OUT: Pin = Pin(PORT_0, 13); // MO
    pub const SPI_IN: Pin = Pin(PORT_0, 15); // MI
    pub const RADIO_SELECT: Pin = Pin(PORT_0, 27); // D10
    pub const RADIO_BUSY: Pin = Pin(PORT_0, 6); // D11
    pub const RADIO_RESET: Pin = Pin(PORT_0, 8); // D12
    pub const BACKLIGHT: Pin = Pin(PORT_1, 9); // D13
    pub const LCD_DATA: Pin = Pin(PORT_0, 4); // A0
    pub const LCD_RESET: Pin = Pin(PORT_0, 5); // A1
    pub const LCD_SELECT: Pin = Pin(PORT_0, 30); // A2
    pub const KNOB_A: Pin = Pin(PORT_0, 7); // D6
    pub const KNOB_B: Pin = Pin(PORT_0, 26); // D9
    pub const KNOB_PRESS: Pin = Pin(PORT_0, 28); // A3
    pub const BACK: Pin = Pin(PORT_0, 2); // A4
    pub const MOTOR: Pin = Pin(PORT_0, 3); // A5
    pub const DATA: Pin = Pin(PORT_0, 12); // SDA
    pub const CLOCK: Pin = Pin(PORT_0, 11); // SCL
    pub const GPS_DATA: Pin = Pin(PORT_0, 24); // RX
    pub const GPS_POWER: Pin = Pin(PORT_1, 8); // D5
    pub const PIEZO: Pin = Pin(PORT_0, 10); // D2
    pub const LED: Pin = Pin(PORT_1, 15);
    pub const CELL: Pin = Pin(PORT_0, 29); // A6
}

const STORE: u32 = 0x000D_A000;

static INPUTS: InputQueue = InputQueue::new();
static SWITCHES: Slot<Inputs> = Slot::new(Inputs::new());
static READY: AtomicBool = AtomicBool::new(false);
/// Times the clock counter has started over, each 512 seconds.
static LAPS: AtomicU32 = AtomicU32::new(0);

/// Four bytes at a time, as the hardware wants.
#[repr(align(4))]
struct Dma<const N: usize>([u8; N]);

/// The hardware fills this.
static GPS_IN: Slot<Dma<256>> = Slot::new(Dma([0; 256]));
static CELL_IN: Slot<Dma<4>> = Slot::new(Dma([0; 4]));

fn finished(event: Reg) -> bool {
    let is = event.read() != 0;
    if is {
        event.write(0);
        // The write has to land before anything asks again.
        event.read();
    }
    is
}

/// Milliseconds, from a clock that keeps going while the flash holds everything else up.
fn now_ms() -> u32 {
    let (ticks, laps) = chip::without_interrupts(|| loop {
        if finished(RTC.at(0x104)) {
            LAPS.store(LAPS.load(Ordering::Relaxed).wrapping_add(1), Ordering::Relaxed);
        }
        let ticks = RTC.at(0x504).read() & 0xFF_FFFF;
        // If it started over just now, the two do not belong together.
        if RTC.at(0x104).read() == 0 {
            break (ticks, LAPS.load(Ordering::Relaxed));
        }
    });
    (((laps as u64) << 24 | ticks as u64) * 1000 / 32768) as u32
}

/// Called a thousand times a second.
pub fn tick() {
    if READY.load(Ordering::Acquire) {
        let switches = Switches {
            a: pins::KNOB_A.get(),
            b: pins::KNOB_B.get(),
            press: pins::KNOB_PRESS.get(),
            back: pins::BACK.get(),
        };
        // SAFETY: only this interrupt uses it, and it does not interrupt itself.
        unsafe { SWITCHES.get() }.sample(now_ms(), switches, &INPUTS);
    }
}

/// Blinks the red light forever. For when nothing else can be trusted.
pub fn fault() -> ! {
    pins::LED.drive(false);
    loop {
        pins::LED.put(true);
        chip::spin(2_000_000);
        pins::LED.put(false);
        chip::spin(2_000_000);
    }
}

/// Everything a program needs around its `fn(Chip) -> !`.
#[macro_export]
macro_rules! program {
    ($run:ident) => {
        chip::startup!(interrupts: 48);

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
    /// What the GPS sent, and how much of it has been read.
    gps: [u8; 256],
    gps_len: usize,
    gps_read: usize,
    buzzing: Option<u32>,
    adc_ready: bool,
}

impl Chip {
    /// # Safety
    ///
    /// Call it once. The chip has one of everything.
    pub unsafe fn start() -> Chip {
        start_clocks();
        free_the_piezo_pin();
        set_up_pins();
        RANDOM.at(0x504).write(1);
        RANDOM.at(0x100).write(0);
        RANDOM.at(0x000).write(1);
        chip::start_tick(MHZ * 1000);
        READY.store(true, Ordering::Release);
        let chip = Chip {
            gps: [0; 256],
            gps_len: 0,
            gps_read: 0,
            buzzing: None,
            adc_ready: false,
        };
        start_gps();
        chip
    }
}

fn pause_us(us: u32) {
    let start = CYCLES.at(4).read();
    while CYCLES.at(4).read().wrapping_sub(start) < us * MHZ {}
}

fn wait_us(event: Reg, limit_us: u32) -> bool {
    (0..limit_us).any(|_| {
        pause_us(1);
        event.read() != 0
    })
}

fn start_clocks() {
    // The cycle counter.
    SYSTEM.at(0xDFC).set_bits(1 << 24);
    CYCLES.at(4).write(0);
    CYCLES.at(0).set_bits(1);
    // The fast crystal.
    CLOCK.at(0x100).write(0);
    CLOCK.at(0x000).write(1);
    wait_us(CLOCK.at(0x100), 5000);
    // The slow one, or if it does not start, the chip's own.
    for source in [1, 0] {
        CLOCK.at(0x518).write(source);
        CLOCK.at(0x104).write(0);
        CLOCK.at(0x008).write(1);
        if wait_us(CLOCK.at(0x104), 100_000) {
            break;
        }
    }
    RTC.at(0x508).write(0);
    RTC.at(0x000).write(1);
}

/// The piezo's pin belongs to NFC until a setting says otherwise. That takes a restart, once.
fn free_the_piezo_pin() {
    let pins = SETTINGS.at(0x20C);
    if pins.read() & 1 != 0 {
        write_word(pins, pins.read() & !1);
        SYSTEM.at(0xD0C).write(0x05FA_0004);
        barrier();
        loop {
            core::hint::spin_loop();
        }
    }
}

fn set_up_pins() {
    use pins::*;
    for pin in [SPI_CLOCK, SPI_OUT, LCD_DATA, PIEZO, MOTOR, LED] {
        pin.drive(false);
    }
    // The backlight is lit by the pull on its pin. GPS_POWER high runs the receiver.
    for pin in [RADIO_SELECT, LCD_SELECT, RADIO_RESET, LCD_RESET, GPS_POWER] {
        pin.drive(true);
    }
    for pin in [SPI_IN, RADIO_BUSY, KNOB_A, KNOB_B, KNOB_PRESS, BACK, BACKLIGHT] {
        pin.set_up(PULLED_UP);
    }
    for pin in [DATA, pins::CLOCK] {
        pin.set_up(ONLY_LOW);
    }
    CELL.set_up(ANALOG);
}

/// 9600 baud, received straight into `GPS_IN`.
fn start_gps() {
    const UNUSED: u32 = 0xFFFF_FFFF;
    pins::GPS_DATA.set_up(INPUT);
    SERIAL.at(0x500).write(0);
    SERIAL.at(0x514).write(pins::GPS_DATA.1);
    for pin in [0x50C, 0x510, 0x508] {
        SERIAL.at(pin).write(UNUSED);
    }
    SERIAL.at(0x524).write(0x0027_5000);
    SERIAL.at(0x56C).write(0);
    SERIAL.at(0x110).write(0);
    SERIAL.at(0x124).write(0);
    SERIAL.at(0x480).write(0xF);
    SERIAL.at(0x500).write(8);
    receive_gps();
}

fn receive_gps() {
    barrier();
    SERIAL.at(0x534).write(GPS_IN.as_ptr() as u32);
    SERIAL.at(0x538).write(256);
    SERIAL.at(0x000).write(1);
}

fn wait_for_flash() {
    while FLASH_CONTROL.at(0x400).read() == 0 {}
    barrier();
}

/// Lets the flash be written or erased while `f` runs.
fn with_flash(mode: u32, f: impl FnOnce()) {
    wait_for_flash();
    FLASH_CONTROL.at(0x504).write(mode);
    barrier();
    f();
    barrier();
    wait_for_flash();
    FLASH_CONTROL.at(0x504).write(0);
    barrier();
}

fn write_word(at: Reg, value: u32) {
    with_flash(1, || at.write(value));
}

// SAFETY: memory.ld keeps this part of the flash for saves. Written only through the flash
// controller, and nothing else points into it.
const SAVES: Block = unsafe { Block::new(STORE) };

impl Port for Chip {
    const NAME: &'static str = "FEATHER";
    /// The LSM303AGR is both. The offset is halfway between what each way of the compass read
    /// pointing north and south: -150 and -400 on X, 60 and -150 on Y.
    const SENSORS: Sensors = Sensors {
        tilt: board::Chip {
            address: 0x19,
            id: (0x0F, 0x33),
            setup: &[(0x20, 0x57), (0x23, 0x88)],
            readings: 0x28 | 0x80,
        },
        tilt_signs: [1, 1, 1],
        compass: board::Chip {
            address: 0x1E,
            id: (0x4F, 0x40),
            setup: &[(0x60, 0x00), (0x62, 0x10)],
            readings: 0x68 | 0x80,
        },
        heading_axes: [0, 1],
        offset: (275, 45),
        turned: 21,
    };
    const SPI_HALF_TICKS: u32 = MHZ;
    /// 1200 mAh at 200 mA.
    const MINUTES_TO_FULL: u32 = 360;
    const DATA_AT: u32 = 8;
    const TICKS_PER_US: u32 = MHZ;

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
        let pin = pin_of(line);
        pin.put(false);
        pin.set_up(OUTPUT | ONLY_LOW);
    }

    fn let_go(&mut self, line: Line) {
        pin_of(line).set_up(ONLY_LOW);
    }

    fn line(&self, line: Line) -> bool {
        pin_of(line).get()
    }

    fn ticks(&self) -> u32 {
        CYCLES.at(4).read()
    }

    fn now(&self) -> u32 {
        now_ms()
    }

    fn gps_byte(&mut self) -> Option<u8> {
        if self.gps_read == self.gps_len {
            // A line error stops nothing, once it is cleared.
            if finished(SERIAL.at(0x124)) {
                SERIAL.at(0x480).write(0xF);
            }
            if !finished(SERIAL.at(0x110)) {
                return None;
            }
            self.gps_len = (SERIAL.at(0x53C).read() as usize).min(256);
            self.gps_read = 0;
            // SAFETY: the hardware is done with it until `receive_gps`. It wrote behind the
            // compiler's back, so the read has to be volatile.
            self.gps = unsafe { GPS_IN.as_ptr().read_volatile() }.0;
            receive_gps();
            if self.gps_len == 0 {
                return None;
            }
        }
        self.gps_read += 1;
        Some(self.gps[self.gps_read - 1])
    }

    fn gps_power(&mut self, on: bool) {
        pins::GPS_POWER.drive(on);
    }

    fn inputs(&self) -> &InputQueue {
        &INPUTS
    }

    fn random(&mut self, out: &mut [u8]) {
        for byte in out {
            wait_us(RANDOM.at(0x100), 1000);
            RANDOM.at(0x100).write(0);
            *byte = RANDOM.at(0x508).read() as u8;
        }
    }

    /// A timer flips the pin, with nothing for the program to do.
    fn buzz(&mut self, wave: Option<Wave>) {
        let Some(Wave { hz, .. }) = wave else {
            self.buzzing = None;
            TIMER.at(0x004).write(1);
            LINKS.at(0x508).write(1);
            PIN_TASKS.at(0x510).write(0);
            pins::PIEZO.drive(false);
            return;
        };
        // It counts at 16 MHz, and two flips are one wave.
        let count = (8_000_000 / hz.max(1) as u32).clamp(40, 65535);
        // While it sounds only the count changes. Stopping it would click.
        TIMER.at(0x540).write(count);
        if self.buzzing.replace(count).is_some() {
            return;
        }
        pins::PIEZO.drive(false);
        PIN_TASKS.at(0x510).write(3 | pins::PIEZO.1 << 8 | 3 << 16);
        TIMER.at(0x140).write(0);
        for zero in [0x504, 0x508, 0x510] {
            TIMER.at(zero).write(0);
        }
        TIMER.at(0x200).write(1);
        LINKS.at(0x510).write(0x4000_A140);
        LINKS.at(0x514).write(0x4000_6000);
        LINKS.at(0x504).write(1);
        TIMER.at(0x00C).write(1);
        TIMER.at(0x000).write(1);
    }

    fn backlight(&mut self, on: bool) {
        if on {
            pins::BACKLIGHT.set_up(PULLED_UP);
        } else {
            pins::BACKLIGHT.drive(false);
        }
    }

    fn cell_mv(&mut self) -> Option<i32> {
        ADC.at(0x500).write(1);
        ADC.at(0x510).write(6);
        ADC.at(0x514).write(0);
        ADC.at(0x518).write(5 << 16);
        ADC.at(0x5F0).write(2);
        ADC.at(0x62C).write(CELL_IN.as_ptr() as u32);
        ADC.at(0x630).write(1);
        // Each part starts with a task, and says when it is done.
        let run = |task: u32, done: u32, limit_us| {
            ADC.at(done).write(0);
            ADC.at(task).write(1);
            wait_us(ADC.at(done), limit_us)
        };
        self.adc_ready = self.adc_ready || run(0x00C, 0x110, 10_000);
        let ok = self.adc_ready && run(0x000, 0x100, 1000) && run(0x004, 0x104, 1000);
        run(0x008, 0x114, 1000);
        ADC.at(0x500).write(0);
        barrier();
        if !ok {
            return None;
        }
        // SAFETY: the converter was stopped and turned off above. Volatile as in `gps_byte`.
        let [low, high, ..] = unsafe { CELL_IN.as_ptr().read_volatile() }.0;
        // 12 bits of 3.6 V, on a pin that gets half the battery.
        Some((i16::from_le_bytes([low, high]) as i32).max(0) * 3600 / 4096 * 2)
    }

    fn on_usb(&mut self) -> bool {
        CLOCK.at(0x438).has(1)
    }

    fn store_read(&self, at: u32, out: &mut [u8]) {
        for (i, byte) in out.iter_mut().enumerate() {
            let i = at + i as u32;
            *byte = SAVES.at(i & !3).read().to_le_bytes()[i as usize & 3];
        }
    }

    fn store_erase(&mut self, at: u32) -> bool {
        with_flash(2, || FLASH_CONTROL.at(0x508).write(STORE + at));
        true
    }

    fn store_write(&mut self, at: u32, bytes: &[u8]) -> bool {
        // From the end, so that a mark at the front is the last thing written.
        for (i, piece) in bytes.chunks(4).enumerate().rev() {
            let mut word = [0xFF; 4];
            word[..piece.len()].copy_from_slice(piece);
            write_word(SAVES.at(at + 4 * i as u32), u32::from_le_bytes(word));
        }
        true
    }
}

fn pin_of(line: Line) -> Pin {
    match line {
        Line::Data => pins::DATA,
        Line::Clock => pins::CLOCK,
    }
}
