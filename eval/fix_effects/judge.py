import ast
import io
import json
import re
import subprocess
import tokenize
import warnings
from collections import Counter
from pathlib import Path

import checks

UNREADABLE = (SyntaxError, ValueError, RecursionError, tokenize.TokenError)
HERE = Path(__file__).resolve().parent
SCRIPTS = {".js", ".jsx", ".mjs", ".cjs", ".ts", ".tsx", ".mts", ".cts"}
HASHES = {".rb", ".rake", ".gemspec", ".sh", ".toml", ".yml", ".yaml", ".cfg", ".ini"}
SLASHES = {".go", ".rs", ".java", ".c", ".h", ".css", ".scss", ".less"}


def python(text):
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        ast.parse(text)
    return [
        token.string
        for token in tokenize.generate_tokens(io.StringIO(text).readline)
        if token.type == tokenize.COMMENT
    ]


def slashes(text):
    pattern = re.compile(
        r'"(?:\\.|[^"\\\n])*"|`[^`]*`|\'(?:\\.|[^\'\\\n])\'|(//[^\n]*|/\*.*?\*/)',
        re.DOTALL,
    )
    return [match.group(1) for match in pattern.finditer(text) if match.group(1)]


def hashes(text):
    return [line for line in text.splitlines() if line.lstrip().startswith("#")]


def scripts(pairs, typescript):
    done = subprocess.run(
        ["node", "--stack-size=4000", HERE / "comments.mjs", typescript],
        input=json.dumps(pairs),
        capture_output=True,
        text=True,
        check=True,
    )
    return json.loads(done.stdout)


def ruby_valid(text):
    done = subprocess.run(
        ["ruby", "-c", "-W0", "-"],
        input=text,
        capture_output=True,
        text=True,
        check=False,
    )
    return done.returncode == 0


def compare(home, names, typescript):
    unparsed, lost = [], []
    queue = []
    for name in names:
        path = home / name
        shown = subprocess.run(
            ["git", "show", f"HEAD:{name}"], cwd=home, capture_output=True, check=False
        )
        if shown.returncode != 0:
            continue
        old = shown.stdout.decode("utf-8", "replace")
        if not path.exists():
            continue
        new = path.read_bytes().decode("utf-8", "replace")
        suffix = path.suffix.lower()
        if suffix in SCRIPTS:
            queue.append((name, old, new))
            continue
        try:
            reader = (
                python
                if suffix in {".py", ".pyi"}
                else slashes
                if suffix in SLASHES
                else hashes
                if suffix in HASHES
                else None
            )
            if suffix == ".json":
                json.loads(old)
                reader = lambda text: json.loads(text) and []
            first = reader(old) if reader else None
            if suffix in {".rb", ".rake", ".gemspec"} and not ruby_valid(old):
                raise SyntaxError(name)
        except UNREADABLE:
            first = None
        if first is None:
            continue
        try:
            second = reader(new)
            if suffix in {".rb", ".rake", ".gemspec"} and not ruby_valid(new):
                raise SyntaxError(name)
        except UNREADABLE:
            unparsed.append(name)
            continue
        gone = fewer(first, second)
        if gone:
            lost.append([name, gone])
    if queue:
        read = scripts([[name, old, new] for name, old, new in queue], str(typescript))
        for (name, _, _), (old, new) in zip(queue, read, strict=True):
            if old is None:
                continue
            if new is None:
                unparsed.append(name)
                continue
            gone = fewer(old, new)
            if gone:
                lost.append([name, gone])
    return {"unparsed": unparsed, "lost": lost}


OBSOLETE = re.compile(
    r"^/[/*]\s*tslint:(?:enable|disable)"
    r"|^#\s*(?:$|(?:(?:flake8|ruff)[:\[].*)?noqa\b|rubocop:(?:dis|en)able\b"
    r"|(?:-\*-.*|en)?coding[:=]\s*utf-8)",
    re.IGNORECASE,
)


def said(comments):
    kept = (text.strip() for text in comments)
    return [text.casefold() for text in kept if not OBSOLETE.match(text)]


