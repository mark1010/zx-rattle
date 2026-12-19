//! A 48K ZX Spectrum around the processor: memory, the ULA's ports and the picture.

use crate::beeper::Beeper;
use crate::files::{self, Tape};
use crate::z80::{Bus, Cpu};

pub const FRAME_STATES: u64 = 69888;
/// How long the ULA holds its interrupt line.
const INTERRUPT_STATES: u64 = 32;

/// How long the ROM takes from switching on to being ready for a key, and a little more.
pub const BOOT_FRAMES: u32 = 120;

pub const BORDER: usize = 32;
pub const WIDTH: usize = 256 + 2 * BORDER;
pub const HEIGHT: usize = 192 + 2 * BORDER;

/// What the processor sees. The keyboard has eight half rows of five keys, and 0 is pressed.
pub struct Ula {
    pub memory: Vec<u8>,
    pub keys: [u8; 8],
    pub border: u8,
    pub beeper: Beeper,
}

impl Ula {
    /// Writes to memory, where the ROM doesn't change.
    pub fn store(&mut self, address: u16, value: u8) {
        if address >= 0x4000 {
            self.memory[address as usize] = value;
        }
    }
}

impl Bus for Ula {
    fn read(&mut self, address: u16, _time: u64) -> u8 {
        self.memory[address as usize]
    }

    fn write(&mut self, address: u16, value: u8, _time: u64) {
        self.store(address, value);
    }

    fn input(&mut self, port: u16, _time: u64) -> u8 {
        if port & 1 != 0 {
            return 0xFF;
        }
        let mut columns = 0x1Fu8;
        for row in 0..8usize {
            if (port >> (8 + row)) & 1 == 0 {
                columns &= self.keys[row];
            }
        }
        columns | 0xA0
    }

    fn output(&mut self, port: u16, value: u8, time: u64) {
        if port & 1 == 0 {
            self.border = value & 7;
            self.beeper.set(value & 0x10 != 0, time);
        }
    }

    // Contention isn't modelled yet.
    fn delay(&mut self, _address: u16, _time: u64) -> u64 {
        0
    }

    fn port_delay(&mut self, _port: u16, _time: u64) -> u64 {
        0
    }
}

pub struct Spectrum {
    pub cpu: Cpu,
    pub ula: Ula,
    pub tape: Tape,
    pub frames: u64,
}

impl Spectrum {
    /// A machine that has just been switched on, or `None` if the ROM isn't 16K.
    pub fn new(rom: &[u8]) -> Option<Spectrum> {
        if rom.len() != 0x4000 {
            return None;
        }
        let mut memory = vec![0u8; 0x10000];
        memory[..0x4000].copy_from_slice(rom);
        Some(Spectrum {
            cpu: Cpu::new(),
            ula: Ula { memory, keys: [0x1F; 8], border: 7, beeper: Beeper::new() },
            tape: Tape::empty(),
            frames: 0,
        })
    }

    /// Runs for a fiftieth of a second, and leaves its sound in the beeper.
    pub fn frame(&mut self) {
        self.ula.beeper.samples.clear();
        let start = self.frames * FRAME_STATES;
        let end = start + FRAME_STATES;
        let mut waiting = true;
        while self.cpu.time < end {
            if waiting {
                if self.cpu.time >= start + INTERRUPT_STATES
                    || self.cpu.interrupt(&mut self.ula)
                {
                    waiting = false;
                }
            }
            if self.cpu.pc == files::LOAD_BYTES && self.tape.is_ready() {
                files::load_block(self);
            }
            self.cpu.step(&mut self.ula);
        }
        self.ula.beeper.advance(self.cpu.time);
        self.frames += 1;
    }

    /// The picture as colour numbers from 0 to 15, a row at a time.
    pub fn picture(&self) -> Vec<u8> {
        let mut pixels = vec![self.ula.border; WIDTH * HEIGHT];
        let flashing = (self.frames / 16) & 1 == 1;
        let memory = &self.ula.memory;
        for y in 0..192usize {
            // The rows of each third are stored by their line within a character.
            let row = 0x4000 | ((y & 0xC0) << 5) | ((y & 0x07) << 8) | ((y & 0x38) << 2);
            let colours = 0x5800 + (y / 8) * 32;
            let target = (y + BORDER) * WIDTH + BORDER;
            for column in 0..32usize {
                let mut bits = memory[row + column];
                let attribute = memory[colours + column];
                if flashing && attribute & 0x80 != 0 {
                    bits = !bits;
                }
                let bright = (attribute & 0x40) >> 3;
                let ink = (attribute & 7) | bright;
                let paper = ((attribute >> 3) & 7) | bright;
                for bit in 0..8usize {
                    let on = (bits >> (7 - bit)) & 1 == 1;
                    pixels[target + column * 8 + bit] = if on { ink } else { paper };
                }
            }
        }
        pixels
    }

    /// Holds down or releases a key, given its half row and its bit within that.
    pub fn press(&mut self, row: usize, bit: u8, down: bool) {
        if row < 8 && bit < 5 {
            let mask = 1u8 << bit;
            if down {
                self.ula.keys[row] &= !mask;
            } else {
                self.ula.keys[row] |= mask;
            }
        }
    }
}
