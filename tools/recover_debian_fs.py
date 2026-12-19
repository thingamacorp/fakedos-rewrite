"""Recover the full Linux virtual filesystem: buildUnixFilesystem (0x10008fdd0)
plus debianFilesystemAdditions (0x10005c450), by bounded CPU emulation.

Pass 1 runs buildUnixFilesystem with its calls stubbed (like recover_filesystem.py).
Pass 2 runs debianFilesystemAdditions against a modelled Dictionary<String,[UnixFile]>
built from pass 1. Only the arithmetic and stores of the original code are
interpreted; the Swift runtime helpers it calls are modelled in Python:
  Dictionary.find / setValue, Array.replaceSubrange (range removal),
  Array buffer growth, string equality. Unknown calls fail closed.

Output goes to research/local/recovered (or $FAKEDOS_UNIX_OUT).
Run after recover_filesystem.py, which rewrites the base Linux filesystem.
"""
import json
import os
import re
import struct
from pathlib import Path

from capstone import CS_ARCH_X86, CS_MODE_64, Cs
from unicorn import UC_ARCH_X86, UC_HOOK_CODE, UC_MODE_64, Uc
from unicorn.x86_const import (UC_X86_REG_RAX, UC_X86_REG_RCX, UC_X86_REG_RDI,
                               UC_X86_REG_RDX, UC_X86_REG_RIP, UC_X86_REG_RSI,
                               UC_X86_REG_RSP, UC_X86_REG_R13)

from analyze_original import MachO
from check_original import check

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "research/local/fakedos-original/FakeDOS/FakeDOS.app/Contents/MacOS/FakeDOS"
BUILD = 0x10008FDD0
ADDITIONS = 0x10005C450
HEAP = 0x200000000
ELEM = 64


