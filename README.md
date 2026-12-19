# A ZX Spectrum in Rattle

A 48K ZX Spectrum emulator written in [Rattle](https://github.com/anthropics/rattle), a Rust-like language with proofs. The emulator is a Linux program that runs in WSL, and a page in your browser is its screen, keyboard and speaker.

**Rattle proves the whole emulator memory safe** each time it's built, down to the executable, and without a handwritten proof. See [what that means](#what-is-proved) and what it doesn't.

![The intro, with rainbow bars in the border around its title](docs/intro.png)

![Cyclone, running in the emulator's page in a browser](docs/cyclone.png)

*Cyclone © Vortex Software. It isn't included, but you can get it from [World of Spectrum](https://worldofspectrum.org/archive/software/games/cyclone-vortex-software).*

![A BASIC program that prints "hello from rattle!" until the Spectrum asks whether to scroll](docs/basic.png)

## What works

- The Z80, with its undocumented instructions, flags and timing
- The screen at 50 frames a second, drawn as the beam moves, and the keyboard and beeper
- Memory and port contention, and the floating bus, which Sidewize needs
- A Kempston or Interface 2 joystick, from the arrow keys or a gamepad
- `.tap` tapes that use the ROM's own loader, and 48K `.sna` and `.z80` snapshots

It doesn't load tapes that have their own loaders. Changes to the border within a frame show, but their exact place hasn't been checked.

## What is proved

Building the emulator checks a proof that it has no undefined behaviour. If Rattle is right, then no game, key press or web request can make it read or write memory that it shouldn't. That covers the processor, the picture, the sound, the file loaders and the web server.

- **It isn't proved to be a correct Spectrum.** The evidence for that is [the tests](#testing).
- **It may still stop with an error.** Arithmetic that overflows or a bad index ends the program, but can't corrupt it.
- **The page isn't covered.** It's ordinary JavaScript, in `src/page.html`.
- **It rests on Rattle,** which is an unaudited research preview with [known holes](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/docs/THREAT_MODEL.md), and on the compiler described below.

To see it refuse something, add an unchecked read through a raw pointer to any file in `src` and build again.

## Which Rattle this uses

Rattle is a research preview with no version numbers or official builds, so this is the exact one that it was made and tested with.

| | |
|---|---|
| Source | [anthropics/rattle](https://github.com/anthropics/rattle) at commit [`3237c1496bb7566637d2bacf51c67d8c984d4e56`](https://github.com/anthropics/rattle/commit/3237c1496bb7566637d2bacf51c67d8c984d4e56), from 17 December 2026 |
| Compiler | An **unofficial** prebuilt one, from [suryarajendhran/rattle-builds](https://github.com/suryarajendhran/rattle-builds), release `rattle-3237c1496` |
| Its archive | `rattle-x86_64-unknown-linux-musl.tar.gz`, SHA-256 `509ed75e6e466a3a7220822d75ddd119bac5bd3feea1ca69dd84c620b00d9859` |
| The `rattle` executable | SHA-256 `f33002fbf311d44a0c1d4df229dbcbed5bdb06e401a992fb12f615fdc35747e0` |
| Standard library | Compiled and proved from the source above with that compiler, by Bazel 9.3.1 |
| System | Ubuntu 26.04.1 in WSL 2 |

We didn't build the compiler ourselves, which takes hours and 32 GiB of memory. Rattle's build is meant to be reproducible, and on 19 December 2026 five other publishers listed the same hash for the executable. That suggests that it came from the public source, but it isn't proof. If you'd rather not trust it, follow [Rattle's instructions](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/README.md#building-from-source) to build your own.

## Setting up

You need Windows with WSL 2 and a distribution named `Ubuntu`. The scripts expect this inside it:

- a user named `rattle`
- Rattle's source in `/home/rattle/src`, at the commit above, with its compiler at `rattle/build/rattle`
- [Bazelisk](https://github.com/bazelbuild/bazelisk), installed as `bazel`, and `gcc`

Then put a 48K Spectrum ROM, which is 16,384 bytes, at `roms/48.rom`. It's Amstrad's copyright and isn't included here.

## Playing

The first build also checks the proofs of Rattle's own library. That took 7 minutes on a Ryzen 9 5900HX with 15 GB of memory for WSL. After that, a build takes well under a minute.

Run `play.cmd`, open <http://localhost:4848/>, and drop a game on the page. Only this computer can connect. To start, try `intro/intro.tap`, which is ours. Any key ends it. Refreshing the page restarts the Spectrum.

| PC | Spectrum |
|---|---|
| Shift | Caps Shift |
| Ctrl | Symbol Shift |
| Tab | Both, for extended mode |
| Esc | Break |

Arrows, Backspace and punctuation work as they are.

The Joystick button switches between none, a Kempston and an Interface 2. With one on, the arrows move it and right Ctrl or right Alt fires. A gamepad's stick, cross and buttons work too. Leave it off unless the game wants it.

## Testing

```powershell
wsl -d Ubuntu -u root -- bash tools/get_tests.sh
wsl -d Ubuntu -u root -- bash tools/wsl.sh './zx steps /home/rattle/zxtests/z80tests.bin'
wsl -d Ubuntu -u root -- bash tools/wsl.sh './zx cpm tests/zexall.com'
```

The first suite is [SingleStepTests](https://github.com/SingleStepTests/z80), with 1,000 cases for each of 1,604 instruction sequences. The second is [ZEXALL](https://github.com/agn453/ZEXALL). Both pass.

For the ULA's timing, it passes Ramsoft's Floating Spy and the 48K tests in Philip Kendall's fusetest and contention test, and Float48K reads the bytes that a [48K Spectrum's floating bus](https://sinclair.wiki.zxnet.co.uk/wiki/Floating_bus) should have. These programs are [listed here](https://github.com/redcode/ZXSpectrum/wiki/Tests), and load like games.

The proved program was also given 2,000 damaged, random or made-up tapes and snapshots. It refused some and ran the rest, and never crashed.

## The code

| File | Contents |
|---|---|
| `src/z80.rs` | The processor |
| `src/spectrum.rs` | Memory, ports, the ULA's timing and the picture |
| `src/beeper.rs` | Sound |
| `src/files.rs` | Tapes and snapshots |
| `src/keys.rs` | Key presses, paced so that the ROM sees them |
| `src/web.rs`, `src/page.html` | The server and its page |
| `src/png.rs` | Screenshots |
| `src/checks.rs` | The test runners |
| `src/film.rs` | Plays from a script and saves the pictures and sound, to make a video from |
| `intro/intro.asm` | A Spectrum intro in Z80 assembly. Build it with `pasmo --tapbas intro.asm intro.tap`. |
| `tools/wsl.sh` | Builds, proves and runs it as an unprivileged user with the Windows drives hidden |

## Who wrote it

Claude Opus 5.5, Anthropic's AI model, wrote the code, the tests' runners and this README in Claude Code, at the request and under the direction of markh (mark1010). It was written afresh and isn't a port of another emulator, but it rests on decades of work by the people who documented the Z80 and the Spectrum, and on the authors of the test suites above.

## Licence

[MIT](LICENSE), for the code, the intro and the text. The games in the screenshots belong to their owners, and so does the Spectrum's ROM.
