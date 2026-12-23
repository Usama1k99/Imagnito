//! Checks every format against what the original Python programs wrote.

use imagnito_core::picit::{self, Chance, Picture};
use imagnito_core::scramble::{self, Version};
use imagnito_core::steganos::{self, Level, Shape, Signature};
use imagnito_core::{Error, Key};
use sha2::{Digest, Sha256};

const SIGNATURE: Signature = Signature { text: "Stand-In-Signature-For-Tests", prefix: "StandInPrefix" };

struct Case {
    key: Key,
    text: String,
    fields: Vec<&'static str>,
}

impl Case {
    fn number(&self, index: usize) -> usize {
        self.fields[index].parse().unwrap()
    }
}

fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect()
}

fn cases(kind: &str) -> Vec<Case> {
    let text = |hex| String::from_utf8(unhex(hex)).unwrap();
    let cases: Vec<Case> = include_str!("fixtures/golden.txt")
        .lines()
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .filter(|f| f[0] == kind)
        .map(|f| Case { key: Key::parse(&text(f[1])).unwrap(), text: text(f[2]), fields: f[3..].to_vec() })
        .collect();
    assert!(!cases.is_empty());
    cases
}

fn sha(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 7 + (i >> 8) * 13) as u8).collect()
}

#[test]
fn scramble_matches() {
    for (kind, version) in [("scramble", Version::Current), ("scramble-6", Version::V6)] {
        for case in cases(kind) {
            let original = pattern(case.number(0) * case.number(1) * 3);
            let mut data = original.clone();
            scramble::encrypt(&mut data, &case.key, version);
            assert_eq!(sha(&data), case.fields[2], "{kind} {:?}", case.key);
            scramble::decrypt(&mut data, &case.key, version);
            assert!(data == original);
        }
    }
}

#[test]
fn steganos_matches() {
    for case in cases("steganos") {
        let (width, height) = (case.number(0), case.number(1));
        let level = [Level::KeyInside, Level::Unchecked, Level::Checked][case.number(2)];
        let vertical = case.fields[3] == "0";
        let shape = Shape { width, height, channels: 3 };
        let mut data = pattern(width * height * 3);
        let hidden = steganos::hide(&mut data, shape, &case.text, &case.key, level, SIGNATURE, vertical);
        if case.fields[4] == "too-long" {
            assert!(matches!(hidden, Err(Error::TooLong { .. })));
            continue;
        }
        hidden.unwrap();
        assert_eq!(sha(&data), case.fields[4]);

        let found = steganos::find(&data, shape, SIGNATURE).unwrap();
        assert_eq!(found.level, level);
        let revealed = found.clone().reveal(Some(&case.key), SIGNATURE).unwrap();
        assert_eq!((revealed.text, revealed.verified), (case.text, true));
        let wrong = found.reveal(Some(&Key::parse("wrong").unwrap()), SIGNATURE);
        match level {
            Level::KeyInside => assert!(wrong.unwrap().verified),
            Level::Unchecked => assert!(!wrong.unwrap().verified),
            Level::Checked => assert_eq!(wrong, Err(Error::WrongKey)),
        }
    }
}

#[test]
fn picit_matches() {
    for case in cases("picit") {
        let chance = Chance { vertical: case.fields[0] == "0", filler: 99 };
        let picture = picit::create(&case.text, &case.key, chance).unwrap();
        assert_eq!(picture.side, case.number(1));
        assert_eq!(sha(&picture.rgb), case.fields[2], "{:?}", case.key);
        assert!(picit::find_old(&picture).is_none());
        for turn in 0..4 {
            let read = picit::read(&turned(&picture, turn), &case.key).unwrap();
            assert_eq!(read.text, case.text);
        }
        let wrong = picit::read(&picture, &Key::parse("wrong").unwrap());
        assert_eq!(wrong, Err(Error::NotPicIt));
    }
}

#[test]
fn old_picit_is_read() {
    for case in cases("picit-old") {
        let picture = Picture { side: case.number(2), rgb: unhex(case.fields[3]) };
        for turn in 0..4 {
            let old = picit::find_old(&turned(&picture, turn)).unwrap();
            assert_eq!(old.needs_key(), case.fields[0] != "0");
            assert_eq!(old.clone().read(Some(&case.key)).unwrap().text, case.text);
            let wrong = old.read(Some(&Key::parse("wrong").unwrap()));
            match case.fields[0] {
                "0" => assert!(wrong.unwrap().verified),
                "1" => assert!(!wrong.unwrap().verified),
                _ => assert_eq!(wrong, Err(Error::WrongKey)),
            }
        }
    }
}

#[test]
fn damaged_old_picit_is_not_mistaken_for_text() {
    for case in cases("picit-old").iter().filter(|c| c.fields[0] == "0") {
        let mut picture = Picture { side: case.number(2), rgb: unhex(case.fields[3]) };
        // The first pixel is the length. One less cuts off the end of the signature.
        picture.rgb[2] -= 1;
        assert!(picit::find_old(&picture).is_none());
    }
}

