//! The Peeple Beeper, with no hardware in it.
//!
//! [`Beeper`] is the whole pager. A machine gives it a [`hal::Hal`] and calls [`Beeper::tick`]
//! over and over. `docs/master-document.md` says how everything here is meant to behave.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

pub mod art;
mod beeper;
pub mod canvas;
pub mod contacts;
mod font;
pub mod games;
pub mod gps;
pub mod hal;
pub mod mascots;
mod motion;
pub mod radio;
pub mod sketches;
pub mod sound;
mod store;
pub mod ui;
pub mod util;

pub use beeper::{Beeper, Link};
