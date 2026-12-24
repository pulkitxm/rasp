import tempfile
import tomllib
import unittest
import urllib.error
from pathlib import Path
from unittest import mock

import select_repos


def found(name, stars=1000, **more):
    return {
        "full_name": name,
        "name": name.split("/")[1],
        "html_url": f"https://github.com/{name}",
        "language": "Go",
        "stargazers_count": stars,
        "size": 5000,
        "created_at": "2015-01-01T00:00:00Z",
        **more,
    }


def commit(name, sha, fork=False):
    return {"sha": sha, "repository": {"full_name": name, "fork": fork}}


class ExcludedTest(unittest.TestCase):
    def test_a_plain_public_repo_is_taken(self):
        self.assertIsNone(select_repos.excluded(found("a/a")))

    def test_what_is_left_out(self):
        for more, reason in (
            ({"archived": True}, "archived"),
            ({"fork": True}, "fork"),
            ({"mirror_url": "https://example.com"}, "mirror"),
            ({"size": select_repos.MAX_SIZE_KB + 1}, "1.5 GB"),
            ({"size": 3}, "3 KB"),
            ({"topics": ["phishing"]}, "holds malware or phishing pages"),
            ({"topics": ["awesome-list"]}, "prose: topic awesome-list"),
        ):
            self.assertEqual(select_repos.excluded(found("a/a", **more)), reason)
        self.assertEqual(select_repos.excluded(found("a/awesome-go")), "prose: awesome")
        self.assertIn(
            "under 365 days old",
            select_repos.excluded(found("a/a", created_at="2999-01-01T00:00:00Z")),
        )


class PickTest(unittest.TestCase):
    def test_known_and_excluded_repos_do_not_count(self):
        known = {"a/known"}
        log = []
        picked = select_repos.pick(
            [
                found("A/Known"),
                found("a/old", archived=True),
                found("a/b"),
                found("a/c"),
            ],
            1,
            known,
            log,
            "Go",
        )
        self.assertEqual([repo["name"] for repo in picked], ["a/b"])
        self.assertEqual(picked[0]["category"], "go")
        self.assertIn("a/b", known)
        self.assertEqual(log, ["skip a/old (Go, 1,000 stars): archived"])

    def test_a_stress_repo_needs_the_proof_in_its_files(self):
        stress = {"wanted": 5, "pool": ["topic:x"], "proof": "filename:X"}
        candidates = [found("a/with", 5), found("a/without", 9)]
        hits = {"items": [{"repository": {"full_name": "a/with"}}]}
        with (
            mock.patch.object(select_repos, "search", return_value=candidates),
            mock.patch.object(select_repos, "get", return_value=hits),
        ):
            picked = select_repos.pick_stress("bazel", stress, 1, set(), [])
        self.assertEqual(
            [(repo["name"], repo["category"]) for repo in picked], [("a/with", "bazel")]
        )

    def test_a_proof_can_ask_for_many_files(self):
        counts = {"a/big": 300, "a/small": 299}

        def get(path, params, partial=False):
            return {"total_count": counts[params["q"].split("repo:")[1]]}

        with mock.patch.object(select_repos, "get", side_effect=get):
            self.assertEqual(
                select_repos.proven(
                    list(counts), {"proof": "extension:md", "files": 300}
                ),
                {"a/big"},
            )


def code_search(files):
    def get(path, params, partial=False):
        names = [word[5:] for word in params["q"].split() if word.startswith("repo:")]
        items = [
            {"repository": {"full_name": name}}
            for name in names
            for _ in range(files[name])
        ]
        return {"total_count": len(items), "items": items[: params["per_page"]]}

    return get


