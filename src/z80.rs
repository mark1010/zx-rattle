//! A Zilog Z80, including its undocumented instructions, flags and internal registers.
//!
//! Time is kept to the machine cycle: every memory and port access goes to the `Bus` with the
//! T-state at which it starts, so a machine can add its own delays (the Spectrum's contention).

pub const CARRY: u8 = 0x01;
pub const SUBTRACT: u8 = 0x02;
pub const PARITY: u8 = 0x04;
pub const HALF: u8 = 0x10;
pub const ZERO: u8 = 0x40;
pub const SIGN: u8 = 0x80;
/// The undocumented copies of bits 3 and 5.
const COPIES: u8 = 0x28;

/// What the processor is connected to.
pub trait Bus {
    fn read(&mut self, address: u16, time: u64) -> u8;
    fn write(&mut self, address: u16, value: u8, time: u64);
    fn input(&mut self, port: u16, time: u64) -> u8;
    fn output(&mut self, port: u16, value: u8, time: u64);
    /// How many T-states the machine stops the processor for, if it puts `address` on the bus now.
    fn delay(&mut self, address: u16, time: u64) -> u64;
    /// The same, over the whole of a port access.
    fn port_delay(&mut self, port: u16, time: u64) -> u64;
}

/// Which register HL stands for, as chosen by a DD or FD prefix.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Index {
    Hl,
    Ix,
    Iy,
}

pub struct Cpu {
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub other_af: u16,
    pub other_bc: u16,
    pub other_de: u16,
    pub other_hl: u16,
    pub ix: u16,
    pub iy: u16,
    pub sp: u16,
    pub pc: u16,
    pub i: u8,
    pub r: u8,
    /// The internal address latch, also called MEMPTR.
    pub wz: u16,
    /// The flags, if the last instruction set them, and otherwise 0.
    pub q: u8,
    pub iff1: bool,
    pub iff2: bool,
    pub mode: u8,
    /// The last instruction was EI or a prefix, so no interrupt can be taken yet.
    pub shielded: bool,
    /// The last instruction copied IFF2 to the parity flag.
    pub loaded_iff2: bool,
    pub halted: bool,
    /// The prefix that the next instruction has.
    pub prefix: Index,
    /// T-states since the start.
    pub time: u64,
}

fn word(high: u8, low: u8) -> u16 {
    ((high as u16) << 8) | (low as u16)
}

fn high(value: u16) -> u8 {
    (value >> 8) as u8
}

fn low(value: u16) -> u8 {
    (value & 0xFF) as u8
}

/// The parity flag for a value: set if it has an even number of 1s.
fn parity(value: u8) -> u8 {
    if value.count_ones() & 1 == 0 { PARITY } else { 0 }
}

/// The sign, zero and undocumented flags for a result.
fn shape(value: u8) -> u8 {
    (value & (SIGN | COPIES)) | if value == 0 { ZERO } else { 0 }
}

fn when(condition: bool, flag: u8) -> u8 {
    if condition { flag } else { 0 }
}

impl Cpu {
    pub fn new() -> Cpu {
        Cpu {
            a: 0xFF,
            f: 0xFF,
            b: 0,
            c: 0,
            d: 0,
            e: 0,
            h: 0,
            l: 0,
            other_af: 0,
            other_bc: 0,
            other_de: 0,
            other_hl: 0,
            ix: 0,
            iy: 0,
            sp: 0xFFFF,
            pc: 0,
            i: 0,
            r: 0,
            wz: 0,
            q: 0,
            iff1: false,
            iff2: false,
            mode: 0,
            shielded: false,
            loaded_iff2: false,
            halted: false,
            prefix: Index::Hl,
            time: 0,
        }
    }

    // Registers

    pub fn bc(&self) -> u16 {
        word(self.b, self.c)
    }

    pub fn de(&self) -> u16 {
        word(self.d, self.e)
    }

    pub fn hl(&self) -> u16 {
        word(self.h, self.l)
    }

    pub fn af(&self) -> u16 {
        word(self.a, self.f)
    }

    pub fn set_bc(&mut self, value: u16) {
        self.b = high(value);
        self.c = low(value);
    }

    pub fn set_de(&mut self, value: u16) {
        self.d = high(value);
        self.e = low(value);
    }

    pub fn set_hl(&mut self, value: u16) {
        self.h = high(value);
        self.l = low(value);
    }

    pub fn set_af(&mut self, value: u16) {
        self.a = high(value);
        self.f = low(value);
    }

    fn set_flags(&mut self, flags: u8) {
        self.f = flags;
        self.q = flags;
    }

    /// HL, or the index register that stands for it.
    fn pointer(&self, index: Index) -> u16 {
        match index {
            Index::Hl => self.hl(),
            Index::Ix => self.ix,
            Index::Iy => self.iy,
        }
    }

