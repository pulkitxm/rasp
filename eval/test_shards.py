import tomllib
import unittest

import shards

LIMIT_MINUTES = 90
ESTIMATE_FACTOR = 3
MIN_MEASURED = 400
MOST_JOBS_IN_A_MATRIX = 256


def repo(name, size=1000, language="Go", **more):
    return {"name": name, "size": size, "language": language, **more}


class PackTest(unittest.TestCase):
    def test_the_longest_repos_are_spread_over_the_shards(self):
        repos = [repo(f"a/{n}", seconds=n) for n in (900, 800, 100, 100, 100)]
        packed, loads = shards.pack(repos, 2)
        self.assertEqual(sorted(loads), [1000, 1000])
        self.assertEqual(
            {packed[0][0]["name"], packed[1][0]["name"]}, {"a/900", "a/800"}
        )

    def test_repos_without_a_size_are_dealt_out_evenly(self):
        packed, _ = shards.pack([{"name": f"a/{n}"} for n in range(10)], 4)
        self.assertEqual([len(shard) for shard in packed], [3, 3, 2, 2])


class CostTest(unittest.TestCase):
    def test_a_measured_time_wins(self):
        self.assertEqual(
            shards.cost(repo("a/a", seconds=7), [repo("b/b", seconds=9)]), 7
        )

    def test_an_unmeasured_repo_costs_the_mean_of_the_nearest_in_size(self):
        small = [repo(f"s/{n}", 1000, seconds=10) for n in range(shards.NEAREST)]
        large = [repo(f"l/{n}", 900_000, seconds=500) for n in range(shards.NEAREST)]
        self.assertEqual(shards.cost(repo("a/a", 1200, "Nix"), small + large), 10)
        self.assertEqual(shards.cost(repo("a/a", 800_000, "Nix"), small + large), 500)

    def test_a_slow_language_raises_the_cost(self):
        go = [repo(f"g/{n}", seconds=10) for n in range(shards.NEAREST)]
        java = [repo(f"j/{n}", 1100, "Java", seconds=90) for n in range(shards.NEAREST)]
        self.assertEqual(shards.cost(repo("a/a", 900, "Java"), go + java), 90)


class LogTest(unittest.TestCase):
    def test_seconds_come_from_the_time_between_two_repos(self):
        log = (
            "\ufeff2026-12-23T13:52:50.1399409Z Current runner version: '2.338.2'\n"
            "2026-12-23T13:53:00.0000000Z ##[group]Run python3 eval/gate.py --manifest m run\n"
            "2026-12-23T13:53:00.5000000Z python3 eval/gate.py --manifest m run\n"
            "2026-12-23T13:53:40.0000000Z a/one: 0 failures\n"
            "2026-12-23T13:53:40.1000000Z b/fast: 2 failures\n"
            "2026-12-23T14:03:40.1000000Z c/slow: 11 failures\n"
        )
        self.assertEqual(
            shards.read_seconds(log), {"a/one": 40, "b/fast": 1, "c/slow": 600}
        )

    def test_a_repo_that_could_not_be_checked_has_no_time(self):
        log = (
            "2026-12-23T13:53:00.0000000Z ##[group]Run python3 eval/gate.py run\n"
            "2026-12-23T13:53:09.0000000Z a/broken: gate error\n"
            "2026-12-23T13:53:40.0000000Z a/one: 0 failures\n"
        )
        self.assertEqual(shards.read_seconds(log), {"a/one": 31})

    def test_a_log_without_the_gate_has_no_times(self):
        self.assertEqual(shards.read_seconds("<Error>BlobNotFound</Error>"), {})
        self.assertEqual(
            shards.read_seconds("2026-12-23T13:53:40.0000000Z a/one: 0 failures\n"), {}
        )


class WideSweepTest(unittest.TestCase):
    def setUp(self):
        self.repos = tomllib.loads(shards.MANIFEST.read_text())["repo"]
        self.packed, _ = shards.pack(self.repos, shards.workflow_shards())

    def test_no_shard_passes_the_limit_even_when_every_estimate_triples(self):
        measured = [repo for repo in self.repos if "seconds" in repo]
        self.assertGreater(len(measured), MIN_MEASURED)
        for shard in self.packed:
            seconds = sum(
                repo["seconds"]
                if "seconds" in repo
                else ESTIMATE_FACTOR * shards.cost(repo, measured)
                for repo in shard
            )
            self.assertLess(seconds / 60, LIMIT_MINUTES)

    def test_one_matrix_holds_every_shard(self):
        self.assertLessEqual(shards.workflow_shards(), MOST_JOBS_IN_A_MATRIX)

    def test_every_repo_is_in_one_shard(self):
        names = [repo["name"] for shard in self.packed for repo in shard]
        self.assertEqual(sorted(names), sorted(repo["name"] for repo in self.repos))
        self.assertTrue(all(self.packed))


if __name__ == "__main__":
    unittest.main()
