//! Tapes (.tap) and snapshots (.sna). The files come from anywhere, so nothing in them is trusted.

use crate::spectrum::{FRAME_STATES, Spectrum};
use crate::z80::{CARRY, Index};

/// The ROM's routine that loads one block from the tape.
pub const LOAD_BYTES: u16 = 0x0556;
const SNAPSHOT: usize = 27 + 0xC000;

pub struct Tape {
    blocks: Vec<Vec<u8>>,
    next: usize,
}

impl Tape {
    pub fn empty() -> Tape {
        Tape { blocks: Vec::new(), next: 0 }
    }

    /// Splits a .tap file into its blocks, or returns `None` if it isn't one.
    pub fn parse(bytes: &[u8]) -> Option<Tape> {
        let mut blocks: Vec<Vec<u8>> = Vec::new();
        let mut at = 0usize;
        while at < bytes.len() {
            if bytes.len() - at < 2 {
                return None;
            }
            let size = (bytes[at] as usize) | ((bytes[at + 1] as usize) << 8);
            at += 2;
            // A block has at least its flag and its checksum.
            if size < 2 || bytes.len() - at < size {
                return None;
            }
            let mut block: Vec<u8> = Vec::new();
            block.extend_from_slice(&bytes[at..at + size]);
            blocks.push(block);
            at += size;
        }
        if blocks.is_empty() { None } else { Some(Tape { blocks, next: 0 }) }
    }

    pub fn is_ready(&self) -> bool {
        self.next < self.blocks.len()
    }
}

/// Does the work of the ROM's LOAD_BYTES at once, when the processor is about to run it.
///
/// A is the flag that the block should have, IX is where it goes, DE is its length, and the carry
/// flag tells LOAD from VERIFY. The routine returns with carry set if all went well.
pub fn load_block(machine: &mut Spectrum) {
    let at = machine.tape.next;
    if at >= machine.tape.blocks.len() {
        return;
    }
    machine.tape.next = at + 1;
    let size = machine.tape.blocks[at].len();
    let flag = machine.tape.blocks[at][0];
    let loading = machine.cpu.f & CARRY != 0;
    let mut good = flag == machine.cpu.a;
    if good {
        let mut parity = 0u8;
        for place in 0..size {
            parity ^= machine.tape.blocks[at][place];
        }
        let wanted = machine.cpu.de() as usize;
        let count = wanted.min(size - 2);
        for place in 0..count {
            let byte = machine.tape.blocks[at][1 + place];
            let address = machine.cpu.ix;
            if loading {
                machine.ula.store(address, byte);
            } else if machine.ula.memory[address as usize] != byte {
                good = false;
            }
            machine.cpu.ix = address.wrapping_add(1);
        }
        machine.cpu.set_de((wanted - count) as u16);
        good = good && wanted == size - 2 && parity == 0;
    }
    machine.cpu.f = if good { CARRY } else { 0 };
    machine.cpu.iff1 = true;
    machine.cpu.iff2 = true;
    // Return to the caller.
    machine.cpu.pc = pop(machine);
}

fn pop(machine: &mut Spectrum) -> u16 {
    let sp = machine.cpu.sp;
    let first = machine.ula.memory[sp as usize] as u16;
    let second = machine.ula.memory[sp.wrapping_add(1) as usize] as u16;
    machine.cpu.sp = sp.wrapping_add(2);
    first | (second << 8)
}

/// Puts a 48K .sna snapshot into a machine, and says whether it was one.
pub fn load_snapshot(machine: &mut Spectrum, bytes: &[u8]) -> bool {
    if bytes.len() != SNAPSHOT {
        return false;
    }
    let word = |at: usize| (bytes[at] as u16) | ((bytes[at + 1] as u16) << 8);
    let cpu = &mut machine.cpu;
    cpu.i = bytes[0];
    cpu.other_hl = word(1);
    cpu.other_de = word(3);
    cpu.other_bc = word(5);
    cpu.other_af = word(7);
    cpu.set_hl(word(9));
    cpu.set_de(word(11));
    cpu.set_bc(word(13));
    cpu.iy = word(15);
    cpu.ix = word(17);
    cpu.iff2 = bytes[19] & 4 != 0;
    cpu.iff1 = cpu.iff2;
    cpu.r = bytes[20];
    cpu.set_af(word(21));
    cpu.sp = word(23);
    cpu.mode = bytes[25] & 3;
    cpu.q = 0;
    cpu.wz = 0;
    cpu.shielded = false;
    cpu.loaded_iff2 = false;
    cpu.halted = false;
    cpu.prefix = Index::Hl;
    cpu.time = machine.frames * FRAME_STATES;
    machine.ula.border = bytes[26] & 7;
    machine.ula.memory[0x4000..0x10000].copy_from_slice(&bytes[27..SNAPSHOT]);
    // The program counter is on the stack.
    machine.cpu.pc = pop(machine);
    true
}

/// The machine as a 48K .sna snapshot. The format overwrites two bytes below the stack.
pub fn save_snapshot(machine: &Spectrum) -> Vec<u8> {
    let cpu = &machine.cpu;
    let sp = cpu.sp.wrapping_sub(2);
    let mut memory: Vec<u8> = Vec::new();
    memory.extend_from_slice(&machine.ula.memory[0x4000..0x10000]);
    for (offset, byte) in [(0u16, cpu.pc as u8), (1u16, (cpu.pc >> 8) as u8)] {
        let address = sp.wrapping_add(offset) as usize;
        if address >= 0x4000 {
            memory[address - 0x4000] = byte;
        }
    }
    let mut out: Vec<u8> = vec![cpu.i];
    for value in [
        cpu.other_hl,
        cpu.other_de,
        cpu.other_bc,
        cpu.other_af,
        cpu.hl(),
        cpu.de(),
        cpu.bc(),
        cpu.iy,
        cpu.ix,
    ] {
        out.push(value as u8);
        out.push((value >> 8) as u8);
    }
    out.push(if cpu.iff2 { 4 } else { 0 });
    out.push(cpu.r);
    out.push(cpu.f);
    out.push(cpu.a);
    out.push(sp as u8);
    out.push((sp >> 8) as u8);
    out.push(cpu.mode);
    out.push(machine.ula.border);
    out.extend_from_slice(&memory);
    out
}
