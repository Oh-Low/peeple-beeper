//! Reads PNG files, all but interlaced ones and 16-bit colour.

use crate::inflate::inflate;
use std::path::Path;

pub struct Image {
    pub width: usize,
    pub height: usize,
    /// Red, green, blue, and how solid it is.
    pixels: Vec<[u8; 4]>,
}

impl Image {
    pub fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        self.pixels[y * self.width + x]
    }

    /// A square of it, from the left edge. What is past the edges has the colour of the corner.
    pub fn window(&self, top: usize, size: usize) -> Image {
        let at = |i: usize| {
            let (x, y) = (i % size, top + i / size);
            if x < self.width && y < self.height { self.pixel(x, y) } else { self.pixels[0] }
        };
        Image { width: size, height: size, pixels: (0..size * size).map(at).collect() }
    }

    /// Light on dark, going by the pixels around the edge.
    pub fn has_dark_edges(&self) -> bool {
        let (right, bottom) = (self.width - 1, self.height - 1);
        let across = (0..self.width).flat_map(|x| [(x, 0), (x, bottom)]);
        let down = (0..self.height).flat_map(|y| [(0, y), (right, y)]);
        let edge: Vec<u32> = across
            .chain(down)
            .map(|(x, y)| match self.pixel(x, y).map(u32::from) {
                [_, _, _, a] if a < 128 => 255,
                [r, g, b, _] => (r + g + b) / 3,
            })
            .collect();
        edge.iter().sum::<u32>() < 128 * edge.len() as u32
    }
}

pub fn read(path: &Path) -> Result<Image, String> {
    let file = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    decode(&file).map_err(|why| format!("{}: {why}", path.display()))
}

fn decode(file: &[u8]) -> Result<Image, String> {
    const CUT_SHORT: &str = "the file is cut short";
    let mut rest = file.strip_prefix(b"\x89PNG\r\n\x1a\n").ok_or("not a PNG")?;
    let (mut head, mut palette, mut clear, mut packed) = (&[][..], &[][..], &[][..], vec![]);
    while let Some((len, after)) = rest.split_first_chunk() {
        let len = u32::from_be_bytes(*len) as usize;
        let kind = after.get(..4).ok_or(CUT_SHORT)?;
        let data = after.get(4..4 + len).ok_or(CUT_SHORT)?;
        match kind {
            b"IHDR" => head = data,
            b"PLTE" => palette = data,
            b"tRNS" => clear = data,
            b"IDAT" => packed.extend_from_slice(data),
            _ => {}
        }
        rest = after.get(8 + len..).unwrap_or(&[]);
    }
    let [w0, w1, w2, w3, h0, h1, h2, h3, depth, colour, _, _, interlaced] = *head else {
        return Err("it has no size".into());
    };
    let size = |bytes| u32::from_be_bytes(bytes) as usize;
    let (width, height) = (size([w0, w1, w2, w3]), size([h0, h1, h2, h3]));
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(format!("{width} by {height} is not a size for this"));
    }
    if interlaced != 0 {
        return Err("save it without interlacing".into());
    }
    if !matches!(depth, 1 | 2 | 4 | 8) {
        return Err(format!("save it with 8 bits a colour, not {depth}"));
    }
    let channels = match colour {
        0 | 3 => 1,
        4 => 2,
        2 => 3,
        6 => 4,
        _ => return Err(format!("colour type {colour} is not a real one")),
    };

    let depth = depth as usize;
    let row_len = (width * channels * depth).div_ceil(8);
    // The first two bytes only say how it was packed.
    let mut data = inflate(packed.get(2..).ok_or(CUT_SHORT)?).ok_or("the picture is damaged")?;
    if data.len() < (row_len + 1) * height {
        return Err(CUT_SHORT.into());
    }
    unfilter(&mut data, row_len, (channels * depth).div_ceil(8))?;

    let top = (1u32 << depth) - 1;
    let mut pixels = Vec::with_capacity(width * height);
    for row in data.chunks_exact(row_len + 1).take(height).map(|row| &row[1..]) {
        let raw = |i: usize| {
            let bit = i * depth;
            row[bit / 8] as u32 >> (8 - depth - bit % 8) & top
        };
        let sample = |i: usize| (raw(i) * 255 / top) as u8;
        // One colour can be marked as clear.
        let is_clear = |x: usize| {
            clear.len() >= 2 * channels
                && (0..channels).all(|c| {
                    raw(x * channels + c) == u16::from_be_bytes([clear[2 * c], clear[2 * c + 1]]) as u32
                })
        };
        for x in 0..width {
            let i = x * channels;
            pixels.push(match colour {
                3 => {
                    let i = raw(x) as usize;
                    let rgb = palette.get(3 * i..3 * i + 3).ok_or("a colour is missing")?;
                    [rgb[0], rgb[1], rgb[2], clear.get(i).copied().unwrap_or(255)]
                }
                0 => [sample(i), sample(i), sample(i), if is_clear(x) { 0 } else { 255 }],
                4 => [sample(i), sample(i), sample(i), sample(i + 1)],
                2 => {
                    let a = if is_clear(x) { 0 } else { 255 };
                    [sample(i), sample(i + 1), sample(i + 2), a]
                }
                _ => [sample(i), sample(i + 1), sample(i + 2), sample(i + 3)],
            });
        }
    }
    Ok(Image { width, height, pixels })
}

/// Each row starts with how it was changed to pack better. This changes them back.
fn unfilter(data: &mut [u8], row_len: usize, step: usize) -> Result<(), String> {
    let mut above = vec![0; row_len];
    for row in data.chunks_exact_mut(row_len + 1) {
        let (filter, row) = row.split_first_mut().unwrap();
        for x in 0..row_len {
            let left = if x >= step { row[x - step] } else { 0 };
            let corner = if x >= step { above[x - step] } else { 0 };
            let guess = match *filter {
                0 => 0,
                1 => left,
                2 => above[x],
                3 => ((left as u16 + above[x] as u16) / 2) as u8,
                4 => closest(left, above[x], corner),
                other => return Err(format!("row filter {other} is not a real one")),
            };
            row[x] = row[x].wrapping_add(guess);
        }
        above.copy_from_slice(row);
    }
    Ok(())
}

fn closest(left: u8, above: u8, corner: u8) -> u8 {
    let (a, b, c) = (left as i32, above as i32, corner as i32);
    let guess = a + b - c;
    let (from_a, from_b, from_c) = ((guess - a).abs(), (guess - b).abs(), (guess - c).abs());
    if from_a <= from_b && from_a <= from_c {
        left
    } else if from_b <= from_c {
        above
    } else {
        corner
    }
}
