import collections
import json
import sys
import xml.etree.ElementTree as ElementTree
from pathlib import Path


def all_tests(path):
    suites = json.loads(path.read_text(encoding="utf-8"))["rust-suites"]
    return {
        (suite, name)
        for suite, found in suites.items()
        for name, case in found["testcases"].items()
        if not case["ignored"]
    }


def passed_tests(path):
    return [
        (suite.get("name"), case.get("name"))
        for suite in ElementTree.parse(path).getroot().iter("testsuite")
        for case in suite.iter("testcase")
        if not any(
            case.find(kind) is not None for kind in ("failure", "error", "skipped")
        )
    ]


def problems(folder):
    parts = sorted(path for path in folder.iterdir() if path.is_dir())
    if not parts:
        return ["no part has reported"]
    lists = {part.name: all_tests(part / "tests.json") for part in parts}
    expected = set().union(*lists.values())
    ran = collections.Counter(
        test for part in parts for test in passed_tests(part / "junit.xml")
    )
    found = [
        f"{name} does not know {' '.join(test)}"
        for name, known in lists.items()
        for test in sorted(expected - known)
    ]
    found += [
        f"no part passed {' '.join(test)}" for test in sorted(expected - set(ran))
    ]
    found += [
        f"{count} parts ran {' '.join(test)}"
        for test, count in sorted(ran.items())
        if count > 1
    ]
    found += [f"nobody listed {' '.join(test)}" for test in sorted(set(ran) - expected)]
    once = [part.name for part in parts if (part / "once").exists()]
    if len(once) != 1:
        found.append(
            f"the steps that run once per system ran in {len(once)} parts, not in 1"
        )
    if not expected:
        found.append("no part has listed a test")
    if not found:
        print(f"{len(parts)} parts ran each of the {len(expected)} tests once")
    return found


def main():
    found = problems(Path(sys.argv[1]))
    for problem in found:
        print(problem, file=sys.stderr)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
