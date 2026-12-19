; The intro: a rainbow in the border, colours rolling through the title, and a tune in two voices.
;
; It runs on a 48K Spectrum. Build intro.tap with: pasmo --tapbas intro.asm intro.tap
;
; The main loop takes exactly one line of the picture, 224 T-states, for all the lines that matter.
; In each line it writes to the border and speaker twice, while the beam is off to the side. The ULA
; doesn't hold the processor up there, so every line takes the same time.

LINES   equ 300                 ; Lines in the main loop. The rest of the 312 is for the housekeeping.
SPEED   equ 6                   ; Frames for each step of the tune
STEPS   equ 64

TITLE   equ 0x5800 + 6 * 32 + 4 ; Where the rolling colours go: 6 rows of 24 columns
ROWS    equ 6

        org 0x8000

start:  di
        push ix
        exx
        push hl                 ; BASIC needs this one back.
        exx
        call draw

        ; An interrupt that only returns. The table has 257 bytes, as the bus can hold anything.
        ld hl, 0xFE00
        ld de, 0xFE01
        ld bc, 256
        ld (hl), 0xFD
        ldir
        ld a, 0xC9
        ld (0xFDFD), a
        ld a, 0xFE
        ld i, a
        im 2
        call tick

frame:  ei
        halt
        ; 29 T-states into the frame. Wait, so that the first write below comes 150 into a line.
        ld hl, (bars)
        ld bc, LINES
        ld a, (0)
        ld a, (0)
        ld a, (0)
        nop

line:   add ix, de              ; The bass: DE is how fast its wave goes round.
        ld a, ixh
        rla
        sbc a, a
        and 16
        or (hl)                 ; The border's colour for this line
        out (254), a
        exx
        add hl, de              ; The lead, in the other registers
        ld a, h
        exx
        rla
        sbc a, a
        and 16
        or (hl)
        jr $ + 2
        out (254), a
        inc hl
        ld a, (0)               ; 70 T-states of nothing
        ld a, (0)
        jr $ + 2
        jr $ + 2
        jr $ + 2
        nop
        nop
        dec bc
        ld a, b
        or c
        jp nz, line

        call tick
        xor a
        in a, (254)             ; Any key ends it.
        cpl
        and 31
        jr z, frame

        im 1
        exx
        pop hl
        exx
        pop ix
        ld a, 7
        out (254), a
        ei
        ret

; The housekeeping, which has about 2,500 T-states.
tick:   ; Move both waves on by the 12 lines that the main loop misses, or the notes would be flat.
        ld h, d
        ld l, e
        add hl, hl
        add hl, de
        add hl, hl
        add hl, hl
        ex de, hl
        add ix, de
        push ix
        exx
        push hl
        ld h, d
        ld l, e
        add hl, hl
        add hl, de
        add hl, hl
        add hl, hl
        pop de
        add hl, de
        exx

        ld hl, count
        inc (hl)
        ld a, (hl)

        ; Where in the bars the border starts
        and 127
        ld e, a
        ld d, 0
        ld hl, sine
        add hl, de
        ld e, (hl)
        ld hl, rainbow
        add hl, de
        ld (bars), hl

        ; Roll the title's colours, with the stack pointer as a fast pen.
        ld a, (count)
        rrca
        rrca
        and 15
        ld e, a
        ld hl, inks
        add hl, de
        ld (tick2 + 1), sp
        ld ix, TITLE + 24
        ld b, ROWS
tick1:  ld sp, ix
        ld d, (hl)
        ld e, d
        push de
        push de
        push de
        push de
        push de
        push de
        push de
        push de
        push de
        push de
        push de
        push de
        inc hl
        ld de, 32
        add ix, de
        djnz tick1
tick2:  ld sp, 0

        ; The tune
        ld hl, wait
        dec (hl)
        jr nz, tick3
        ld (hl), SPEED
        ld a, (step)
        ld l, a
        inc a
        and STEPS - 1
        ld (step), a
        ld h, 0
        add hl, hl
        add hl, hl
        ld de, tune
        add hl, de
        ld e, (hl)
        inc hl
        ld d, (hl)
        inc hl
        ld (bass), de
        ld e, (hl)
        inc hl
        ld d, (hl)
        ld (lead), de
tick3:  pop ix
        ld de, (lead)
        push de
        exx
        pop de
        exx
        ld de, (bass)
        ret

; Draws everything that stays.
draw:   xor a
        out (254), a
        ld hl, 0x4000
        ld de, 0x4001
        ld bc, 6143
        ld (hl), a
        ldir
        ld hl, 0x5800
        ld de, 0x5801
        ld bc, 767
        ld (hl), 0x47           ; Bright white on black
        ldir

        ld hl, name
        ld bc, 0x0805           ; From line 8 and column 5
        ld de, 0x0202           ; Twice as tall and twice as wide
        call big
        ld hl, rattle
        ld bc, 0x3004
        ld de, 0x0604
        call big

        ld hl, words
draw1:  ld a, (hl)
        inc hl
        or a
        ret z
        ld c, a                 ; Column, and then line
        ld b, (hl)
        inc hl
        ld de, 0x0101
        call big
        jr draw1

; Draws the text at HL, which ends with a 0, from line B and column C, with each dot D lines tall and
; E dots wide, where E is 1, 2 or 4. Returns with HL after the text.
big:    ld (scale), de
big1:   ld a, (hl)
        inc hl
        or a
        ret z
        push hl
        push bc
        ld l, a                 ; The ROM's letters are at 0x3C00 plus 8 times their code.
        ld h, 0
        add hl, hl
        add hl, hl
        add hl, hl
        ld de, 0x3C00
        add hl, de
        ld a, 8
