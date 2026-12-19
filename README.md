# A ZX Spectrum in Rattle

A 48K ZX Spectrum emulator written in [Rattle](https://github.com/anthropics/rattle), a Rust-like language with proofs. The emulator is a Linux program that runs in WSL, and a page in your browser is its screen, keyboard and speaker.

**No proofs are checked yet.** It's built with `--unproved`, so Rattle guarantees nothing about it. What it has is tests.

## What works

- The Z80, with its undocumented instructions, flags and timing
- The screen at 50 frames a second, the keyboard and the beeper
- `.tap` tapes that use the ROM's own loader, and 48K `.sna` snapshots

It doesn't have memory contention, border effects within a frame, `.z80` files, joysticks or tapes with their own loaders.

## Which Rattle this uses

Rattle is a research preview with no version numbers or official builds, so this is the exact one that it was made and tested with.

| | |
|---|---|
| Source | [anthropics/rattle](https://github.com/anthropics/rattle) at commit [`3237c1496bb7566637d2bacf51c67d8c984d4e56`](https://github.com/anthropics/rattle/commit/3237c1496bb7566637d2bacf51c67d8c984d4e56), from 17 December 2026 |
| Compiler | An **unofficial** prebuilt one, from [suryarajendhran/rattle-builds](https://github.com/suryarajendhran/rattle-builds), release `rattle-3237c1496` |
| Its archive | `rattle-x86_64-unknown-linux-musl.tar.gz`, SHA-256 `509ed75e6e466a3a7220822d75ddd119bac5bd3feea1ca69dd84c620b00d9859` |
| The `rattle` executable | SHA-256 `f33002fbf311d44a0c1d4df229dbcbed5bdb06e401a992fb12f615fdc35747e0` |
| Standard library | Compiled from the source above with that compiler, by Bazel 9.3.1 |
| System | Ubuntu 26.04.1 in WSL 2 |

We didn't build the compiler ourselves, which takes hours and 32 GiB of memory. Rattle's build is meant to be reproducible, and on 19 December 2026 five other publishers listed the same hash for the executable. That suggests that it came from the public source, but it isn't proof. If you'd rather not trust it, follow [Rattle's instructions](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/README.md#building-from-source) to build your own.

## Setting up

You need Windows with WSL 2 and a distribution named `Ubuntu`. The scripts expect this inside it:

- a user named `rattle`
- Rattle's source in `/home/rattle/src`, at the commit above, with its compiler at `rattle/build/rattle`
- Rattle's library, built from its `rattle` folder with
  `bazel build --output_groups=code //library/{core,os,access,heap,global,alloc,std}`

Then put a 48K Spectrum ROM, which is 16,384 bytes, at `roms/48.rom`. It's Amstrad's copyright and isn't included here.

## Playing

Run `play.cmd`, open <http://localhost:4848/>, and drop a game on the page. Only this computer can connect. Refreshing the page restarts the Spectrum.

| PC | Spectrum |
|---|---|
| Shift | Caps Shift |
| Ctrl | Symbol Shift |
| Tab | Both, for extended mode |
| Esc | Break |

Arrows, Backspace and punctuation work as they are.

## Testing

```powershell
wsl -d Ubuntu -u root -- bash tools/get_tests.sh
wsl -d Ubuntu -u root -- bash tools/wsl.sh './zx steps /home/rattle/zxtests/z80tests.bin'
wsl -d Ubuntu -u root -- bash tools/wsl.sh './zx cpm tests/zexall.com'
```

The first suite is [SingleStepTests](https://github.com/SingleStepTests/z80), with 1,000 cases for each of 1,604 instruction sequences. The second is [ZEXALL](https://github.com/agn453/ZEXALL). Both pass.

## The code

| File | Contents |
|---|---|
| `src/z80.rs` | The processor |
| `src/spectrum.rs` | Memory, ports and the picture |
| `src/beeper.rs` | Sound |
| `src/files.rs` | Tapes and snapshots |
| `src/keys.rs` | Key presses, paced so that the ROM sees them |
| `src/web.rs`, `src/page.html` | The server and its page |
| `src/png.rs` | Screenshots |
| `src/checks.rs` | The test runners |
| `tools/wsl.sh` | Builds and runs it as an unprivileged user with the Windows drives hidden |

## Who wrote it

Claude Opus 5.5, Anthropic's AI model, wrote the code, the tests' runners and this README in Claude Code, at the request and under the direction of the repository's owner. It was written afresh and isn't a port of another emulator, but it rests on decades of work by the people who documented the Z80 and the Spectrum, and on the authors of the test suites above.
