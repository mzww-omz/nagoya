#!/usr/bin/env python3
"""Minimal ECMA-335 metadata reader for static inspection of managed assemblies.

Lab tooling for the Nagoya stable-skin research
(docs/research/client/stable-assembly-inspection.md). Reads the CLI
metadata root of a PE file and exposes:

  - stream headers and table row counts
  - the #US (user string) heap: every ldstr string constant
  - TypeDef / Field / MethodDef / Property names and ownership ranges
  - the Constant table (enum member values)
  - method-body IL scan for ldstr (0x72) tokens

Usage:
    inspect-managed-metadata.py <assembly> [--strings] [--types] [--enums]

This performs plain static reading of the assembly as-is. It does not
deobfuscate, patch, or execute anything, and it never writes outside
the paths the operator chooses. Per AGENTS.md section 3/12, inspection
output stays in git-ignored lab directories; only independently phrased
functional findings are committed to the repository. Stdlib only.
"""

import struct
import sys


class PE:
    def __init__(self, path):
        self.path = path
        with open(path, "rb") as f:
            self.d = f.read()
        d = self.d
        self.pe = struct.unpack("<I", d[0x3C:0x40])[0]
        assert d[self.pe:self.pe + 4] == b"PE\x00\x00", "not a PE"
        self.nsec = struct.unpack("<H", d[self.pe + 6:self.pe + 8])[0]
        self.opt_size = struct.unpack("<H", d[self.pe + 20:self.pe + 22])[0]
        self.opt = self.pe + 24
        self.magic = struct.unpack("<H", d[self.opt:self.opt + 2])[0]
        dd = self.opt + (96 if self.magic == 0x10B else 112)
        self.cli_rva, self.cli_size = struct.unpack("<II", d[dd + 14 * 8:dd + 14 * 8 + 8])
        self.sec = self.opt + self.opt_size

    def rva2off(self, rva):
        for i in range(self.nsec):
            base = self.sec + i * 40
            vsize, vaddr, rawsize, rawoff = struct.unpack(
                "<IIII", self.d[base + 8:base + 24])
            if vaddr <= rva < vaddr + max(vsize, rawsize):
                return rawoff + (rva - vaddr)
        return None

    def cli_metadata(self):
        """Returns (metadata_offset, metadata_size) or None if native."""
        if not self.cli_rva:
            return None
        off = self.rva2off(self.cli_rva)
        md_rva, md_size = struct.unpack("<II", self.d[off + 8:off + 16])
        return self.rva2off(md_rva), md_size


def read_compressed_uint(d, pos):
    b = d[pos]
    if b & 0x80 == 0:
        return b, pos + 1
    if b & 0xC0 == 0x80:
        return ((b & 0x3F) << 8) | d[pos + 1], pos + 2
    return ((b & 0x1F) << 24) | (d[pos + 1] << 16) | (d[pos + 2] << 8) | d[pos + 3], pos + 4


