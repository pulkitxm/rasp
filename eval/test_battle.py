import subprocess
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

import battle
import battle_causes
import battle_change
import battle_judge
import battle_report
import battle_select
import battle_tools
import wide_tools


def result(kind="css", name="plain", files=()):
    about = {"version": "1", "cpu_s": 1.25, "memory_mb": 10.4}
    return {
        "set": name,
        "kind": kind,
        "tools": {"rasp": about, "prettier": about},
        "files": list(files),
    }


class BattleTest(unittest.TestCase):
    def test_every_fault_counts_by_the_same_rule(self):
        files = [
            {"path": "a", "valid": True, "differs": False},
            {
                "path": "b",
                "valid": False,
                "differs": True,
                "rasp": {"refused": "x"},
                "prettier": {"refused": "x", "again": True},
            },
            {
                "path": "c",
                "valid": True,
                "differs": True,
                "rasp": {"refused": "x", "lost": "word"},
                "prettier": {"meaning": "a => b", "crash": "boom"},
            },
            {
                "path": "d",
                "valid": True,
                "differs": True,
                "rasp": {"meaning": "SPACE a => b"},
                "prettier": {"hang": True},
            },
        ]
        counted = battle_report.tally(result(files=files))
        none = dict.fromkeys(battle_report.COUNTS, 0)
        self.assertEqual(counted["rasp"], {**none, "refused": 1, "lost": 1, "space": 1})
        self.assertEqual(
            counted["prettier"],
            {**none, "again": 1, "meaning": 1, "crash": 1, "hang": 1},
        )

    def test_a_file_that_differs_has_the_first_cause_that_fits(self):
        def cause(kind, ours, theirs, entry=None):
            entry = {"valid": True, **(entry or {})}
            texts = (b"", ours.encode(), theirs.encode())
            return battle_causes.cause(kind, entry, "other", texts)

        purpose, layout = battle_causes.PURPOSE, battle_causes.LAYOUT
        self.assertEqual(cause("html", "<li>a", "<li>a</li>")[1], purpose)
        self.assertEqual(cause("php", "f(\n  $a\n)", "f(\n  $a,\n)")[1], purpose)
        self.assertEqual(cause("cpp", "f(1,2)", "f(1, 2)")[1], layout)
        macro = "#define C(x) #x\nC(1,{})\n"
        self.assertEqual(cause("cpp", macro.format(2), macro.format(" 2"))[1], purpose)
        self.assertEqual(cause("markdown", "a \nb", "a\nb")[1], purpose)
        self.assertEqual(
            cause("css", "a b", "a  b"), ("white space or line breaks", layout)
        )
        self.assertEqual(cause("css", "a", "b"), ("other layout", layout))
        faults = {"rasp": {"again": True}, "other": {"meaning": "x"}}
        self.assertEqual(
            cause("css", "a", "b", faults),
            ("other changes the code", battle_causes.OTHER),
        )
        del faults["other"]
        self.assertEqual(cause("css", "a", "b", faults)[1], battle_causes.RASP)

    def test_every_difference_on_purpose_has_a_heading(self):
        named = battle_causes.NAMED.read_text().splitlines()
        for heading in battle_causes.headings():
            self.assertIn(f"## {heading}", named)

    def test_a_version_range_gives_its_lowest_version(self):
        pattern = r"^php:(.*)$"
        self.assertEqual(battle_tools.lowest("php:^8.1 || ^7.4", pattern), "7.4")
        self.assertEqual(battle_tools.lowest("php:>=8.2 <9", pattern), "8.2")
        self.assertEqual(battle_tools.lowest("none", pattern), "")

    def test_an_error_about_a_config_stops_the_comparison(self):
        tool = battle_tools.Tool("rasp", [], "1")
        self.assertTrue(tool.gave_up("failed /home/a/mago.json  unknown field"))
        self.assertFalse(tool.gave_up("failed a.php  Expected `;`"))

    def test_a_change_is_the_same_in_every_run(self):
        text = b"const alpha = (one, two) => one + two;\n" * 40
        for name in battle_change.SETS:
            first = battle_change.changed(name, "javascript", "a.js", text)
            second = battle_change.changed(name, "javascript", "a.js", text)
            self.assertEqual(first, second, name)
        self.assertEqual(
            battle_change.changed("windows", "css", "a", b"a\r\nb\n"), b"a\r\nb\r\n"
        )
        self.assertEqual(battle_change.changed("no-end", "css", "a", b"a \n\n"), b"a")

    def test_added_comments_stay_outside_of_strings(self):
        text = "call('one two three', \"four five\"); // six seven\n" * 60
        found = battle_change.changed("comments", "javascript", "a", text.encode())
        self.assertIn(b"added", found)
        for part in (b"'one two three'", b'"four five"', b"// six seven\n"):
            self.assertEqual(found.count(part), 60)

    def test_known_projects_and_prose_are_left_out(self):
        fresh = {"full_name": "a/tool", "size": 5000, "topics": []}
        cases = (
            (fresh, "Go", set(), True),
            (fresh, "Go", {"a/tool"}, False),
            ({**fresh, "size": 5}, "Go", set(), False),
            ({**fresh, "full_name": "a/awesome-go"}, "Go", set(), False),
            ({**fresh, "full_name": "a/awesome-go"}, "Markdown", set(), True),
            ({**fresh, "topics": ["ransomware"]}, "Go", set(), False),
        )
        for repo, language, taken, expected in cases:
            found = battle_select.fits(repo, language, taken)
            self.assertEqual(found, expected, (repo, language))

    def test_projects_chosen_by_hand_say_why(self):
        repos = battle_select.load()
        names = [repo["name"].lower() for repo in repos]
        self.assertEqual(len(names), len(set(names)))
        chosen = [repo for repo in repos if "why" in repo]
        self.assertGreaterEqual(len(chosen), 50)
        self.assertGreaterEqual(len(repos), 200)
        for repo in repos:
            self.assertRegex(repo["commit"], r"^[0-9a-f]{40}$")

    def test_new_causes_fit_only_their_own_difference(self):
        def cause(kind, ours, theirs):
            texts = (b"", ours.encode(), theirs.encode())
            return battle_causes.cause(kind, {"valid": True}, "other", texts)[1]

        purpose, layout = battle_causes.PURPOSE, battle_causes.LAYOUT
        cases = (
            ("css", "a {\n  b: c !important;\n}", "a {\n  b: c !important ;\n}"),
            ("c", "if (a)\n  FT(b);\n", "if (a) {\n  FT(b);\n}\n"),
            ("kotlin", "import b\n// c\nimport a\n", "// c\nimport a\nimport b\n"),
        )
        for kind, ours, theirs in cases:
            self.assertEqual(cause(kind, ours, theirs), purpose, kind)
        others = (
            ("c", "if (a)\n  f(b);\n", "if (a) {\n  f(b);\n}\n"),
            ("kotlin", "val a = 1", "val a = 2"),
            ("kotlin", "import a\n\nf()\ng()\n", "import a\n\ng()\nf()\n"),
            ("kotlin", "import a\n\nf()\n\ng()\n", "import a\n\nf()\ng()\n"),
        )
        for kind, ours, theirs in others:
            self.assertEqual(cause(kind, ours, theirs), layout, ours)
        self.assertEqual(cause("css", "a { b: c }", "a { b: d }"), layout)

    def test_comments_of_a_style_sheet_are_read_outside_of_texts(self):
        text = 'a { b: "/* no */"; /* one */ c: url(//x) } // two\n'
        self.assertEqual(battle_judge.comments_of("css", text), ["/* one */"])
        self.assertEqual(
            battle_judge.comments_of("scss", text), ["/* one */", "// two"]
        )

    def test_only_words_that_are_gone_count_as_lost(self):
        self.assertEqual(battle_judge.lost("css", ["/* a b */"], ["/* a */"]), "b")
        self.assertEqual(
            battle_judge.lost("java", ["/** a<p>b */"], ["/** a b */"]), ""
        )
        self.assertEqual(battle_judge.lost("java", ["/** a b */"], ["/** a */"]), "b")

    def test_braces_around_one_statement_are_no_change_of_meaning(self):
        def is_single(parent, *inside):
            return battle_judge.is_single_block(
                SimpleNamespace(
                    type="compound_statement",
                    parent=SimpleNamespace(type=parent),
                    named_children=[SimpleNamespace(type=name) for name in inside],
                )
            )

        self.assertTrue(is_single("if_statement", "comment", "call"))
        self.assertFalse(is_single("if_statement", "call", "call"))
        self.assertFalse(is_single("function_definition", "call"))

    def test_a_comma_in_a_kotlin_text_counts_only_as_a_part_of_it(self):
        self.assertEqual(
            battle_judge.written("kotlin", '"${ms(a, 1,)}"'), '"${ms(a, 1)}"'
        )
        self.assertEqual(battle_judge.written("kotlin", '"a, b"'), '"a, b"')

    def test_an_extension_hands_its_access_level_to_members_without_one(self):
        def node(kind, *children, text=b"", id=None):
            return SimpleNamespace(type=kind, children=children, text=text, id=id)

        def access(word):
            return node("modifiers", node("visibility_modifier", text=word))

        members = (
            node("property_declaration", id=1),
            node("property_declaration", access(b"private"), id=2),
            node("property_declaration", access(b"internal(set)"), id=3),
        )
        for kind, expected in (
            ("extension", ("public", [1, 3])),
            ("class", (None, ())),
        ):
            declaration = node(
                "class_declaration",
                access(b"public"),
                node(kind),
                node("class_body", *members),
            )
            self.assertEqual(battle_judge.handed_down(declaration), expected)
        for word, expected in (
            ("public", "public"),
            ("fileprivate", "private"),
            ("internal", ""),
        ):
            self.assertEqual(battle_judge.written("swift", word), expected)

    def test_a_syntax_error_or_a_word_of_the_source_is_no_crash(self):
        rustfmt = battle_tools.Tool("rustfmt", [], "1")
        quote = "error[E0765]: unterminated double quote string"
        self.assertTrue(rustfmt.only_refused(101, quote))
        self.assertFalse(rustfmt.only_refused(101, "thread panicked at a.rs"))
        self.assertFalse(battle_tools.Tool("rasp", [], "1").only_refused(101, ""))
        rubocop = battle_tools.Tool("rubocop", [], "1")
        self.assertFalse(rubocop.crashed(1, 'it "raises internal errors" do'))
        ktlint = battle_tools.Tool("ktlint", [], "1")
        self.assertTrue(ktlint.crashed(1, "An internal error occurred in the Rule"))

    def test_a_program_that_no_release_holds_is_named_as_such(self):
        with tempfile.TemporaryDirectory() as root:
            for args in (
                ["init", "-q"],
                ["commit", "-q", "--allow-empty", "-m", "a"],
                ["tag", "v1.0.0"],
            ):
                subprocess.run(
                    ["git", "-c", "user.name=a", "-c", "user.email=a@b", *args],
                    cwd=root,
                    check=True,
                )
            self.assertEqual(battle_report.measured("1.0.0", root), "1.0.0")
            self.assertEqual(
                battle_report.measured("1.1.0", root),
                "1.1.0 with the changes since then",
            )

    def test_settings_of_biome_may_have_comments(self):
        text = '{"a": "// x", /* b */ "c": [1, 2,], // d\n}'
        self.assertEqual(battle.with_comments(text), {"a": "// x", "c": [1, 2]})

    def test_a_version_of_ruff_that_a_project_asks_for_is_dropped(self):
        with tempfile.TemporaryDirectory() as folder:
            source = Path(folder, "ruff.toml")
            source.write_text('required-version = "==0.1"\nline-length = 90\n')
            target = Path(folder, "out", "ruff.toml")
            battle.copy_config(source, target)
            self.assertEqual(target.read_text(), "line-length = 90\n")

    def test_the_newest_releases_replace_the_ones_of_the_other_tests(self):
        battle_tools.take_newest()
        for name, version in battle_tools.RELEASES.items():
            self.assertEqual(wide_tools.RELEASES[name][0], version)
        ruff = f"ruff=={battle_tools.PACKAGES['ruff']}"
        self.assertIn(ruff, wide_tools.PY_PACKAGES)


if __name__ == "__main__":
    unittest.main()
