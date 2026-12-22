"""Export auditable reference data; never treat string order as control flow."""
import json
from pathlib import Path
import struct
from analyze_original import MachO
from check_original import check

ROOT = Path(__file__).resolve().parents[1]
LOCAL = ROOT / "research/local"


def export():
    check(LOCAL/"fakedos-original/FakeDOS/FakeDOS.app/Contents/MacOS/FakeDOS")
    index = json.loads((LOCAL / "analysis/index.json").read_text())
    m = MachO(LOCAL / "fakedos-original/FakeDOS/FakeDOS.app/Contents/MacOS/FakeDOS")

    def swift(address):
        a, b = struct.unpack("<QQ", m.read(address, 16))
        if b >> 60 == 0xe:
            return m.read(address, (b >> 56) & 15).decode()
        if b >> 60 == 8 and a >> 60 == 0xd:
            return m.read((b & 0x7fffffffffffffff) + 32, a & 0xfffffffffffffff).decode()
        raise ValueError(f"Not a supported static string at {address:x}")

    groups = {}
    for f in index["functions"]:
        groups[f["symbol"]] = {"address": f["address"], "strings": f["strings"]}
    def strings(needle):
        f = next(f for f in index["functions"] if needle in f["symbol"])
        return [s["text"] for s in f["strings"]]

    # Verified in cmdHelp: 20 pairs, stride 32, starts at symbol+0x28.
    help_ = [(swift(0x100190138 + i * 32), swift(0x100190148 + i * 32)) for i in range(20)]
    content = strings("getFileContent")
    files = dict(zip(["MSDOS.SYS", "AUTOEXEC.BAT", "CONFIG.SYS", "WIN.INI", "SYSTEM.INI", "DETLOG.TXT", "BOOTLOG.TXT", "NETLOG.TXT"], content))
    readme = LOCAL / "fakedos-original/FakeDOS/FakeDOS.app/Contents/Resources/FakeDOS_FakeDOS.bundle/Contents/Resources/readme.txt"
    files["README.TXT"] = readme.read_text(errors="replace")
    result = {"sha256": m.sha256, "help": help_, "mem": strings("cmdMemyyF"), "chkdsk": strings("cmdChkdskyyF"), "file_contents": files, "functions": groups}
    trace_path=LOCAL/"recovered/text-traces.json"
    if trace_path.exists():result["traces"]=json.loads(trace_path.read_text())
    ghost_path=LOCAL/"recovered/ghost.json"
    if ghost_path.exists():result["ghost_commands"]=json.loads(ghost_path.read_text())["commands"]
    dispatch_path=LOCAL/"recovered/dispatch.json"
    if dispatch_path.exists():result["dispatch"]=json.loads(dispatch_path.read_text())
    unix_path=LOCAL/"recovered/unix-dispatch.json"
    if unix_path.exists():result["unix_dispatch"]=json.loads(unix_path.read_text())
    destination = LOCAL / "recovered/reference.json"
    destination.parent.mkdir(exist_ok=True)
    destination.write_text(json.dumps(result, indent=2, ensure_ascii=False))
    # Portable bitmap format makes SDL_image/TTF unnecessary. Original remains local.
    from PIL import Image
    atlas = Image.open(readme.parent / "cp437_8x16.png").convert("RGBA")
    glyphs = bytearray()
    for code in range(256):
        for y in range(16):
            bits = 0
            for x in range(8):
                r, g, b, a = atlas.getpixel(((code % 16) * 8 + x, (code // 16) * 16 + y))
                if a > 127 and max(r, g, b) > 127:
                    bits |= 1 << (7 - x)
            glyphs.append(bits)
    (destination.parent / "font.bin").write_bytes(glyphs)
    (destination.parent / "cp437.json").write_text(json.dumps([bytes([i]).decode("cp437") for i in range(256)], ensure_ascii=False))
    import zlib
    for source in readme.parent.glob("win95_*.bin"):
        raw = zlib.decompress(source.read_bytes(), -15)
        if len(raw) != 768 + 640 * 480:
            raise ValueError(f"Unexpected indexed image size: {source}")
        (destination.parent / (source.stem + ".raw")).write_bytes(raw)
        image = Image.frombytes("P", (640, 480), raw[768:])
        image.putpalette(raw[:768])
        image.convert("RGB").save(destination.parent / (source.stem + ".png"))
    print(f"Exported {len(help_)} HELP entries, {len(files)} text files, {len(groups)} function reference groups, bitmap font")


if __name__ == "__main__":
    export()