    fn set_pointer(&mut self, index: Index, value: u16) {
        match index {
            Index::Hl => self.set_hl(value),
            Index::Ix => self.ix = value,
            Index::Iy => self.iy = value,
        }
    }

    /// An 8-bit register by its number in an instruction. Number 6, which is (HL), isn't one.
    fn register(&self, number: u8, index: Index) -> u8 {
        match number {
            0 => self.b,
            1 => self.c,
            2 => self.d,
            3 => self.e,
            4 => high(self.pointer(index)),
            5 => low(self.pointer(index)),
            _ => self.a,
        }
    }

    fn set_register(&mut self, number: u8, index: Index, value: u8) {
        match number {
            0 => self.b = value,
            1 => self.c = value,
            2 => self.d = value,
            3 => self.e = value,
            4 => {
                let pair = word(value, low(self.pointer(index)));
                self.set_pointer(index, pair);
            }
            5 => {
                let pair = word(high(self.pointer(index)), value);
                self.set_pointer(index, pair);
            }
            _ => self.a = value,
        }
    }

    /// A register pair by its number, where 3 is SP.
    fn pair(&self, number: u8, index: Index) -> u16 {
        match number {
            0 => self.bc(),
            1 => self.de(),
            2 => self.pointer(index),
            _ => self.sp,
        }
    }

    fn set_pair(&mut self, number: u8, index: Index, value: u16) {
        match number {
            0 => self.set_bc(value),
            1 => self.set_de(value),
            2 => self.set_pointer(index, value),
            _ => self.sp = value,
        }
    }

    fn condition(&self, number: u8) -> bool {
        let flag = match number >> 1 {
            0 => ZERO,
            1 => CARRY,
            2 => PARITY,
            _ => SIGN,
        };
        (self.f & flag != 0) == (number & 1 == 1)
    }

    // Machine cycles

    fn wait(&mut self, states: u64) {
        self.time = self.time.wrapping_add(states);
    }

