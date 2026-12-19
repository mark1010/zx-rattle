//! Turns the speaker, which is only ever in or out, into sound at 48 kHz.
//!
//! A sample is the share of its time that the speaker was out. One lasts 72 11/12 T-states, so time
//! is counted here in twelfths of a T-state.

const PARTS: u64 = 12;
const SAMPLE: u64 = 875;
const LOUDEST: u64 = 24000;

pub struct Beeper {
    out: bool,
    /// How far the sound is made, in twelfths of a T-state.
    at: u64,
    /// How much of the current sample is made, and how much of that the speaker was out for.
    made: u64,
    high: u64,
    /// What was made since the last `clear`.
    pub samples: Vec<u16>,
}

impl Beeper {
    pub fn new() -> Beeper {
        Beeper { out: false, at: 0, made: 0, high: 0, samples: Vec::new() }
    }

    /// Makes the sound up to a time in T-states.
    pub fn advance(&mut self, time: u64) {
        let end = time * PARTS;
        while self.at < end {
            let part = (end - self.at).min(SAMPLE - self.made);
            self.at += part;
            self.made += part;
            if self.out {
                self.high += part;
            }
            if self.made == SAMPLE {
                self.samples.push((self.high * LOUDEST / SAMPLE) as u16);
                self.made = 0;
                self.high = 0;
            }
        }
    }

    /// Moves the speaker.
    pub fn set(&mut self, out: bool, time: u64) {
        if out != self.out {
            self.advance(time);
            self.out = out;
        }
    }
}
