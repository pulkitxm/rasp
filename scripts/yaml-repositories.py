import collections
import json
import subprocess
import sys
from pathlib import Path

RENAMED = {
    "duplicate-keys": "key-duplicates",
    "syntax": "anchors",
    "duplicate-anchors": "anchors",
    "unused-anchors": "anchors",
}


def official(program, folder):
    done = subprocess.run(
        [program, "-f", "parsable", "."], cwd=folder, capture_output=True, text=True, check=False
    )
    found = collections.defaultdict(set)
    for line in done.stdout.splitlines():
        path, row, column, rest = line.split(":", 3)
        rule = rest.rsplit("(", 1)[1].rstrip(")") if rest.endswith(")") else "syntax"
        found[path.removeprefix("./")].add((int(row), int(column), rule))
    return found


def ours(program, folder):
    done = subprocess.run(
        [program, "lint", "--format", "json"], cwd=folder, capture_output=True, text=True, check=False
    )
    report = json.loads(done.stdout)
    found = collections.defaultdict(set)
    for item in report["diagnostics"]:
        engine, _, rule = item["rule"].partition("/")
        if engine == "yaml":
            found[item["path"]].add((item["line"], item["column"], RENAMED.get(rule, rule)))
    return found, {item["path"] for item in report["skipped"]}


def main():
    yamllint, rasp, settings, *folders = sys.argv[1:]
    alone = {"yamllint": collections.Counter(), "rasp": collections.Counter()}
    examples = collections.defaultdict(list)
    both = files = left_out = 0
    for folder in folders:
        for name in (".yamllint", ".yamllint.yaml", ".yamllint.yml", "rasp.toml", ".rasp.toml"):
            Path(folder, name).unlink(missing_ok=True)
        Path(folder, ".yamllint").write_text(Path(settings).read_text())
        moved = subprocess.run([rasp, "config", "migrate"], cwd=folder, capture_output=True, text=True, check=False)
        if "[lint.yaml]" not in moved.stdout:
            raise SystemExit(f"{folder}: {moved.stdout}{moved.stderr}")
        theirs = official(yamllint, folder)
        found, skipped = ours(rasp, folder)
        for path in Path(folder).rglob("*.y*ml"):
            name = path.relative_to(folder).as_posix()
            if path.suffix not in (".yml", ".yaml") or not path.is_file() or ".git/" in name:
                continue
            if name in skipped or any(row[2] == "syntax" for row in theirs[name]):
                left_out += 1
                continue
            files += 1
            both += len(theirs[name] & found[name])
            for who, rows in (("yamllint", theirs[name] - found[name]), ("rasp", found[name] - theirs[name])):
                for line, column, rule in sorted(rows):
                    alone[who][rule] += 1
                    if len(examples[who, rule]) < 12:
                        text = path.read_text(encoding="utf-8", errors="replace").split("\n")
                        shown = "\n".join(f"      {row[:120]}" for row in text[max(0, line - 3) : line + 1])
                        examples[who, rule].append(f"{Path(folder).name}/{name}:{line}:{column}\n{shown}")
    print(f"{files} files compared, {left_out} left out, {both} findings of both programs")
    for who, rules in alone.items():
        print(f"{who} alone: {dict(rules.most_common())}")
    for (who, rule), places in sorted(examples.items()):
        print(f"\n== {who} alone, {rule}")
        print("\n".join(places))


if __name__ == "__main__":
    main()
