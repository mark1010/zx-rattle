//! Passes key presses to the Spectrum no faster than its ROM can notice them.

use crate::spectrum::Spectrum;

/// The ROM reads the keys once a frame and wants to see each for a while, so a quick tap is held.
const SHORTEST_PRESS: u64 = 3;
const SHORTEST_GAP: u64 = 2;
/// It also takes a key that comes back within five frames for one that never left. Games mostly
/// read the keys themselves, so this is only for when the ROM is running, as it is in BASIC.
const SHORTEST_ROM_GAP: u64 = 6;

/// A key's number is its half row times 8 plus its bit.
pub const ENTER: u8 = 6 * 8;
pub const SYMBOL_SHIFT: u8 = 7 * 8 + 1;
pub const J: u8 = 6 * 8 + 3;
pub const P: u8 = 5 * 8;

pub struct Keys {
    waiting: Vec<(u8, bool)>,
    /// When each key last changed.
    changed: [u64; 64],
    /// When any key last went down.
    pressed: u64,
    now: u64,
}

impl Keys {
    pub fn new() -> Keys {
        Keys { waiting: Vec::new(), changed: [0u64; 64], pressed: 0, now: SHORTEST_ROM_GAP }
    }

    pub fn add(&mut self, key: u8, down: bool) {
        // Nobody types this far ahead, so drop the rest.
        if key < 64 && self.waiting.len() < 1000 {
            self.waiting.push((key, down));
        }
    }

    /// Types LOAD "" and Enter. In BASIC, J is LOAD.
    pub fn type_load(&mut self) {
        self.waiting.clear();
        for key in [J, P, P, ENTER] {
            if key == P {
                self.add(SYMBOL_SHIFT, true);
            }
            self.add(key, true);
            self.add(key, false);
            if key == P {
                self.add(SYMBOL_SHIFT, false);
            }
        }
    }

    /// Presses what it can before the machine's next frame.
    pub fn apply(&mut self, machine: &mut Spectrum) {
        self.now += 1;
        let now = self.now;
        let mut used = 0usize;
        while used < self.waiting.len() {
            let (key, down) = self.waiting[used];
            let shortest = if !down {
                SHORTEST_PRESS
            } else if machine.cpu.pc < 0x4000 {
                SHORTEST_ROM_GAP
            } else {
                SHORTEST_GAP
            };
            // A shift has to outlast the key that it's for, so a release counts from any press.
            let since = if down { self.changed[key as usize] } else { self.pressed };
            if now - since < shortest {
                // The rest waits too, so that the order stays.
                break;
            }
            if down {
                self.pressed = now;
            }
            self.changed[key as usize] = now;
            machine.press((key >> 3) as usize, key & 7, down);
            used += 1;
        }
        self.waiting.drain(..used);
    }
}
