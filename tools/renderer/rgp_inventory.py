#!/usr/bin/env python3
"""Read compiled shader resource metadata from uncompressed RDF RGP captures.

Python standard library only. Does not decode SQTT, estimate GPU duration,
execute captured code, or alter a capture/cache. Resource counts are compiler
metadata, not measured costs. Unknown/compressed formats fail explicitly.
"""

import argparse
import csv
import mmap
from pathlib import Path
import struct
import sys


class FormatError(ValueError):
    pass


def span(data, offset, size):
    if offset < 0 or size < 0 or offset > len(data) or size > len(data) - offset:
        raise FormatError("range extends beyond input")
    return data[offset:offset + size]


class MessagePack:
    """Bounded decoder for the ordinary MessagePack values in PAL metadata."""

    def __init__(self, data):
        self.data = data
        self.pos = 0
        self.budget = 1_000_000

    def take(self, count):
        value = span(self.data, self.pos, count)
        self.pos += count
        return value

    def number(self, fmt):
        return struct.unpack(">" + fmt, self.take(struct.calcsize(fmt)))[0]

    def read(self, depth=0):
        self.budget -= 1
        if depth > 64 or self.budget < 0:
            raise FormatError("metadata nesting/item limit exceeded")
        tag = self.take(1)[0]
        if tag <= 0x7f:
            return tag
        if tag >= 0xe0:
            return tag - 256
        if tag == 0xc0:
            return None
        if tag in (0xc2, 0xc3):
            return tag == 0xc3
        numeric = {0xca: "f", 0xcb: "d", 0xcc: "B", 0xcd: "H",
                   0xce: "I", 0xcf: "Q", 0xd0: "b", 0xd1: "h",
                   0xd2: "i", 0xd3: "q"}
        if tag in numeric:
            return self.number(numeric[tag])
        if 0xa0 <= tag <= 0xbf or tag in (0xc4, 0xc5, 0xc6, 0xd9, 0xda, 0xdb):
            size = (tag & 31) if tag >= 0xa0 and tag <= 0xbf else self.number(
                {0xc4: "B", 0xc5: "H", 0xc6: "I", 0xd9: "B", 0xda: "H", 0xdb: "I"}[tag])
            value = self.take(size)
            return value if tag in (0xc4, 0xc5, 0xc6) else value.decode("utf-8")
        if 0x90 <= tag <= 0x9f or tag in (0xdc, 0xdd):
            count = (tag & 15) if tag <= 0x9f else self.number("H" if tag == 0xdc else "I")
            if count > self.budget:
                raise FormatError("metadata array exceeds item limit")
            return [self.read(depth + 1) for _ in range(count)]
        if 0x80 <= tag <= 0x8f or tag in (0xde, 0xdf):
            count = (tag & 15) if tag <= 0x8f else self.number("H" if tag == 0xde else "I")
            if count * 2 > self.budget:
                raise FormatError("metadata map exceeds item limit")
            result = {}
            for _ in range(count):
                key = self.read(depth + 1)
                if not isinstance(key, (str, int)) or key in result:
                    raise FormatError("unsupported or duplicate metadata map key")
                result[key] = self.read(depth + 1)
            return result
        raise FormatError(f"unsupported MessagePack tag {tag:#x}")


def metadata(elf):
    if span(elf, 0, 6) != b"\x7fELF\x02\x01":
        raise FormatError("CodeObject is not little-endian ELF64")
    shoff = struct.unpack("<Q", span(elf, 40, 8))[0]
    entry_size, count = struct.unpack("<HH", span(elf, 58, 4))
    if entry_size != 64 or not count:
        raise FormatError("unsupported ELF section table")
    span(elf, shoff, count * entry_size)
    found = []
    for index in range(count):
        section = struct.unpack("<IIQQQQIIQQ", span(elf, shoff + index * entry_size, 64))
        if section[1] != 7:  # SHT_NOTE
            continue
        notes = span(elf, section[4], section[5])
        pos = 0
        while pos < len(notes):
            namesz, descsz, kind = struct.unpack("<III", span(notes, pos, 12))
            pos += 12
            name = span(notes, pos, namesz).rstrip(b"\0")
            pos += (namesz + 3) & ~3
            desc = span(notes, pos, descsz)
            pos += (descsz + 3) & ~3
            if name == b"AMDGPU" and kind == 32:
                decoder = MessagePack(desc)
                value = decoder.read()
                if decoder.pos != len(desc) or not isinstance(value, dict):
                    raise FormatError("invalid PAL metadata root")
                found.append(value)
    if len(found) != 1:
        raise FormatError(f"expected one PAL metadata note, found {len(found)}")
    return found[0]


