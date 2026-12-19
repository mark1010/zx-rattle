"""Pack the SingleStepTests/z80 JSON files into one binary file for the Rattle test runner.

Usage: python3 -I convert_tests.py SOURCE.tar.gz OUTPUT.bin

Everything is a little-endian u16. For each instruction: the name's length, its characters and the
number of cases. For each case: the 25 starting registers, the RAM (count, then address and value),
the same for the end state, the number of T-states, and the port accesses (count, then port, value
and 1 for a write).
"""
import json
import struct
import sys
import tarfile

REGISTERS = ("pc sp a b c d e f h l i r ei wz ix iy af_ bc_ de_ hl_ im p q iff1 iff2").split()


def state(values, out):
    out.extend(values[name] for name in REGISTERS)
    out.append(len(values["ram"]))
    for address, value in values["ram"]:
        out += (address, value)


def main(source, target):
    files = 0
    with tarfile.open(source, "r|gz") as archive, open(target, "wb") as output:
        for member in archive:
            if not (member.isfile() and "/v1/" in member.name and member.name.endswith(".json")):
                continue
            name = member.name.rsplit("/", 1)[1][:-5]
            cases = json.load(archive.extractfile(member))
            out = [len(name), *name.encode("ascii"), len(cases)]
            for case in cases:
                state(case["initial"], out)
                state(case["final"], out)
                out.append(len(case["cycles"]))
                ports = case.get("ports", [])
                out.append(len(ports))
                for port, value, direction in ports:
                    out += (port, value, 1 if direction == "w" else 0)
            output.write(struct.pack(f"<{len(out)}H", *out))
            files += 1
    print(f"packed {files} instructions")


main(*sys.argv[1:])
