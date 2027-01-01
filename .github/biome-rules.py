import json
import os
import re
import shutil
import subprocess
import sys
from collections import Counter
from pathlib import Path

RASP, TOP, FIXTURES = sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3])
SCRIPTS = {".js", ".cjs", ".mjs", ".jsx", ".ts", ".cts", ".mts", ".tsx"}
ENV = {**os.environ, "NO_COLOR": "1", "RASP_NO_CACHE": "1"}
NAMES = [line.split("/")[1] for line in (FIXTURES / "rules.txt").read_text().split()]
PINNED = {"pulkit.page": "2.5.14", "slow.voyage": "2.6.4"}
RULES = {}


def groups_of(version):
    schema = json.loads((TOP / "tools" / version / "node_modules" / "@biomejs" / "biome" / "configuration_schema.json").read_text())
    parts = schema.get("$defs") or schema["definitions"]
    groups = ["a11y", "complexity", "correctness", "nursery", "performance", "security", "style", "suspicious"]
    return {name: group for group in groups for name in parts[group.capitalize()]["properties"] if name in NAMES}


def kebab(name):
    return re.sub(r"[A-Z]", lambda m: "-" + m[0].lower(), name)


def run(command, folder):
    return subprocess.run(command, cwd=folder, env=ENV, capture_output=True, text=True)


def copied(source, target):
    shutil.rmtree(target, ignore_errors=True)
    for path in sorted(source.rglob("*")):
        if path.is_file() and path.suffix in SCRIPTS and "node_modules" not in path.parts:
            place = target / path.relative_to(source)
            place.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, place)
    subprocess.run(["git", "init", "-q"], cwd=target, check=True)


def by_biome(biome, folder, rules):
    groups = {}
    for name in rules:
        groups.setdefault(RULES[name], {})[name] = "error"
    config = {"files": {"maxSize": 99999999}, "linter": {"rules": {"preset": "none", **groups}}, "formatter": {"enabled": False}, "assist": {"enabled": False}}
    (folder / "biome.json").write_text(json.dumps(config))
    done = run([biome, "lint", "--reporter=json", "--max-diagnostics=none"], folder)
    (folder / "biome.json").unlink()
    found, failed = Counter(), set()
    for item in json.loads(done.stdout)["diagnostics"]:
        place = item.get("location") or {}
        path, name = str(place.get("path") or "").removeprefix("./"), item["category"].split("/")[-1]
        if name in rules:
            start = place.get("start") or {}
            found[path, name, start.get("line"), start.get("column")] += 1
        else:
            failed.add(path)
            print("    other report", path, item["category"], str(item.get("message"))[:200])
    return found, failed


def table(folder, rules):
    names = "".join(f'"biome/{kebab(name)}" = "error"\n' for name in rules)
    (folder / "rasp.toml").write_text(f'[lint.javascript]\nplugins = []\n\n[lint.javascript.categories]\ncorrectness = "off"\n\n[lint.javascript.rules]\n{names}')


def by_rasp(folder, rules):
    table(folder, rules)
    done = run([RASP, "lint", "--format", "json"], folder)
    known = {kebab(name): name for name in rules}
    found = Counter()
    for item in json.loads(done.stdout)["diagnostics"]:
        name = known.get(item["rule"].split("/")[-1], item["rule"])
        found[item["path"], name, item.get("line"), item.get("column")] += 1
    return found


def told(label, theirs, ours, failed):
    theirs = Counter({k: v for k, v in theirs.items() if k[0] not in failed})
    ours = Counter({k: v for k, v in ours.items() if k[0] not in failed})
    print(f"{label}: Biome {theirs.total()}, rasp {ours.total()}, only Biome {(theirs - ours).total()}, only rasp {(ours - theirs).total()}, not read by Biome {len(failed)}")
    for side, rest in (("only Biome", theirs - ours), ("only rasp", ours - theirs)):
        for place in sorted(rest, key=str)[:40]:
            print("   ", side, *place)


def compared(version):
    biome = TOP / "tools" / version / "node_modules" / ".bin" / "biome"
    RULES.clear()
    RULES.update(groups_of(version))
    print(f"== Biome {version}: {len(RULES)} of {len(NAMES)} rules, not in this version: {', '.join(sorted(set(NAMES) - set(RULES))) or 'none'}")
    expected, work = {}, TOP / "rules-work"
    for name in sorted(RULES):
        if not (FIXTURES / name).is_dir():
            continue
        copied(FIXTURES / name, work)
        theirs, failed = by_biome(biome, work, [name])
        ours = by_rasp(work, [name])
        told(name, theirs, ours, failed)
        places = {}
        for (path, _, line, column), count in sorted(theirs.items(), key=str):
            if path not in failed:
                places.setdefault(path, []).extend([f"{line}:{column}"] * count)
        expected[name] = places
        for write, command in (("biome", [biome, "lint", "--write", "--unsafe", f"--only={RULES[name]}/{name}"]), ("rasp", [RASP, "lint", "--fix", "--fix-suggestions"])):
            copied(FIXTURES / name, work / write)
            if write == "rasp":
                table(work / write, [name])
            run(command, work / write)
        for path in sorted((work / "biome").rglob("*")):
            other = work / "rasp" / path.relative_to(work / "biome")
            if path.is_file() and path.suffix in SCRIPTS and path.read_bytes() != other.read_bytes():
                target = TOP / "report" / "rules" / version / name / path.relative_to(work / "biome").parent
                target.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(path, target / (path.name + ".biome"))
                shutil.copyfile(other, target / (path.name + ".rasp"))
                print("    other fix", name, path.relative_to(work / "biome"))
    (TOP / "report" / f"expected-{version}.json").write_text(json.dumps(expected, indent=2) + "\n")
    for project, pinned in PINNED.items():
        if pinned == version:
            copied(TOP / "projects" / project, work)
            theirs, failed = by_biome(biome, work, list(RULES))
            told(project, theirs, by_rasp(work, list(RULES)), failed)


for version in ("2.6.4", "2.5.14"):
    compared(version)