def hash128(pair):
    if not isinstance(pair, list) or len(pair) != 2 or any(
        type(n) is not int or not 0 <= n < 1 << 64 for n in pair
    ):
        raise FormatError("invalid 128-bit hash")
    # PAL stores low word first; RGP displays the high word first.
    return f"{pair[1]:016X}{pair[0]:016X}"


FIELDS = ["capture", "code_object", "pipeline_hash", "api_shader_hash", "api_stage",
          "hardware_stage", "wave_size", "vgpr_count", "sgpr_count",
          "scratch_memory_size", "lds_size", "group_dimensions", "code_object_bytes"]


def inventory(data, capture):
    if span(data, 0, 8) != b"AMD_RDF ":
        raise FormatError("not an AMD RDF capture")
    version, reserved, offset, size = struct.unpack("<IIQQ", span(data, 8, 24))
    if version != 3 or reserved or size % 64:
        raise FormatError("unsupported RDF header/index")
    index = span(data, offset, size)
    rows = []
    for number in range(size // 64):
        entry = index[number * 64:(number + 1) * 64]
        flags, version, ho, hs, do, ds, unpacked = struct.unpack("<IIQQQQQ", entry[16:])
        span(data, ho, hs)
        # Validate ranges without materializing large SQTT/counter payloads.
        if do > len(data) or ds > len(data) - do:
            raise FormatError("chunk extends beyond capture")
        if entry[:16].rstrip(b"\0") != b"CodeObject":
            continue
        if flags or unpacked or version != 2:
            raise FormatError("compressed/unknown CodeObject format is unsupported")
        if ds > 64 * 1024 * 1024:
            raise FormatError("CodeObject exceeds 64 MiB limit")
        pal = metadata(span(data, do, ds))
        for pipeline in pal.get("amdpal.pipelines", []):
            pipeline_hash = hash128(pipeline[".internal_pipeline_hash"])
            stages = pipeline.get(".hardware_stages", {})
            for api_stage, shader in pipeline.get(".shaders", {}).items():
                for hardware in shader.get(".hardware_mapping", []):
                    stage = stages[hardware]
                    rows.append(dict(zip(FIELDS, [
                        capture, number, pipeline_hash, hash128(shader[".api_shader_hash"]),
                        api_stage, hardware, stage.get(".wavefront_size", ""),
                        stage.get(".vgpr_count", ""), stage.get(".sgpr_count", ""),
                        stage.get(".scratch_memory_size", ""), stage.get(".lds_size", ""),
                        "x".join(map(str, stage.get(".threadgroup_dimensions", []))), ds,
                    ])))
    return sorted(rows, key=lambda r: (r["api_shader_hash"], r["pipeline_hash"], r["hardware_stage"]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("captures", type=Path, nargs="+")
    parser.add_argument("--csv", type=Path, required=True)
    args = parser.parse_args()
    # Parse all inputs before creating output; never overwrite an input capture.
    if args.csv.resolve() in {p.resolve() for p in args.captures}:
        parser.error("output must not be an input capture")
    rows = []
    for path in args.captures:
        with path.open("rb") as source:
            if source.seek(0, 2) == 0:
                raise FormatError(f"empty capture: {path.name}")
            source.seek(0)
            with mmap.mmap(source.fileno(), 0, access=mmap.ACCESS_READ) as data:
                current = inventory(data, path.name)
        rows.extend(current)
        spilling = sum(isinstance(r["scratch_memory_size"], int) and r["scratch_memory_size"] > 0 for r in current)
        print(f"{path.name}: {len(current)} shader-stage records, {spilling} report scratch memory")
    with args.csv.open("w", newline="", encoding="utf-8") as output:
        writer = csv.DictWriter(output, FIELDS)
        writer.writeheader()
        writer.writerows(rows)
    print("Metadata only: records are not execution counts; no GPU timings or native Orbit hash mapping inferred.")


if __name__ == "__main__":
    try:
        main()
    except (FormatError, OSError, UnicodeError, KeyError, TypeError, struct.error) as error:
        sys.exit(f"RGP inventory failed: {error}")
