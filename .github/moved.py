import json
import os
import re
import subprocess
import sys
from collections import Counter, defaultdict
from pathlib import Path

RASP, FOLDER, BIOME, CONFIG, TABLE = sys.argv[1], Path(sys.argv[2]), sys.argv[3], Path(sys.argv[4]), Path(sys.argv[5])
SCRIPTS = {".js", ".cjs", ".mjs", ".jsx", ".ts", ".cts", ".mts", ".tsx"}
ENV = {**os.environ, "NO_COLOR": "1", "RASP_NO_CACHE": "1"}


def run(command):
    return subprocess.run(command, cwd=FOLDER, env=ENV, capture_output=True, text=True)


def equals():
    known = {"source/organizeImports": ["biome/organize-imports"]}
    for line in TABLE.read_text().splitlines():
        name, *words = line.split()
        known[name] = [word.lstrip("=~<") for word in words if word[0] in "=~<"]
    return known


def reveal():
    count = 0
    names = run(["git", "ls-files"]).stdout.splitlines()
    for path in (FOLDER / name for name in names):
        if path.suffix in SCRIPTS and path.is_file():
            text = path.read_bytes()
            count += text.count(b"biome-ignore")
            path.write_bytes(text.replace(b"biome-ignore", b"biome-was-on"))
    return count


def places(items, name):
    found = defaultdict(Counter)
    for item in items:
        path, line, rule = name(item)
        if Path(path).suffix in SCRIPTS:
            found[rule][path, line] += 1
    return found


def of_biome(item):
    place = item.get("location") or {}
    return str(place.get("path") or "").removeprefix("./"), (place.get("start") or {}).get("line"), item["category"]


def of_rasp(item):
    return item["path"], item.get("line"), item["rule"]


def main():
    print("comments that silence Biome, taken away in this copy:", reveal())
    config = FOLDER / "biome.json"
    kept = config.read_text() if config.exists() else None
    config.write_text(CONFIG.read_text())
    done = run([BIOME, "check", "--formatter-enabled=false", "--reporter=json", "--max-diagnostics=none"])
    config.unlink()
    report = json.loads(done.stdout)
    print("Biome read", report["summary"])
    theirs = places(report["diagnostics"], of_biome)
    done = run([RASP, "lint", "--format", "json"])
    ours = places(json.loads(done.stdout)["diagnostics"], of_rasp)
    print("rasp exit", done.returncode, done.stderr[:600])
    table, used = equals(), set()
    print(f"biome.json was there after the move: {kept is not None}; it is gone for this comparison")
    print("rule of Biome | rule of rasp | both | only Biome | only rasp")
    for rule in sorted(theirs):
        names = table.get(re.sub("^(lint|assist)/", "", rule))
        found = Counter()
        for name in names or []:
            short = re.sub("^(eslint|oxlint|oxc)/", "", name)
            for own in ours:
                if own == name or own.endswith("/" + short) or own == short:
                    found += ours[own]
                    used.add(own)
        both = (theirs[rule] & found).total()
        print(rule, "|", ", ".join(names) if names else "no equal", "|", both, "|", (theirs[rule] - found).total(), "|", (found - theirs[rule]).total())
        for side, rest in (("only Biome", theirs[rule] - found), ("only rasp", found - theirs[rule])):
            for place in sorted(rest, key=str)[:25]:
                print("   ", side, *place)
    print("rules of rasp without a finding of Biome:")
    for own in sorted(set(ours) - used):
        print(own, ours[own].total())
        for place in sorted(ours[own], key=str)[:25]:
            print("   ", *place)
    done = run([RASP, "fmt", "--check"])
    kinds = Counter(Path(line.split()[2]).suffix for line in done.stdout.splitlines() if line.startswith("would reformat"))
    print("files that rasp fmt would change, by kind:", dict(kinds))
    config.write_text(CONFIG.read_text())
    done_by_biome = run([BIOME, "format", "--reporter=json", "--max-diagnostics=none"])
    config.unlink()
    print("Biome format:", json.loads(done_by_biome.stdout)["summary"])
    print("rasp fmt --check without biome.json: exit", done.returncode, done.stdout[-400:], done.stderr[-400:])


main()
