import json
import os
import re
import shutil
import subprocess
import sys
from collections import Counter, defaultdict
from pathlib import Path

RASP, FOLDER, BIOME, TABLE, SPECS, REPORT = sys.argv[1], Path(sys.argv[2]), sys.argv[3], Path(sys.argv[4]), Path(sys.argv[5]), Path(sys.argv[6])
SCRIPTS = {".js", ".cjs", ".mjs", ".jsx", ".ts", ".cts", ".mts", ".tsx"}
GROUPS = ["a11y", "complexity", "correctness", "performance", "security", "style", "suspicious", "nursery"]
DOMAINS = ["drizzle", "next", "playwright", "project", "qwik", "react", "reactNative", "solid", "test", "turborepo", "types", "vue"]
TESTS = {line.split()[0].split("/")[1] for line in TABLE.read_text().splitlines() if "@test" in line.split() or "=jest/" in line}
ENV = {**os.environ, "NO_COLOR": "1", "RASP_NO_CACHE": "1"}


def run(command):
    return subprocess.run(command, cwd=FOLDER, env=ENV, capture_output=True, text=True)


def equals():
    known, typed = {}, set()
    for line in TABLE.read_text().splitlines():
        name, *words = line.split()
        rule = name.split("/")[1]
        known[rule] = [word[1:] for word in words if word[0] == "="]
        if any(word[0] == "~" for word in words):
            typed.add(rule)
    return known, typed


def snippets(path):
    text = re.sub(r"^\s*//[^\n]*$", "", path.read_text(), flags=re.M)
    try:
        return [item for item in json.loads(re.sub(r",(\s*[\]}])", r"\1", text)) if isinstance(item, str)]
    except (json.JSONDecodeError, TypeError):
        return []


def chunks(text):
    text = text.replace("biome-ignore", "biome-was-on")
    lines, found, open_lines, depth = text.splitlines(), [], [], 0
    for line in lines:
        bare = re.sub(r"//.*$|'[^']*'|\"[^\"]*\"|`[^`]*`", "", line)
        depth += sum(bare.count(c) for c in "([{") - sum(bare.count(c) for c in ")]}")
        open_lines.append(line)
        if depth <= 0 and re.search(r"[;})\]>`'\"]\s*(/[/*].*)?$", line):
            found.append("\n".join(open_lines))
            open_lines, depth = [], 0
    if open_lines:
        found.append("\n".join(open_lines))
    found = [item.strip("\n") for item in found if item.strip()]
    shared = [item for item in found if re.match(r"\s*(import\b|['\"]use )", item)]
    alone = [item for item in found if item not in shared]
    return ["\n".join([*shared, item]) + "\n" for item in alone] + [item + "\n" for item in shared]


def ending_of(ending, text, rule):
    if ending in {".js", ".jsx", ".mjs", ".ts", ".tsx", ".mts"}:
        ending = ".tsx" if re.search(r"</|/>|<>", text) else ".ts"
    return (".test" if rule in TESTS else "") + ending


def plant():
    planted = set()
    for folder in sorted(SPECS.glob("*/*")):
        if folder.parent.name not in GROUPS or not folder.is_dir():
            continue
        target = FOLDER / "planted" / folder.name
        for path in sorted(folder.rglob("*")):
            if not path.is_file() or "invalid" not in path.name.lower() or path.with_suffix(".options.json").exists():
                continue
            if path.suffix in SCRIPTS:
                ending, parts = path.suffix, chunks(path.read_text())
            elif path.suffix == ".jsonc":
                ending, parts = ".js", snippets(path)
            else:
                continue
            for at, text in enumerate(parts):
                target.mkdir(parents=True, exist_ok=True)
                target.joinpath(f"{path.stem}-{at}{ending_of(ending, text, folder.name)}").write_text(text)
                planted.add(folder.name)
    return planted


def main():
    shutil.rmtree(FOLDER, ignore_errors=True)
    FOLDER.mkdir(parents=True)
    run(["git", "init", "-q"])
    table, typed = equals()
    planted = plant()
    rules = {group: {"preset": "all"} for group in GROUPS if group != "nursery"}
    nursery = {folder.name: "warn" for folder in SPECS.joinpath("nursery").iterdir() if folder.is_dir() and folder.name in table}
    config = json.dumps({"linter": {"domains": dict.fromkeys(DOMAINS, "all"), "rules": {"preset": "all", **rules, "nursery": nursery}}}, indent=2)
    FOLDER.joinpath("biome.json").write_text(config)
    moved = run([RASP, "config", "migrate", "--remove-sources"])
    REPORT.joinpath("everything.migrate.txt").write_text(moved.stdout + moved.stderr)
    shutil.copy(FOLDER / "rasp.toml", REPORT / "everything.rasp.toml")
    FOLDER.joinpath("biome.json").write_text(config)
    done = run([BIOME, "lint", "--reporter=json", "--max-diagnostics=none", "planted"])
    REPORT.joinpath("everything.biome.err").write_text(done.stderr[:20000])
    FOLDER.joinpath("biome.json").unlink()
    theirs, unread = defaultdict(set), set()
    for item in json.loads(done.stdout)["diagnostics"]:
        place = item.get("location") or {}
        path = str(place.get("path") or "").removeprefix("./")
        parts, rule = path.split("/"), item["category"].split("/")[-1]
        if item["category"] == "parse":
            unread.add(path)
        elif len(parts) == 3 and parts[1] == rule:
            theirs[rule].add(path)
    found = run([RASP, "lint", "--format", "json", "planted"])
    REPORT.joinpath("everything.rasp.err").write_text(found.stderr[:20000])
    ours, others = defaultdict(set), defaultdict(Counter)
    for item in json.loads(found.stdout)["diagnostics"]:
        if item["rule"] in {"oxlint/oxlint", "oxlint"} or re.search(r"/TS/\d", item["rule"]):
            unread.add(item["path"])
        short = re.sub("^(oxlint/)?(eslint/)?", "", item["rule"]).replace("next/", "nextjs/").replace("react-hooks/", "react/")
        ours[item["path"]].add(short)
    rows = []
    for rule in sorted(theirs):
        read = sorted(theirs[rule] - unread)
        missed = [path for path in read if not ours[path] & set(table.get(rule, []))]
        rows.append({"rule": rule, "equal": table.get(rule, []), "typed": rule in typed, "biome": len(theirs[rule]), "read": len(read), "missed": [
            {"path": path, "text": FOLDER.joinpath(path).read_text()[:600], "others": sorted(ours[path])} for path in missed]})
    silent = sorted(planted - set(theirs))
    REPORT.joinpath("everything.json").write_text(json.dumps({"rows": rows, "silent": silent}, indent=1))
    print("rules:", len(rows), "; every example found:", sum(bool(r["equal"]) and r["read"] > 0 and not r["missed"] for r in rows))
    for row in rows:
        if row["missed"] or not row["read"]:
            print(row["rule"], "=", ", ".join(row["equal"]) or "nothing", ":", len(row["missed"]), "of", row["read"], "missed")
    print("Biome finds nothing in the examples of:", ", ".join(silent))


main()