class FilledTest(unittest.TestCase):
    def test_a_repo_with_one_file_of_its_language_is_left_out(self):
        candidates = [found("a/Prose", 9), found("a/Code", 5), found("a/more", 3)]
        log = []
        known = set()
        files = {"a/Prose": 1, "a/Code": select_repos.MIN_FILES, "a/more": 50}
        with (
            mock.patch.object(select_repos, "search", return_value=candidates),
            mock.patch.object(select_repos, "get", side_effect=code_search(files)),
        ):
            picked = select_repos.pick_language("Go", 1, 1, known, log)
        self.assertEqual([repo["name"] for repo in picked], ["a/Code"])
        self.assertEqual(known, {"a/code"})
        self.assertEqual(log, ["skip a/Prose (Go, 9 stars): under 5 Go files"])

    def test_large_repos_do_not_hide_the_small_ones(self):
        files = {f"a/{n}": 4 for n in range(8)} | {"a/huge": 900, "a/last": 6}
        for names in (list(files), list(reversed(files))):
            with mock.patch.object(select_repos, "get", side_effect=code_search(files)):
                self.assertEqual(select_repos.filled(names, "Go"), {"a/huge", "a/last"})

    def test_a_page_of_repos_with_few_files_is_split(self):
        files = {f"a/{n}": 4 for n in range(30)} | {"a/last": 6}
        with mock.patch.object(select_repos, "get", side_effect=code_search(files)):
            self.assertEqual(select_repos.filled(list(files), "Go"), {"a/last"})


class LookupTest(unittest.TestCase):
    def failing(self, code):
        error = urllib.error.HTTPError("https://example.com", code, "", {}, None)
        self.addCleanup(error.close)
        return mock.patch.object(select_repos, "get", side_effect=error)

    def test_a_batch_in_which_every_repo_is_gone_is_empty(self):
        with self.failing(422):
            self.assertEqual(select_repos.lookup(["a/gone"]), {})

    def test_any_other_error_stops_the_selection(self):
        with self.failing(401), self.assertRaises(urllib.error.HTTPError):
            select_repos.lookup(["a/a"])


class GetTest(unittest.TestCase):
    def test_an_incomplete_answer_is_asked_again_and_never_cached(self):
        cut = {"incomplete_results": True, "items": []}
        full = {"incomplete_results": False, "items": [1]}
        with tempfile.TemporaryDirectory() as cache:
            with (
                mock.patch.object(select_repos, "CACHE", Path(cache)),
                mock.patch.object(
                    select_repos, "fetch", side_effect=[cut, full, *[cut] * 6]
                ) as fetch,
            ):
                self.assertEqual(select_repos.get("/a", {}), full)
                self.assertEqual(select_repos.get("/a", {}), full)
                self.assertEqual(fetch.call_count, 2)
                self.assertEqual(select_repos.get("/b", {}, partial=True), cut)
                with self.assertRaises(RuntimeError):
                    select_repos.get("/b", {})
            self.assertEqual(len(list(Path(cache).iterdir())), 1)


class PinTest(unittest.TestCase):
    def test_a_quiet_repo_is_pinned_after_the_busy_ones(self):
        def commits(query):
            if "repo:a/busy" in query:
                return [commit("a/busy", "1" * 40), commit("a/busy", "2" * 40)]
            return [commit("a/quiet", "3" * 40)] if "repo:a/quiet" in query else []

        log = []
        with mock.patch.object(select_repos, "commits", side_effect=commits):
            pinned = select_repos.pin(
                [{"name": "a/busy"}, {"name": "a/quiet"}, {"name": "a/empty"}], log
            )
        self.assertEqual(
            pinned,
            [
                {"name": "a/busy", "commit": "1" * 40},
                {"name": "a/quiet", "commit": "3" * 40},
            ],
        )
        self.assertEqual(log, ["skip a/empty: no commit found"])


