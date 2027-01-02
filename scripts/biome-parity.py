import json
import os
import re
import shutil
import subprocess
import sys
from collections import Counter
from pathlib import Path

RASP, BIOME, SPECS, TABLE, TOP = (Path(name).resolve() for name in sys.argv[1:6])
ENV = {**os.environ, "NO_COLOR": "1", "RASP_NO_CACHE": "1"}
KINDS = {"css": (".css",), "html": (".html",), "json": (".json", ".jsonc")}
IDS = dict(
    re.findall(
        r'\(\s*"((?:css|html|json)-[a-z-]+)",\s*"([A-Za-z]+)",?\s*\)', TABLE.read_text()
    )
)
SCHEMA = json.loads((BIOME.parent.parent / "configuration_schema.json").read_text())
PARTS = SCHEMA.get("$defs") or SCHEMA["definitions"]
GROUPS = [
    "a11y",
    "complexity",
    "correctness",
    "nursery",
    "performance",
    "security",
    "style",
    "suspicious",
]
GROUP = {
    name: group for group in GROUPS for name in PARTS[group.capitalize()]["properties"]
}
WORK = TOP / "work"
REFUSED = Path(__file__).resolve().with_name("biome-refused.json")


def run(command, folder):
    return subprocess.run(
        command, cwd=folder, env=ENV, capture_output=True, text=True, check=False
    )


def snake(key):
    return re.sub(r"[A-Z]", lambda m: "_" + m[0].lower(), key)


def as_toml(value):
    if isinstance(value, dict):
        return (
            "{ "
            + ", ".join(
                f"{json.dumps(key)} = {as_toml(item)}" for key, item in value.items()
            )
            + " }"
        )
    if isinstance(value, list):
        return "[" + ", ".join(as_toml(item) for item in value) + "]"
    return json.dumps(value)


def by_biome(rules, options):
    groups = {}
    for name in rules:
        groups.setdefault(GROUP[name], {})[name] = (
            {"level": "error", "options": options} if options else "error"
        )
    config = {
        "files": {"maxSize": 99999999},
        "formatter": {"enabled": False},
        "assist": {"enabled": False},
        "css": {"parser": {"tailwindDirectives": True, "cssModules": True}},
        "html": {"linter": {"enabled": True}},
        "linter": {"rules": {"preset": "none", **groups}},
    }
    (WORK / "biome.json").write_text(json.dumps(config))
    done = run([BIOME, "lint", "--reporter=json", "--max-diagnostics=none"], WORK)
    (WORK / "biome.json").unlink()
    found, unread = Counter(), set()
    try:
        items = json.loads(done.stdout)["diagnostics"]
    except ValueError:
        print("    no report of Biome:", done.stderr[:300])
        return found, unread
    for item in items:
        place = item.get("location") or {}
        path, name = (
            str(place.get("path") or "").removeprefix("./"),
            item["category"].split("/")[-1],
        )
        if name in rules:
            start = place.get("start") or {}
            found[path, name, start.get("line") or 1, start.get("column") or 1] += 1
        elif item["category"] == "parse":
            unread.add(path)
        else:
            print(
                "    other report",
                path,
                item["category"],
                str(item.get("message"))[:160],
            )
    return found, unread


def by_rasp(ids, options):
    text = 'preset = "none"\n'
    for rule in ids:
        text += f'\n[rules.{rule}]\nlevel = "error"\n'
        text += "".join(
            f"{snake(key)} = {as_toml(value)}\n" for key, value in options.items()
        )
    (WORK / "rasp.toml").write_text(text)
    done = run([RASP, "check", "--format", "json"], WORK)
    (WORK / "rasp.toml").unlink()
    found, unread = Counter(), set()
    try:
        items = json.loads(done.stdout)["diagnostics"]
    except ValueError:
        print("    no report of rasp:", done.stderr[:300])
        return found, unread
    for item in items:
        if item["message"].startswith("invalid "):
            unread.add(item["path"])
        found[item["path"], IDS[item["rule"]], item["line"], item["column"]] += 1
    return found, unread


def statements(text):
    parts, start, depth, place = [], 0, 0, 0
    for token in re.finditer(
        r"/\*.*?\*/|\"(?:\\\\.|[^\"\n])*\"|'(?:\\\\.|[^'\n])*'|[{};]", text, re.DOTALL
    ):
        mark, place = token[0], token.end()
        depth += {"{": 1, "}": -1}.get(mark, 0)
        if depth <= 0 and mark in "};":
            parts.append(text[start:place])
            start, depth = place, 0
    return [part for part in [*parts, text[start:]] if part.strip()]


