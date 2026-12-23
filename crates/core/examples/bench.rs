//! Times one operation for `tools/benchmark.py`: `bench OPERATION SIZE [RUNS]`.
//!
//! SIZE is megapixels for pictures and characters for text. Prints milliseconds, one run
//! per line.

use std::time::Instant;

use imagnito_core::Key;
use imagnito_core::picit::{self, Chance};
use imagnito_core::scramble::{self, Version};
use imagnito_core::steganos::{self, Level, Shape, Signature};

const SIGNATURE: Signature = Signature { text: "Stand-In-Signature-For-Tests", prefix: "StandInPrefix" };

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let size: usize = args[2].parse().unwrap();
    let runs = args.get(3).map_or(1, |r| r.parse().unwrap());
    let key = Key::parse("correct horse battery staple").unwrap();
    let time = |run: &mut dyn FnMut()| {
        for _ in 0..runs {
            let started = Instant::now();
            run();
            println!("{:.4}", started.elapsed().as_secs_f64() * 1000.0);
        }
    };
    let (operation, kind) = args[1].split_once('-').unwrap();
    // As in the app, the input is kept, so every run works on a copy.
    if kind == "scramble" {
        let rgb: Vec<u8> = pattern(size * 3_000_000);
        let run = |cipher: fn(&mut [u8], &Key, Version)| {
            let mut copy = rgb.clone();
            cipher(&mut copy, &key, Version::Current);
            std::hint::black_box(copy);
        };
        match operation {
            "encrypt" => time(&mut || run(scramble::encrypt)),
            _ => time(&mut || run(scramble::decrypt)),
        }
        return;
    }
    let text: String = "The quick brown fox jumps over the lazy dog. ".chars().cycle().take(size).collect();
    if kind == "steganos" {
        let shape = Shape { width: 1600, height: 1250, channels: 3 };
        let rgb = pattern(6_000_000);
        let hide = || {
            let mut copy = rgb.clone();
            steganos::hide(&mut copy, shape, &text, &key, Level::Checked, SIGNATURE, true).unwrap();
            copy
        };
        match operation {
            "hide" => time(&mut || drop(std::hint::black_box(hide()))),
            _ => {
                let hidden = hide();
                time(&mut || {
                    let found = steganos::find(&hidden, shape, SIGNATURE).unwrap();
                    assert_eq!(found.reveal(Some(&key), SIGNATURE).unwrap().text, text);
                });
            }
        }
    } else {
        let create = || picit::create(&text, &key, Chance { vertical: true, filler: 0 }).unwrap();
        match operation {
            "create" => time(&mut || drop(std::hint::black_box(create()))),
            _ => {
                let picture = create();
                time(&mut || {
                    assert!(picit::find_old(&picture).is_none());
                    assert_eq!(picit::read(&picture, &key).unwrap().text, text);
                });
            }
        }
    }
}

fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 7 + (i >> 8) * 13) as u8).collect()
}
