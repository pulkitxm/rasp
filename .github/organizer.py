import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

RASP, TOP = sys.argv[1], Path(sys.argv[2])
SCRIPTS = {".js", ".cjs", ".mjs", ".jsx", ".ts", ".cts", ".mts", ".tsx"}
IMPORT = r"^import (?:[^\n{]*\{[^}]*\})?[^\n]*\n"
STATEMENT, ONE = re.compile(f"(?:{IMPORT}){{2,}}", re.M), re.compile(IMPORT, re.M)
NAMES = re.compile(r"\{ ([^{}\n]+?) \}")
GROUPS = {"groups": [":NODE:", ":BLANK_LINE:", [":PACKAGE:", "!react"], "react", ":BLANK_LINE:", ":PATH:"], "identifierOrder": "lexicographic", "sortBareImports": True}
ENV = {**os.environ, "NO_COLOR": "1", "RASP_NO_CACHE": "1"}


def turned(statement):
    return NAMES.sub(lambda m: "{ " + ", ".join(reversed(m[1].rstrip(",").split(", "))) + " }", statement)


def shuffled(text):
    return STATEMENT.sub(lambda m: "".join(turned(s) for s in reversed(ONE.findall(m[0]))), text)


def files(folder):
    return {
        str(path.relative_to(folder)): path.read_bytes()
        for path in sorted(folder.rglob("*"))
        if path.is_file() and path.suffix in SCRIPTS and "node_modules" not in path.parts
    }


def run(command, folder):
    return subprocess.run(command, cwd=folder, env=ENV, capture_output=True, text=True)


def found_by_biome(biome, folder):
    done = run([biome, "check", "--formatter-enabled=false", "--linter-enabled=false", "--reporter=json", "--max-diagnostics=none"], folder)
    found, failed = set(), set()
    for item in json.loads(done.stdout)["diagnostics"]:
        place = (item.get("location") or {}).get("path") or ""
        place = place if isinstance(place, str) else place.get("file", "")
        side = found if item.get("category") == "assist/source/organizeImports" else failed
        side.add(place.removeprefix("./"))
    return found, failed


def found_by_rasp(folder):
    done = run([RASP, "lint", "--format", "json"], folder)
    return {name for name in files(folder) if name in done.stdout}, done


def setup(folder, texts, options):
    shutil.rmtree(folder, ignore_errors=True)
    for name, text in texts.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text)
    subprocess.run(["git", "init", "-q"], cwd=folder, check=True)
    rule = {"level": "on", "options": options} if options else "on"
    config = {"files": {"maxSize": 99999999}, "linter": {"enabled": False}, "formatter": {"enabled": False}, "assist": {"actions": {"source": {"organizeImports": rule}}}}
    (folder / "biome.json").write_text(json.dumps(config))


def compare(project, version, texts, options, label):
    biome = TOP / "tools" / version / "node_modules" / ".bin" / "biome"
    left, right = TOP / "work" / "biome", TOP / "work" / "rasp"
    setup(left, texts, options)
    setup(right, texts, options)
    moved = run([RASP, "config", "migrate"], right)
    config = (right / "rasp.toml").read_text() if (right / "rasp.toml").exists() else moved.stdout + moved.stderr
    (right / "biome.json").unlink(missing_ok=True)
    (right / "rasp.toml").write_text(config + "\n[lint.javascript.categories]\ncorrectness = \"off\"\n")
    theirs, failed = found_by_biome(biome, left)
    ours, _ = found_by_rasp(right)
    run([biome, "check", "--write", "--formatter-enabled=false", "--linter-enabled=false"], left)
    fixed = run([RASP, "lint", "--fix"], right)
    after, mine = files(left), files(right)
    differ = [name for name in after if after[name] != mine.get(name)]
    run([RASP, "lint", "--fix"], right)
    again = [name for name, text in files(right).items() if text != mine[name]]
    shutil.copy(left / "biome.json", right / "biome.json")
    left_over, _ = found_by_biome(biome, right)
    print(f"{project} {label} Biome {version}: {len(texts)} files, Biome reports {len(theirs)}, rasp {len(ours)}, only Biome {sorted(theirs - ours)[:5]}, only rasp {sorted(ours - theirs)[:5]}, changed {sum(after[n] != texts[n] for n in after)}, other bytes {len(differ)} {differ[:5]}, changed again {len(again)}, not read by Biome {len(failed)}, left {len(left_over)}")
    target = TOP / "report" / f"{project}-{label}-{version}"
    target.mkdir(parents=True, exist_ok=True)
    (target / "rasp.toml").write_text(config)
    (target / "fix.txt").write_text(fixed.stdout[-4000:] + fixed.stderr[-4000:])
    for name in differ[:20]:
        flat = name.replace("/", "__")
        (target / (flat + ".biome")).write_bytes(after[name])
        (target / (flat + ".rasp")).write_bytes(mine.get(name, b""))
    if project == "made-up":
        for name, text in after.items():
            (target / name).write_bytes(text)


def main():
    versions = {"made-up": ["2.5.14", "2.6.4"]}
    for folder in sorted((TOP / "projects").iterdir()):
        texts, options, pinned = files(folder), None, versions.get(folder.name)
        config = next(iter(sorted(folder.glob("biome.json*"))), None)
        if config:
            text = config.read_text()
            pinned = [re.search(r"schemas/([0-9.]+)/", text)[1]]
            plain = re.sub(r",(\s*[}\]])", r"\1", re.sub(r"^\s*//.*$", "", text, flags=re.M))
            own = json.loads(plain).get("assist", {}).get("actions", {}).get("source", {}).get("organizeImports")
            options = own.get("options") if isinstance(own, dict) else None
        for version in pinned or ["2.6.4"]:
            compare(folder.name, version, texts, options, "as-is")
            mixed = {name: shuffled(text.decode("utf-8", "surrogateescape")).encode("utf-8", "surrogateescape") for name, text in texts.items()}
            compare(folder.name, version, mixed, options, "shuffled")
            if folder.name == "made-up":
                compare(folder.name, version, mixed, GROUPS, "groups")


main()
