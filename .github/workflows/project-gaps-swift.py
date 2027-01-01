import collections
import hashlib
import pathlib
import re
import subprocess
import sys

corpus, work, fmt, lint = sys.argv[1:5]
work = pathlib.Path(work)
names = sys.argv[5:]
commits = dict(line.split() for line in open(corpus) if line.strip())


def run(*command, **options):
    return subprocess.run(command, check=True, capture_output=True, **options)


def formatted(paths, place):
    place.mkdir(parents=True)
    listing = "\n".join(map(str, paths)) + "\n"
    config = work / "default.json"
    config.write_text("{}")
    run(fmt, "--configuration", str(config), "--out", str(place), input=listing.encode())
    return [place / f"{index}.out" for index in range(len(paths))]


def linted(paths, rule=None, fix=False):
    config = work / "lint.yml"
    config.write_text(f"only_rules: [{rule}]\n" if rule else "{}\n")
    command = [lint, "--config", str(config)] + (["--fix"] if fix else [])
    listing = "\n".join(map(str, paths)) + "\n"
    output = run(*command, input=listing.encode()).stdout.decode()
    return [line.split("\t") for line in output.splitlines()]


sources = []
for name in names:
    folder = work / "repos" / name.replace("/", "-")
    folder.mkdir(parents=True)
    run("git", "init", "-q", cwd=folder)
    run("git", "fetch", "-q", "--depth", "1", f"https://github.com/{name}", commits[name], cwd=folder)
    run("git", "checkout", "-q", "FETCH_HEAD", cwd=folder)
    sources += [path for path in sorted(folder.rglob("*.swift")) if path.is_file()]

tree = work / "formatted"
tree.mkdir()
kept = []
for source, out in zip(sources, formatted(sources, work / "first")):
    if out.exists():
        target = tree / f"{len(kept)}.swift"
        target.write_bytes(out.read_bytes())
        kept.append((source, target))
print(f"{len(sources)} files, {len(kept)} formatted")
before = collections.Counter(found[3] for found in linted([source for source, _ in kept]) if len(found) > 3)
after = collections.defaultdict(list)
for found in linted([target for _, target in kept]):
    if len(found) > 3:
        after[found[3]].append((pathlib.Path(found[0]), int(found[1])))
for rule in sorted(set(before) | set(after)):
    places = after[rule]
    files = sorted({path for path, _ in places})[:400]
    undone = []
    if files:
        texts = {path: path.read_bytes() for path in files}
        linted(files, rule, fix=True)
        changed = [path for path in files if path.read_bytes() != texts[path]]
        if changed:
            outs = formatted(changed, work / "again" / rule)
            undone = [path for path, out in zip(changed, outs) if out.exists() and out.read_bytes() == texts[path]]
        for path, text in texts.items():
            path.write_bytes(text)
    layout = {"closing_brace", "colon", "comma", "empty_parentheses_with_trailing_closure", "statement_position", "switch_case_alignment", "trailing_whitespace", "vertical_parameter_alignment", "function_name_whitespace", "no_fallthrough_only", "redundant_void_return", "syntactic_sugar", "implicit_getter"}
    mark = "UNDONE" if undone else "LAYOUT" if rule in layout else ""
    print(f"{rule}: {before[rule]} before, {len(places)} after, fmt undoes the fix in {len(undone)} of {len(files)} files {mark}")
    if not mark:
        continue
    shown = 0
    seen = set()
    for path, line in places:
        if undone and rule not in layout and path not in undone:
            continue
        lines = path.read_text().splitlines()
        sample = lines[max(0, line - 4) : line + 1]
        shape = hashlib.sha1(re.sub(r"\w+", "w", "\n".join(s.strip() for s in sample[-3:])).encode()).digest()
        if shape in seen:
            continue
        seen.add(shape)
        print("\n".join(f"    {number}| {text}" for number, text in enumerate(sample, max(0, line - 4) + 1)) + "\n")
        shown += 1
        if shown == 14:
            break
