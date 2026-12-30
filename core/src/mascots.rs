//! The Beeple. Their order is part of the radio protocol and the saved data, so add new ones at
//! the end.

use crate::art;
use crate::canvas::Picture;

pub struct Mascot {
    pub name: &'static str,
    pub picture: &'static Picture,
}

pub const COUNT: usize = 13;

pub static ALL: [Mascot; COUNT] = [
    Mascot { name: "Voidfarer", picture: &art::VOIDFARERS },
    Mascot { name: "Octohat", picture: &art::OCTOHAT },
    Mascot { name: "Camnon", picture: &art::CAMNON },
    Mascot { name: "Vibey Eye", picture: &art::VIBEY_EYE },
    Mascot { name: "Alleycat", picture: &art::ALLEYCAT },
    Mascot { name: "Beep Bop", picture: &art::BEEPBOP },
    Mascot { name: "Dino", picture: &art::DINO },
    Mascot { name: "Midge", picture: &art::MIDGE },
    Mascot { name: "Oscar", picture: &art::OSCAR },
    Mascot { name: "Robort v2", picture: &art::ROBOT },
    Mascot { name: "Spooder", picture: &art::SPOODER },
    Mascot { name: "Teef", picture: &art::TEEF },
    Mascot { name: "Starlina", picture: &art::STARLINA },
];