def fewer(old, new):
    old, new = said(old), said(new)
    if len(new) >= len(old):
        return []
    left = Counter(old)
    left.subtract(Counter(new))
    return [text[:120] for text, count in left.items() for _ in range(max(count, 0))][
        : len(old) - len(new)
    ]


def documents(text):
    reader, place = json.JSONDecoder(), 0
    while True:
        starts = [
            at for at in (text.find("{", place), text.find("[", place)) if at >= 0
        ]
        if not starts:
            return
        try:
            value, place = reader.raw_decode(text, min(starts))
            yield value
        except ValueError:
            place = min(starts) + 1


OF_RASP = {"ruff": "ruff/", "oxlint": "oxlint/", "rubocop": "rubocop/", "typos": ""}


def findings(tool, text, home):
    if tool in {"clippy", "cargo-machete", "pre-commit-hooks"}:
        return None
    if tool == "typos":
        said = [json.loads(line) for line in text.splitlines() if '"type"' in line]
        return Counter(
            (one["path"].removeprefix("./"), one.get("line_num") or 1, "typos")
            for one in said
            if one["type"] == "typo"
        )
    value = next(documents(text), None)
    if value is None:
        return None
    return Counter(READERS[tool](value, f"{home}/"))


def of_rasp(value, _):
    if "diagnostics" not in value:
        yield from (one for part in value.values() for one in of_knip(part, _))
        return
    for one in value["diagnostics"]:
        yield one["path"], one.get("line") or 1, one["rule"]


def of_ruff(value, home):
    for one in value:
        name = one["filename"].removeprefix(home)
        yield name, one["location"]["row"], f"ruff/{one['code']}"


def of_oxlint(value, _):
    for one in value["diagnostics"]:
        labels = one.get("labels") or [{}]
        line = labels[0].get("span", {}).get("line") or 1
        rule = re.sub(r"[()]", "/", one.get("code") or "").strip("/")
        yield one.get("filename", ""), line, f"oxlint/{rule or 'oxlint'}"


def of_eslint(value, home):
    for file in value:
        for one in file["messages"]:
            yield file["filePath"].removeprefix(home), one.get("line", 1), one["ruleId"]


def of_rubocop(value, _):
    for file in value["files"]:
        for one in file["offenses"]:
            if not one.get("corrected"):
                line = one["location"]["line"]
                yield file["path"], line, f"rubocop/{one['cop_name']}"


def of_biome(value, _):
    for one in value["diagnostics"]:
        place = one.get("location") or {}
        line = (place.get("start") or {}).get("line", 1)
        path = place.get("path") or ""
        yield path if isinstance(path, str) else path.get("file"), line, one["category"]


def of_knip(value, _):
    for file in value.get("issues", []):
        for sort, listed in file.items():
            if isinstance(listed, list):
                for one in listed:
                    names = one if isinstance(one, list) else [one]
                    said = "+".join(sorted(str(name.get("name")) for name in names))
                    yield file["file"], 0, f"{sort} {said}"


READERS = {
    "rasp": of_rasp,
    "ruff": of_ruff,
    "oxlint": of_oxlint,
    "eslint": of_eslint,
    "rubocop": of_rubocop,
    "biome": of_biome,
    "knip": of_knip,
}


def false_claims(old, left, fresh):
    def by_rule(found):
        total = Counter()
        for (path, _, rule), count in found.items():
            total[path, rule] += count
        return total

    old, left, fresh = by_rule(old), by_rule(left), by_rule(fresh)
    wrong = {
        key: min(count, fresh[key]) - left[key]
        for key, count in old.items()
        if min(count, fresh[key]) > left[key]
    }
    return [f"{path} {rule}: {count}" for (path, rule), count in sorted(wrong.items())]


def same_findings(found):
    official = next((tool for tool in (*OF_RASP, "knip") if found.get(tool)), None)
    if official is None or found.get("rasp") is None:
        return None
    own = Counter(
        {
            key: count
            for key, count in found["rasp"].items()
            if key[2].startswith(OF_RASP.get(official, ""))
        }
    )
    other = found[official]
    return {
        "tool": official,
        "both": sum((own & other).values()),
        "rasp": [
            f"{path}:{line} {rule}"
            for path, line, rule in sorted((own - other).elements())
        ],
        "official": [
            f"{path}:{line} {rule}"
            for path, line, rule in sorted((other - own).elements())
        ],
    }


