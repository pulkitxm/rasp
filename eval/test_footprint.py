import struct
import tempfile
import unittest
from pathlib import Path

import footprint


def elf(sections):
    names = b"\0" + b"".join(name.encode() + b"\0" for name in sections) + b".names\0"
    headers = [struct.pack("<IIQQQQ24x", 0, 0, 0, 0, 0, 0)]
    for name, size in sections.items():
        headers.append(
            struct.pack(
                "<IIQQQQ24x", names.index(name.encode() + b"\0"), 1, 0, 0, 0, size
            )
        )
    headers.append(
        struct.pack("<IIQQQQ24x", names.index(b".names\0"), 3, 0, 0, 64, len(names))
    )
    start = 64 + len(names)
    identity = b"\x7fELF\x02\x01".ljust(16, b"\0")
    fields = struct.pack(
        "<HHIQQQIHHHHHH",
        2,
        62,
        1,
        0,
        0,
        start,
        0,
        64,
        0,
        0,
        64,
        len(headers),
        len(headers) - 1,
    )
    return identity + fields + names + b"".join(headers)


class SectionSizesTest(unittest.TestCase):
    def test_sections_are_grouped_by_what_they_hold(self):
        with tempfile.TemporaryDirectory() as folder:
            binary = Path(folder) / "rasp"
            binary.write_bytes(
                elf({".text": 500, ".rodata": 200, ".eh_frame": 30, ".eh_frame_hdr": 4})
            )
            self.assertEqual(
                footprint.section_sizes(binary),
                {
                    "code": 500,
                    "read-only data": 200,
                    "relocated data": 0,
                    "unwind tables": 34,
                },
            )


class InstructionsTest(unittest.TestCase):
    def test_every_process_of_a_command_counts(self):
        log = "==7== I refs:        1,234,567\n==9== I   refs:      1,000\n"
        self.assertEqual(footprint.total_instructions(log), 1235567)

    def test_a_log_without_a_count_is_an_error(self):
        with self.assertRaises(SystemExit):
            footprint.total_instructions("valgrind: cannot run")


class ReportTest(unittest.TestCase):
    @staticmethod
    def result(commit, size, count):
        return {
            "commit": commit,
            "bytes": {"binary": size, "code": size},
            "instructions": {"version": count},
        }

    def test_only_growth_over_the_limit_is_marked(self):
        text = footprint.report(
            self.result("a" * 40, 1_000_000, 100_000_000),
            self.result("b" * 40, 1_020_000, 102_000_000),
        )
        self.assertIn("| binary | 1.00 MB | 1.02 MB | +2.00% | over 1% |", text)
        self.assertIn("| code | 1.00 MB | 1.02 MB | +2.00% |  |", text)
        self.assertIn("| version | 100.00 M | 102.00 M | +2.00% |  |", text)

    def test_without_a_binary_of_main_only_the_new_numbers_are_listed(self):
        text = footprint.report(None, self.result("b" * 40, 1_020_000, 102_000_000))
        self.assertIn("| binary | | 1.02 MB | | |", text)
        self.assertNotIn("over", text)


if __name__ == "__main__":
    unittest.main()
