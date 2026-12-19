@echo off
rem Builds the emulator if it has changed, and serves it at http://localhost:4848/ until Ctrl+C.
wsl -d Ubuntu -u root --cd "%~dp0." -- bash tools/wsl.sh "./zx serve roms/48.rom 4848"
