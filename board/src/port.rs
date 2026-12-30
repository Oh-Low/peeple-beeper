//! What each chip has to provide.

use beeper::sound::Wave;
use crate::{InputQueue, Sensors};

/// Pins this side drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Out {
    SpiClock,
    SpiOut,
    /// Low while talking to the glass.
    LcdSelect,
    /// High for picture bytes, low for commands.
    LcdData,
    LcdReset,
    /// Low while talking to the radio.
    RadioSelect,
    RadioReset,
    Motor,
}

/// Pins this side reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum In {
    SpiIn,
    RadioBusy,
    /// The switches read low when closed.
    KnobA,
    KnobB,
    KnobPress,
    Back,
    /// The line from the GPS. High when idle.
    GpsData,
}

/// The two sensor lines. Either end can pull one low, and a resistor pulls it high.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Data,
    Clock,
}

/// Every pin is set up before a [`crate::Board`] gets the port.
pub trait Port {
    const NAME: &'static str;
    const SENSORS: Sensors;
    /// How long each half of an SPI clock lasts on top of the time the code takes, in ticks.
    const SPI_HALF_TICKS: u32;
    /// From empty, on this board's battery and charger.
    const MINUTES_TO_FULL: u32;

    fn set(&mut self, pin: Out, high: bool);
    fn get(&self, pin: In) -> bool;
    fn pull_low(&mut self, line: Line);
    fn let_go(&mut self, line: Line);
    fn line(&self, line: Line) -> bool;

    /// A fast counter for short waits.
    fn ticks(&self) -> u32;
    const TICKS_PER_US: u32;
    /// The count from one reading to a later one, across at most one wrap.
    fn ticks_between(from: u32, to: u32) -> u32 {
        to.wrapping_sub(from)
    }
    /// Milliseconds since power on. Wraps after 49.7 days.
    fn now(&self) -> u32;

    /// The next byte the GPS has sent.
    fn gps_byte(&mut self) -> Option<u8>;
    fn gps_power(&mut self, on: bool);
    /// Filled by an interrupt.
    fn inputs(&self) -> &InputQueue;
    fn random(&mut self, out: &mut [u8]);
    /// Plays a square wave until told otherwise. `None` is silence.
    /// A board that cannot change the width leaves it at half, so nothing fades.
    fn buzz(&mut self, wave: Option<Wave>);
    fn backlight(&mut self, on: bool);
    /// See `Hal::brightness`. A board that can only turn it on and off leaves this out.
    fn brightness(&mut self, _percent: u8) {}

    /// The battery, in thousandths of a volt.
    fn cell_mv(&mut self) -> Option<i32>;
    fn on_usb(&mut self) -> bool;

    /// Where the saved data starts in the store. What comes before it is written last.
    const DATA_AT: u32;
    /// Offsets are from the start of the store.
    fn store_read(&self, at: u32, out: &mut [u8]);
    /// Clears the 4 KB from `at` on.
    fn store_erase(&mut self, at: u32) -> bool;
    /// Up to 256 bytes, on places cleared since they were last written.
    fn store_write(&mut self, at: u32, bytes: &[u8]) -> bool;
}
