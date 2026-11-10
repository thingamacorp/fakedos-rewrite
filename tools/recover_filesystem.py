"""Recover virtual filesystem initializers by bounded CPU emulation.

This does NOT run the macOS app: only the initializer's arithmetic and stores
are interpreted. All calls are intercepted, no OS code or syscalls execute.
Unknown calls fail closed. Requires unicorn and capstone.
"""
import json
from pathlib import Path
import re
import struct
from unicorn import Uc, UC_ARCH_X86, UC_MODE_64, UC_HOOK_CODE
from unicorn.x86_const import UC_X86_REG_RAX, UC_X86_REG_RDI, UC_X86_REG_RSI, UC_X86_REG_RDX, UC_X86_REG_RCX, UC_X86_REG_R13, UC_X86_REG_RSP, UC_X86_REG_RIP
from capstone import Cs, CS_ARCH_X86, CS_MODE_64
from analyze_original import MachO
from check_original import check


ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "research/local/fakedos-original/FakeDOS/FakeDOS.app/Contents/MacOS/FakeDOS"


def recover(unix=False):
    check(BINARY)
    m = MachO(BINARY)
    uc = Uc(UC_ARCH_X86, UC_MODE_64)
    for _, vm, _, off, size in m.segments:
        if size:
            base = vm & ~4095
            uc.mem_map(base, ((vm - base + size + 4095) // 4096) * 4096)
            uc.mem_write(vm, m.raw[off:off + size])
    uc.mem_map(0x200000000, 0x1000000)
    uc.mem_map(0x300000000, 0x100000)
    uc.reg_write(UC_X86_REG_RSP, 0x3000ffff0)
    uc.reg_write(UC_X86_REG_R13, 0x200000000)
    uc.mem_write(0x200000000, bytes(4096))
    cursor = 0x200001000
    calls = {}
    assembly = (ROOT / "research/local/fakedos-disassembly.txt").read_text()
    for line in assembly.splitlines():
        match = re.match(r"([a-f0-9]+):.*\tcallq\t(.+)", line)
        if match:
            calls[int(match[1], 16)] = match[2]
    md = Cs(CS_ARCH_X86, CS_MODE_64)
    entrypoint = 0x10008fdd0 if unix else 0x1000d5580
    result = {"directories": {}, "children": {}, "provenance": {"sha256": m.sha256, "function": hex(entrypoint), "method": "bounded initializer emulation; runtime calls stubbed", "limitations": ["Debian filesystem additions not yet emulated"] if unix else ["README metadata supplied from bundle"]}}

    def integer(reg):
        return uc.reg_read(reg)

    def words(address):
        return struct.unpack("<QQ", uc.mem_read(address, 16))

    def string(a, b):
        if b >> 60 == 0xe:
            return (a.to_bytes(8, "little") + b.to_bytes(8, "little"))[:(b >> 56) & 15].decode("utf-8")
        if b >> 60 == 8 and a >> 60 == 0xd:
            return bytes(uc.mem_read((b & 0x7fffffffffffffff) + 32, a & 0xfffffffffffffff)).decode("utf-8")
        raise ValueError(f"Unknown Swift string {a:x} {b:x}")

    def hook(_uc, address, size, _):
        nonlocal cursor
        inst = next(md.disasm(bytes(uc.mem_read(address, size)), address))
        if inst.mnemonic == "syscall":
            raise RuntimeError("Syscalls forbidden")
        if inst.mnemonic != "call":
            return
        name = calls.get(address, "UNKNOWN")
        if "_swift_allocObject" in name:
            count = integer(UC_X86_REG_RSI)
            ptr = cursor
            cursor += (count + 4095) & ~4095
            uc.reg_write(UC_X86_REG_RAX, ptr)
        elif "_swift_initStaticObject" in name:
            uc.reg_write(UC_X86_REG_RAX, integer(UC_X86_REG_RSI))
        elif "readmeSize" in name:
            uc.reg_write(UC_X86_REG_RAX, (BINARY.parent.parent / "Resources/FakeDOS_FakeDOS.bundle/Contents/Resources/readme.txt").stat().st_size)
        elif "readmeDate" in name or "readmeTime" in name:
            text = b"11-09-26" if "Date" in name else b" 3:43p"
            uc.reg_write(UC_X86_REG_RAX, int.from_bytes(text.ljust(8, b"\0"), "little"))
            uc.reg_write(UC_X86_REG_RDX, (0xe0 | len(text)) << 56)
        elif "_NativeDictionaryV8setValue" in name:
            ptr = integer(UC_X86_REG_RDI)
            key = string(integer(UC_X86_REG_RSI), integer(UC_X86_REG_RDX))
            print(f"dictionary at {address:x}: {key!r}, array={ptr:x}")
            if ptr == 0:
                result["directories" if "FileV" in name else "children"][key] = []
                uc.reg_write(UC_X86_REG_RIP, address + size)
                return
            count = struct.unpack("<Q", uc.mem_read(ptr + 16, 8))[0]
            if count > 1000:
                raise ValueError("Invalid array count")
            if "UnixFileV" in name:
                files = []
                for i in range(count):
                    p = ptr + 32 + i * 64
                    content_words = words(p + 48)
                    files.append({"name": string(*words(p)), "directory": bool(uc.mem_read(p + 16, 1)[0]), "executable": bool(uc.mem_read(p + 17, 1)[0]), "size": struct.unpack("<Q", uc.mem_read(p + 24, 8))[0], "permissions": string(*words(p + 32)), "content": string(*content_words) if content_words != (0, 0) else None})
                result["directories"][key] = files
            elif "FileV" in name:
                files = []
                for i in range(count):
                    p = ptr + 32 + i * 80
                    name_, ext = string(*words(p)), string(*words(p + 16))
                    files.append({"name": name_, "ext": ext, "size": struct.unpack("<Q", uc.mem_read(p + 32, 8))[0], "date": string(*words(p + 40)), "time": string(*words(p + 56)), "directory": bool(uc.mem_read(p + 72, 1)[0])})
                result["directories"][key] = files
            else:
                result["children"][key] = [string(*words(ptr + 32 + i * 16)) for i in range(count)]
        elif "_swift_isUniquelyReferenced" in name:
            uc.reg_write(UC_X86_REG_RAX, 1)
        elif "instantiateConcreteType" in name:
            uc.reg_write(UC_X86_REG_RAX, 0x200000800)
        elif "dictionaryLiteral" in name:
            uc.reg_write(UC_X86_REG_RAX, 0x200000900)
        elif "debianFilesystemAdditions" in name and unix:
            pass  # Explicitly recorded limitation, not silently approximated.
        elif any(s in name for s in ("_swift_beginAccess", "_swift_endAccess", "_swift_bridgeObjectRetain", "_swift_release", "_swift_bridgeObjectRelease")):
            pass
        else:
            raise RuntimeError(f"Unimplemented call at {address:x}: {name}")
        uc.reg_write(UC_X86_REG_RIP, address + size)

    uc.hook_add(UC_HOOK_CODE, hook)
    # Stop before epilogue RET; stack contains no native return target.
    start = assembly.index("\n_$s7FakeDOS8DOSLogicC19buildUnixFilesystem" if unix else "\n_$s7FakeDOS0A10FilesystemC05buildC0")
    start = assembly.index(":\n", start)
    tail = assembly[start:].split("\n_")[0]
    returns = re.findall(r"([0-9a-f]+):.*\tretq", tail)
    uc.emu_start(entrypoint, int(returns[-1], 16), count=100000)
    dest = ROOT / "research/local/recovered"
    dest.mkdir(exist_ok=True)
    (dest / ("unix-filesystem.json" if unix else "filesystem.json")).write_text(json.dumps(result, indent=2))
    print(f"Recovered {len(result['directories'])} directories, {sum(map(len, result['directories'].values()))} entries")


if __name__ == "__main__":
    import sys
    recover("--unix" in sys.argv)
