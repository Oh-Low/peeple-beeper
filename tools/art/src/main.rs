//! Turns black-and-white PNG pictures into `core/src/art.rs`.
//!
//! Dark is ink. Light, and anything mostly see-through, is paper.
//!
//! ```text
//! art badge.png                    print the picture
//! art --write badge.png            add it to core/src/art.rs as BADGE, or replace it
//! art --write --name STAR a.png    under another name
//! art --invert light-on-dark.png
//! art --write --mascots            all the Beeple, from art/mascots/
//! ```

mod inflate;
mod png;

use png::Image;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const ART: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../core/src/art.rs");
const MASCOTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../art/mascots");
const MASCOT_SIZE: usize = 64;

/// Their files, and what the pager calls them. A new one also needs a row at the end of
/// `core/src/mascots.rs`, for its name on the screen.
const KNOWN: [(&str, &str); 13] = [
    ("Voidfarers V1.png", "VOIDFARERS"),
    ("OctoHat.png", "OCTOHAT"),
    ("camnon.png", "CAMNON"),
    ("Vibey Eye V2.png", "VIBEY_EYE"),
    ("Alleycat v1.png", "ALLEYCAT"),
    ("Beep and silent bop.png", "BEEPBOP"),
    ("Dino.png", "DINO"),
    ("Midge the Smidge.png", "MIDGE"),
    ("Oscar.png", "OSCAR"),
    ("Robort v2.png", "ROBOT"),
    ("Spooder.png", "SPOODER"),
    ("TEEF.png", "TEEF"),
    ("Starlina.png", "STARLINA"),
];

/// Rows to leave off the top of a mascot. The others start at the top left.
const SKIP_ROWS: [(&str, usize); 1] = [("Vibey Eye V2.png", 3)];

/// In the screen's format: 8 stacked pixels to a byte, the top one in the lowest bit.
struct Picture {
    name: String,
    width: usize,
    height: usize,
    bits: Vec<u8>,
}

impl Picture {
    fn new(name: String, image: &Image, invert: bool) -> Picture {
        let (width, height) = (image.width, image.height);
        let mut bits = vec![0; width * height.div_ceil(8)];
        for y in 0..height {
            for x in 0..width {
                let [r, g, b, a] = image.pixel(x, y).map(u32::from);
                let dark = (r + g + b) / 3 < 128;
                if a >= 128 && dark != invert {
                    bits[y / 8 * width + x] |= 1 << (y % 8);
                }
            }
        }
        Picture { name, width, height, bits }
    }

    fn start(&self) -> String {
        format!("#[rustfmt::skip]\npub static {}: Picture = ", self.name)
    }

    fn source(&self) -> String {
        let rows: String = self
            .bits
            .chunks(16)
            .map(|row| {
                let row: Vec<String> = row.iter().map(|b| format!("0x{b:02x}")).collect();
                format!("        {},\n", row.join(", "))
            })
            .collect();
        format!(
            "{}Picture {{\n    width: {},\n    height: {},\n    bits: &[\n{rows}    ],\n}};\n",
            self.start(),
            self.width,
            self.height,
        )
    }

    /// Replaces the picture of this name, or goes at the end.
    fn put_in(&self, art: &mut String) {
        const END: &str = "\n};\n";
        match art.find(&self.start()) {
            Some(from) => {
                let to = art[from..].find(END).map_or(art.len(), |n| from + n + END.len());
                art.replace_range(from..to, &self.source());
            }
            None => *art = format!("{}\n\n{}", art.trim_end(), self.source()),
        }
    }
}

fn name_for(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let words: Vec<String> = stem
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_uppercase)
        .collect();
    let name = words.join("_");
    // A name cannot start with a digit.
    if name.starts_with(|c: char| c.is_ascii_alphabetic()) { name } else { format!("ART_{name}") }
}

