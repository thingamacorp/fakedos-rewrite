"""Recover the GEM desktop bitmaps (GemArt) as rows of ' ', '.' (white) and '#' (black).

The original builds each gemArt* array from immediates at first use, so the initialisers are
executed with every call stubbed out. Writes research/local/recovered/gem.json.
"""
import json
import re
import struct
import sys

from unicorn.x86_const import UC_X86_REG_RAX, UC_X86_REG_RIP, UC_X86_REG_RSI, UC_X86_REG_RSP

from recover_text import ROOT, Trace


class GemArt(Trace):
    def __init__(self):
        super().__init__()
        self.objects = []

    def hook(self, uc, address, size, _):
        instruction = next(self.md.disasm(bytes(uc.mem_read(address, size)), address))
        if instruction.mnemonic == "syscall":
            raise RuntimeError("Syscalls forbidden")
        if instruction.mnemonic != "call":
            return
        # swift_allocObject gets fresh memory; swift_initStaticObject returns its argument.
        pointer = self.heap
        self.heap += 0x2000
        if "initStaticObject" in self.calls.get(address, ""):
            pointer = self.reg(UC_X86_REG_RSI)
        self.objects.append(pointer)
        uc.reg_write(UC_X86_REG_RAX, pointer)
        uc.reg_write(UC_X86_REG_RIP, address + size)

    def rows(self, address):
        stop = 0x200F00000
        self.store(0x200FFF000, stop)
        self.uc.reg_write(UC_X86_REG_RSP, 0x200FFF000)
        self.objects = []
        self.uc.emu_start(address, stop, count=20000)
        for pointer in reversed(self.objects):
            count = struct.unpack("<Q", self.uc.mem_read(pointer + 16, 8))[0]
            if 0 < count < 200:
                return [self.decode(*self.words(pointer + 32 + 16 * i)) for i in range(count)]
        raise ValueError(f"No array built at {address:x}")


def main():
    listing = (ROOT / "research/local/fakedos-disassembly.txt").read_text().splitlines()
    art = {}
    for i, line in enumerate(listing):
        match = re.match(r"_\$s7FakeDOS\d+gemArt(\w+?)33_\w+_WZ:$", line)
        if match:
            address = int(listing[i + 1].split(":")[0], 16)
            art[match[1].lower()] = GemArt().rows(address)
    if len(art) != 18:
        raise ValueError(f"Expected 18 GEM bitmaps, found {len(art)}")
    out = ROOT / "research/local/recovered/gem.json"
    if len(sys.argv) > 1:
        out = ROOT / sys.argv[1]
    out.write_text(json.dumps({"art": art}))
    print(f"Recovered {len(art)} GEM bitmaps")


if __name__ == "__main__":
    main()
