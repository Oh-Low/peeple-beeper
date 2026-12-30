//! The ST7567 glass.

use crate::machine::Machine;
use crate::port::{Out, Port};
use beeper::canvas::Canvas;

/// How dark the ink is: the coarse setting, then the fine one.
pub(crate) const RATIO: u8 = 0x22;
pub(crate) const CONTRAST: u8 = 0x34;

pub(crate) struct Lcd;

impl Lcd {
    pub fn start<P: Port>(m: &mut Machine<P>) {
        m.port.set(Out::LcdReset, false);
        m.wait_ms(10);
        m.port.set(Out::LcdReset, true);
        m.wait_ms(10);
        // Reset, and time for it to finish.
        Self::command(m, &[0xE2]);
        m.wait_ms(5);
        // Bias, both scan directions, no test pattern, not inverted, and the first row.
        Self::command(m, &[0xA2, 0xA0, 0xC8, 0xA4, 0xA6, 0x40]);
        Self::set_contrast(m, RATIO, CONTRAST);
        // Power on, and time for it to rise.
        Self::command(m, &[0x2F]);
        m.wait_ms(50);
        Self::command(m, &[0xAF]);
    }

    /// In steps of the fine setting from the usual.
    pub fn shift_contrast<P: Port>(m: &mut Machine<P>, steps: i8) {
        Self::set_contrast(m, RATIO, CONTRAST.saturating_add_signed(steps).min(0x3F));
    }

    pub fn set_contrast<P: Port>(m: &mut Machine<P>, ratio: u8, contrast: u8) {
        Self::command(m, &[ratio, 0x81, contrast]);
    }

    fn command<P: Port>(m: &mut Machine<P>, bytes: &[u8]) {
        Self::write(m, false, bytes);
    }

    fn write<P: Port>(m: &mut Machine<P>, picture: bool, bytes: &[u8]) {
        m.port.set(Out::RadioSelect, true);
        m.port.set(Out::LcdData, picture);
        m.port.set(Out::LcdSelect, false);
        for &byte in bytes {
            m.spi(byte);
        }
        m.port.set(Out::LcdSelect, true);
    }

    /// The glass takes the picture as the canvas holds it: 8 bands of 128 bytes.
    pub fn show<P: Port>(m: &mut Machine<P>, canvas: &Canvas) {
        for (band, bytes) in canvas.0.as_chunks::<128>().0.iter().enumerate() {
            Self::command(m, &[0xB0 | band as u8, 0x10, 0x00]);
            Self::write(m, true, bytes);
            m.service();
        }
    }
}