class Metadata:
    TABLES = {
        0x00: "Module", 0x01: "TypeRef", 0x02: "TypeDef", 0x04: "Field",
        0x06: "MethodDef", 0x08: "Param", 0x09: "InterfaceImpl",
        0x0A: "MemberRef", 0x0B: "Constant", 0x0C: "CustomAttribute",
        0x0D: "FieldMarshal", 0x0E: "DeclSecurity", 0x0F: "ClassLayout",
        0x10: "FieldLayout", 0x11: "StandAloneSig", 0x12: "EventMap",
        0x14: "Event", 0x15: "PropertyMap", 0x17: "Property",
        0x18: "MethodSemantics", 0x19: "MethodImpl", 0x1A: "ModuleRef",
        0x1B: "TypeSpec", 0x1C: "ImplMap", 0x1D: "FieldRVA",
        0x20: "Assembly", 0x23: "AssemblyRef", 0x28: "ManifestResource",
        0x2A: "GenericParam", 0x2B: "MethodSpec", 0x2C: "GenericParamConstraint",
    }

    def __init__(self, pe):
        self.pe = pe
        md = pe.cli_metadata()
        if md is None:
            raise ValueError("native assembly (no CLI metadata)")
        self.md_off, self.md_size = md
        d = pe.d
        assert d[self.md_off:self.md_off + 4] == b"BSJB"
        pos = self.md_off + 4
        pos += 4  # major/minor
        pos += 4  # reserved
        vlen = struct.unpack("<I", d[pos:pos + 4])[0]
        pos += 4
        self.version = d[pos:pos + vlen].rstrip(b"\x00").decode(errors="replace")
        pos += vlen
        pos += 2  # flags
        nstreams = struct.unpack("<H", d[pos:pos + 2])[0]
        pos += 2
        self.streams = {}
        for _ in range(nstreams):
            off, size = struct.unpack("<II", d[pos:pos + 8])
            pos += 8
            end = d.index(b"\x00", pos)
            name = d[pos:end].decode()
            pos = (end + 4) & ~3  # padded to 4-byte boundary
            self.streams[name] = (self.md_off + off, size)
        self._parse_tables()

    def _parse_tables(self):
        d = self.pe.d
        off, size = self.streams.get("#~") or self.streams.get("#-")
        self.tables_off = off
        pos = off + 4  # reserved
        pos += 2  # major/minor
        self.heap_sizes = d[pos]
        pos += 2  # heapSizes + reserved
        self.valid = struct.unpack("<Q", d[pos:pos + 8])[0]
        pos += 8
        pos += 8  # sorted
        self.rows = {}
        for t in range(64):
            if self.valid >> t & 1:
                self.rows[t] = struct.unpack("<I", d[pos:pos + 4])[0]
                pos += 4
        self.tables_data = pos

    def idx_string(self):
        return 4 if self.heap_sizes & 0x01 else 2

    def idx_guid(self):
        return 4 if self.heap_sizes & 0x02 else 2

    def idx_blob(self):
        return 4 if self.heap_sizes & 0x04 else 2

    def idx_table(self, t):
        return 4 if self.rows.get(t, 0) >= 0x10000 else 2

    def coded_idx(self, tables, tagbits):
        maxrows = max(self.rows.get(t, 0) for t in tables)
        return 4 if maxrows >= (1 << (16 - tagbits)) else 2

    def table_offset(self, t):
        pos = self.tables_data
        for tt in range(64):
            if not (self.valid >> tt & 1):
                continue
            if tt == t:
                return pos
            pos += self.rows[tt] * self.row_size(tt)
        raise KeyError(t)

    def row_size(self, t):
        s, g, b = self.idx_string(), self.idx_guid(), self.idx_blob()
        simple = lambda tt: self.idx_table(tt)
        if t == 0x00:
            return 2 + s + g * 3
        if t == 0x01:
            return self.coded_idx([0x00, 0x1A, 0x23, 0x01], 2) + s * 2
        if t == 0x02:
            return 4 + s * 2 + self.coded_idx([0x02, 0x01, 0x1B], 2) + simple(0x04) + simple(0x06)
        if t == 0x04:
            return 2 + s + b
        if t == 0x06:
            return 4 + 2 + 2 + s + b + simple(0x08)
        if t == 0x08:
            return 2 + 2 + s
        if t == 0x09:
            return simple(0x02) + self.coded_idx([0x02, 0x01, 0x1B], 2)
        if t == 0x0A:
            return self.coded_idx([0x02, 0x01, 0x1A, 0x06, 0x1B], 3) + s + b
        if t == 0x0B:
            return 2 + self.coded_idx([0x04, 0x08, 0x17], 2) + b
        if t == 0x0C:
            return self.coded_idx([0x06, 0x04, 0x01, 0x02, 0x08, 0x09, 0x0A, 0x00,
                                   0x0E, 0x17, 0x14, 0x11, 0x1A, 0x1B, 0x20, 0x23,
                                   0x28, 0x2A, 0x2B, 0x2C], 5) \
                + self.coded_idx([0x06, 0x0A], 3) + b
        if t == 0x0D:
            return self.coded_idx([0x04, 0x08], 1) + b
        if t == 0x0E:
            return 2 + self.coded_idx([0x02, 0x06, 0x20], 2) + b
        if t == 0x0F:
            return 2 + 4 + simple(0x02)
        if t == 0x10:
            return 4 + simple(0x04)
        if t == 0x11:
            return b
        if t == 0x12:
            return simple(0x02) + simple(0x14)
        if t == 0x14:
            return 2 + s + self.coded_idx([0x02, 0x01, 0x1B], 2)
        if t == 0x15:
            return simple(0x02) + simple(0x17)
        if t == 0x17:
            return 2 + s + b
        if t == 0x18:
            return 2 + simple(0x06) + self.coded_idx([0x14, 0x17], 1)
        if t == 0x19:
            return simple(0x02) + self.coded_idx([0x06, 0x0A], 1) * 2
        if t == 0x1A:
            return s
        if t == 0x1B:
            return b
        if t == 0x1C:
            return 2 + self.coded_idx([0x04, 0x06], 1) + s + simple(0x1A)
        if t == 0x1D:
            return 4 + simple(0x04)
        if t == 0x20:
            return 4 + 2 * 4 + 4 + b + s * 2
        if t == 0x23:
            return 2 * 4 + 4 + b + s * 2 + b
        if t == 0x28:
            return 4 + 4 + s + self.coded_idx([0x00, 0x1A, 0x23, 0x01], 2)
        if t == 0x2A:
            return 2 + 2 + self.coded_idx([0x02, 0x06], 1) + s
        if t == 0x2B:
            return self.coded_idx([0x06, 0x0A], 1) + b
        if t == 0x2C:
            return simple(0x2A) + self.coded_idx([0x02, 0x01, 0x1B], 2)
        raise ValueError(f"unknown table {hex(t)}")

    def string_heap(self):
        return self.streams.get("#Strings") or self.streams["#String"]

    def get_string(self, idx):
        off, _ = self.string_heap()
        end = self.pe.d.index(b"\x00", off + idx)
        return self.pe.d[off + idx:end].decode("utf-8", errors="replace")

    def us_strings(self):
        """Yields (heap_offset, string) for every entry in the #US heap."""
        off, size = self.streams["#US"]
        d = self.pe.d
        pos = off + 1  # entry 0 is a single 0x00
        end = off + size
        out = []
        while pos < end:
            start = pos
            length, pos = read_compressed_uint(d, pos)
            if length <= 1:
                if length == 0:
                    break
                continue
            raw = d[pos:pos + length - 1]
            pos += length - 1
            out.append((start - off, raw.decode("utf-16-le", errors="replace")))
        return out

    def typedefs(self):
        """Yields (row_1based, name, namespace, field_list_start, method_list_start)."""
        t = 0x02
        if t not in self.rows:
            return
        off = self.table_offset(t)
        d = self.pe.d
        rs = self.row_size(t)
        s = self.idx_string()
        fsize = self.idx_table(0x04)
        msize = self.idx_table(0x06)
        for i in range(self.rows[t]):
            base = off + i * rs
            name_idx = int.from_bytes(d[base + 4:base + 4 + s], "little")
            ns_idx = int.from_bytes(d[base + 4 + s:base + 4 + 2 * s], "little")
            flist = int.from_bytes(d[base + rs - fsize - msize:base + rs - msize], "little")
            mlist = int.from_bytes(d[base + rs - msize:base + rs], "little")
            yield (i + 1, self.get_string(name_idx), self.get_string(ns_idx), flist, mlist)

    def field_names(self):
        """Returns {row_1based: name} for the Field table."""
        t = 0x04
        out = {}
        if t not in self.rows:
            return out
        off = self.table_offset(t)
        d = self.pe.d
        rs = self.row_size(t)
        s = self.idx_string()
        for i in range(self.rows[t]):
            base = off + i * rs
            ni = int.from_bytes(d[base + 2:base + 2 + s], "little")
            out[i + 1] = self.get_string(ni)
        return out

    def method_names(self):
        """Returns {row_1based: (rva, name)} for the MethodDef table."""
        t = 0x06
        out = {}
        if t not in self.rows:
            return out
        off = self.table_offset(t)
        d = self.pe.d
        rs = self.row_size(t)
        s = self.idx_string()
        for i in range(self.rows[t]):
            base = off + i * rs
            rva = struct.unpack("<I", d[base:base + 4])[0]
            ni = int.from_bytes(d[base + 8:base + 8 + s], "little")
            out[i + 1] = (rva, self.get_string(ni))
        return out

    def field_constants(self):
        """Returns {field_row_1based: (element_type, value)} from the Constant table."""
        t = 0x0B
        out = {}
        if t not in self.rows:
            return out
        off = self.table_offset(t)
        d = self.pe.d
        rs = self.row_size(t)
        b = self.idx_blob()
        cidx = self.coded_idx([0x04, 0x08, 0x17], 2)
        boff, _ = self.streams["#Blob"]
        for i in range(self.rows[t]):
            base = off + i * rs
            typ = d[base]
            parent = int.from_bytes(d[base + 2:base + 2 + cidx], "little")
            tag = parent & 0x3
            row = parent >> 2
            if tag != 0:
                continue  # only Field parents
            bidx = int.from_bytes(d[base + 2 + cidx:base + 2 + cidx + b], "little")
            ln, pos = read_compressed_uint(d, boff + bidx)
            raw = d[pos:pos + ln]
            val = None
            if typ == 0x02 and raw:
                val = bool(raw[0])
            elif typ == 0x03 and raw:
                val = chr(struct.unpack("<H", raw[:2])[0])
            elif typ == 0x04 and raw:
                val = struct.unpack("<b", raw[:1])[0]
            elif typ == 0x05 and len(raw) >= 2:
                val = struct.unpack("<h", raw[:2])[0]
            elif typ == 0x06 and len(raw) >= 4:
                val = struct.unpack("<I", raw[:4])[0]
            elif typ == 0x07 and len(raw) >= 8:
                val = struct.unpack("<Q", raw[:8])[0]
            elif typ == 0x08 and len(raw) >= 4:
                val = struct.unpack("<i", raw[:4])[0]
            elif typ == 0x09 and len(raw) >= 8:
                val = struct.unpack("<q", raw[:8])[0]
            elif typ == 0x0E:
                val = raw.decode("utf-16-le", errors="replace")
            out[row] = (typ, val)
        return out

    def method_il(self, rva):
        """Returns the IL bytes of a method body, or None."""
        if rva == 0:
            return None
        off = self.pe.rva2off(rva)
        if off is None:
            return None
        d = self.pe.d
        b0 = d[off]
        if b0 & 0x03 == 0x02:  # tiny header
            code_size = b0 >> 2
            return d[off + 1:off + 1 + code_size]
        if b0 & 0x03 == 0x03:  # fat header
            flags_size = struct.unpack("<H", d[off:off + 2])[0]
            header_size = ((flags_size >> 12) & 0xF) * 4
            code_size = struct.unpack("<I", d[off + 4:off + 8])[0]
            return d[off + header_size:off + header_size + code_size]
        return None