class RefreshTest(unittest.TestCase):
    def test_a_moved_repo_keeps_its_name_and_blocks_its_new_one(self):
        sha = "a" * 40
        current = [
            {
                "name": "old/name",
                "stars": 1,
                "commit": sha,
                "category": "js",
                "seconds": 9,
            }
        ]

        def lookup(names):
            stars = {"New/Name": 77, "x/copy": 3}
            return {
                name.lower(): found(name, stars[name])
                for name in names
                if name in stars
            }

        with (
            mock.patch.object(select_repos, "lookup", side_effect=lookup),
            mock.patch.object(
                select_repos,
                "commits",
                return_value=[
                    commit("x/copy", sha),
                    commit("New/Name", sha),
                    commit("x/fork", sha, True),
                ],
            ),
        ):
            kept, known = select_repos.refresh(current, [])
        self.assertEqual(kept[0]["name"], "old/name")
        self.assertEqual((kept[0]["stars"], kept[0]["size"]), (77, 5000))
        self.assertEqual((kept[0]["commit"], kept[0]["seconds"]), (sha, 9))
        self.assertEqual(known, {"old/name", "new/name"})

    def test_a_repo_that_is_gone_stops_the_selection(self):
        current = [{"name": "a/gone", "stars": 5, "commit": "b" * 40, "category": "go"}]
        with (
            mock.patch.object(select_repos, "lookup", return_value={}),
            mock.patch.object(select_repos, "commits", return_value=[]),
            self.assertRaisesRegex(SystemExit, "a/gone is not a public repo"),
        ):
            select_repos.refresh(current, [])


class GroupTest(unittest.TestCase):
    def test_kept_repos_stay_in_their_group_and_new_ones_fill_the_smallest(self):
        size = select_repos.GROUP_SIZE
        kept = [{"name": f"k/{n}", "group": n % 2 + 1} for n in range(size)]
        added = [{"name": f"c/{n}"} for n in range(size + 1)]
        repos = select_repos.assign_groups([dict(repo) for repo in kept], added)
        self.assertEqual(repos[:size], kept)
        sizes = [sum(repo["group"] == n for repo in repos) for n in (1, 2, 3)]
        self.assertEqual(sum(sizes), 2 * size + 1)
        self.assertLessEqual(max(sizes) - min(sizes), 1)

    def test_a_repo_without_a_commit_is_not_written(self):
        with self.assertRaises(KeyError):
            select_repos.render([{**select_repos.entry(found("a/a")), "group": 1}])


class ManifestTest(unittest.TestCase):
    def setUp(self):
        self.text = select_repos.MANIFEST.read_text()
        self.repos = tomllib.loads(self.text)["repo"]

    def test_the_manifest_is_written_as_the_script_writes_it(self):
        self.assertEqual(select_repos.render(self.repos), self.text)

    def test_more_than_a_thousand_repos_are_pinned_once(self):
        self.assertGreater(len(self.repos), 1000)
        for repo in self.repos:
            self.assertRegex(repo["commit"], r"^[0-9a-f]{40}$")
            self.assertEqual(repo["url"], f"https://github.com/{repo['name']}")
            self.assertGreater(repo["stars"], 0)
        names = {repo["name"].lower() for repo in self.repos}
        self.assertEqual(len(names), len(self.repos))
        self.assertEqual(names & select_repos.UNSAFE, set())

    def test_every_language_and_stress_has_repos(self):
        languages = {repo["language"] for repo in self.repos}
        self.assertEqual(set(select_repos.LANGUAGES) - languages, set())
        categories = {repo["category"] for repo in self.repos}
        self.assertEqual(set(select_repos.STRESS) - categories, set())

    def test_no_stress_shares_its_category_with_a_language(self):
        self.assertEqual(
            set(select_repos.STRESS) & set(select_repos.LANGUAGES.values()), set()
        )

    def test_groups_fit_one_benchmark_run(self):
        sizes = {}
        for repo in self.repos:
            sizes[repo["group"]] = sizes.get(repo["group"], 0) + 1
        self.assertLessEqual(max(sizes.values()), select_repos.GROUP_SIZE)
        self.assertEqual(sorted(sizes), list(range(1, len(sizes) + 1)))


if __name__ == "__main__":
    unittest.main()
