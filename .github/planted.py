import json
import os
import re
import shutil
import subprocess
import sys
from collections import Counter, defaultdict
from pathlib import Path

RASP, FOLDER, BIOME, CONFIG, TABLE, SPECS = sys.argv[1], Path(sys.argv[2]), sys.argv[3], Path(sys.argv[4]), Path(sys.argv[5]), Path(sys.argv[6])
SCRIPTS = {".js", ".cjs", ".mjs", ".jsx", ".ts", ".cts", ".mts", ".tsx"}
GROUPS = {"a11y", "complexity", "correctness", "performance", "security", "style", "suspicious", "nursery"}
ENV = {**os.environ, "NO_COLOR": "1", "RASP_NO_CACHE": "1"}


def run(command):
    return subprocess.run(command, cwd=FOLDER, env=ENV, capture_output=True, text=True)


def equals():
    known = {}
    for line in TABLE.read_text().splitlines():
        name, *words = line.split()
        known[name.split("/")[1]] = [word.lstrip("=~<") for word in words if word[0] in "=~<"]
    return known


def snippets(path):
    text = re.sub(r"^\s*//[^\n]*$", "", path.read_text(), flags=re.M)
    try:
        return [item for item in json.loads(re.sub(r",(\s*[\]}])", r"\1", text)) if isinstance(item, str)]
    except (json.JSONDecodeError, TypeError):
        return []


def plant():
    planted = set()
    shutil.rmtree(FOLDER / "planted", ignore_errors=True)
    for folder in sorted(SPECS.glob("*/*")):
        if folder.parent.name not in GROUPS or not folder.is_dir():
            continue
        target = FOLDER / "planted" / folder.name
        for path in sorted(folder.rglob("*")):
            if not path.is_file() or "invalid" not in path.name.lower():
                continue
            if path.with_suffix(".options.json").exists():
                continue
            name = "-".join(path.relative_to(folder).parts)
            if path.suffix in SCRIPTS:
                target.mkdir(parents=True, exist_ok=True)
                target.joinpath(name).write_bytes(path.read_bytes().replace(b"biome-ignore", b"biome-was-on"))
                planted.add(folder.name)
            elif path.suffix == ".jsonc":
                for at, text in enumerate(snippets(path)):
                    target.mkdir(parents=True, exist_ok=True)
                    target.joinpath(f"{path.stem}-{at}.js").write_text(text)
                    planted.add(folder.name)
    return planted


def main():
    table, planted = equals(), plant()
    config = FOLDER / "biome.json"
    config.write_text(CONFIG.read_text())
    done = run([BIOME, "check", "--formatter-enabled=false", "--reporter=json", "--max-diagnostics=none", "planted"])
    config.unlink()
    Path(f"{FOLDER}.biome-planted.json").write_text(done.stdout)
    theirs, unread = defaultdict(Counter), set()
    for item in json.loads(done.stdout)["diagnostics"]:
        place = item.get("location") or {}
        path = str(place.get("path") or "").removeprefix("./")
        parts, rule = path.split("/"), item["category"].split("/")[-1]
        if item["category"] == "parse":
            unread.add(path)
        elif len(parts) == 3 and parts[1] == rule:
            theirs[rule][path, (place.get("start") or {}).get("line")] += 1
    ours = defaultdict(Counter)
    failed = set()
    text = run([RASP, "lint", "--format", "json", "planted"]).stdout
    Path(f"{FOLDER}.rasp-planted.json").write_text(text)
    report = json.loads(text)
    for item in report["diagnostics"]:
        parts = item["path"].split("/")
        if len(parts) != 3 or parts[1] not in planted:
            continue
        short = re.sub("^(oxlint/)?(eslint/|react-hooks/)?", "", item["rule"])
        wanted = [re.sub("^react/", "", name) if "hooks" in item["rule"] else name for name in table.get(parts[1], [])]
        if short in wanted:
            ours[parts[1]][item["path"], item.get("line")] += 1
        if "parse" in item["rule"] or "syntax" in item["rule"]:
            failed.add(item["path"])
    same, other, lost, without = [], [], [], []
    for rule in sorted(theirs):
        if not table.get(rule):
            without.append(rule)
            continue
        files = {path for path, _ in theirs[rule]} - unread - failed
        found = {path for path, _ in ours[rule]}
        if not files:
            without.append(rule + " (example not read by both)")
        elif not files & found:
            lost.append(rule)
        elif Counter({k: 1 for k in theirs[rule] if k[0] in files}) - Counter({k: 1 for k in ours[rule]}):
            other.append(rule)
        else:
            same.append(rule)
    print("rules with an example:", len(planted), "; on in this project, found by Biome in its example:", len(theirs))
    print("rasp finds every line that Biome finds:", len(same), ", ".join(same))
    print("rasp finds the rule, but not on every line:", len(other))
    for rule in other:
        files = {path for path, _ in theirs[rule]} - unread - failed
        left = sorted((k for k in theirs[rule] if k[0] in files and k not in ours[rule]), key=str)
        print("  ", rule, "=", ", ".join(table[rule]), ": Biome", sum(k[0] in files for k in theirs[rule]), "lines, without rasp", len(left), left[:8])
    print("rasp finds nothing where Biome does:", len(lost))
    for rule in lost:
        print("  ", rule, "=", ", ".join(table[rule]), sorted(theirs[rule], key=str)[:5])
    print("no equal or not readable:", len(without), ", ".join(without))
    off = sorted(planted - set(theirs))
    print("Biome finds nothing in the example with this config (off here, or needs another setting):", len(off), ", ".join(off))


main()