def main(argv):
    if len(argv) < 2:
        print(__doc__)
        return 2
    pe = PE(argv[1])
    md = Metadata(pe)
    print(f"file: {argv[1]}")
    print(f"runtime: {md.version}")
    print(f"streams: {sorted(md.streams)}")
    print("tables:")
    for t in sorted(md.rows):
        print(f"  {md.TABLES.get(t, hex(t))} (0x{t:02X}): {md.rows[t]} rows")
    if "--strings" in argv:
        strs = md.us_strings()
        print(f"#US entries: {len(strs)}")
        for off, s in strs:
            print(f"US+{off:06x}: {s!r}")
    if "--types" in argv:
        for row, name, ns, flist, mlist in md.typedefs():
            print(f"TypeDef #{row}: {ns}.{name} (fields from #{flist}, methods from #{mlist})")
    if "--enums" in argv:
        fields = md.field_names()
        constants = md.field_constants()
        types = list(md.typedefs())
        starts = [t[3] for t in types] + [max(fields) + 1 if fields else 1]
        for i, (row, name, ns, flist, mlist) in enumerate(types):
            fend = starts[i + 1] if i + 1 < len(starts) else max(fields) + 1
            members = [(fields.get(r), constants.get(r, (None, None))[1])
                       for r in range(flist, fend) if fields.get(r) not in (None, "value__")]
            if members and all(v is not None for _, v in members):
                print(f"enum {ns}.{name}: {members}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