/// Turned clockwise by some quarters.
fn turned(picture: &Picture, quarters: usize) -> Picture {
    let side = picture.side;
    (0..quarters).fold(picture.clone(), |p, _| {
        let at = |x: usize, y: usize| (y * side + x) * 3;
        let rgb = (0..side * side)
            .flat_map(|i| {
                let from = at(i / side, side - 1 - i % side);
                [p.rgb[from], p.rgb[from + 1], p.rgb[from + 2]]
            })
            .collect();
        Picture { side, rgb }
    })
}

/// A drawing-like picture: smooth areas, edges and a little grain.
fn drawing(width: usize, height: usize) -> Vec<u8> {
    let pixel = |x: usize, y: usize| {
        let base = if (x / 40 + y / 30).is_multiple_of(2) { 200 } else { 40 };
        [0, 1, 2].map(|c| (base + x * (c + 1) / 16 % 50 + (x * 31 + y * 17) % 5) as u8)
    };
    (0..height).flat_map(|y| (0..width).flat_map(move |x| pixel(x, y))).collect()
}

#[test]
fn decrypt_any_picks_the_version_and_notices_a_wrong_key() {
    let (key, wrong) = (Key::parse("right").unwrap(), Key::parse("Right").unwrap());
    let original = drawing(320, 200);
    assert!(!scramble::looks_scrambled(&original, 320));
    for version in [Version::Current, Version::V6] {
        let mut data = original.clone();
        scramble::encrypt(&mut data, &key, version);
        assert!(scramble::looks_scrambled(&data, 320));
        let mut opened = data.clone();
        let result = scramble::decrypt_any(&mut opened, 320, &key);
        assert_eq!((result.version, result.suspicious), (version, false));
        assert!(opened == original);
        assert!(scramble::decrypt_any(&mut data, 320, &wrong).suspicious);
    }
}

#[test]
fn text_the_originals_garbled_now_survives() {
    let key = Key::parse("key").unwrap();
    let text = "سلام, नमस्ते, 日本, 👋🏽";
    for vertical in [true, false] {
        let picture = picit::create(text, &key, Chance { vertical, filler: 0 }).unwrap();
        assert_eq!(picit::read(&picture, &key).unwrap().text, text);
    }
    let shape = Shape { width: 60, height: 40, channels: 4 };
    let original = pattern(60 * 40 * 4);
    let mut data = original.clone();
    steganos::hide(&mut data, shape, text, &key, Level::Checked, SIGNATURE, true).unwrap();
    assert!(data.iter().zip(&original).all(|(a, b)| a.abs_diff(*b) <= 1));
    assert!(data.iter().zip(&original).skip(3).step_by(4).all(|(a, b)| a == b), "transparency changed");
    let found = steganos::find(&data, shape, SIGNATURE).unwrap();
    assert_eq!(found.reveal(Some(&key), SIGNATURE).unwrap().text, text);
}

#[test]
fn steganos_fills_a_picture_exactly() {
    let key = Key::parse("[12, 34]").unwrap();
    for level in [Level::KeyInside, Level::Checked] {
        for (width, height) in [(31, 17), (17, 31), (20, 20), (400, 1)] {
            let shape = Shape { width, height, channels: 3 };
            let room = steganos::capacity(shape, &key, level, SIGNATURE);
            let mut data = pattern(width * height * 3);
            let text = "x".repeat(room);
            steganos::hide(&mut data, shape, &text, &key, level, SIGNATURE, false).unwrap();
            let found = steganos::find(&data, shape, SIGNATURE).unwrap();
            assert_eq!(found.reveal(Some(&key), SIGNATURE).unwrap().text, text);
            let longer = steganos::hide(&mut data, shape, &(text + "x"), &key, level, SIGNATURE, false);
            assert_eq!(longer, Err(Error::TooLong { needed: room + 1, available: room }));
        }
    }
}

#[test]
fn nothing_is_found_in_ordinary_pictures() {
    for (width, height) in [(1, 1), (2, 2), (3, 3), (90, 90), (64, 200)] {
        for seed in 0..40usize {
            let mut state = seed as u64 + 1;
            let rgb: Vec<u8> = (0..width * height * 3)
                .map(|_| {
                    state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    if seed == 0 { 0 } else { (state >> 56) as u8 }
                })
                .collect();
            let shape = Shape { width, height, channels: 3 };
            assert_eq!(steganos::find(&rgb, shape, SIGNATURE).unwrap_err(), Error::NotSteganos);
            if width == height {
                let picture = Picture { side: width, rgb };
                assert!(picit::find_old(&picture).is_none());
                assert_eq!(picit::read(&picture, &Key::parse("k").unwrap()), Err(Error::NotPicIt));
            }
        }
    }
}
