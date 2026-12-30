//! On the Feather, the pager's own data leaves about 64 KB for the stack. Run it the way the
//! board does with much less than that. Too little ends the whole test program.
//!
//! Only a release build says anything about the board: `cargo test --release -p sim --test stack`.

use beeper::canvas::Edge;
use beeper::gps::Offset;
use beeper::hal::{Knob, WallClock};
use sim::Field;

const STACK: usize = 32 * 1024;
const NOON: WallClock = WallClock { time: Some((12, 0)), date: None };

#[test]
#[cfg_attr(debug_assertions, ignore = "needs --release")]
fn the_pager_needs_little_stack() {
    let mut field = Field::default();
    for (name, east) in [("A", 0), ("B", 75), ("C", 150)] {
        field.add_stranger(name, Offset { north: 0, east }, |_| Vec::new());
    }
    field.introduce_all();
    let field = Box::new(field);
    std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || walk(field))
        .unwrap()
        .join()
        .unwrap();
}

/// Turns and presses at random, long enough to have been everywhere.
#[allow(clippy::boxed_local, reason = "on the stack is what this must avoid")]
fn walk(mut field: Box<Field>) {
    let mut dice: u32 = 0x2545_F491;
    for step in 0..120_000u32 {
        for i in 0..field.units.len() {
            dice ^= dice << 13;
            dice ^= dice >> 17;
            dice ^= dice << 5;
            let machine = &mut field.units[i].machine;
            match dice >> 24 {
                0..=9 => machine.push_knob(Knob::Clockwise),
                10..=14 => machine.push_knob(Knob::CounterClockwise),
                15..=22 => machine.push_knob(Knob::Press),
                23..=26 => machine.push_knob(Knob::Release),
                27 => machine.push_back(),
                28 if step % 64 == 0 => machine.up = Some(Edge::Left),
                29 if step % 64 == 0 => machine.up = Some(Edge::Right),
                30 if step % 64 == 0 => machine.up = Some(Edge::Top),
                _ => {}
            }
            field.tick(i, step * 16, NOON);
        }
        // Forgetting everything builds it all again.
        if step % 30_000 == 29_999 {
            let unit = &mut field.units[0];
            unit.beeper.reset(&mut unit.machine);
        }
    }
}
