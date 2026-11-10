"""Index the original x86-64 Mach-O; recover Swift static string references.

LLVM's literal comments are misleading for Swift strings: the tagged address
points 32 bytes before UTF-8 storage. Resolve the actual bytes instead.
No external Python packages needed. Outputs are private analysis artifacts.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import struct


class MachO:
    def __init__(self, path):
        raw = Path(path).read_bytes()
        self.sha256 = hashlib.sha256(raw).hexdigest()
        if raw[:4] == b"\xca\xfe\xba\xbe":
            count = struct.unpack_from(">I", raw, 4)[0]
            for i in range(count):
                cpu, _, offset, size, _ = struct.unpack_from(">IIIII", raw, 8 + i * 20)
                if cpu == 0x01000007:
                    raw = raw[offset:offset + size]
                    break
            else:
                raise ValueError("No x86-64 slice")
        if raw[:4] != b"\xcf\xfa\xed\xfe":
            raise ValueError("Expected little-endian 64-bit Mach-O")
        self.raw = raw
        self.segments = []
        position = 32
        for _ in range(struct.unpack_from("<I", raw, 16)[0]):
            command, size = struct.unpack_from("<II", raw, position)
            if command == 0x19:
                name = raw[position + 8:position + 24].rstrip(b"\0").decode()
                vmaddr, vmsize, fileoff, filesize = struct.unpack_from("<QQQQ", raw, position + 24)
                self.segments.append((name, vmaddr, vmsize, fileoff, filesize))
            position += size

    def read(self, address, length):
        for _, vmaddr, _, offset, size in self.segments:
            if vmaddr <= address and address + length <= vmaddr + size:
                return self.raw[offset + address - vmaddr:offset + address - vmaddr + length]
        raise ValueError(f"Unmapped address {address:x}")

    def cstring(self, address):
        result = bytearray()
        for i in range(65536):
            value = self.read(address + i, 1)
            if value == b"\0":
                return result.decode("utf-8")
            result.extend(value)
        raise ValueError("Unterminated string")


def analyze(binary, disassembly, output):
    macho = MachO(binary)
    functions = []
    current = None
    lines = Path(disassembly).read_text().splitlines()
    for number, line in enumerate(lines, 1):
        if line.startswith("_") and line.endswith(":"):
            if current:
                functions.append(current)
            current = {"symbol": line[:-1], "line": number, "instructions": [], "calls": [], "strings": []}
        elif current:
            instruction = re.match(r"([0-9a-f]+):\s+(?:[0-9a-f]{2} )*[0-9a-f]{2}\s+(.+)", line)
            if not instruction:
                continue
            address = int(instruction[1], 16)
            if "address" not in current:
                current["address"] = hex(address)
            current["instructions"].append(line)
            if "callq\t" in line or "jmp\t_" in line:
                current["calls"].append(line.split("\t")[-1])
            reference = re.search(r"leaq\s+(-?0x[0-9a-f]+)\(%rip\)", line)
            if reference:
                # RIP-relative LEA in this binary is 7 bytes.
                target = address + 7 + int(reference[1], 16)
                try:
                    text = macho.cstring(target + 32)
                    if text and all(c.isprintable() or c in "\r\n\t" for c in text):
                        current["strings"].append({"at": hex(address), "storage": hex(target + 32), "text": text,
                                                   "confidence": "candidate: verify Swift tag and length at use site"})
                except (ValueError, UnicodeDecodeError):
                    pass
    if current:
        functions.append(current)
    output.mkdir(parents=True, exist_ok=True)
    app_functions = [f for f in functions if "7FakeDOS" in f["symbol"]]
    for f in app_functions:
        name = f["symbol"]
        if any(token in name for token in ("DOSLogic", "AutoMode", "DOSFile", "Session", "Filesystem", "DOSScreen", "DOSSound")):
            (output / (f.get("address", "unknown") + ".asm")).write_text("\n".join(f["instructions"]) + "\n")
    index = [{k: v for k, v in f.items() if k != "instructions"} for f in app_functions]
    (output / "index.json").write_text(json.dumps({"binary_sha256": macho.sha256, "functions": index}, indent=2, ensure_ascii=False))
    (output / "inventory.md").write_text("# Statically recovered function inventory\n\n" +
        "\n".join(f"- `{f.get('address')}` `{f['symbol']}` — {len(f['instructions'])} instructions, {len(f['strings'])} string candidates" for f in app_functions))
    print(f"Indexed {len(app_functions)} application functions; output: {output}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, default=Path("research/local/fakedos-original/FakeDOS/FakeDOS.app/Contents/MacOS/FakeDOS"))
    parser.add_argument("--disassembly", type=Path, default=Path("research/local/fakedos-disassembly.txt"))
    parser.add_argument("--output", type=Path, default=Path("research/local/analysis"))
    args = parser.parse_args()
    analyze(args.binary, args.disassembly, args.output)
