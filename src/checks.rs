//! Runs the processor against two test suites: SingleStepTests, which checks each instruction's
//! whole effect, and ZEXDOC/ZEXALL, which are CP/M programs that check themselves.

use std::io::{self, Write};

use crate::z80::{Bus, Cpu};

/// 64K of memory and nothing else, which records what happens at its ports.
struct Plain {
    memory: Vec<u8>,
    inputs: Vec<u8>,
    next_input: usize,
    ports: Vec<(u16, u8, bool)>,
}

impl Plain {
    fn new() -> Plain {
        Plain { memory: vec![0u8; 65536], inputs: Vec::new(), next_input: 0, ports: Vec::new() }
    }
}

impl Bus for Plain {
    fn read(&mut self, address: u16, _time: u64) -> u8 {
        self.memory[address as usize]
    }

    fn write(&mut self, address: u16, value: u8, _time: u64) {
        self.memory[address as usize] = value;
    }

    fn input(&mut self, port: u16, _time: u64) -> u8 {
        let value = if self.next_input < self.inputs.len() {
            self.inputs[self.next_input]
        } else {
            0xFF
        };
        self.next_input += 1;
        self.ports.push((port, value, false));
        value
    }

    fn output(&mut self, port: u16, value: u8, _time: u64) {
        self.ports.push((port, value, true));
    }

    fn delay(&mut self, _address: u16, _time: u64) -> u64 {
        0
    }

    fn port_delay(&mut self, _port: u16, _time: u64) -> u64 {
        0
    }
}

/// Reads the file that tools/convert_tests.py writes.
struct Reader {
    bytes: Vec<u8>,
    at: usize,
}

impl Reader {
    fn done(&self) -> bool {
        self.at >= self.bytes.len()
    }

    fn next(&mut self) -> u16 {
        let value = (self.bytes[self.at] as u16) | ((self.bytes[self.at + 1] as u16) << 8);
        self.at += 2;
        value
    }
}

const REGISTERS: usize = 25;
const NAMES: [&str; 25] = [
    "pc", "sp", "a", "b", "c", "d", "e", "f", "h", "l", "i", "r", "ei", "wz", "ix", "iy", "af'",
    "bc'", "de'", "hl'", "im", "p", "q", "iff1", "iff2",
];

fn load(cpu: &mut Cpu, v: &[u16; 25]) {
    cpu.pc = v[0];
    cpu.sp = v[1];
    cpu.a = v[2] as u8;
    cpu.b = v[3] as u8;
    cpu.c = v[4] as u8;
    cpu.d = v[5] as u8;
    cpu.e = v[6] as u8;
    cpu.f = v[7] as u8;
    cpu.h = v[8] as u8;
    cpu.l = v[9] as u8;
    cpu.i = v[10] as u8;
    cpu.r = v[11] as u8;
    cpu.shielded = v[12] != 0;
    cpu.wz = v[13];
    cpu.ix = v[14];
    cpu.iy = v[15];
    cpu.other_af = v[16];
    cpu.other_bc = v[17];
    cpu.other_de = v[18];
    cpu.other_hl = v[19];
    cpu.mode = v[20] as u8;
    cpu.loaded_iff2 = v[21] != 0;
    cpu.q = v[22] as u8;
    cpu.iff1 = v[23] != 0;
    cpu.iff2 = v[24] != 0;
}

fn save(cpu: &Cpu) -> [u16; 25] {
    [
        cpu.pc,
        cpu.sp,
        cpu.a as u16,
        cpu.b as u16,
        cpu.c as u16,
        cpu.d as u16,
        cpu.e as u16,
        cpu.f as u16,
        cpu.h as u16,
        cpu.l as u16,
        cpu.i as u16,
        cpu.r as u16,
        cpu.shielded as u16,
        cpu.wz,
        cpu.ix,
        cpu.iy,
        cpu.other_af,
        cpu.other_bc,
        cpu.other_de,
        cpu.other_hl,
        cpu.mode as u16,
        cpu.loaded_iff2 as u16,
        cpu.q as u16,
        cpu.iff1 as u16,
        cpu.iff2 as u16,
    ]
}

