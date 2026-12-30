use crate::fake::FakePort;
use crate::wire_test::WireTest;
use crate::*;
use beeper::hal::{Note, STORAGE_BYTES};

fn board() -> Board<FakePort> {
    Board::start(FakePort::new())
}

#[test]
fn the_glass_shows_the_canvas() {
    let mut b = board();
    assert_eq!(
        b.m.port.glass_commands,
        [0xE2, 0xA2, 0xA0, 0xC8, 0xA4, 0xA6, 0x40, 0x22, 0x81, 0x34, 0x2F, 0xAF]
    );
    b.canvas.small(3, 17, "HELLO");
    b.canvas.frame(0, 0, 128, 64);
    let want = b.canvas.0;
    b.flush();
    assert!(b.m.port.glass == want);
}

/// The commands the C version sends, from `sx1262_setup.c`.
#[test]
fn the_radio_is_set_up() {
    let want: [&[u8]; 16] = [
        &[0x80, 0x00],
        &[0x97, 0x02, 0x00, 0x02, 0x80],
        &[0x96, 0x00],
        &[0x9D, 0x01],
        &[0x89, 0x7F],
        &[0x8A, 0x01],
        &[0x86, 0x39, 0x30, 0x00, 0x00],
        &[0x98, 0xE1, 0xE9],
        &[0x95, 0x04, 0x07, 0x00, 0x01],
        &[0x8E, 0xF7, 0x04],
        &[0x8F, 0x00, 0x00],
        &[0x8B, 0x07, 0x04, 0x01, 0x00],
        &[0x8C, 0x00, 0x40, 0x00, 0xFF, 0x01, 0x00],
        &[0x08, 0x00, 0x43, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        &[0x80, 0x00],
        &[0x82, 0xFF, 0xFF, 0xFF],
    ];
    assert_eq!(board().m.port.radio.commands, want);
}

#[test]
fn a_frame_goes_out_and_the_radio_listens_again() {
    let mut b = board();
    for (whisper, power) in [(false, 21), (true, 0xF7)] {
        b.m.port.radio.commands.clear();
        b.set_whisper(whisper);
        b.send(b"hi there");
        let radio = &b.m.port.radio;
        assert_eq!(radio.sent.last().unwrap(), b"hi there");
        assert_eq!(radio.commands[1], [0x8E, power, 0x04]);
        assert_eq!(radio.commands[2], [0x8C, 0, 0x40, 0, 8, 1, 0]);
        assert_eq!(radio.commands.last().unwrap(), &[0x82, 0xFF, 0xFF, 0xFF]);
        assert!(radio.commands.contains(&vec![0x8C, 0, 0x40, 0, 0xFF, 1, 0]));
    }
}

#[test]
fn a_frame_comes_in_once() {
    let mut b = board();
    assert!(b.receive().is_none());
    let radio = &mut b.m.port.radio;
    radio.incoming = Some((b"page".to_vec(), 91));
    radio.flags = 0x0002;
    let got = b.receive().unwrap();
    assert_eq!((got.frame.as_bytes(), got.strength), (&b"page"[..], -45));
    assert!(b.receive().is_none());
    // One with a bad checksum is dropped.
    b.m.port.radio.flags = 0x0042;
    assert!(b.receive().is_none());
    assert_eq!((b.m.port.radio.flags, b.radio.damaged), (0, 1));
}

#[test]
fn a_dead_radio_does_not_stop_the_pager() {
    let mut port = FakePort::new();
    port.radio.stuck = true;
    let mut b = Board::start(port);
    b.send(b"x");
    assert!(b.receive().is_none());
    assert!(b.m.port.radio.sent.is_empty());
}

#[test]
fn the_sensors_answer() {
    let mut b = board();
    let a = b.accel().unwrap();
    assert_eq!((a.x, a.y, a.z, a.motor), (0, 0, 1000, false));
    b.vibe(100);
    let h = b.heading().unwrap();
    assert_eq!((h.tilt_deg, h.still, h.motor, h.degrees), (0, true, true, 58));
}

/// What the RP2350 board read on 2026-12-30, on the wire test's third page.
#[test]
fn the_sensors_face_the_right_way() {
    let mut b = board();
    let raw = |thousandths: [i32; 3]| thousandths.map(|n| n * 16384 / 1000);
    let mut accel = |read| {
        b.m.port.sense(raw(read), [0; 3]);
        let a = b.accel().unwrap();
        [a.x, a.y, a.z].map(|n| (n as f32 / 1000.0).round() as i32)
    };
    assert_eq!(accel([-35, -9, 996]), [0, 0, 1], "flat");
    assert_eq!(accel([-14, -1001, -18]), [0, 1, 0], "on its bottom edge");
    assert_eq!(accel([981, 3, 30]), [-1, 0, 0], "on its right edge");

    // Turning from north to east raises the heading. The marks for the two were rough.
    let mut heading = |read| {
        b.m.port.sense(raw([-35, -9, 996]), read);
        b.heading().unwrap().degrees
    };
    assert_eq!(heading([1326, -1293, -1907]), 332);
    assert_eq!(heading([938, 663, -2032]), 47);
}

#[test]
fn sounds_and_the_motor_stop_on_time_during_a_save() {
    let mut b = board();
    b.tone(Note::B7, 60);
    b.vibe(60);
    assert!(b.save(&[9; 50_000]));
    let buzzes = &b.m.port.buzzes;
    assert_eq!((buzzes[0].1.map(|w| w.hz), buzzes[1].1), (Some(Note::B7.hz()), None));
    assert!((60..110).contains(&(buzzes[1].0 - buzzes[0].0)), "{buzzes:?}");
    assert!(!b.m.motor_running());
}

#[test]
fn saves_come_back() {
    let mut b = board();
    let mut out = vec![0; STORAGE_BYTES];
    assert_eq!(b.load(&mut out), 0);
    for len in [1, 255, 256, 257, 5000, STORAGE_BYTES, 12, 0] {
        let bytes: Vec<u8> = (0..len).map(|i| (i * 7 + len) as u8).collect();
        assert!(b.save(&bytes));
        assert_eq!(b.load(&mut out), len);
        assert!(out[..len] == bytes);
    }
    assert!(!b.save(&vec![0; STORAGE_BYTES + 1]));
}

#[test]
fn the_gps_sets_the_clock_and_the_place() {
    let mut b = board();
    let line = "$GNRMC,123519.00,A,4807.0380,N,01131.0000,E,0.0,0.0,230326,,,A*";
    let sum = line[1..line.len() - 1].bytes().fold(0, |a, b| a ^ b);
    b.m.port.gps.extend(format!("{line}{sum:02X}\r\n").bytes());
    b.m.service();
    assert_eq!(b.clock().time, Some((12, 35)));
    assert!(b.gps_fix().is_some());
    b.gps_power(false);
    assert!(b.gps_fix().is_none() && !b.m.port.gps_on);
    b.gps_power(true);
    assert!(b.gps_fix().is_none());
}

#[test]
fn the_pager_starts() {
    let mut b = board();
    let mut beeper = Box::new(Beeper::new());
    let blank = b.m.port.glass;
    for _ in 0..2000 {
        b.step(&mut beeper);
        b.m.port.time_us.set(b.m.port.time_us.get() + 1000);
    }
    assert!(b.m.port.glass != blank && b.m.port.glass.iter().any(|&x| x != 0));
    assert_eq!(b.battery().unwrap().percent, 60);
}

fn print(glass: &[u8; 1024]) {
    for y in (0..64).step_by(2) {
        let at = |x: usize, y: usize| glass[y / 8 * 128 + x] >> (y % 8) & 1;
        let row: String = (0..128)
            .map(|x| [' ', '▀', '▄', '█'][(at(x, y) | at(x, y + 1) << 1) as usize])
            .collect();
        println!("{row}");
    }
}

/// To look at it: `cargo test -p board wire_test -- --nocapture`.
#[test]
fn the_wire_test_runs() {
    let mut t = WireTest::start(FakePort::new());
    let run = |t: &mut WireTest<FakePort>| {
        for _ in 0..1500 {
            t.step();
            t.m.port.time_us.set(t.m.port.time_us.get() + 1000);
        }
        print(&t.m.port.glass);
    };
    run(&mut t);
    assert!(t.m.port.radio.sent.is_empty(), "it only sends when asked");

    let mut switches = Inputs::new();
    let mut press = |t: &mut WireTest<FakePort>, press, back| {
        for now in 0..100 {
            let held = (30..60).contains(&now);
            let s = Switches { a: true, b: true, press: !(held && press), back: !(held && back) };
            switches.sample(now, s, &t.m.port.inputs);
        }
    };
    press(&mut t, false, true);
    run(&mut t);
    assert_eq!(t.m.port.radio.sent, [[0x50, 0x42, 1, 0], [0x50, 0x42, 1, 1]]);
    press(&mut t, true, false);
    run(&mut t);
}

/// Sensors that sit a quarter turn around, on a board that pulls the compass by (150, -80).
#[test]
fn the_calibration_page_lists_what_it_read() {
    const G: i32 = 16384;
    let mut t = WireTest::start(FakePort::new());
    let mut switches = Inputs::new();
    let mut tap = |t: &mut WireTest<FakePort>, back: bool| {
        for now in 0..100 {
            let held = (30..60).contains(&now);
            let s = Switches { a: true, b: true, press: !held || back, back: !(held && back) };
            switches.sample(now, s, &t.m.port.inputs);
        }
    };
    let run = |t: &mut WireTest<FakePort>, ms: u32| {
        let until = t.m.now() + ms;
        while t.m.now() < until {
            t.step();
            t.m.port.time_us.set(t.m.port.time_us.get() + 1000);
        }
    };
    let compass = |degrees: i32| {
        let (sin, cos) = (degrees as f64).to_radians().sin_cos();
        [(700.0 * cos) as i32 + 150, (700.0 * sin) as i32 - 80, 400]
    };
    let (flat, up, side) = ([0, 0, G], [G, 0, 0], [0, G, 0]);

    tap(&mut t, false);
    run(&mut t, 10);
    tap(&mut t, false);
    run(&mut t, 300);
    print(&t.m.port.glass);

    // A step that moves is not taken.
    tap(&mut t, false);
    t.m.port.sense(flat, compass(0));
    run(&mut t, 1300);
    t.m.port.sense([G / 4, 0, G], compass(0));
    run(&mut t, 1000);
    print(&t.m.port.glass);
    assert_eq!(t.calibration.step, 0);

    for (i, tilt) in [flat, up, side].into_iter().enumerate() {
        t.m.port.sense(tilt, compass(0));
        tap(&mut t, false);
        run(&mut t, 3000);
        assert_eq!((t.calibration.step, t.calibration.tilts[i]), (i + 1, tilt));
    }
    // Still on its edge, so the compass does not count yet.
    tap(&mut t, false);
    run(&mut t, 100);
    assert!(t.calibration.step == 3 && t.calibration.circles.is_none());
    for degrees in (0..720).step_by(5) {
        t.m.port.sense(flat, compass(degrees));
        run(&mut t, 40);
    }
    run(&mut t, 250);
    print(&t.m.port.glass);
    assert_eq!(t.calibration.circles, Some([(-550, 850), (-780, 620)]));
    // Lifting it off the table changes nothing.
    t.m.port.sense(up, [5000; 3]);
    run(&mut t, 100);
    assert_eq!(t.calibration.circles, Some([(-550, 850), (-780, 620)]));
    tap(&mut t, false);
    run(&mut t, 10);

    for degrees in [0, 90] {
        t.m.port.sense(flat, compass(degrees));
        tap(&mut t, false);
        run(&mut t, 3000);
    }
    print(&t.m.port.glass);
    assert_eq!(t.calibration.compasses[4..], [[850, -80, 400], [150, 620, 400]]);

    // Back undoes one step, and a press on the last page goes to the first.
    tap(&mut t, true);
    run(&mut t, 10);
    assert_eq!(t.calibration.step, 5);
    tap(&mut t, false);
    run(&mut t, 3000);
    tap(&mut t, false);
    run(&mut t, 10);
    assert!(t.view == crate::wire_test::View::Parts);
    assert!(t.m.port.radio.sent.is_empty());
}
