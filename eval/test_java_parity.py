import contextlib
import io
import itertools
import json
import tempfile
import unittest
from pathlib import Path

import java_parity as parity


def lint(found, failed=()):
    return {"found": found, "failed": {name: "cannot parse" for name in failed}}


def shard(part, index, counts, differences=()):
    return {
        "part": part,
        "shard": index,
        "shards": 2,
        "complete": True,
        "counts": counts,
        "sets": {"lint-pmd all rules": ["A", f"B{index}"]},
        "differences": list(differences),
        "notes": [],
    }


class Sampling(unittest.TestCase):
    def test_files_are_picked_evenly_over_the_whole_list(self):
        self.assertEqual(parity.evenly(list(range(10)), 4), [0, 2, 5, 7])
        self.assertEqual(parity.evenly([1, 2], 4), [1, 2])

    def test_the_shards_hold_every_file_once(self):
        items = list(range(11))
        parts = [parity.shard_of(items, (index, 3)) for index in range(3)]
        self.assertEqual(sorted(itertools.chain.from_iterable(parts)), items)

    def test_the_corpus_counts_a_file_once_for_each_place_and_content(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for jar, text in (
                ("a-1", "class A {}"),
                ("b-1", "class A {}"),
                ("c-1", "class A{}"),
            ):
                (root / jar / "p").mkdir(parents=True)
                (root / jar / "p/A.java").write_text(text)
                (root / f"{jar}.done").write_text("1")
            listing = root / "corpus.txt"
            listing.write_text("g:a:1 x\ng:b:1 x\ng:c:1 x\n")
            self.assertEqual(
                parity.corpus_entries(root, listing), ["a-1/p/A.java", "c-1/p/A.java"]
            )
            (root / "c-1.done").unlink()
            with self.assertRaises(SystemExit):
                parity.corpus_entries(root, listing)

    def test_the_project_list_of_the_crate_is_read(self):
        projects = parity.projects_list()
        self.assertTrue(all(len(digest) == 64 for _, _, digest, _ in projects))
        self.assertIn("flink", [name for name, *_ in projects])


class Output(unittest.TestCase):
    def test_checkstyle_lines_become_places_and_others_are_kept(self):
        with tempfile.TemporaryDirectory() as folder:
            stdout = (
                "Starting audit...\n"
                f"[WARN] {folder}/p/A.java:3:7: a: b [Indentation]\n"
                f"[ERROR] {folder}/p/A.java:4: long [LineLength]\n"
                "[WARN] something else\n"
                "Audit done.\n"
                "Checkstyle ends with 1 errors.\n"
            )
            found, unread = parity.checkstyle_places(Path(folder), stdout)
        self.assertEqual(
            dict(found["p/A.java"]),
            {
                (3, 7, "Indentation"): {("warn", "")},
                (4, 1, "LineLength"): {("error", "")},
            },
        )
        self.assertEqual(unread, ["[WARN] something else"])

    def test_a_formatter_trace_is_not_taken_for_a_refused_file(self):
        errors, unexplained = parity.gjf_errors(
            "p/A.java:1:15: error: illegal start\nclass A{int x=;}\n  ^\n"
        )
        self.assertEqual(
            (errors, unexplained), ({"p/A.java": "1:15: illegal start"}, False)
        )
        errors, unexplained = parity.gjf_errors(
            "p/B.java:error: Imports not contiguous\n"
        )
        self.assertEqual(
            (errors, unexplained), ({"p/B.java": "Imports not contiguous"}, False)
        )
        errors, unexplained = parity.gjf_errors(
            "error: null\njava.lang.StackOverflowError\n\tat x\n"
        )
        self.assertEqual((errors, unexplained), ({}, True))

    def test_the_files_rasp_names_are_found(self):
        output = "formatted B.java  +1 -1\nfailed p/A.java  /w/p/A.java:3:11: expected an expression\n"
        found = [match.group(1, 2) for match in parity.RASP_REFUSED.finditer(output)]
        self.assertEqual(
            found, [("p/A.java", "/w/p/A.java:3:11: expected an expression")]
        )
        message = "checkstyle could not lint p/A.java: /w/p/A.java:1:17: expected an expression"
        self.assertEqual(parity.RASP_UNLINTED.search(message).group(1), "p/A.java")


class Comparison(unittest.TestCase):
    def test_every_difference_and_every_uncompared_file_is_counted(self):
        results = parity.Results("lint-checkstyle", (0, 1))
        warn = {("warn", "")}
        official = {
            "A.java": {
                (1, 1, "X"): warn,
                (2, 1, "Y"): warn,
                (3, 1, "Z"): {("error", "")},
            },
            "B.java": {(1, 1, "X"): warn},
        }
        rasp = lint(
            {"A.java": {(1, 1, "X"): warn, (3, 1, "Z"): warn, (4, 1, "W"): warn}},
            failed=["C.java"],
        )
        same = parity.compare_lint(
            results,
            "t",
            "all",
            ["A.java", "B.java", "C.java"],
            official,
            {"B.java": "boom"},
            rasp,
        )
        self.assertFalse(same)
        counts = {column: n for (_, _, column), n in results.counts.items()}
        self.assertEqual(
            counts,
            {
                "files": 3,
                "same": 2,
                "missing": 1,
                "extra": 1,
                "differs": 1,
                "official_failed": 1,
                "rasp_failed": 1,
            },
        )
        self.assertEqual(len(results.differences), 4)
        self.assertEqual(results.notes, [["t", "B.java", "official tool fails: boom"]])

    def test_a_formatted_file_is_put_in_one_column(self):
        ok, rejected = ("ok", ""), ("rejected", "1:1: no")

        def outcome(status, state=None, got=b"once", refused=False, changed=False):
            return parity.classify(
                b"source", status, b"once", state, got, refused, changed
            )

        self.assertEqual(outcome(ok), "identical")
        self.assertEqual(outcome(ok, got=b"other"), "different")
        self.assertEqual(outcome(ok, changed=True), "different")
        self.assertEqual(
            outcome(ok, {"unstable": True, "settled": b"twice"}, b"twice"),
            "settled_identical",
        )
        self.assertEqual(
            outcome(ok, {"unstable": True, "settled": b"twice"}), "different"
        )
        self.assertEqual(outcome(ok, {"never": "x"}), "never_settles")
        self.assertEqual(outcome(ok, {"refuses_own": "x"}), "official_refuses_own")
        self.assertEqual(outcome(rejected, got=b"source", refused=True), "both_reject")
        self.assertEqual(outcome(rejected, got=b"source"), "different")
        self.assertEqual(outcome(("crashed", "")), "official_crashes")
        self.assertEqual(outcome(("timeout", "")), "not_compared")


class Adapting(unittest.TestCase):
    def test_only_what_checkstyle_names_is_left_out(self):
        rules = (
            '<module name="Checker"><module name="TreeWalker">'
            '<module name="LineLength"/><module name="NeedBraces"><property name="gone" value="1"/></module>'
            "</module></module>"
        )
        text, note = parity.repaired(
            rules, "TreeWalker is not allowed as a parent of LineLength Please review"
        )
        self.assertEqual(note, "moved LineLength")
        self.assertIn('</module><module name="LineLength"/></module>', text)
        error = "cannot initialize module NeedBraces - Property 'gone' does not exist"
        text, note = parity.repaired(rules, error)
        self.assertEqual(note, "property gone")
        self.assertIn('<module name="NeedBraces"/>', text)
        self.assertIsNone(parity.repaired(rules, "no idea"))


class Summary(unittest.TestCase):
    def test_the_shards_add_up_into_the_tables(self):
        reports = [
            shard(
                "lint-pmd",
                index,
                [["lint-pmd", "all", "files", 1000], ["lint-pmd", "all", "same", 5]],
            )
            for index in range(2)
        ]
        merged = parity.merge(reports)
        text = parity.markdown(merged, ["lint-pmd"])
        self.assertIn("## Lint: PMD quickstart", text)
        self.assertIn("| all | 2,000 | 3 | 10 | 0 | 0 |", text)
        self.assertNotIn("Incomplete", text)

    def test_a_missing_shard_or_part_is_said_and_fails_the_report(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "results").mkdir()
            data = shard(
                "lint-pmd",
                0,
                [["lint-pmd", "all", "files", 1]],
                [["lint-pmd", "A.java", "extra"]],
            )
            (root / "results/a.json").write_text(json.dumps(data))
            summary = root / "summary.md"
            with contextlib.redirect_stdout(io.StringIO()):
                code = parity.report(
                    root / "results", root / "out", summary, ["lint-pmd", "projects"]
                )
            text = summary.read_text()
            differences = (root / "out/differences.txt").read_text()
        self.assertEqual(code, 1)
        self.assertIn("No result from:** lint-pmd shard 1 of 2, projects", text)
        self.assertEqual(differences, "[lint-pmd] A.java: extra\n")

    def test_a_shard_that_stopped_early_counts_as_missing(self):
        stopped = shard("projects", 1, []) | {"complete": False}
        merged = parity.merge([shard("projects", 0, []), stopped])
        self.assertEqual(merged["missing"], ["projects shard 1 of 2"])

    def test_a_long_list_of_differences_says_how_many_are_elsewhere(self):
        entries = [["t", f"{n}.java", "x" * 100] for n in range(20)]
        text = parity.summary_section("Differences", entries, 500, "differences.txt")
        self.assertIn("## Differences: 20", text)
        self.assertIn("16 more are only in `differences.txt`", text)


if __name__ == "__main__":
    unittest.main()
