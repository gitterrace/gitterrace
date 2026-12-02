#!/usr/bin/env python3
"""Whether two macOS builds of git-terrace are the same code: the benched binary against the one
the release published. Run once per release, before the deploy.

A Mach-O build is never byte-identical across two machines: ld64 writes an LC_UUID per link and
codesign a signature over the file, and the release runner's toolchain path differs. So this
compares what runs, not the file: every section of __TEXT, __DATA_CONST and __DATA (code,
constants, initialised data, relocations into them) byte for byte, and the load commands that
change how it loads, with LC_UUID and LC_CODE_SIGNATURE left out. __LINKEDIT holds the symbol and
fixup tables the signature covers, and is compared by its fixups only (dyld_info).

Usage: release-identity-check.py <benched> <released> | --self-test
Exit 0 when the code is the same, 1 naming the first section that differs.
"""

from __future__ import annotations

import hashlib
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

# Mach-O 64, little endian.
MAGIC = 0xFEEDFACF
LC_SEGMENT_64 = 0x19
SEGMENTS = (b"__TEXT", b"__DATA_CONST", b"__DATA")
# Load commands that differ between two links of the same code: the link's UUID, where the
# signature sits, and the source version ld stamps. Everything else is compared.
SKIP_CMDS = {0x1B, 0x1D, 0x2A}  # LC_UUID, LC_CODE_SIGNATURE, LC_SOURCE_VERSION
# Section types with no bytes in the file: S_ZEROFILL, S_GB_ZEROFILL, S_THREAD_LOCAL_ZEROFILL.
ZEROFILL = {0x1, 0xC, 0x12}


def sections(data: bytes) -> dict[str, bytes]:
    """`segment,section` -> its bytes in the file, for the compared segments."""
    magic, _, _, _, ncmds, _, _, _ = struct.unpack_from("<IiiIIIII", data, 0)
    if magic != MAGIC:
        raise ValueError("not a 64-bit Mach-O")
    out: dict[str, bytes] = {}
    off = 32
    for _ in range(ncmds):
        cmd, size = struct.unpack_from("<II", data, off)
        if cmd == LC_SEGMENT_64:
            nsects = struct.unpack_from("<I", data, off + 64)[0]
            s = off + 72
            for _ in range(nsects):
                name, segname = struct.unpack_from("<16s16s", data, s)
                _, size64, offset, _, _, _, _, flags = struct.unpack_from("<QQIIIIII", data, s + 32)
                segname, name = segname.rstrip(b"\0"), name.rstrip(b"\0")
                if segname in SEGMENTS and flags & 0xFF not in ZEROFILL and offset:
                    key = f"{segname.decode()},{name.decode()}"
                    out[key] = data[offset : offset + size64]
                s += 80
        off += size
    return out


def load_commands(data: bytes) -> list[bytes]:
    """The load commands that shape the loaded image, UUID and signature left out."""
    _, _, _, _, ncmds, _, _, _ = struct.unpack_from("<IiiIIIII", data, 0)
    out, off = [], 32
    for _ in range(ncmds):
        cmd, size = struct.unpack_from("<II", data, off)
        if cmd not in SKIP_CMDS and cmd != LC_SEGMENT_64:
            out.append(data[off : off + size])
        off += size
    return out


def fixups(path: Path) -> str:
    """dyld's view of the binds and rebases, which the code relies on and __LINKEDIT encodes.
    Empty without dyld_info (not macOS): the sections and load commands still decide."""
    if not shutil.which("dyld_info"):
        return ""
    r = subprocess.run(
        ["dyld_info", "-fixups", str(path)], capture_output=True, text=True, check=False
    )
    return r.stdout.split("\n", 1)[1] if r.returncode == 0 else ""


def is_macho(path: Path) -> bool:
    with path.open("rb") as f:
        head = f.read(4)
    return len(head) == 4 and struct.unpack("<I", head)[0] == MAGIC


def differences(a: Path, b: Path) -> list[str]:
    """What differs between two builds, empty when the code is the same."""
    da, db = a.read_bytes(), b.read_bytes()
    sa, sb = sections(da), sections(db)
    diffs = [f"section {k} is only in one" for k in sorted(set(sa) ^ set(sb))]
    for k in sorted(set(sa) & set(sb)):
        if sa[k] != sb[k]:
            h = [hashlib.sha256(x).hexdigest()[:12] for x in (sa[k], sb[k])]
            diffs.append(f"section {k} differs ({len(sa[k])} bytes, {h[0]} against {h[1]})")
    if load_commands(da) != load_commands(db):
        diffs.append("the load commands differ (beside LC_UUID, the signature and the version)")
    fa, fb = fixups(a), fixups(b)
    if fa != fb:
        diffs.append("the fixups differ")
    return diffs


def self_test(binary: Path) -> bool:
    """A binary is the same code as itself with its UUID and signature changed, and a binary
    with one byte of code flipped is not. False (skipped) for a binary that is not a Mach-O:
    the guard's own build on a Linux runner."""

    def fail(msg: str) -> None:
        sys.exit(f"release-identity self-test failed: {msg}")

    if not is_macho(binary):
        return False
    with tempfile.TemporaryDirectory() as d:
        base = Path(d, "a")
        shutil.copyfile(binary, base)
        same = Path(d, "b")
        data = bytearray(base.read_bytes())
        # Another link's UUID: the LC_UUID payload rewritten.
        off, ncmds = 32, struct.unpack_from("<I", data, 16)[0]
        for _ in range(ncmds):
            cmd, size = struct.unpack_from("<II", data, off)
            if cmd == 0x1B:
                data[off + 8 : off + 24] = bytes(range(16))
            off += size
        same.write_bytes(bytes(data))
        if shutil.which("codesign"):
            subprocess.run(
                ["codesign", "-f", "-s", "-", str(same)], capture_output=True, check=False
            )
        if got := differences(base, same):
            fail(f"a new UUID and signature read as other code: {got}")
        flipped = Path(d, "c")
        data = bytearray(base.read_bytes())
        text = sections(bytes(data))["__TEXT,__text"]
        at = bytes(data).find(text[4096:4160]) + 7
        data[at] ^= 0xFF
        flipped.write_bytes(bytes(data))
        got = differences(base, flipped)
        if not any("__TEXT,__text" in g for g in got):
            fail(f"one flipped byte of code read as the same code: {got}")
    return True


def main() -> int:
    if sys.argv[1:2] == ["--self-test"]:
        if self_test(Path(sys.argv[2])):
            print("release-identity self-test: ok")
        else:
            print(f"release-identity self-test: {sys.argv[2]} is not a Mach-O, skipped")
        return 0
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    a, b = Path(sys.argv[1]), Path(sys.argv[2])
    for p in (a, b):
        if not is_macho(p):
            sys.exit(f"release-identity: {p} is not a 64-bit Mach-O")
    if diffs := differences(a, b):
        print("\n".join(f"release-identity: {d}" for d in diffs))
        return 1
    print(f"release-identity: {a.name} and {b.name} are the same code")
    return 0


if __name__ == "__main__":
    sys.exit(main())