/// Runs every case in the file, and says whether all passed.
pub fn single_steps(bytes: Vec<u8>) -> bool {
    let mut reader = Reader { bytes, at: 0 };
    let mut bus = Plain::new();
    let mut instructions = 0u32;
    let mut cases = 0u32;
    let mut failed_instructions = 0u32;
    let mut failed_cases = 0u32;
    while !reader.done() {
        let length = reader.next();
        let mut name = String::new();
        for _ in 0..length {
            name.push(reader.next() as u8 as char);
        }
        let count = reader.next();
        let mut failures = 0u32;
        let mut first = String::new();
        for case in 0..count {
            let mut start = [0u16; 25];
            for slot in 0..REGISTERS {
                start[slot] = reader.next();
            }
            let mut touched: Vec<u16> = Vec::new();
            for _ in 0..reader.next() {
                let address = reader.next();
                let value = reader.next() as u8;
                bus.memory[address as usize] = value;
                touched.push(address);
            }
            let mut end = [0u16; 25];
            for slot in 0..REGISTERS {
                end[slot] = reader.next();
            }
            let mut ram: Vec<(u16, u8)> = Vec::new();
            for _ in 0..reader.next() {
                let address = reader.next();
                let value = reader.next() as u8;
                ram.push((address, value));
            }
            let states = reader.next() as u64;
            let mut ports: Vec<(u16, u8, bool)> = Vec::new();
            bus.inputs.clear();
            bus.next_input = 0;
            bus.ports.clear();
            for _ in 0..reader.next() {
                let port = reader.next();
                let value = reader.next() as u8;
                let written = reader.next() != 0;
                if !written {
                    bus.inputs.push(value);
                }
                ports.push((port, value, written));
            }

            let mut cpu = Cpu::new();
            load(&mut cpu, &start);
            cpu.step(&mut bus);
            let got = save(&cpu);

            let mut report = String::new();
            for slot in 0..REGISTERS {
                if got[slot] != end[slot] {
                    report.push_str(&format!(
                        " {}={:04x} not {:04x}",
                        NAMES[slot], got[slot], end[slot]
                    ));
                }
            }
            for (address, value) in &ram {
                let found = bus.memory[*address as usize];
                if found != *value {
                    report.push_str(&format!(" ({:04x})={:02x} not {:02x}", address, found, value));
                }
            }
            if cpu.time != states {
                report.push_str(&format!(" time={} not {}", cpu.time, states));
            }
            if bus.ports != ports {
                report.push_str(" ports differ");
            }
            if !report.is_empty() {
                if failures == 0 {
                    first = format!("case {}:{}", case, report);
                }
                failures += 1;
            }
            for address in &touched {
                bus.memory[*address as usize] = 0;
            }
            for (address, _) in &ram {
                bus.memory[*address as usize] = 0;
            }
            cases += 1;
        }
        instructions += 1;
        if failures > 0 {
            failed_instructions += 1;
            failed_cases += failures;
            println!("FAIL {}: {} of {}; {}", name, failures, count, first);
        }
    }
    println!(
        "{} instructions and {} cases: {} instructions and {} cases failed",
        instructions, cases, failed_instructions, failed_cases
    );
    failed_cases == 0 && cases > 0
}

/// Runs a CP/M program that only prints, until it returns to the system.
pub fn cpm(program: Vec<u8>) -> bool {
    let mut bus = Plain::new();
    for (offset, byte) in program.iter().enumerate() {
        bus.memory[0x100 + offset] = *byte;
    }
    // The program finds the top of its memory in the jump at 5.
    bus.memory[6] = 0x00;
    bus.memory[7] = 0xF0;
    let mut cpu = Cpu::new();
    cpu.pc = 0x100;
    cpu.sp = 0xF000;
    let mut text: Vec<u8> = Vec::new();
    let mut whole: Vec<u8> = Vec::new();
    loop {
        if cpu.pc == 0 {
            break;
        }
        if cpu.pc == 5 {
            if cpu.c == 2 {
                text.push(cpu.e);
            } else if cpu.c == 9 {
                let mut address = cpu.de();
                for _ in 0..1000 {
                    let byte = bus.memory[address as usize];
                    if byte == b'$' {
                        break;
                    }
                    text.push(byte);
                    address = address.wrapping_add(1);
                }
            }
            let _ = io::stdout().write_all(&text);
            let _ = io::stdout().flush();
            whole.extend_from_slice(&text);
            text.clear();
            // Return to the caller.
            let sp = cpu.sp;
            let first = bus.memory[sp as usize] as u16;
            let second = bus.memory[sp.wrapping_add(1) as usize] as u16;
            cpu.pc = first | (second << 8);
            cpu.sp = sp.wrapping_add(2);
            continue;
        }
        cpu.step(&mut bus);
    }
    println!();
    println!("{} T-states", cpu.time);
    let output = String::from_utf8_lossy(&whole).to_string();
    !output.contains("ERROR") && output.contains("Tests complete")
}
