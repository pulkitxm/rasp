import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import code_words

FAKE = """#!/usr/bin/env python3
from pathlib import Path
for path in sorted(Path(".").rglob("*.go")):
    text = path.read_text()
    if "refuse" in text:
        print(f"failed {path}  expected declaration")
    else:
        path.write_text(text.replace("// note", ""))
"""
SAMPLES = Path(__file__).resolve().parent / "code_words"


class Compared(unittest.TestCase):
    def found(self, before, after, language):
        found = code_words.difference(before.encode(), after.encode(), language)
        return found and tuple(
            {word.decode(): count for word, count in side.items()} for side in found
        )

    def assert_same(self, language, *pairs):
        for before, after in pairs:
            with self.subTest(before=before):
                self.assertIsNone(self.found(before, after, language))

    def test_a_lost_word_is_found_in_every_language(self):
        for language in code_words.ALLOWED:
            with self.subTest(language=language):
                self.assertEqual(
                    self.found("a note b", "a b", language),
                    ({"NOTE" if language == "sql" else "note": 1}, {}),
                )

    def test_one_of_two_equal_words_is_found(self):
        self.assertEqual(
            self.found("a(); a(); // a", "a(); // a", "go"), ({"a": 1}, {})
        )

    def test_a_lost_sign_of_a_comment_is_found(self):
        self.assertEqual(self.found("/* a / b */", "/* a b */", "c"), ({"/": 1}, {}))
        self.assertEqual(self.found("// a * b", "// a b", "java"), ({"*": 1}, {}))

    def test_a_changed_number_is_found(self):
        self.assertEqual(self.found("1.05", "1.5", "go"), ({"05": 1}, {"5": 1}))

    def test_a_sentence_in_an_open_tag_of_a_javadoc_is_found(self):
        self.assertEqual(
            self.found("/** <p lost */", "/** */", "java"), ({"lost": 1, "<": 1}, {})
        )

    def test_an_import_that_is_used_may_not_go(self):
        self.assertEqual(
            self.found("import a.B;\nB b;", "B b;", "java"),
            ({"import": 1, "a": 1, ".": 1, "B": 1}, {}),
        )

    def test_the_style_of_a_language_is_no_loss(self):
        self.assert_same(
            "java", ("import a.B;\nC c;", "C c;"), ("/** a\n * b */", "/** a b */")
        )
        self.assert_same("python", ("a = 'b'; c = .5", 'a = "b"\nc = 0.5\n'))
        self.assert_same("php", ("# a\nECHO 1;", "// a\necho 1;"))
        self.assert_same("sql", ("select a", "SELECT a"))
        self.assert_same("shell", ("a=`b`", "a=$(b)"), ("a \\\n b", "a b"))
        self.assert_same("go", ("0XAB", "0xab"))
        self.assert_same("c", ("namespace a {\n}", "namespace a {\n}  // namespace a"))
        self.assert_same("terraform", ('a = "${b}"', "a = b"))
        self.assert_same("swift", ("Array<A>", "[A]"))

    def test_every_difference_that_is_allowed_has_a_reason(self):
        for rules in code_words.ALLOWED.values():
            reasons = [
                *rules["marks"].values(),
                *rules.get("words", {}).values(),
                *(reason for reason, _ in rules.get("rewrites", ())),
            ]
            for reason in reasons:
                self.assertGreater(len(reason.split()), 2)


class Marked(unittest.TestCase):
    def test_every_place_between_two_tokens_gets_every_mark(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder, "a.go")
            path.write_text("a+b")
            found = dict(
                code_words.marked(str(path), "go", code_words.forms_of("go", "words"))
            )
        self.assertEqual(len(found), 4 * len(code_words.SLASHES))
        self.assertEqual(found[f"{path}@1:0"], b"a /* k1001k, a */ +b")

    def test_every_kind_has_marks(self):
        for kind in ("words", "comments", "rulers", "odd"):
            for language in code_words.ALLOWED:
                with self.subTest(kind=kind, language=language):
                    self.assertTrue(code_words.forms_of(language, kind))

    def test_every_language_has_a_sample(self):
        found = {language for _, language in code_words.sources([SAMPLES])}
        self.assertEqual(found, set(code_words.ALLOWED))


class Swept(unittest.TestCase):
    def run_over(self, files, *options):
        with tempfile.TemporaryDirectory() as folder:
            home = Path(folder)
            fake = home / "rasp"
            fake.write_text(FAKE)
            fake.chmod(0o755)
            code = home / "code"
            code.mkdir()
            for name, text in files.items():
                (code / name).write_text(text)
            out = home / "out"
            arguments = [
                str(fake),
                str(code),
                "--out",
                str(out),
                "--jobs",
                "1",
                *options,
            ]
            printed = io.StringIO()
            with contextlib.redirect_stdout(printed):
                code = code_words.main(arguments)
            faults = [json.loads(line) for line in out.read_text().splitlines()]
            return code, printed.getvalue().strip(), faults

    def test_a_formatter_that_drops_a_comment_is_found(self):
        code, printed, (fault,) = self.run_over(
            {
                "a.go": "a\n",
                "b.go": "b // note\n",
                "c.go": "refuse // note\n",
                "d.md": "note\n",
            }
        )
        self.assertEqual(code, 1)
        self.assertEqual(
            printed, "go: 3 files, 1 changed, 1 refused, 1 with a difference"
        )
        self.assertEqual(Path(fault["file"]).name, "b.go")
        self.assertEqual(fault["lost"], {"note": 1})

    def test_a_formatter_that_keeps_every_word_passes(self):
        code, _, faults = self.run_over({"a.go": "a+b\n"}, "--marks", "1")
        self.assertEqual((code, faults), (0, []))


if __name__ == "__main__":
    unittest.main()
