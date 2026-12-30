import unittest

import battle_causes
import battle_change
import battle_report
import battle_select
import battle_tools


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


if __name__ == "__main__":
    unittest.main()
