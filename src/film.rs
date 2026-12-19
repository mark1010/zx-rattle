//! Plays from a script, and saves the pictures and the sound to make a video from.
//!
//! A script has one step in a line:
//!
//! - `load FILE`: switch on, and load a .tap, .sna or .z80
//! - `run FRAMES`: run, and save that
//! - `skip FRAMES`: run without saving
//! - `down KEY` and `up KEY`: a letter, a digit, or enter, space, caps or symbol
//! - `stick BITS`: plug in a Kempston joystick and move it

use std::fs::File;
use std::io::Write;

use crate::files::{self, Tape};
use crate::keys::Keys;
use crate::spectrum::{BOOT_FRAMES, Spectrum};

/// The eight half rows of the keyboard, each from its outer key inwards. The others have names.
const ROWS: [&str; 8] = ["?zxcv", "asdfg", "qwert", "12345", "09876", "poiuy", "?lkjh", "??mnb"];

fn key(name: &str) -> Option<(usize, u8)> {
    match name {
        "caps" => return Some((0, 0)),
        "enter" => return Some((6, 0)),
        "space" => return Some((7, 0)),
        "symbol" => return Some((7, 1)),
        _ => {}
    }
    let bytes = name.as_bytes();
    if bytes.len() != 1 || bytes[0] == b'?' {
        return None;
    }
    for row in 0..8usize {
        let keys = ROWS[row].as_bytes();
        for bit in 0..5usize {
            if keys[bit] == bytes[0] {
                return Some((row, bit as u8));
            }
        }
    }
    None
}

fn wrong(error: std::io::Error) -> String {
    format!("can't save the film: {}", error)
}

/// Runs a script. Each picture is a byte for each dot, and the sound is 16-bit samples at 48 kHz.
pub fn film(rom: &[u8], script: &str, pictures: &str, sound: &str) -> Result<(), String> {
    let mut pictures = File::create(pictures).map_err(wrong)?;
    let mut sound = File::create(sound).map_err(wrong)?;
    let mut machine = Spectrum::new(rom).ok_or(String::from("bad ROM"))?;
    let mut keys = Keys::new();
    for line in script.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("#") {
            continue;
        }
        let (step, rest) = match line.find(' ') {
            Some(space) => (&line[..space], line[space + 1..].trim()),
            None => (line, ""),
        };
        let problem = || format!("can't follow the script's line: {}", line);
        if step == "load" {
            let bytes = std::fs::read(rest).map_err(|error| format!("{}: {}", rest, error))?;
            machine = Spectrum::new(rom).ok_or(String::from("bad ROM"))?;
            keys = Keys::new();
            let good = if rest.ends_with(".tap") {
                for _ in 0..BOOT_FRAMES {
                    machine.frame();
                }
                match Tape::parse(&bytes) {
                    Some(tape) => {
                        machine.tape = tape;
                        keys.type_load();
                        true
                    }
                    None => false,
                }
            } else if rest.ends_with(".z80") {
                files::load_z80(&mut machine, &bytes)
            } else {
                files::load_snapshot(&mut machine, &bytes)
            };
            if !good {
                return Err(problem());
            }
        } else if step == "run" || step == "skip" {
            let frames: u32 = rest.parse().map_err(|_| problem())?;
            for _ in 0..frames {
                keys.apply(&mut machine);
                machine.frame();
                if step == "run" {
                    pictures.write_all(machine.picture()).map_err(wrong)?;
                    let mut bytes: Vec<u8> = Vec::new();
                    for sample in &machine.ula.beeper.samples {
                        bytes.push(*sample as u8);
                        bytes.push((*sample >> 8) as u8);
                    }
                    sound.write_all(&bytes).map_err(wrong)?;
                }
            }
        } else if step == "down" || step == "up" {
            let (row, bit) = key(rest).ok_or(problem())?;
            machine.press(row, bit, step == "down");
        } else if step == "stick" {
            let bits: u8 = rest.parse().map_err(|_| problem())?;
            machine.ula.joystick = Some(bits & 0x1F);
        } else {
            return Err(problem());
        }
    }
    Ok(())
}
