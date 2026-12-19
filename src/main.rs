//! A ZX Spectrum emulator.

mod beeper;
mod checks;
mod files;
mod film;
mod keys;
mod png;
mod spectrum;
mod web;
mod z80;

use std::process::ExitCode;

use files::Tape;
use keys::Keys;
use spectrum::Spectrum;

const USAGE: &str = "usage: zx serve ROM PORT           play in a browser on this computer
       zx tape ROM GAME.tap FRAMES OUT.png OUT.sna
                                  load a tape, run for FRAMES more, and save both
       zx snap ROM GAME FRAMES OUT.png
                                  run a .sna or .z80 snapshot for FRAMES and save the screen
       zx film ROM SCRIPT PICTURES SOUND
                                  play from a script and save it, as src/film.rs says
       zx steps TESTS.bin          check each instruction
       zx cpm PROGRAM.com         run ZEXDOC or ZEXALL
       zx boot ROM FRAMES OUT.png run for FRAMES fiftieths of a second and save the screen";

fn boot(rom: &str, frames: &str, out: &str) -> Result<(), String> {
    let rom = std::fs::read(rom).map_err(|error| format!("can't read the ROM: {}", error))?;
    let frames: u32 = frames.parse().map_err(|_| String::from("FRAMES has to be a number"))?;
    let mut machine = Spectrum::new(&rom).ok_or(String::from("the ROM has to be 16384 bytes"))?;
    for _ in 0..frames {
        machine.frame();
    }
    picture(&machine, out)
}

fn picture(machine: &Spectrum, out: &str) -> Result<(), String> {
    let image = png::encode(machine.picture(), spectrum::WIDTH, spectrum::HEIGHT, 2);
    std::fs::write(out, &image).map_err(|error| format!("can't write the picture: {}", error))
}

fn file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("can't read {}: {}", path, error))
}

fn tape(args: &[String]) -> Result<(), String> {
    let mut machine = Spectrum::new(&file(&args[2])?).ok_or(String::from("bad ROM"))?;
    let tape = Tape::parse(&file(&args[3])?).ok_or(String::from("that isn't a .tap file"))?;
    let frames: u32 = args[4].parse().map_err(|_| String::from("FRAMES has to be a number"))?;
    for _ in 0..spectrum::BOOT_FRAMES {
        machine.frame();
    }
    machine.tape = tape;
    let mut keys = Keys::new();
    keys.type_load();
    for _ in 0..frames {
        keys.apply(&mut machine);
        machine.frame();
    }
    picture(&machine, &args[5])?;
    std::fs::write(args[6].as_str(), &files::save_snapshot(&machine))
        .map_err(|error| format!("can't write the snapshot: {}", error))
}

fn snap(args: &[String]) -> Result<(), String> {
    let mut machine = Spectrum::new(&file(&args[2])?).ok_or(String::from("bad ROM"))?;
    let bytes = file(&args[3])?;
    let good = if args[3].ends_with(".z80") {
        files::load_z80(&mut machine, &bytes)
    } else {
        files::load_snapshot(&mut machine, &bytes)
    };
    if !good {
        return Err(String::from("that isn't a 48K snapshot"));
    }
    let frames: u32 = args[4].parse().map_err(|_| String::from("FRAMES has to be a number"))?;
    for _ in 0..frames {
        machine.frame();
    }
    picture(&machine, &args[5])
}

fn serve(rom: &str, port: &str) -> Result<(), String> {
    let rom = std::fs::read(rom).map_err(|error| format!("can't read the ROM: {}", error))?;
    if rom.len() != 0x4000 {
        return Err(String::from("the ROM has to be 16384 bytes"));
    }
    let port: u16 = port.parse().map_err(|_| String::from("PORT has to be a number"))?;
    web::serve(rom, port).map_err(|error| format!("can't serve: {}", error))
}

fn run(args: &[String]) -> Result<bool, String> {
    let command = if args.len() > 1 { args[1].as_str() } else { "" };
    if command == "steps" && args.len() == 3 {
        let bytes = std::fs::read(args[2].as_str()).map_err(|error| format!("{}", error))?;
        Ok(checks::single_steps(bytes))
    } else if command == "cpm" && args.len() == 3 {
        let bytes = std::fs::read(args[2].as_str()).map_err(|error| format!("{}", error))?;
        Ok(checks::cpm(bytes))
    } else if command == "boot" && args.len() == 5 {
        boot(&args[2], &args[3], &args[4])?;
        Ok(true)
    } else if command == "tape" && args.len() == 7 {
        tape(args)?;
        Ok(true)
    } else if command == "snap" && args.len() == 6 {
        snap(args)?;
        Ok(true)
    } else if command == "film" && args.len() == 6 {
        let script = String::from_utf8_lossy(&file(&args[3])?).to_string();
        film::film(&file(&args[2])?, &script, &args[4], &args[5])?;
        Ok(true)
    } else if command == "serve" && args.len() == 4 {
        serve(&args[2], &args[3])?;
        Ok(true)
    } else {
        Err(String::from(USAGE))
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("{}", message);
            ExitCode::FAILURE
        }
    }
}
