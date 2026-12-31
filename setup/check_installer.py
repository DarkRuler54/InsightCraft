"""Verify the unsigned Inno 7 setup's local, solid LZMA2 payload without installing it."""
import argparse
import hashlib
import lzma
from pathlib import Path
import re
import tomllib

ROOT = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
DEFAULT = ROOT / "dist" / f"InsightCraft-{VERSION}-Setup-x64.exe"


def installer_code(data: bytes) -> bytearray:
    """Apply the x86 branch address filter used by this Inno build before compression."""
    out = bytearray(data)
    for start in range(0, len(data), 65536):
        end = min(start + 65536, len(data))
        pos = start
        while pos + 4 < end:
            if data[pos] not in (0xE8, 0xE9):
                pos += 1
                continue
            if data[pos + 4] in (0, 255):
                operand = int.from_bytes(data[pos + 1:pos + 4], "little")
                relative = (operand + pos + 5) & 0xFFFFFF
                out[pos + 1:pos + 4] = relative.to_bytes(3, "little")
                if operand & 0x800000:
                    out[pos + 4] ^= 0xFF
            pos += 5
    return out


def verify(setup: Path, exe: Path) -> None:
    script = (ROOT / "setup/InsightCraft.iss").read_text(encoding="utf-8-sig")
    sources = re.findall(r'^Source: "([^"]+)";', script, re.MULTILINE)
    if not sources or sources[0] != "{#AppExecutable}":
        raise ValueError("Unexpected installer layout")
    files = [exe]
    for name in sources[1:]:
        item = (ROOT / "setup" / name).resolve(strict=True)
        if not item.is_relative_to(ROOT) or not item.is_file():
            raise ValueError("Expected project file")
        files.append(item)
    expected = installer_code(exe.read_bytes())
    for item in files[1:]:
        expected.extend(item.read_bytes())
    contents = setup.read_bytes()
    start = contents.index(b"zlb\x1a") + 4
    prop = contents[start]
    if prop > 28:
        raise ValueError("Unsupported LZMA2 dictionary")
    dictionary = (2 | (prop & 1)) << ((prop // 2) + 11)
    reader = lzma.LZMADecompressor(format=lzma.FORMAT_RAW, filters=[
        {"id": lzma.FILTER_LZMA2, "dict_size": dictionary}
    ])
    actual = reader.decompress(contents[start + 1:], max_length=len(expected) + 1)
    if not reader.eof or expected != actual:
        raise ValueError("Setup payload differs from the original build")
    print(f"{len(files)} files verified, {len(actual)} bytes. SHA256 {hashlib.sha256(contents).hexdigest()}")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--setup", type=Path, default=DEFAULT)
    cli.add_argument("--exe", type=Path, default=ROOT / "target/release/InsightCraft.exe")
    opts = cli.parse_args()
    verify(opts.setup, opts.exe)