def in_pieces(rule, path, options):
    pieces = statements(path.read_text())
    fresh()
    ending = path.name.removeprefix(path.name.split(".")[0])
    for number, piece in enumerate(pieces):
        (WORK / f"p{number}{ending}").write_text(piece)
    left = told(f"{rule}, {path.name} in {len(pieces)} pieces", [rule], options)
    texts = [(WORK / name).read_text().strip() for name in LAST_UNREAD]
    refused[f"{rule}/{path.name}"] = sorted(texts)
    return left


LAST_UNREAD = set()
refused = {}


def told(label, ids, options):
    theirs, closed = by_biome([IDS[rule] for rule in ids], options)
    ours, unread = by_rasp(ids, options)
    LAST_UNREAD.clear()
    LAST_UNREAD.update(closed)
    left = closed | unread
    theirs = Counter(
        {key: count for key, count in theirs.items() if key[0] not in left}
    )
    ours = Counter({key: count for key, count in ours.items() if key[0] not in left})
    missing, more = theirs - ours, ours - theirs
    print(
        f"{label}: Biome {theirs.total()}, rasp {ours.total()}, only Biome {missing.total()}, only rasp {more.total()}, not read by Biome {len(closed)}, not read by rasp {len(unread - closed)} {sorted(unread - closed)[:5]}"
    )
    for side, rest in (("only Biome", missing), ("only rasp", more)):
        for place in sorted(rest, key=str)[:25]:
            print("   ", side, *place)
    return missing.total() + more.total() + len(unread - closed)


def fresh():
    shutil.rmtree(WORK, ignore_errors=True)
    WORK.mkdir(parents=True)
    subprocess.run(["git", "init", "-q"], cwd=WORK, check=True)


def copied(files, source):
    fresh()
    for path in files:
        place = WORK / path.relative_to(source)
        place.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(path, place)


other = 0
without = []
for rule, name in IDS.items():
    kind = rule.split("-")[0]
    source = SPECS / f"biome_{kind}_analyze" / "tests" / "specs" / GROUP[name] / name
    files = [
        path
        for path in sorted(source.rglob("*"))
        if path.is_file()
        and path.suffix in KINDS[kind]
        and not path.name.endswith(".options.json")
    ]
    if not files:
        without.append(rule)
        continue
    own = {
        path: path.with_name(path.name.split(".")[0] + ".options.json")
        for path in files
    }
    plain = [path for path in files if not own[path].is_file()]
    if plain:
        copied(plain, source)
        other += told(rule, [rule], {})
        for path in [source / name for name in sorted(LAST_UNREAD)]:
            other += in_pieces(rule, path, {})
    for path in files:
        if path in plain:
            continue
        setting = json.loads(
            re.sub(r"^\s*//.*$", "", own[path].read_text(), flags=re.MULTILINE)
        )
        setting = (
            setting.get("linter", {})
            .get("rules", {})
            .get(GROUP[name], {})
            .get(name, {})
        )
        options = setting.get("options") or {} if isinstance(setting, dict) else {}
        copied([path], source)
        other += told(f"{rule} with {json.dumps(options)[:200]}", [rule], options)
        if LAST_UNREAD:
            other += in_pieces(rule, path, options)
print("rules without examples:", ", ".join(without) or "none")
for project in sorted((TOP / "projects").iterdir()):
    for kind, endings in KINDS.items():
        files = [
            path
            for path in sorted(project.rglob("*"))
            if path.is_file()
            and path.suffix in endings
            and not {"node_modules", ".git"} & set(path.parts)
            and path.name not in ("biome.json", "biome.jsonc")
        ]
        copied(files, project)
        other += told(
            f"{project.name}, {len(files)} {kind} files",
            [rule for rule in IDS if rule.startswith(kind)],
            {},
        )
known = json.loads(REFUSED.read_text())
(TOP / "biome-refused.json").write_text(
    json.dumps(refused, indent=2, sort_keys=True, ensure_ascii=True) + "\n"
)
for name in sorted(known.keys() | refused.keys()):
    if known.get(name) != refused.get(name):
        print(
            f"{name}: the pieces that Biome cannot read are not those of {REFUSED.name}"
        )
        other += 1
print(
    f"pieces that Biome cannot read: {sum(map(len, refused.values()))} of {len(refused)} files"
)
print("places that differ:", other)
sys.exit(other > 0)
