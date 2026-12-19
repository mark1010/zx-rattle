//! A 48K ZX Spectrum around the processor: memory, the ULA's ports and the picture.
//!
//! The ULA draws while the processor runs. T-states count from the start of the interrupt. In each
//! of the picture's 192 lines, it fetches for 128 T-states of the 224. Every 8 of those go to a pair
//! of columns: pixels, colours, pixels, colours, and 4 T-states with nothing.

use crate::beeper::Beeper;
use crate::files::{self, Tape};
use crate::z80::{Bus, Cpu};

pub const FRAME_STATES: u64 = 69888;
/// How long the ULA holds its interrupt line.
const INTERRUPT_STATES: u64 = 32;
const LINE_STATES: u64 = 224;
/// When the ULA first fetches a byte of the picture.
const FIRST_FETCH: u64 = 14338;
/// When it first holds up a processor that wants the memory they share.
const FIRST_DELAY: u64 = 14335;
/// When it draws the top left corner of the border that we show, 32 lines and 32 pixels before the
/// picture. It draws two pixels in a T-state.
const FIRST_EDGE: u64 = 14336 - 32 * LINE_STATES - 16;
/// Pixels and colours for 32 columns in a line.
const LINE_FETCHES: usize = 64;
const FETCHES: usize = 192 * LINE_FETCHES;
/// The border's colour can change every eight pixels.
const LINE_EDGES: usize = WIDTH / 8;
const EDGES: usize = HEIGHT * LINE_EDGES;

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
    /// A Kempston joystick, if one is plugged in: right, left, down, up and fire from bit 0 up.
    pub joystick: Option<u8>,
    /// The picture as colour numbers from 0 to 15, a row at a time.
    pixels: Vec<u8>,
    /// When this frame started.
    start: u64,
    /// How many of this frame's fetches and pieces of border are done.
    fetched: usize,
    edged: usize,
    /// The pixels that were fetched last, and wait for their colours.
    bits: u8,
    flashing: bool,
}

/// Where the ULA finds a fetch of a line. The rows of each third are stored by their line within a
/// character.
fn fetch_address(y: usize, fetch: usize) -> usize {
    let column = fetch / 2;
    if fetch & 1 == 0 {
        0x4000 | ((y & 0xC0) << 5) | ((y & 0x07) << 8) | ((y & 0x38) << 2) | column
    } else {
        0x5800 + (y / 8) * 32 + column
    }
}

/// How long the ULA holds up the processor at a time, if it wants the memory that they share.
fn contention(time: u64) -> u64 {
    let state = time % FRAME_STATES;
    if state < FIRST_DELAY {
        return 0;
    }
    let since = state - FIRST_DELAY;
    if since / LINE_STATES >= 192 || since % LINE_STATES >= 128 {
        return 0;
    }
    6u64.saturating_sub(since % LINE_STATES % 8)
}

fn is_shared(address: u16) -> bool {
    address & 0xC000 == 0x4000
}

impl Ula {
    fn new(memory: Vec<u8>) -> Ula {
        Ula {
            memory,
            keys: [0x1F; 8],
            border: 7,
            beeper: Beeper::new(),
            joystick: None,
            pixels: vec![7u8; WIDTH * HEIGHT],
            start: 0,
            fetched: 0,
            edged: 0,
            bits: 0,
            flashing: false,
        }
    }

    fn start_frame(&mut self, start: u64, flashing: bool) {
        self.start = start;
        self.flashing = flashing;
        self.fetched = 0;
        self.edged = 0;
    }

    /// Draws the picture from what was fetched up to and including a time.
    fn draw(&mut self, time: u64) {
        let now = time.saturating_sub(self.start);
        while self.fetched < FETCHES {
            let y = self.fetched / LINE_FETCHES;
            let fetch = self.fetched % LINE_FETCHES;
            let due = FIRST_FETCH
                + y as u64 * LINE_STATES
                + (fetch / 4) as u64 * 8
                + (fetch % 4) as u64;
            if due > now {
                return;
            }
            let byte = self.memory[fetch_address(y, fetch)];
            if fetch & 1 == 0 {
                self.bits = byte;
            } else {
                self.colour(y, fetch / 2, byte);
            }
            self.fetched += 1;
        }
    }

