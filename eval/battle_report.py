import json
import subprocess
import time
from collections import Counter
from pathlib import Path

import battle_tools

DATA = Path(__file__).resolve().parent.parent / "site" / "src" / "data" / "battle.json"
OWN = ("biome", "large", *battle_tools.PEERS)
CONTENT = ("meaning", "space", "lost")
COUNTS = ("crash", "hang", "left", "refused", "meaning", "space", "lost", "again")


def tally(result):
    files = result["files"]
    counted = {}
    for tool in result["tools"]:
        row = dict.fromkeys(COUNTS, 0)
        for entry in files:
            found = entry.get(tool, {})
            if str(found.get("meaning", "")).startswith("SPACE "):
                found = {**found, "space": True}
                del found["meaning"]
            for name in COUNTS:
                if name in found and (name != "refused" or entry["valid"]):
                    row[name] += 1
        counted[tool] = row
    return counted


def line(result):
    counted = tally(result)
    files = result["files"]
    parts = [
        f"{result['set']}/{result['kind']}: {len(files)} files, "
        f"{sum(entry['valid'] for entry in files)} judged, "
        f"{sum(entry['differs'] for entry in files)} differ"
    ]
    for tool, row in counted.items():
        about = result["tools"][tool]
        found = " ".join(f"{name}={count}" for name, count in row.items() if count)
        parts.append(f"{tool} [{found}] {about['cpu_s']}s {about['memory_mb']}MB")
    return " | ".join(parts)


def content(result):
    changed = [
        entry
        for entry in result["files"]
        if any(name in entry.get("rasp", {}) for name in CONTENT)
    ]
    return len(changed), sum(not entry["differs"] for entry in changed)


def add(total, result):
    counted = tally(result)
    total["files"] += len(result["files"])
    total["judged"] += sum(entry["valid"] for entry in result["files"])
    total["differ"] += sum(entry["differs"] for entry in result["files"])
    total["unchanged"] += sum(entry["unchanged"] for entry in result["files"])
    found, alike = content(result)
    total["content"] += found
    total["alike"] += alike
    for tool, row in counted.items():
        about = result["tools"][tool]
        kept = total["tools"].setdefault(tool, Counter())
        kept.update(row)
        kept["cpu_s"] = round(kept["cpu_s"] + about["cpu_s"], 1)
        kept["memory_mb"] = max(kept["memory_mb"], round(about["memory_mb"]))


def empty():
    counts = ("files", "judged", "differ", "unchanged", "content", "alike")
    return {**dict.fromkeys(counts, 0), "tools": {}}


def causes(result):
    counted = Counter(
        tuple(entry["cause"]) for entry in result["files"] if "cause" in entry
    )
    return [
        {"cause": cause, "files": files, "reason": reason}
        for (cause, reason), files in sorted(
            counted.items(), key=lambda row: (-row[1], row[0])
        )
    ]


def measured(version, root=DATA.parent):
    found = [
        subprocess.run(
            ["git", "rev-parse", "--quiet", "--verify", f"{name}^{{commit}}"],
            cwd=root,
            capture_output=True,
            text=True,
            check=False,
        ).stdout
        for name in (f"v{version}", "HEAD")
    ]
    is_release = found[0] and found[0] == found[1]
    return version if is_release else f"{version} with the changes since then"


def write(results, repos):
    kinds, versions = {}, {}
    for path in sorted(results.glob("*.json")):
        result = json.loads(path.read_text())
        kind = result["kind"]
        name = result["set"]
        row = kinds.setdefault(
            f"{kind}-{name}" if name in OWN else kind,
            {"plain": empty(), "changed": empty(), "sets": [], "causes": []},
        )
        is_plain = name == "plain" or name in OWN
        add(row["plain" if is_plain else "changed"], result)
        if is_plain:
            row["causes"] = causes(result)
        else:
            row["sets"].append(name)
        for tool, about in result["tools"].items():
            versions[tool] = about["version"]
    rows = []
    for kind, row in sorted(kinds.items()):
        other = next(tool for tool in row["plain"]["tools"] if tool != "rasp")
        parts = {}
        for part in ("plain", "changed"):
            tools = row[part].pop("tools")
            if part == "changed":
                for counts in tools.values():
                    del counts["cpu_s"], counts["memory_mb"]
            parts[part] = {
                **row[part],
                "rasp": dict(tools.get("rasp", {})),
                "other": dict(tools.get(other, {})),
            }
        rows.append(
            {
                "kind": kind,
                "other": other,
                **parts,
                "sets": row["sets"],
                "causes": row["causes"],
            }
        )
    versions["rasp"] = measured(versions["rasp"])
    data = {
        "date": time.strftime("%Y-%m-%d", time.gmtime()),
        "projects": len(repos),
        "chosen": sum("why" in repo for repo in repos),
        "versions": dict(sorted(versions.items())),
        "kinds": rows,
    }
    DATA.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n")
    print(f"wrote {DATA}")