/// The Beeple whose files are here. Any other file is named, since the order of the Beeple is
/// part of what pagers send each other, and a person has to choose it.
fn mascots() -> Result<Vec<Picture>, String> {
    let folder = std::fs::read_dir(MASCOTS).map_err(|e| format!("{MASCOTS}: {e}"))?;
    let mut files: Vec<PathBuf> = folder.flatten().map(|entry| entry.path()).collect();
    files.retain(|path| path.extension().is_some_and(|e| e == "png"));
    files.sort();
    let mut found = vec![];
    for path in &files {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let Some((_, name)) = KNOWN.iter().find(|(known, _)| *known == file) else {
            println!("{file} is not one of the pager's Beeple, so it was left out");
            continue;
        };
        let image = png::read(path)?;
        let skip = SKIP_ROWS.iter().find(|(known, _)| *known == file).map_or(0, |&(_, n)| n);
        let invert = image.has_dark_edges();
        let image = image.window(skip, MASCOT_SIZE);
        found.push(Picture::new(name.to_string(), &image, invert));
    }
    for (file, name) in KNOWN {
        if !found.iter().any(|p| p.name == name) {
            println!("{file} is missing, so {name} stays as it was");
        }
    }
    Ok(found)
}

fn run() -> Result<(), String> {
    let (mut write, mut invert, mut all_mascots, mut name) = (false, false, false, None);
    let mut files: Vec<PathBuf> = vec![];
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match &arg[..] {
            "--write" => write = true,
            "--invert" => invert = true,
            "--mascots" => all_mascots = true,
            "--name" => name = Some(args.next().ok_or("--name needs a name")?),
            other if other.starts_with("--") => return Err(format!("{other} is not an option")),
            _ => files.push(arg.into()),
        }
    }
    if files.is_empty() && !all_mascots {
        return Err("usage: art [--write] [--invert] [--name NAME] PICTURE.png... | --mascots".into());
    }
    if name.is_some() && files.len() != 1 {
        return Err("--name is for one picture".into());
    }

    let mut pictures = if all_mascots { mascots()? } else { vec![] };
    for path in &files {
        let name = name_for(name.as_deref().map_or(path, Path::new));
        pictures.push(Picture::new(name, &png::read(path)?, invert));
    }
    if !write {
        for picture in &pictures {
            println!("{}", picture.source());
        }
        return Ok(());
    }
    let mut art = std::fs::read_to_string(ART).map_err(|e| format!("{ART}: {e}"))?;
    for picture in &pictures {
        picture.put_in(&mut art);
        println!("{} {}x{}", picture.name, picture.width, picture.height);
    }
    std::fs::write(ART, art).map_err(|e| format!("{ART}: {e}"))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("art: {why}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each Beeple in the pager is what its file says. This also reads real PNG files.
    #[test]
    fn the_pager_has_the_current_pictures() {
        let art = std::fs::read_to_string(ART).unwrap();
        let found = mascots().unwrap();
        assert!(found.len() >= 11);
        for picture in found {
            assert!(art.contains(&picture.source()), "{} is out of date", picture.name);
        }
    }

    #[test]
    fn pictures_are_added_and_replaced() {
        let picture = |name: &str, bits| Picture { name: name.into(), width: 2, height: 8, bits };
        let mut art = "// Top.\n".to_string();
        picture("A", vec![1, 2]).put_in(&mut art);
        picture("B", vec![3, 4]).put_in(&mut art);
        picture("A", vec![5, 6]).put_in(&mut art);
        let a = art.find("0x05, 0x06").unwrap();
        assert!(a < art.find("0x03, 0x04").unwrap() && !art.contains("0x01"));
        assert_eq!(art.matches("pub static").count(), 2);
    }

    #[test]
    fn names() {
        assert_eq!(name_for(Path::new("a/vibey eye.png")), "VIBEY_EYE");
        assert_eq!(name_for(Path::new("8ball.png")), "ART_8BALL");
    }
}