big2:   push af
        ld a, (scale + 1)
big3:   push af
        push hl
        ld a, (hl)
        call address
        call stretch
        pop hl
        inc b
        pop af
        dec a
        jr nz, big3
        inc hl
        pop af
        dec a
        jr nz, big2
        pop bc
        ld a, (scale)
        add a, c
        ld c, a
        pop hl
        jr big1

; Puts the screen address of line B and column C in HL. Keeps A.
address:
        push af
        ld a, b
        and 7
        or 0x40
        ld h, a
        ld a, b
        rrca
        rrca
        rrca
        and 0x18
        or h
        ld h, a
        ld a, b
        add a, a
        add a, a
        and 0xE0
        or c
        ld l, a
        pop af
        ret

; Writes the dots in A to HL, each as wide as the scale says.
stretch:
        push bc
        ld d, a
        ld a, (scale)
        ld c, a                 ; Bytes to write
stretch1:
        ld e, 1                 ; Its 1 falls out once eight dots are in.
stretch2:
        rlc d
        sbc a, a
        push af
        ld a, (scale)
        ld b, a
        pop af
stretch3:
        rrca
        rl e
        jr c, stretch4
        djnz stretch3
        jr stretch2
stretch4:
        ld (hl), e
        inc l
        dec c
        jr nz, stretch1
        pop bc
        ret

name:   defb "ZX SPECTRUM", 0
rattle: defb "RATTLE", 0
; Column, line and text
words:  defb 11, 32, "written in", 0
        defb 7, 112, "by Claude Opus 5.5", 0
        defb 4, 128, "A 48K Spectrum emulator,", 0
        defb 7, 136, "proved memory safe", 0
        defb 5, 152, "This intro is Z80 code", 0
        defb 9, 176, "Press any key", 0
        defb 0

count:  defb 0
wait:   defb 1
step:   defb 0
bars:   defw rainbow
bass:   defw 0
lead:   defw 0
scale:  defw 0

; The title's colours, from the top down. It starts at any of the first 16.
inks:   rept 2
        defb 0x42, 0x42, 0x46, 0x46, 0x46, 0x44, 0x44, 0x44
        defb 0x45, 0x45, 0x45, 0x41, 0x43, 0x43, 0x43, 0x42
        endm

; A line each. Neighbouring colours take turns where they meet.
rainbow:
        rept 9
        defb 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 1, 1, 3, 1, 3
        defb 3, 2, 3, 2, 2, 2, 6, 2, 6, 6, 6, 4, 6, 4, 4, 4
        defb 5, 4, 5, 5, 5, 1, 5, 1, 1, 0, 1, 0, 0, 0, 0, 0
        endm

; 48 - 48 cos(x), in 128 steps
sine:
        defb 0, 0, 0, 1, 1, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12
        defb 14, 16, 18, 19, 21, 23, 25, 27, 30, 32, 34, 36, 39, 41, 43, 46
        defb 48, 50, 53, 55, 57, 60, 62, 64, 66, 69, 71, 73, 75, 77, 78, 80
        defb 82, 84, 85, 87, 88, 89, 90, 91, 92, 93, 94, 95, 95, 95, 96, 96
        defb 96, 96, 96, 95, 95, 95, 94, 93, 92, 91, 90, 89, 88, 87, 85, 84
        defb 82, 80, 78, 77, 75, 73, 71, 69, 66, 64, 62, 60, 57, 55, 53, 50
        defb 48, 46, 43, 41, 39, 36, 34, 32, 30, 27, 25, 23, 21, 19, 18, 16
        defb 14, 12, 11, 9, 8, 7, 6, 5, 4, 3, 2, 1, 1, 1, 0, 0
; How fast a wave goes round for each note: its frequency times 65536 / 15625.
nF2     equ 366
nG2     equ 411
nA2     equ 461
nC3     equ 549
nF3     equ 732
nG3     equ 822
nA3     equ 923
nC4     equ 1097
nG4     equ 1644
nA4     equ 1845
nB4     equ 2071
nC5     equ 2195
nD5     equ 2463
nE5     equ 2765
nF5     equ 2930
nG5     equ 3288
nA5     equ 3691
; Bass and lead
tune:
        defw nA2, nA4, nA2, nC5, nA3, nE5, nA2, nA5
        defw nA2, nE5, nA3, nC5, nA2, nE5, nA3, nG5
        defw nA2, nA5, nA2, nA5, nA3, nE5, nA2, nE5
        defw nA2, nC5, nA3, nD5, nA2, nE5, nA3, nE5
        defw nF2, nA4, nF2, nC5, nF3, nF5, nF2, nA5
        defw nF2, nF5, nF3, nC5, nF2, nF5, nF3, nG5
        defw nF2, nA5, nF2, nA5, nF3, nF5, nF2, nF5
        defw nF2, nC5, nF3, nD5, nF2, nF5, nF3, nF5
        defw nC3, nG4, nC3, nC5, nC4, nE5, nC3, nG5
        defw nC3, nE5, nC4, nC5, nC3, nE5, nC4, nF5
        defw nC3, nG5, nC3, nG5, nC4, nE5, nC3, nE5
        defw nC3, nC5, nC4, nD5, nC3, nE5, nC4, nE5
        defw nG2, nG4, nG2, nB4, nG3, nD5, nG2, nG5
        defw nG2, nD5, nG3, nB4, nG2, nD5, nG3, nE5
        defw nG2, nG5, nG2, nG5, nG3, nF5, nG2, nF5
        defw nG2, nD5, nG3, nD5, nG2, nB4, nG3, nB4
        end start