    /// Reads an instruction's byte, which also refreshes memory.
    fn fetch<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let pc = self.pc;
        let delay = bus.delay(pc, self.time);
        self.wait(delay);
        let value = bus.read(pc, self.time);
        self.wait(4);
        self.pc = pc.wrapping_add(1);
        self.r = (self.r & 0x80) | (self.r.wrapping_add(1) & 0x7F);
        value
    }

    fn read<B: Bus>(&mut self, bus: &mut B, address: u16) -> u8 {
        let delay = bus.delay(address, self.time);
        self.wait(delay);
        let value = bus.read(address, self.time);
        self.wait(3);
        value
    }

    fn write<B: Bus>(&mut self, bus: &mut B, address: u16, value: u8) {
        let delay = bus.delay(address, self.time);
        self.wait(delay);
        bus.write(address, value, self.time);
        self.wait(3);
    }

    /// T-states in which the processor works internally, with `address` left on the bus.
    fn idle<B: Bus>(&mut self, bus: &mut B, address: u16, states: u32) {
        for _ in 0..states {
            let delay = bus.delay(address, self.time);
            self.wait(delay.wrapping_add(1));
        }
    }

    fn idle_refresh<B: Bus>(&mut self, bus: &mut B, states: u32) {
        let address = word(self.i, self.r);
        self.idle(bus, address, states);
    }

    fn input<B: Bus>(&mut self, bus: &mut B, port: u16) -> u8 {
        let delay = bus.port_delay(port, self.time);
        self.wait(delay);
        let value = bus.input(port, self.time);
        self.wait(4);
        value
    }

    fn output<B: Bus>(&mut self, bus: &mut B, port: u16, value: u8) {
        let delay = bus.port_delay(port, self.time);
        self.wait(delay);
        bus.output(port, value, self.time);
        self.wait(4);
    }

    /// Reads the byte after the instruction.
    fn operand<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let pc = self.pc;
        let value = self.read(bus, pc);
        self.pc = pc.wrapping_add(1);
        value
    }

    fn operand_word<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let first = self.operand(bus);
        let second = self.operand(bus);
        word(second, first)
    }

    fn read_word<B: Bus>(&mut self, bus: &mut B, address: u16) -> u16 {
        let first = self.read(bus, address);
        let second = self.read(bus, address.wrapping_add(1));
        word(second, first)
    }

    fn write_word<B: Bus>(&mut self, bus: &mut B, address: u16, value: u16) {
        self.write(bus, address, low(value));
        self.write(bus, address.wrapping_add(1), high(value));
    }

    fn push<B: Bus>(&mut self, bus: &mut B, value: u16) {
        self.sp = self.sp.wrapping_sub(1);
        let sp = self.sp;
        self.write(bus, sp, high(value));
        self.sp = sp.wrapping_sub(1);
        let sp = self.sp;
        self.write(bus, sp, low(value));
    }

    fn pop<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let sp = self.sp;
        let value = self.read_word(bus, sp);
        self.sp = sp.wrapping_add(2);
        value
    }

    /// The address that an instruction on (HL) uses. With a prefix, it is (IX+d) or (IY+d).
    fn address<B: Bus>(&mut self, bus: &mut B, index: Index) -> u16 {
        if index == Index::Hl {
            return self.hl();
        }
        let address = self.displaced(bus, index);
        let last = self.pc.wrapping_sub(1);
        self.idle(bus, last, 5);
        address
    }

    fn displaced<B: Bus>(&mut self, bus: &mut B, index: Index) -> u16 {
        let offset = self.operand(bus);
        let address = self.pointer(index).wrapping_add(offset as i8 as i16 as u16);
        self.wz = address;
        address
    }

    // Arithmetic

    fn add(&mut self, value: u8, carry: u8) {
        let a = self.a;
        let sum = (a as u16).wrapping_add(value as u16).wrapping_add(carry as u16);
        let result = low(sum);
        let half = (a ^ value ^ result) & HALF;
        let overflow = ((a ^ result) & (value ^ result) & 0x80) >> 5;
        self.a = result;
        self.set_flags(shape(result) | half | overflow | high(sum));
    }

    /// The result of A - value - carry, and its flags.
    fn difference(&self, value: u8, carry: u8) -> (u8, u8) {
        let a = self.a;
        let full = (a as u16).wrapping_sub(value as u16).wrapping_sub(carry as u16);
        let result = low(full);
        let half = (a ^ value ^ result) & HALF;
        let overflow = ((a ^ value) & (a ^ result) & 0x80) >> 5;
        let flags = shape(result) | half | overflow | SUBTRACT | (high(full) & CARRY);
        (result, flags)
    }

    fn subtract(&mut self, value: u8, carry: u8) {
        let (result, flags) = self.difference(value, carry);
        self.a = result;
        self.set_flags(flags);
    }

    /// ADD, ADC, SUB, SBC, AND, XOR, OR and CP, by their number in an instruction.
    fn arithmetic(&mut self, operation: u8, value: u8) {
        let carry = self.f & CARRY;
        match operation {
            0 => self.add(value, 0),
            1 => self.add(value, carry),
            2 => self.subtract(value, 0),
            3 => self.subtract(value, carry),
            4 => {
                self.a &= value;
                let a = self.a;
                self.set_flags(shape(a) | parity(a) | HALF);
            }
            5 => {
                self.a ^= value;
                let a = self.a;
                self.set_flags(shape(a) | parity(a));
            }
            6 => {
                self.a |= value;
                let a = self.a;
                self.set_flags(shape(a) | parity(a));
            }
            _ => {
                let (_, flags) = self.difference(value, 0);
                self.set_flags((flags & !COPIES) | (value & COPIES));
            }
        }
    }

    fn increment(&mut self, value: u8) -> u8 {
        let result = value.wrapping_add(1);
        let flags = (self.f & CARRY)
            | shape(result)
            | when(result & 0x0F == 0, HALF)
            | when(result == 0x80, PARITY);
        self.set_flags(flags);
        result
    }

    fn decrement(&mut self, value: u8) -> u8 {
        let result = value.wrapping_sub(1);
        let flags = (self.f & CARRY)
            | SUBTRACT
            | shape(result)
            | when(result & 0x0F == 0x0F, HALF)
            | when(result == 0x7F, PARITY);
        self.set_flags(flags);
        result
    }

    fn add_pair(&mut self, index: Index, value: u16) {
        let left = self.pointer(index);
        let sum = (left as u32).wrapping_add(value as u32);
        let result = (sum & 0xFFFF) as u16;
        self.wz = left.wrapping_add(1);
        let flags = (self.f & (SIGN | ZERO | PARITY))
            | (high(result) & COPIES)
            | (high(left ^ value ^ result) & HALF)
            | when(sum > 0xFFFF, CARRY);
        self.set_pointer(index, result);
        self.set_flags(flags);
    }

    /// ADC HL or SBC HL.
    fn carry_pair(&mut self, value: u16, subtracting: bool) {
        let left = self.hl();
        let carry = (self.f & CARRY) as u32;
        let full = if subtracting {
            (left as u32).wrapping_sub(value as u32).wrapping_sub(carry)
        } else {
            (left as u32).wrapping_add(value as u32).wrapping_add(carry)
        };
        let result = (full & 0xFFFF) as u16;
        let signs = if subtracting {
            (left ^ value) & (left ^ result)
        } else {
            (left ^ result) & (value ^ result)
        };
        self.wz = left.wrapping_add(1);
        let flags = (high(result) & (SIGN | COPIES))
            | when(result == 0, ZERO)
            | (high(left ^ value ^ result) & HALF)
            | when(signs & 0x8000 != 0, PARITY)
            | when(subtracting, SUBTRACT)
            | when(full & 0x1_0000 != 0, CARRY);
        self.set_hl(result);
        self.set_flags(flags);
    }

    /// RLC, RRC, RL, RR, SLA, SRA, SLL and SRL, by their number in an instruction.
    fn rotate(&mut self, operation: u8, value: u8) -> u8 {
        let carry = self.f & CARRY;
        let (result, out) = match operation {
            0 => ((value << 1) | (value >> 7), value >> 7),
            1 => ((value >> 1) | (value << 7), value & 1),
            2 => ((value << 1) | carry, value >> 7),
            3 => ((value >> 1) | (carry << 7), value & 1),
            4 => (value << 1, value >> 7),
            5 => ((value >> 1) | (value & 0x80), value & 1),
            6 => ((value << 1) | 1, value >> 7),
            _ => (value >> 1, value & 1),
        };
        self.set_flags(shape(result) | parity(result) | out);
        result
    }

    /// BIT, whose undocumented flags come from `copies`.
    fn test_bit(&mut self, bit: u8, value: u8, copies: u8) {
        let tested = value & (1u8 << bit);
        let flags = (self.f & CARRY)
            | HALF
            | (copies & COPIES)
            | (tested & SIGN)
            | when(tested == 0, ZERO | PARITY);
        self.set_flags(flags);
    }

    /// RLCA, RRCA, RLA, RRA, DAA, CPL, SCF and CCF, by their number in an instruction.
    fn accumulator(&mut self, operation: u8, last_q: u8) {
        let a = self.a;
        let kept = self.f & (SIGN | ZERO | PARITY);
        let carry = self.f & CARRY;
        match operation {
            0..=3 => {
                let (result, out) = match operation {
                    0 => ((a << 1) | (a >> 7), a >> 7),
                    1 => ((a >> 1) | (a << 7), a & 1),
                    2 => ((a << 1) | carry, a >> 7),
                    _ => ((a >> 1) | (carry << 7), a & 1),
                };
                self.a = result;
                self.set_flags(kept | (result & COPIES) | out);
            }
            4 => {
                let mut correction = 0u8;
                let mut out = carry;
                if self.f & HALF != 0 || a & 0x0F > 9 {
                    correction |= 0x06;
                }
                if carry != 0 || a > 0x99 {
                    correction |= 0x60;
                    out = CARRY;
                }
                let subtract = self.f & SUBTRACT;
                let result = if subtract != 0 {
                    a.wrapping_sub(correction)
                } else {
                    a.wrapping_add(correction)
                };
                self.a = result;
                self.set_flags(
                    shape(result) | parity(result) | ((a ^ result) & HALF) | subtract | out,
                );
            }
            5 => {
                let result = !a;
                self.a = result;
                self.set_flags(kept | carry | HALF | SUBTRACT | (result & COPIES));
            }
            6 => {
                let copies = ((last_q ^ self.f) | a) & COPIES;
                self.set_flags(kept | copies | CARRY);
            }
            _ => {
                let copies = ((last_q ^ self.f) | a) & COPIES;
                let flip = if carry != 0 { HALF } else { CARRY };
                self.set_flags(kept | copies | flip);
            }
        }
    }

    // Instructions

    /// Runs one instruction, or one prefix of a longer run of them.
    pub fn step<B: Bus>(&mut self, bus: &mut B) {
        let mut last_q = self.q;
        self.q = 0;
        self.shielded = false;
        self.loaded_iff2 = false;
        if self.halted {
            // It keeps fetching the byte after HALT, and ignores it.
            let pc = self.pc;
            self.fetch(bus);
            self.pc = pc;
            return;
        }
        let mut index = self.prefix;
        self.prefix = Index::Hl;
        let mut code = self.fetch(bus);
        if index == Index::Hl && (code == 0xDD || code == 0xFD) {
            index = if code == 0xDD { Index::Ix } else { Index::Iy };
            code = self.fetch(bus);
            // A prefix counts as an instruction that sets no flags.
            last_q = 0;
        }
        match code {
            0xDD | 0xFD => {
                // Only the last prefix counts. Memory may hold nothing else, so this has to return.
                self.prefix = if code == 0xDD { Index::Ix } else { Index::Iy };
                self.shielded = true;
            }
            0xCB => self.bits(bus, index),
            0xED => self.extended(bus),
            _ => self.plain(bus, code, index, last_q),
        }
    }

    /// Takes a maskable interrupt if the processor lets it, and says whether it did.
    pub fn interrupt<B: Bus>(&mut self, bus: &mut B) -> bool {
        if !self.iff1 || self.shielded {
            return false;
        }
        if self.loaded_iff2 {
            // LD A,I and LD A,R lose the flag if an interrupt follows at once.
            self.f &= !PARITY;
        }
        self.halted = false;
        self.iff1 = false;
        self.iff2 = false;
        self.q = 0;
        self.r = (self.r & 0x80) | (self.r.wrapping_add(1) & 0x7F);
        self.wait(7);
        let pc = self.pc;
        self.push(bus, pc);
        self.pc = if self.mode == 2 {
            let vector = word(self.i, 0xFF);
            self.read_word(bus, vector)
        } else {
            0x0038
        };
        self.wz = self.pc;
        true
    }

    fn plain<B: Bus>(&mut self, bus: &mut B, code: u8, index: Index, last_q: u8) {
        let group = code >> 6;
        let middle = (code >> 3) & 7;
        let last = code & 7;
        match group {
            0 => self.first_quarter(bus, middle, last, index, last_q),
            1 => {
                if code == 0x76 {
                    self.halted = true;
                } else if last == 6 {
                    let address = self.address(bus, index);
                    let value = self.read(bus, address);
                    self.set_register(middle, Index::Hl, value);
                } else if middle == 6 {
                    let address = self.address(bus, index);
                    let value = self.register(last, Index::Hl);
                    self.write(bus, address, value);
                } else {
                    let value = self.register(last, index);
                    self.set_register(middle, index, value);
                }
            }
            2 => {
                let value = if last == 6 {
                    let address = self.address(bus, index);
                    self.read(bus, address)
                } else {
                    self.register(last, index)
                };
                self.arithmetic(middle, value);
            }
            _ => self.last_quarter(bus, middle, last, index),
        }
    }

    fn jump_relative<B: Bus>(&mut self, bus: &mut B, taken: bool) {
        let offset = self.operand(bus);
        if taken {
            let last = self.pc.wrapping_sub(1);
            self.idle(bus, last, 5);
            self.pc = self.pc.wrapping_add(offset as i8 as i16 as u16);
            self.wz = self.pc;
        }
    }

    /// The instructions from 00 to 3F.
    fn first_quarter<B: Bus>(
        &mut self,
        bus: &mut B,
        middle: u8,
        last: u8,
        index: Index,
        last_q: u8,
    ) {
        let number = middle >> 1;
        let odd = middle & 1 == 1;
        match last {
            0 => match middle {
                0 => {}
                1 => {
                    let other = self.other_af;
                    self.other_af = self.af();
                    self.set_af(other);
                }
                2 => {
                    self.idle_refresh(bus, 1);
                    self.b = self.b.wrapping_sub(1);
                    let taken = self.b != 0;
                    self.jump_relative(bus, taken);
                }
                3 => self.jump_relative(bus, true),
                _ => {
                    let taken = self.condition(middle & 3);
                    self.jump_relative(bus, taken);
                }
            },
            1 => {
                if odd {
                    self.idle_refresh(bus, 7);
                    let value = self.pair(number, index);
                    self.add_pair(index, value);
                } else {
                    let value = self.operand_word(bus);
                    self.set_pair(number, index, value);
                }
            }
            2 => self.load_indirect(bus, middle, index),
            3 => {
                self.idle_refresh(bus, 2);
                let value = self.pair(number, index);
                let value = if odd { value.wrapping_sub(1) } else { value.wrapping_add(1) };
                self.set_pair(number, index, value);
            }
            4 | 5 => {
                if middle == 6 {
                    let address = self.address(bus, index);
                    let value = self.read(bus, address);
                    self.idle(bus, address, 1);
                    let value =
                        if last == 4 { self.increment(value) } else { self.decrement(value) };
                    self.write(bus, address, value);
                } else {
                    let value = self.register(middle, index);
                    let value =
                        if last == 4 { self.increment(value) } else { self.decrement(value) };
                    self.set_register(middle, index, value);
                }
            }
            6 => {
                if middle != 6 {
                    let value = self.operand(bus);
                    self.set_register(middle, index, value);
                } else if index == Index::Hl {
                    let value = self.operand(bus);
                    let address = self.hl();
                    self.write(bus, address, value);
                } else {
                    let address = self.displaced(bus, index);
                    let value = self.operand(bus);
                    let last = self.pc.wrapping_sub(1);
                    self.idle(bus, last, 2);
                    self.write(bus, address, value);
                }
            }
            _ => self.accumulator(middle, last_q),
        }
    }

    /// The loads between a register and an address that a register or the instruction gives.
    fn load_indirect<B: Bus>(&mut self, bus: &mut B, middle: u8, index: Index) {
        let a = self.a;
        match middle {
            0 | 2 => {
                let address = if middle == 0 { self.bc() } else { self.de() };
                self.write(bus, address, a);
                self.wz = word(a, low(address.wrapping_add(1)));
            }
            1 | 3 => {
                let address = if middle == 1 { self.bc() } else { self.de() };
                self.a = self.read(bus, address);
                self.wz = address.wrapping_add(1);
            }
            4 => {
                let address = self.operand_word(bus);
                let value = self.pointer(index);
                self.write_word(bus, address, value);
                self.wz = address.wrapping_add(1);
            }
            5 => {
                let address = self.operand_word(bus);
                let value = self.read_word(bus, address);
                self.set_pointer(index, value);
                self.wz = address.wrapping_add(1);
            }
            6 => {
                let address = self.operand_word(bus);
                self.write(bus, address, a);
                self.wz = word(a, low(address.wrapping_add(1)));
            }
            _ => {
                let address = self.operand_word(bus);
                self.a = self.read(bus, address);
                self.wz = address.wrapping_add(1);
            }
        }
    }

    fn call<B: Bus>(&mut self, bus: &mut B, taken: bool) {
        let target = self.operand_word(bus);
        self.wz = target;
        if taken {
            let last = self.pc.wrapping_sub(1);
            self.idle(bus, last, 1);
            let pc = self.pc;
            self.push(bus, pc);
            self.pc = target;
        }
    }

    fn return_to_caller<B: Bus>(&mut self, bus: &mut B) {
        self.pc = self.pop(bus);
        self.wz = self.pc;
    }

    /// The instructions from C0 to FF.
    fn last_quarter<B: Bus>(&mut self, bus: &mut B, middle: u8, last: u8, index: Index) {
        let number = middle >> 1;
        let odd = middle & 1 == 1;
        match last {
            0 => {
                self.idle_refresh(bus, 1);
                if self.condition(middle) {
                    self.return_to_caller(bus);
                }
            }
            1 => {
                if !odd {
                    let value = self.pop(bus);
                    if number == 3 {
                        self.set_af(value);
                    } else {
                        self.set_pair(number, index, value);
                    }
                } else {
                    match number {
                        0 => self.return_to_caller(bus),
                        1 => {
                            let (bc, de, hl) = (self.bc(), self.de(), self.hl());
                            let (other_bc, other_de, other_hl) =
                                (self.other_bc, self.other_de, self.other_hl);
                            self.set_bc(other_bc);
                            self.set_de(other_de);
                            self.set_hl(other_hl);
                            self.other_bc = bc;
                            self.other_de = de;
                            self.other_hl = hl;
                        }
                        2 => self.pc = self.pointer(index),
                        _ => {
                            self.idle_refresh(bus, 2);
                            self.sp = self.pointer(index);
                        }
                    }
                }
            }
            2 => {
                let target = self.operand_word(bus);
                self.wz = target;
                if self.condition(middle) {
                    self.pc = target;
                }
            }
            3 => match middle {
                0 => {
                    self.pc = self.operand_word(bus);
                    self.wz = self.pc;
                }
                2 => {
                    let a = self.a;
                    let port = word(a, self.operand(bus));
                    self.output(bus, port, a);
                    self.wz = word(a, low(port.wrapping_add(1)));
                }
                3 => {
                    let port = word(self.a, self.operand(bus));
                    self.a = self.input(bus, port);
                    self.wz = port.wrapping_add(1);
                }
                4 => {
                    let sp = self.sp;
                    let above = sp.wrapping_add(1);
                    let value = self.read_word(bus, sp);
                    self.idle(bus, above, 1);
                    let old = self.pointer(index);
                    self.write(bus, above, high(old));
                    self.write(bus, sp, low(old));
                    self.idle(bus, sp, 2);
                    self.set_pointer(index, value);
                    self.wz = value;
                }
                5 => {
                    // This one ignores prefixes.
                    let (de, hl) = (self.de(), self.hl());
                    self.set_de(hl);
                    self.set_hl(de);
                }
                6 => {
                    self.iff1 = false;
                    self.iff2 = false;
                }
                _ => {
                    self.iff1 = true;
                    self.iff2 = true;
                    self.shielded = true;
                }
            },
            4 => {
                let taken = self.condition(middle);
                self.call(bus, taken);
            }
            5 => {
                if odd {
                    // The other odd ones are the prefixes, which `step` handles.
                    self.call(bus, true);
                } else {
                    self.idle_refresh(bus, 1);
                    let value =
                        if number == 3 { self.af() } else { self.pair(number, index) };
                    self.push(bus, value);
                }
            }
            6 => {
                let value = self.operand(bus);
                self.arithmetic(middle, value);
            }
            _ => {
                self.idle_refresh(bus, 1);
                let pc = self.pc;
                self.push(bus, pc);
                self.pc = (middle as u16) << 3;
                self.wz = self.pc;
            }
        }
    }

    /// The instructions after CB: rotations and single bits.
    fn bits<B: Bus>(&mut self, bus: &mut B, index: Index) {
        let (code, address) = if index == Index::Hl {
            let code = self.fetch(bus);
            (code, self.hl())
        } else {
            // The displacement comes first, and the code is read as data.
            let address = self.displaced(bus, index);
            let code = self.operand(bus);
            let last = self.pc.wrapping_sub(1);
            self.idle(bus, last, 2);
            (code, address)
        };
        let group = code >> 6;
        let bit = (code >> 3) & 7;
        let number = code & 7;
        let in_memory = index != Index::Hl || number == 6;

        let value = if in_memory {
            let value = self.read(bus, address);
            self.idle(bus, address, 1);
            value
        } else {
            self.register(number, Index::Hl)
        };
        let result = match group {
            0 => self.rotate(bit, value),
            1 => {
                let copies = if in_memory { high(self.wz) } else { value };
                self.test_bit(bit, value, copies);
                return;
            }
            2 => value & !(1u8 << bit),
            _ => value | (1u8 << bit),
        };
        if in_memory {
            self.write(bus, address, result);
        }
        if number != 6 {
            // With a prefix, the result goes both to memory and to this register.
            self.set_register(number, Index::Hl, result);
        }
    }

    /// The instructions after ED.
    fn extended<B: Bus>(&mut self, bus: &mut B) {
        let code = self.fetch(bus);
        let middle = (code >> 3) & 7;
        let last = code & 7;
        let number = middle >> 1;
        let odd = middle & 1 == 1;
        if code >> 6 == 2 && last < 4 && middle >= 4 {
            let backwards = odd;
            let repeats = middle >= 6;
            match last {
                0 => self.block_load(bus, backwards, repeats),
                1 => self.block_compare(bus, backwards, repeats),
                2 => self.block_input(bus, backwards, repeats),
                _ => self.block_output(bus, backwards, repeats),
            }
            return;
        }
        if code >> 6 != 1 {
            return;
        }
        match last {
            0 => {
                let port = self.bc();
                let value = self.input(bus, port);
                self.wz = port.wrapping_add(1);
                if middle != 6 {
                    self.set_register(middle, Index::Hl, value);
                }
                let carry = self.f & CARRY;
                self.set_flags(carry | shape(value) | parity(value));
            }
            1 => {
                let port = self.bc();
                let value = if middle == 6 { 0 } else { self.register(middle, Index::Hl) };
                self.output(bus, port, value);
                self.wz = port.wrapping_add(1);
            }
            2 => {
                self.idle_refresh(bus, 7);
                let value = self.pair(number, Index::Hl);
                self.carry_pair(value, !odd);
            }
            3 => {
                let address = self.operand_word(bus);
                if odd {
                    let value = self.read_word(bus, address);
                    self.set_pair(number, Index::Hl, value);
                } else {
                    let value = self.pair(number, Index::Hl);
                    self.write_word(bus, address, value);
                }
                self.wz = address.wrapping_add(1);
            }
            4 => {
                let a = self.a;
                self.a = 0;
                self.subtract(a, 0);
            }
            5 => {
                self.iff1 = self.iff2;
                self.return_to_caller(bus);
            }
            6 => {
                self.mode = match middle & 3 {
                    2 => 1,
                    3 => 2,
                    _ => 0,
                }
            }
            _ => match middle {
                0 => {
                    self.idle_refresh(bus, 1);
                    self.i = self.a;
                }
                1 => {
                    self.idle_refresh(bus, 1);
                    self.r = self.a;
                }
                2 | 3 => {
                    self.idle_refresh(bus, 1);
                    let value = if middle == 2 { self.i } else { self.r };
                    self.a = value;
                    let flags = (self.f & CARRY) | shape(value) | when(self.iff2, PARITY);
                    self.set_flags(flags);
                    self.loaded_iff2 = true;
                }
                4 | 5 => {
                    // RRD and RLD move decimal digits between A and memory.
                    let address = self.hl();
                    let value = self.read(bus, address);
                    self.idle(bus, address, 4);
                    let a = self.a;
                    let (digit, stored) = if middle == 4 {
                        (value & 0x0F, (value >> 4) | (a << 4))
                    } else {
                        (value >> 4, (value << 4) | (a & 0x0F))
                    };
                    self.write(bus, address, stored);
                    self.a = (a & 0xF0) | digit;
                    self.wz = address.wrapping_add(1);
                    let flags = (self.f & CARRY) | shape(self.a) | parity(self.a);
                    self.set_flags(flags);
                }
                _ => {}
            },
        }
    }

    fn move_by(value: u16, backwards: bool) -> u16 {
        if backwards { value.wrapping_sub(1) } else { value.wrapping_add(1) }
    }

    /// Goes back to the start of a block instruction that isn't finished.
    fn repeat<B: Bus>(&mut self, bus: &mut B, address: u16) {
        self.idle(bus, address, 5);
        self.pc = self.pc.wrapping_sub(2);
        self.wz = self.pc.wrapping_add(1);
        let flags = (self.f & !COPIES) | (high(self.pc) & COPIES);
        self.set_flags(flags);
    }

    /// LDI, LDD, LDIR and LDDR.
    fn block_load<B: Bus>(&mut self, bus: &mut B, backwards: bool, repeats: bool) {
        let (from, to) = (self.hl(), self.de());
        let value = self.read(bus, from);
        self.write(bus, to, value);
        self.idle(bus, to, 2);
        self.set_hl(Cpu::move_by(from, backwards));
        self.set_de(Cpu::move_by(to, backwards));
        let count = self.bc().wrapping_sub(1);
        self.set_bc(count);
        let sum = value.wrapping_add(self.a);
        let flags = (self.f & (SIGN | ZERO | CARRY))
            | (sum & 0x08)
            | ((sum & 0x02) << 4)
            | when(count != 0, PARITY);
        self.set_flags(flags);
        if repeats && count != 0 {
            self.repeat(bus, to);
        }
    }

    /// CPI, CPD, CPIR and CPDR.
    fn block_compare<B: Bus>(&mut self, bus: &mut B, backwards: bool, repeats: bool) {
        let address = self.hl();
        let value = self.read(bus, address);
        self.idle(bus, address, 5);
        self.set_hl(Cpu::move_by(address, backwards));
        let count = self.bc().wrapping_sub(1);
        self.set_bc(count);
        self.wz = Cpu::move_by(self.wz, backwards);
        let (result, flags) = self.difference(value, 0);
        let half = flags & HALF;
        let rest = result.wrapping_sub(half >> 4);
        let flags = (self.f & CARRY)
            | (flags & (SIGN | ZERO | HALF))
            | SUBTRACT
            | (rest & 0x08)
            | ((rest & 0x02) << 4)
            | when(count != 0, PARITY);
        self.set_flags(flags);
        if repeats && count != 0 && result != 0 {
            self.repeat(bus, address);
        }
    }

    /// The flags of the block instructions for ports. `sum` is the byte plus a register.
    fn block_port_flags(&mut self, value: u8, sum: u16) {
        let b = self.b;
        let flags = shape(b)
            | when(sum > 0xFF, HALF | CARRY)
            | parity((low(sum) & 7) ^ b)
            | ((value >> 6) & SUBTRACT);
        self.set_flags(flags);
    }

    /// A port's block instruction changes more flags if it is to run again.
    fn repeat_port<B: Bus>(&mut self, bus: &mut B, address: u16, value: u8) {
        self.repeat(bus, address);
        let b = self.b;
        let mut flags = self.f;
        let mixed = if flags & CARRY != 0 {
            flags &= !HALF;
            if value & 0x80 != 0 {
                flags |= when(b & 0x0F == 0, HALF);
                b.wrapping_sub(1)
            } else {
                flags |= when(b & 0x0F == 0x0F, HALF);
                b.wrapping_add(1)
            }
        } else {
            b
        };
        flags ^= parity(mixed & 7) ^ PARITY;
        self.set_flags(flags);
    }

    /// INI, IND, INIR and INDR.
    fn block_input<B: Bus>(&mut self, bus: &mut B, backwards: bool, repeats: bool) {
        self.idle_refresh(bus, 1);
        let port = self.bc();
        let address = self.hl();
        let value = self.input(bus, port);
        self.write(bus, address, value);
        self.wz = Cpu::move_by(port, backwards);
        self.b = self.b.wrapping_sub(1);
        self.set_hl(Cpu::move_by(address, backwards));
        let neighbour = low(Cpu::move_by(self.c as u16, backwards));
        self.block_port_flags(value, (value as u16).wrapping_add(neighbour as u16));
        if repeats && self.b != 0 {
            self.repeat_port(bus, address, value);
        }
    }

    /// OUTI, OUTD, OTIR and OTDR.
    fn block_output<B: Bus>(&mut self, bus: &mut B, backwards: bool, repeats: bool) {
        self.idle_refresh(bus, 1);
        let address = self.hl();
        let value = self.read(bus, address);
        self.b = self.b.wrapping_sub(1);
        let port = self.bc();
        self.output(bus, port, value);
        self.wz = Cpu::move_by(port, backwards);
        self.set_hl(Cpu::move_by(address, backwards));
        let l = self.l;
        self.block_port_flags(value, (value as u16).wrapping_add(l as u16));
        if repeats && self.b != 0 {
            self.repeat_port(bus, port, value);
        }
    }
}