def counts(entry):
    worse = entry.get("worse", [])
    typed = [text for text in worse if not text.startswith("test:")]
    tested = [text for text in worse if text.startswith("test:")]
    found = Counter()
    found["changed"] = int(entry["files"] > 0)
    found["unparsed"] = len(entry.get("unparsed", []))
    found["broken"] = int(bool(entry.get("unparsed")) or bool(typed))
    found["tests"] = int(bool(tested))
    found["comments"] = sum(len(said(gone)) for _, gone in entry.get("lost", []))
    found["again"] = int(bool(entry.get("again")))
    found["claims"] = len(entry.get("claims", []))
    usual = (0, 2) if entry["tool"] == "typos" else (0, 1)
    found["failed"] = int(any(code not in usual for code in entry["exit"]))
    return found


def line(result):
    name = f"{result['kind']} {result['name']}"
    if "error" in result:
        return f"{name}: ERROR {result['error']}"
    tests = result["before"].get("test", {})
    said = [f"{name}: {len(tests.get('tests', {}))} tests, exit {tests.get('exit')}"]
    for step, entries in result["steps"].items():
        for entry in entries:
            bad = {
                key: value
                for key, value in counts(entry).items()
                if value and key != "changed"
            }
            said.append(f"  {step} {entry['tool']}: {entry['files']} files {bad or ''}")
        found = result.get("findings", {}).get(step)
        if found and (found["rasp"] or found["official"]):
            more, fewer = len(found["rasp"]), len(found["official"])
            said.append(f"  {step}: {found['both']} same, {more} more, {fewer} fewer")
    return "\n".join(said)


SUMS = ("changed", "files", "broken", "tests", "comments", "again", "claims")


def summary(entries):
    total = Counter()
    for entry in entries:
        total["files"] += entry["files"]
        total.update(
            {key: count for key, count in counts(entry).items() if key != "failed"}
        )
    return {name: total[name] for name in SUMS}


def compared(results):
    pairs, listed = {}, {}
    for result in results:
        for step, entries in result.get("steps", {}).items():
            own = next((one for one in entries if one["tool"] == "rasp"), None)
            for other in entries:
                if own and other is not own:
                    pairs.setdefault((step, other["tool"]), []).append((own, other))
        for step, found in result.get("findings", {}).items():
            if found:
                listed.setdefault((step, found["tool"]), []).append(found)
    for (step, tool), both in sorted(pairs.items()):
        row = {
            "step": step,
            "tool": tool,
            "projects": len(both),
            "rasp": summary(own for own, _ in both),
            "official": summary(other for _, other in both),
        }
        found = listed.get((step, tool))
        if found:
            row["findings"] = {
                "both": sum(one["both"] for one in found),
                "rasp_only": sum(len(one["rasp"]) for one in found),
                "official_only": sum(len(one["official"]) for one in found),
            }
        yield row


def projects(results):
    listed = []
    for result in sorted(results, key=lambda one: (one["kind"], one["name"])):
        if "error" not in result:
            listed.append(
                {
                    "kind": result["kind"],
                    "name": result["name"],
                    "tested": checks.useful(result["before"]),
                }
            )
    return listed


def data(results, versions, rasp, run):
    said = run([rasp, "--version"], HERE)[1].split()
    tools = {
        name: version for group in versions.values() for name, version in group.items()
    }
    listed = projects(results)
    report = {
        "rasp": said[-1] if said else "",
        "tools": tools,
        "projects": len(listed),
        "tested": sum(one["tested"] for one in listed),
        "kinds": dict(sorted(Counter(one["kind"] for one in listed).items())),
        "compared": list(compared(results)),
        "names": [f"{one['kind']}/{one['name']}" for one in listed],
    }
    return json.dumps(report, indent=2) + "\n"
