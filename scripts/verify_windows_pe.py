#!/usr/bin/env python3
"""Verify that a Windows release binary is a standalone x64 GUI PE with zero MSVC runtime DLLs."""

import struct
import sys


def inspect_pe(path: str) -> None:
    exe = open(path, "rb").read()
    pe_off = struct.unpack_from("<I", exe, 0x3C)[0]
    if exe[pe_off : pe_off + 4] != b"PE\x00\x00":
        sys.exit(f"ERROR: {path} is not a valid PE executable")

    machine, num_sec = struct.unpack_from("<HH", exe, pe_off + 4)
    opt_size = struct.unpack_from("<H", exe, pe_off + 20)[0]
    magic = struct.unpack_from("<H", exe, pe_off + 24)[0]
    subsystem = struct.unpack_from("<H", exe, pe_off + 24 + 68)[0]

    dd_off = pe_off + 24 + (112 if magic == 0x20B else 96)
    imp_rva, _ = struct.unpack_from("<II", exe, dd_off + 8)
    sec_off = pe_off + 24 + opt_size

    sections = []
    for i in range(num_sec):
        s = sec_off + i * 40
        vsize, vaddr, rsize, rptr = struct.unpack_from("<IIII", exe, s + 8)
        sections.append((vaddr, max(vsize, rsize), rptr))

    def rva_to_off(rva: int):
        for vaddr, span, rptr in sections:
            if vaddr <= rva < vaddr + span:
                return rptr + (rva - vaddr)
        return None

    dlls = []
    off = rva_to_off(imp_rva)
    while off is not None:
        il_rva, _, _, name_rva, _ = struct.unpack_from("<IIIII", exe, off)
        if il_rva == 0 and name_rva == 0:
            break
        noff = rva_to_off(name_rva)
        if noff is None:
            break
        end = exe.index(b"\x00", noff)
        dlls.append(exe[noff:end].decode("ascii", "replace"))
        off += 20

    unique_dlls = sorted(set(dlls))
    print(f"Windows PE verified: machine=0x{machine:x} subsystem={subsystem} (2=GUI)")
    print("Imported DLLs:", unique_dlls)

    if machine != 0x8664:
        sys.exit(f"ERROR: expected x86_64 (0x8664), got 0x{machine:x}")
    if subsystem != 2:
        sys.exit(f"ERROR: expected Windows GUI subsystem (2), got {subsystem}")

    forbidden = [d for d in unique_dlls if d.lower().startswith(("vcruntime", "msvcp"))]
    if forbidden:
        sys.exit(
            f"ERROR: {path} still dynamically imports MSVC runtime DLLs: {forbidden}. "
            "Ensure RUSTFLAGS='-C target-feature=+crt-static' is active."
        )


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: verify_windows_pe.py <path-to-exe>")
    inspect_pe(sys.argv[1])
