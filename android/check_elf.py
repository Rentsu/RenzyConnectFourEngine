"""Verify the ARM64 shared object's ELF LOAD segments before distribution."""
import struct
import sys
from pathlib import Path

data = Path(sys.argv[1]).read_bytes()
header = struct.unpack_from("<16sHHIQQQIHHHHHH", data)
ident, elf_type, machine = header[:3]
assert ident[:6] == b"\x7fELF\x02\x01", "Expected little-endian ELF64"
assert elf_type == 3 and machine == 183, "Expected AArch64 shared object"
phoff, phentsize, phnum = header[5], header[9], header[10]
assert phentsize == 56, "Unexpected program header size"

loads = 0
for index in range(phnum):
    entry = struct.unpack_from("<IIQQQQQQ", data, phoff + index * phentsize)
    kind, _, offset, address, _, _, _, alignment = entry
    if kind != 1:
        continue
    loads += 1
    assert alignment >= 16384 and alignment & (alignment - 1) == 0, (
        f"LOAD {index}: invalid alignment {alignment}"
    )
    assert offset % 16384 == address % 16384, f"LOAD {index}: misaligned address"
    print(f"LOAD {index}: alignment={alignment}")

assert loads > 0, "No LOAD segments"
print("ARM64 ELF 16 KiB alignment checks passed")
