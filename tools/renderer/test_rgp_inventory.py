import struct
import unittest

from rgp_inventory import FormatError, MessagePack, hash128, inventory


def pack(value):
    if isinstance(value, str):
        encoded = value.encode()
        return b"\xdb" + struct.pack(">I", len(encoded)) + encoded
    if isinstance(value, int):
        return b"\xcf" + struct.pack(">Q", value)
    if isinstance(value, list):
        return b"\xdd" + struct.pack(">I", len(value)) + b"".join(map(pack, value))
    if isinstance(value, dict):
        return b"\xdf" + struct.pack(">I", len(value)) + b"".join(
            pack(k) + pack(v) for k, v in value.items())
    raise AssertionError(value)


def capture(flags=0, metadata=None):
    if metadata is None:
        metadata = {"amdpal.pipelines": [{
            ".internal_pipeline_hash": [0x123, 0x456],
            ".shaders": {".compute": {".api_shader_hash": [0x789, 0xabc],
                                      ".hardware_mapping": [".cs"]}},
            ".hardware_stages": {".cs": {".wavefront_size": 32, ".vgpr_count": 256,
                ".sgpr_count": 104, ".scratch_memory_size": 3728, ".lds_size": 512,
                ".threadgroup_dimensions": [32, 1, 1]}},
        }]}
    desc = pack(metadata)
    note = struct.pack("<III", 7, len(desc), 32) + b"AMDGPU\0\0" + desc
    note += b"\0" * (-len(desc) % 4)
    elf = bytearray(64)
    elf[:6] = b"\x7fELF\x02\x01"
    struct.pack_into("<Q", elf, 40, 64)
    struct.pack_into("<HH", elf, 58, 64, 1)
    elf += struct.pack("<IIQQQQIIQQ", 0, 7, 0, 0, 128, len(note), 0, 0, 4, 0) + note
    index = b"CodeObject".ljust(16, b"\0") + struct.pack(
        "<IIQQQQQ", flags, 2, 32, 0, 32, len(elf), 0)
    return b"AMD_RDF " + struct.pack("<IIQQ", 3, 0, 32 + len(elf), 64) + elf + index


class InventoryTests(unittest.TestCase):
    def test_metadata_and_rgp_hash_order(self):
        rows = inventory(capture(), "driving.rgp")
        self.assertEqual(len(rows), 1)
        row = rows[0]
        self.assertEqual(row["api_shader_hash"], "0000000000000ABC0000000000000789")
        self.assertEqual(row["pipeline_hash"], "00000000000004560000000000000123")
        self.assertEqual(row["scratch_memory_size"], 3728)
        self.assertEqual(row["group_dimensions"], "32x1x1")
        self.assertEqual(row["capture"], "driving.rgp")

    def test_all_truncations_fail_instead_of_emitting_partial_inventory(self):
        data = capture()
        for end in range(len(data)):
            with self.subTest(end=end), self.assertRaises((FormatError, struct.error)):
                inventory(data[:end], "broken.rgp")

    def test_compressed_code_objects_fail(self):
        with self.assertRaisesRegex(FormatError, "compressed"):
            inventory(capture(flags=1), "compressed.rgp")

    def test_out_of_range_chunk_fails(self):
        data = bytearray(capture())
        struct.pack_into("<Q", data, len(data) - 64 + 48, 1 << 63)
        with self.assertRaises(FormatError):
            inventory(data, "broken.rgp")

    def test_invalid_hashes_fail(self):
        with self.assertRaises(FormatError):
            hash128([1, -1])
        with self.assertRaises(FormatError):
            hash128([True, 2])
        with self.assertRaises(FormatError):
            hash128([1])

    def test_messagepack_limits_duplicates_and_unsupported_extensions(self):
        for data in [b"\xdd\xff\xff\xff\xff", b"\x91" * 66 + b"\x00",
                     b"\x82\xa1a\x01\xa1a\x02", b"\xd4\x00\x00", b"\xc1"]:
            with self.subTest(data=data), self.assertRaises(FormatError):
                MessagePack(data).read()

    def test_messagepack_common_types(self):
        data = b"\x98\xc0\xc2\xc3\xff\xd1\xff\x00\xc4\x02ab\xca\x3f\x80\x00\x00\xa2ok"
        self.assertEqual(MessagePack(data).read(), [None, False, True, -1, -256, b"ab", 1.0, "ok"])


if __name__ == "__main__":
    unittest.main()