    fn colour(&mut self, y: usize, column: usize, attribute: u8) {
        let flash = self.flashing && attribute & 0x80 != 0;
        let bits = if flash { !self.bits } else { self.bits };
        let bright = (attribute & 0x40) >> 3;
        let ink = (attribute & 7) | bright;
        let paper = ((attribute >> 3) & 7) | bright;
        let target = (y + BORDER) * WIDTH + BORDER + column * 8;
        for bit in 0..8usize {
            let on = (bits >> (7 - bit)) & 1 == 1;
            self.pixels[target + bit] = if on { ink } else { paper };
        }
    }

    /// Draws the border up to a time.
    fn draw_border(&mut self, time: u64) {
        let now = time.saturating_sub(self.start);
        while self.edged < EDGES {
            let y = self.edged / LINE_EDGES;
            let piece = self.edged % LINE_EDGES;
            if FIRST_EDGE + y as u64 * LINE_STATES + piece as u64 * 4 >= now {
                return;
            }
            let x = piece * 8;
            if y < BORDER || y >= BORDER + 192 || x < BORDER || x >= BORDER + 256 {
                for place in 0..8usize {
                    self.pixels[y * WIDTH + x + place] = self.border;
                }
            }
            self.edged += 1;
        }
    }

    /// What is on the bus when nothing answers: the byte that the ULA is fetching, if it is.
    fn floating(&self, time: u64) -> u8 {
        let state = time % FRAME_STATES;
        if state < FIRST_FETCH {
            return 0xFF;
        }
        let y = ((state - FIRST_FETCH) / LINE_STATES) as usize;
        let place = ((state - FIRST_FETCH) % LINE_STATES) as usize;
        if y >= 192 || place >= 128 || place % 8 >= 4 {
            return 0xFF;
        }
        self.memory[fetch_address(y, place / 8 * 4 + place % 8)]
    }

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

    fn write(&mut self, address: u16, value: u8, time: u64) {
        if address >= 0x4000 && address < 0x5B00 {
            // The byte arrives at the end of the cycle.
            self.draw(time.wrapping_add(2));
        }
        self.store(address, value);
    }

    fn input(&mut self, port: u16, time: u64) -> u8 {
        if port & 1 != 0 {
            // The joystick's interface only looks at this bit of the port.
            if port & 0x20 == 0 {
                if let Some(directions) = self.joystick {
                    return directions;
                }
            }
            // The processor looks in the last T-state of the cycle.
            return self.floating(time.wrapping_add(3));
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
            self.draw_border(time.wrapping_add(1));
            self.border = value & 7;
            self.beeper.set(value & 0x10 != 0, time);
        }
    }

    fn delay(&mut self, address: u16, time: u64) -> u64 {
        if is_shared(address) { contention(time) } else { 0 }
    }

    /// The ULA can't tell a port from an address in the shared memory, and also holds the processor
    /// up for its own port.
    fn port_delay(&mut self, port: u16, time: u64) -> u64 {
        let shared = is_shared(port);
        let mut now = time;
        if shared {
            now = now.wrapping_add(contention(now));
        }
        now = now.wrapping_add(1);
        if port & 1 == 0 {
            now = now.wrapping_add(contention(now));
        } else if shared {
            for _ in 0..3 {
                now = now.wrapping_add(contention(now)).wrapping_add(1);
            }
            now = now.wrapping_sub(3);
        }
        now.wrapping_sub(1).wrapping_sub(time)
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
            ula: Ula::new(memory),
            tape: Tape::empty(),
            frames: 0,
        })
    }

    /// Runs for a fiftieth of a second, and leaves its sound in the beeper and its picture drawn.
    pub fn frame(&mut self) {
        self.ula.beeper.samples.clear();
        let start = self.frames * FRAME_STATES;
        let end = start + FRAME_STATES;
        self.ula.start_frame(start, (self.frames / 16) & 1 == 1);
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
        self.ula.draw(end);
        self.ula.draw_border(end);
        self.ula.beeper.advance(self.cpu.time);
        self.frames += 1;
    }

    /// The last frame's picture as colour numbers from 0 to 15, a row at a time.
    pub fn picture(&self) -> &[u8] {
        &self.ula.pixels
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
