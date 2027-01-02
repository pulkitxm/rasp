import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import words

FAKE = """#!/usr/bin/env python3
from pathlib import Path
for path in Path(".").rglob("*.js"):
    path.write_text(path.read_text().replace("/* note */", ""))
"""


class Compared(unittest.TestCase):
    def assert_same(self, before, after, kind):
        self.assertIsNone(words.compare(before, after, kind))

    def lost(self, before, after, kind):
        return words.compare(before, after, kind)["lost"]

    def test_a_lost_word_is_found(self):
        self.assertEqual(self.lost("a // note\n", "a;\n", "js"), {"note": 1})

    def test_a_lost_copy_of_a_word_is_found(self):
        self.assertEqual(self.lost("a; a; // a", "a; // a", "js"), {"a": 1})

    def test_a_lost_sign_is_found(self):
        found = words.compare("a = !b", "a = b", "ts")
        self.assertEqual(found["lost_signs"], {"!": 1})

    def test_a_lost_number_is_found(self):
        self.assertEqual(self.lost("a{b:1px 2px}", "a { b: 1px }", "css"), {"2px": 1})

    def test_the_style_of_code_is_no_loss(self):
        self.assert_same("f('a',(b))", 'f("a", b);\n', "js")
        self.assert_same("a = 0XAB + 1.50 + .5", "a = 0xab + 1.5 + 0.5;\n", "js")

    def test_the_style_of_a_style_sheet_is_no_loss(self):
        self.assert_same(
            "A{color:RED;width:+.50PX}",
            "a {\n  color: red;\n  width: 0.5px;\n}\n",
            "css",
        )

    def test_a_number_keeps_its_value(self):
        self.assertEqual(self.lost("a = 1.05", "a = 1.5;", "js"), {"1.05": 1})
        self.assertEqual(self.lost("a = 10", "a = 1;", "js"), {"10": 1})

    def test_three_dots_in_front_of_a_number_are_no_part_of_it(self):
        self.assert_same("f( ... 2)", "f(...2);\n", "js")


class Marked(unittest.TestCase):
    def test_every_place_gets_every_mark(self):
        found = list(words.marked("a+b", "js", 0))
        self.assertIn(f"a/* {words.MARK} */+b", found)
        self.assertIn(f"a+b// {words.MARK}\n", found)
        self.assertEqual(len(found), 4 * len(words.marks_of("js")))

    def test_the_number_of_places_can_be_limited(self):
        found = list(words.marked("a+b+c+d+e", "js", 2))
        self.assertEqual(len(found), 2 * len(words.marks_of("js")))

    def test_every_place_gets_every_word_of_the_language(self):
        found = list(words.with_words("a+b", "js", 0))
        self.assertIn("a const +b", found)
        self.assertEqual(len(found), 4 * len(words.words_of("js")))

    def test_every_token_is_cut_once(self):
        self.assertEqual(list(words.without_words("a+b", "js", 0)), ["+b", "ab", "a+"])

    def test_a_byte_order_mark_stays_in_front(self):
        self.assertTrue(
            all(
                text.startswith("\ufeff")
                for text in words.with_words("\ufeffa", "js", 0)
            )
        )


class Swept(unittest.TestCase):
    def test_a_formatter_that_drops_a_comment_is_found(self):
        with tempfile.TemporaryDirectory() as folder:
            fake = Path(folder, "rasp")
            fake.write_text(FAKE)
            fake.chmod(0o755)
            good, bad = Path(folder, "good.js"), Path(folder, "bad.js")
            good.write_text("a;\n")
            bad.write_text("a; /* note */\n")
            jobs = [(list(words.whole_files([good, bad])), str(fake), None)]
            ((findings, counts),) = words.checked(jobs, 1)
        self.assertEqual([finding["file"] for finding in findings], [str(bad)])
        self.assertEqual(findings[0]["lost"], {"note": 1})
        self.assertEqual(counts, {"js": 2, "js changed": 1})


if __name__ == "__main__":
    unittest.main()
