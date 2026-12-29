//! Unpacks deflate, which is how PNG files are packed (RFC 1951).

struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn bit(&mut self) -> Option<usize> {
        let bit = *self.bytes.get(self.at / 8)? >> (self.at % 8) & 1;
        self.at += 1;
        Some(bit as usize)
    }

    /// Lowest bit first.
    fn number(&mut self, bits: usize) -> Option<usize> {
        (0..bits).try_fold(0, |n, i| Some(n | self.bit()? << i))
    }
}

/// Codes of different lengths. Within a length they count up in the order of what they mean.
struct Codes {
    /// How many there are of each length.
    counts: [usize; 16],
    meanings: Vec<usize>,
}

impl Codes {
    fn new(lengths: &[usize]) -> Codes {
        let mut counts = [0; 16];
        for &len in lengths.iter().filter(|&&len| len > 0) {
            counts[len] += 1;
        }
        let mut meanings: Vec<usize> = (0..lengths.len()).filter(|&i| lengths[i] > 0).collect();
        meanings.sort_by_key(|&i| lengths[i]);
        Codes { counts, meanings }
    }

    fn read(&self, bits: &mut Bits) -> Option<usize> {
        let (mut code, mut first, mut index) = (0, 0, 0);
        for count in &self.counts[1..] {
            code |= bits.bit()?;
            if code < first + count {
                return self.meanings.get(index + code - first).copied();
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}

/// `None` if it is damaged.
pub fn inflate(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut bits = Bits { bytes, at: 0 };
    let mut out = vec![];
    loop {
        let last = bits.bit()? == 1;
        match bits.number(2)? {
            0 => {
                let at = bits.at.div_ceil(8);
                let len = u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?) as usize;
                out.extend_from_slice(bytes.get(at + 4..at + 4 + len)?);
                bits.at = (at + 4 + len) * 8;
            }
            1 => {
                let len = |i| match i {
                    0..=143 => 8,
                    144..=255 => 9,
                    256..=279 => 7,
                    _ => 8,
                };
                let lengths: Vec<usize> = (0..288).map(len).collect();
                block(&mut bits, &Codes::new(&lengths), &Codes::new(&[5; 30]), &mut out)?;
            }
            2 => {
                let (letters, distances) = tables(&mut bits)?;
                block(&mut bits, &letters, &distances, &mut out)?;
            }
            _ => return None,
        }
        if last {
            return Some(out);
        }
    }
}

/// The codes of a block that brings its own. Their lengths are packed too.
fn tables(bits: &mut Bits) -> Option<(Codes, Codes)> {
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let letters = bits.number(5)? + 257;
    let distances = bits.number(5)? + 1;
    let given = bits.number(4)? + 4;
    let mut lengths = [0; 19];
    for &i in &ORDER[..given] {
        lengths[i] = bits.number(3)?;
    }
    let codes = Codes::new(&lengths);
    let mut lengths = vec![];
    while lengths.len() < letters + distances {
        let (value, times) = match codes.read(bits)? {
            16 => (*lengths.last()?, 3 + bits.number(2)?),
            17 => (0, 3 + bits.number(3)?),
            18 => (0, 11 + bits.number(7)?),
            len => (len, 1),
        };
        lengths.extend(std::iter::repeat_n(value, times));
    }
    let (a, b) = lengths.split_at(letters);
    Some((Codes::new(a), Codes::new(b)))
}

/// Bytes, and copies of what came before.
fn block(bits: &mut Bits, letters: &Codes, distances: &Codes, out: &mut Vec<u8>) -> Option<()> {
    loop {
        match letters.read(bits)? {
            byte @ 0..=255 => out.push(byte as u8),
            256 => return Some(()),
            code => {
                let len = match code - 257 {
                    n @ 0..=7 => 3 + n,
                    28 => 258,
                    n @ 8..=27 => 3 + stretch(bits, n, 4)?,
                    _ => return None,
                };
                let back = match distances.read(bits)? {
                    n @ 0..=3 => 1 + n,
                    n @ 4..=29 => 1 + stretch(bits, n, 2)?,
                    _ => return None,
                };
                let from = out.len().checked_sub(back)?;
                for i in from..from + len {
                    out.push(out[i]);
                }
            }
        }
    }
}

/// Larger sizes share a code, `group` codes to each doubling, and more bits say which it is.
fn stretch(bits: &mut Bits, code: usize, group: usize) -> Option<usize> {
    let more = code / group - 1;
    Some(((group + code % group) << more) + bits.number(more)?)
}
