//! What the buzzer plays. It has one pitch at a time, so an instrument is how the pitch and the
//! loudness move while a note lasts.

use crate::hal::{glide_hz, Note};

/// One moment of a sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wave {
    pub hz: u16,
    /// How much of each wave is high, in thousandths. Half is the loudest, and less is quieter.
    pub width: u16,
}

const FULL: u16 = 500;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Instrument {
    #[default]
    Beep,
    /// Fades away.
    Pluck,
    /// Goes a little up and down.
    Wobble,
    /// Back and forth with the next note of the key.
    Trill,
    /// Falls onto the note from an octave above.
    Zap,
    /// All the notes of a beat, one after another, too fast to count.
    Chords,
}

impl Instrument {
    const ALL: [Instrument; 6] = {
        use Instrument::*;
        [Beep, Pluck, Wobble, Trill, Zap, Chords]
    };

    /// Anything unknown is a beep.
    pub fn from_saved(n: u8) -> Instrument {
        Self::ALL.get(n as usize).copied().unwrap_or_default()
    }

    pub fn next(self) -> Instrument {
        Self::from_saved(self as u8 + 1)
    }

    pub fn label(self) -> &'static str {
        ["Beep", "Pluck", "Wobble", "Trill", "Zap", "Chords"][self as usize]
    }
}

/// How long a pluck takes to get half as wide.
const FADE_MS: u32 = 60;
/// Once up and down.
const WOBBLE_MS: u32 = 150;
/// How far it goes each way, in thousandths of the pitch.
const WOBBLE: i32 = 35;
const TRILL_MS: u32 = 45;
const ZAP_MS: u16 = 90;
const CHORD_MS: u32 = 28;

pub const NOTES_MAX: usize = 9;

/// A note, or a few that take turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sound {
    pub instrument: Instrument,
    /// The first is the main one.
    notes: [u16; NOTES_MAX],
    count: usize,
    /// It slides from here to the main note first.
    from_hz: u16,
    slide_ms: u16,
    pub ms: u16,
}

impl Sound {
    /// Any past [`NOTES_MAX`] are left out. With none it is silent.
    pub fn new(instrument: Instrument, notes: impl IntoIterator<Item = Note>, ms: u16) -> Sound {
        let mut s =
            Sound { instrument, notes: [0; NOTES_MAX], count: 0, from_hz: 0, slide_ms: 0, ms };
        for (slot, note) in s.notes.iter_mut().zip(notes) {
            *slot = note.hz();
            s.count += 1;
        }
        if s.count == 0 {
            s.ms = 0;
        }
        s
    }

    pub fn sliding(self, from: Note, slide_ms: u16) -> Sound {
        Sound { from_hz: from.hz(), slide_ms: slide_ms.min(self.ms), ..self }
    }

    /// `None` when it is over.
    pub fn wave(&self, into: u32) -> Option<Wave> {
        if into >= self.ms as u32 {
            return None;
        }
        let main = self.notes[0];
        let turn = |each_ms| self.notes[(into / each_ms) as usize % self.count.max(1)];
        let mut width = FULL;
        let hz = match self.instrument {
            _ if into < self.slide_ms as u32 => glide_hz(self.from_hz, main, into, self.slide_ms),
            Instrument::Beep | Instrument::Pluck => main,
            Instrument::Wobble => {
                // From the middle: up, down, and back.
                let quarter = WOBBLE_MS as i32 / 4;
                let at = (into % WOBBLE_MS) as i32;
                let bend = match at / quarter {
                    0 => at,
                    1 | 2 => 2 * quarter - at,
                    _ => at - WOBBLE_MS as i32,
                };
                let bend = bend.clamp(-quarter, quarter);
                (main as i32 + main as i32 * WOBBLE * bend / (1000 * quarter)) as u16
            }
            Instrument::Trill => turn(TRILL_MS),
            Instrument::Zap => glide_hz(main.saturating_mul(2), main, into, ZAP_MS),
            Instrument::Chords => turn(CHORD_MS),
        };
        if self.instrument == Instrument::Pluck {
            let whole = (FULL as u32).checked_shr(into / FADE_MS).unwrap_or(0);
            width = (whole - whole * (into % FADE_MS) / (2 * FADE_MS)) as u16;
            // Too thin to hear.
            if width < 4 {
                return None;
            }
        }
        Some(Wave { hz, width })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waves(instrument: Instrument, notes: &[Note]) -> Vec<Wave> {
        let sound = Sound::new(instrument, notes.iter().copied(), 600);
        (0..600).map_while(|ms| sound.wave(ms)).collect()
    }

    #[test]
    fn each_instrument_moves_in_its_own_way() {
        use Instrument::*;
        let notes = [Note::C7, Note::E7, Note::G7];
        let c7 = Note::C7.hz();
        let still = Wave { hz: c7, width: FULL };
        assert_eq!(waves(Beep, &notes), [still; 600]);

        let pluck = waves(Pluck, &notes);
        assert!(pluck.iter().all(|w| w.hz == c7) && (300..500).contains(&pluck.len()));
        assert!(pluck.windows(2).all(|w| w[1].width <= w[0].width));

        let wobble = waves(Wobble, &notes);
        let far = |w: &Wave| w.hz.abs_diff(c7);
        assert!((60..=74).contains(&wobble.iter().map(far).max().unwrap()));
        assert!(wobble.windows(2).all(|w| w[0].hz.abs_diff(w[1].hz) < 6), "no jumps");

        let zap = waves(Zap, &notes);
        assert_eq!((zap[0].hz, zap[90].hz, zap[599].hz), (2 * c7, c7, c7));

        for (instrument, ms) in [(Trill, TRILL_MS), (Chords, CHORD_MS)] {
            let turns = waves(instrument, &notes);
            let heard: Vec<_> = turns.iter().step_by(ms as usize).map(|w| w.hz).collect();
            assert_eq!(heard[..4], [c7, Note::E7.hz(), Note::G7.hz(), c7]);
        }
        assert!(waves(Chords, &[]).is_empty());
    }

    #[test]
    fn every_note_stays_where_the_buzzer_can_play_it() {
        for instrument in Instrument::ALL {
            for note in [Note::F6, Note::Fs8] {
                let all = waves(instrument, &[note]);
                assert!(all.iter().all(|w| (1300..12_000).contains(&w.hz) && w.width <= FULL));
            }
        }
    }
}