class Emu:
    def __init__(self):
        check(BINARY)
        self.m = MachO(BINARY)
        self.uc = Uc(UC_ARCH_X86, UC_MODE_64)
        for _, vm, _, off, size in self.m.segments:
            if size:
                base = vm & ~4095
                self.uc.mem_map(base, ((vm - base + size + 4095) // 4096) * 4096)
                self.uc.mem_write(vm, self.m.raw[off:off + size])
        self.uc.mem_map(HEAP, 0x4000000)
        self.uc.mem_map(0x300000000, 0x100000)
        self.cursor = HEAP + 0x1000
        self.md = Cs(CS_ARCH_X86, CS_MODE_64)
        self.asm = (ROOT / "research/local/fakedos-disassembly.txt").read_text()
        self.calls = {}
        for line in self.asm.splitlines():
            mm = re.match(r"([a-f0-9]+):.*\tcallq\t(.+)", line)
            if mm:
                self.calls[int(mm[1], 16)] = mm[2]
        self.model = {}       # key -> array pointer
        self.storage = None
        self.pass2 = False
        self.children = {}

    # --- memory helpers -------------------------------------------------
    def reg(self, r):
        return self.uc.reg_read(r)

    def q(self, addr):
        return struct.unpack("<Q", self.uc.mem_read(addr, 8))[0]

    def w(self, addr, value):
        self.uc.mem_write(addr, struct.pack("<Q", value & 0xFFFFFFFFFFFFFFFF))

    def words(self, addr):
        return struct.unpack("<QQ", self.uc.mem_read(addr, 16))

    def alloc(self, size):
        p = self.cursor
        self.cursor += (size + 4095) & ~4095
        return p

    def string(self, a, b):
        if b >> 60 == 0xE:
            return (a.to_bytes(8, "little") + b.to_bytes(8, "little"))[:(b >> 56) & 15].decode("utf-8")
        if b >> 60 == 8 and a >> 60 == 0xD:
            return bytes(self.uc.mem_read((b & 0x7FFFFFFFFFFFFFFF) + 32, a & 0xFFFFFFFFFFFFFFF)).decode("utf-8")
        raise ValueError(f"Unknown Swift string {a:x} {b:x}")

    # --- dictionary model (pass 2) -------------------------------------
    def sync_storage(self):
        keys = list(self.model)
        table = self.storage + 0x1000
        self.w(self.storage + 0x10, len(keys))
        self.w(self.storage + 0x38, table)
        for i, k in enumerate(keys):
            self.w(table + 8 * i, self.model[k])

    def hook(self, uc, address, size, _):
        inst = next(self.md.disasm(bytes(uc.mem_read(address, size)), address))
        if inst.mnemonic == "syscall":
            raise RuntimeError("Syscalls forbidden")
        if inst.mnemonic != "call":
            return
        name = self.calls.get(address, "UNKNOWN")
        done = True
        if "_swift_allocObject" in name:
            uc.reg_write(UC_X86_REG_RAX, self.alloc(self.reg(UC_X86_REG_RSI)))
        elif "_swift_initStaticObject" in name:
            uc.reg_write(UC_X86_REG_RAX, self.reg(UC_X86_REG_RSI))
        elif "readmeSize" in name or "readmeDate" in name or "readmeTime" in name:
            raise RuntimeError("DOS-only helper reached")
        elif "_NativeDictionaryV8setValue" in name and not self.pass2:
            self.pass1_set()
        elif "_NativeDictionaryV8setValue" in name:
            value = self.reg(UC_X86_REG_RDI)
            key = self.string(self.reg(UC_X86_REG_RSI), self.reg(UC_X86_REG_RDX))
            self.model[key] = value
            self.sync_storage()
            self.w(self.reg(UC_X86_REG_R13), self.storage)
        elif "RawDictionaryStorageC4find" in name:
            key = self.string(self.reg(UC_X86_REG_RDI), self.reg(UC_X86_REG_RSI))
            keys = list(self.model)
            if key in self.model:
                uc.reg_write(UC_X86_REG_RAX, keys.index(key))
                uc.reg_write(UC_X86_REG_RDX, 1)
            else:
                uc.reg_write(UC_X86_REG_RAX, 0)
                uc.reg_write(UC_X86_REG_RDX, 0)
        elif "_stringCompareWithSmolCheck" in name:
            a = self.string(self.reg(UC_X86_REG_RDI), self.reg(UC_X86_REG_RSI))
            b = self.string(self.reg(UC_X86_REG_RDX), self.reg(UC_X86_REG_RCX))
            uc.reg_write(UC_X86_REG_RAX, int(a == b))
        elif "_swift_isUniquelyReferenced" in name:
            uc.reg_write(UC_X86_REG_RAX, 1)
        elif "instantiateConcreteType" in name:
            uc.reg_write(UC_X86_REG_RAX, HEAP + 0x800)
        elif "dictionaryLiteral" in name:
            uc.reg_write(UC_X86_REG_RAX, HEAP + 0x900)
        elif "ArrayV15replaceSubrange" in name or "SaySa15replaceSubrange" in name or "Sa15replaceSubrange" in name:
            self.replace_subrange()
        elif "_consumeAndCreateNew" in name:
            self.grow()
        elif "UnixFileVWOc" in name or "UnixFileVWOh" in name:
            pass
        elif any(s in name for s in ("_swift_beginAccess", "_swift_endAccess", "_swift_bridgeObjectRetain",
                                      "_swift_release", "_swift_bridgeObjectRelease", "_swift_arrayDestroy")):
            pass
        elif "debianFilesystemAdditions" in name and not self.pass2:
            pass
        else:
            raise RuntimeError(f"Unimplemented call at {address:x}: {name}")
        uc.reg_write(UC_X86_REG_RIP, address + size)

    def pass1_set(self):
        uc = self.uc
        ptr = self.reg(UC_X86_REG_RDI)
        key = self.string(self.reg(UC_X86_REG_RSI), self.reg(UC_X86_REG_RDX))
        self.model[key] = ptr

    def replace_subrange(self):
        cell = self.reg(UC_X86_REG_R13)
        arr = self.q(cell)
        lo, hi = self.reg(UC_X86_REG_RDI), self.reg(UC_X86_REG_RSI)
        count = self.q(arr + 16)
        if not (0 <= lo <= hi <= count):
            raise RuntimeError(f"bad range {lo}..{hi} of {count}")
        data = bytes(self.uc.mem_read(arr + 32 + hi * ELEM, (count - hi) * ELEM))
        self.uc.mem_write(arr + 32 + lo * ELEM, data)
        self.w(arr + 16, count - (hi - lo))
        # the dictionary still points at the same array object; nothing else to do

    def grow(self):
        arr = self.reg(UC_X86_REG_RCX)
        minimum = self.reg(UC_X86_REG_RSI)
        count = self.q(arr + 16)
        cap = self.q(arr + 24) >> 1
        newcap = max(minimum, cap * 2, 4)
        p = self.alloc(32 + newcap * ELEM)
        self.uc.mem_write(p, bytes(self.uc.mem_read(arr, 32 + count * ELEM)))
        self.w(p + 24, newcap * 2)
        # arrays stored in the dictionary model must follow the move
        for k, v in list(self.model.items()):
            if v == arr:
                self.model[k] = p
        if self.pass2:
            self.sync_storage()
        self.uc.reg_write(UC_X86_REG_RAX, p)

    # --- run ------------------------------------------------------------
    def run(self, entry, name_marker):
        self.uc.reg_write(UC_X86_REG_RSP, 0x3000FFFF0)
        start = self.asm.index("\n" + name_marker)
        start = self.asm.index(":\n", start)
        tail = self.asm[start:].split("\n_")[0]
        returns = re.findall(r"([0-9a-f]+):.*\tretq", tail)
        self.uc.emu_start(entry, int(returns[-1], 16), count=2000000)

    def unixfiles(self, ptr):
        if ptr == 0:
            return []
        try:
            count = self.q(ptr + 16)
        except Exception:
            return []  # __swiftEmptyArrayStorage (runtime symbol, not mapped)
        if count > 2000:
            raise ValueError("Invalid array count")
        files = []
        for i in range(count):
            p = ptr + 32 + i * ELEM
            cw = self.words(p + 48)
            content = None if cw == (0, 0) or (cw[1] >> 60) == 0 and cw[0] == 0 else self.string(*cw)
            files.append({
                "name": self.string(*self.words(p)),
                "directory": bool(self.uc.mem_read(p + 16, 1)[0]),
                "executable": bool(self.uc.mem_read(p + 17, 1)[0]),
                "size": self.q(p + 24),
                "permissions": self.string(*self.words(p + 32)),
                "content": content,
            })
        return files


def main():
    e = Emu()
    e.uc.hook_add(UC_HOOK_CODE, e.hook)
    e.uc.reg_write(UC_X86_REG_R13, HEAP)
    e.uc.mem_write(HEAP, bytes(4096))
    e.run(BUILD, "_$s7FakeDOS8DOSLogicC19buildUnixFilesystem")
    before = {k: e.unixfiles(v) for k, v in e.model.items()}
    # pass 2: modelled dictionary cell passed by reference in rdi
    e.pass2 = True
    e.storage = e.alloc(0x4000)
    cell = e.alloc(4096)
    e.w(cell, e.storage)
    e.sync_storage()
    e.uc.reg_write(UC_X86_REG_RDI, cell)
    e.uc.reg_write(UC_X86_REG_R13, HEAP)
    e.run(ADDITIONS, "_$s7FakeDOS8DOSLogicC25debianFilesystemAdditions")
    after = {k: e.unixfiles(v) for k, v in e.model.items()}
    result = {
        "directories": after,
        "children": {},
        "provenance": {
            "sha256": e.m.sha256,
            "function": "0x10008fdd0 then 0x10005c450",
            "method": "bounded initializer emulation; Dictionary/Array runtime helpers modelled",
            "limitations": ["Linux files whose content is built at run time are not covered"],
        },
    }
    out = Path(os.environ.get("FAKEDOS_UNIX_OUT") or ROOT/"research/local/recovered")
    out.mkdir(parents=True, exist_ok=True)
    (out / "unix-filesystem.json").write_text(json.dumps(result, indent=2))
    added = sorted(set(after) - set(before))
    changed = sorted(k for k in before if before[k] != after[k])
    print(f"before: {len(before)} dirs; after: {len(after)} dirs; new dirs: {added}; changed: {changed}")
    print(f"wrote {out/'unix-filesystem.json'}")


if __name__ == "__main__":
    main()
