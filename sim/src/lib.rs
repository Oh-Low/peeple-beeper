//! Simulated hardware, and a field of pagers that hear each other by distance.
//!
//! The desktop bench and the tests use both. There is no protocol code here.

mod field;
mod machine;

pub use field::{strength_at, Field, Unit, RANGE_FT, UNITS_MAX};
pub use machine::{Machine, Sound};
