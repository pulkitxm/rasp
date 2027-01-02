#!/usr/bin/env python3
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time
import tomllib
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import battle_causes
import battle_change
import battle_judge
import battle_report
import battle_select
import battle_tools
import run
import wide

WORK = run.CACHE / "battle"
SUFFIXES = {
    "javascript": (".js", ".mjs", ".cjs", ".jsx"),
    "typescript": (".ts", ".tsx", ".mts", ".cts"),
    "css": (".css",),
    "scss": (".scss",),
    "less": (".less",),
    "json": (".json",),
    "markdown": (".md",),
    "mdx": (".mdx",),
    "yaml": (".yml", ".yaml"),
    "graphql": (".graphql", ".gql"),
    "html": (".html",),
    "vue": (".vue",),
    "svelte": (".svelte",),
    "astro": (".astro",),
    "python": (".py", ".pyi"),
    "go": (".go",),
    "rust": (".rs",),
    "java": (".java",),
    "kotlin": (".kt", ".kts"),
    "swift": (".swift",),
    "c": (".c", ".h"),
    "cpp": (".cc", ".cpp", ".cxx", ".hpp", ".hh", ".mm"),
    "ruby": (".rb",),
    "php": (".php",),
    "dart": (".dart",),
    "shell": (".sh", ".bash"),
    "sql": (".sql",),
    "terraform": (".tf", ".tfvars"),
}
PER_REPO = 60
BATCH = 200
PER_CHANGE = 160
MAX_BYTES = 400_000
UNREADABLE = "\ufffd".encode()
LIMIT_S = 240
FILE_LIMIT_S = 20
LARGE_BYTES = 3_000_000
LARGE_LIMIT_S = 120
LARGE_PER_KIND = 24
LARGE_PER_REPO = 3
NOT_SOURCE = re.compile(
    r"(^|/)(vendor|third_party|node_modules|dist|build|deps|Pods)/|\.min\.|(^|/)(package-lock|composer)\.(json|lock)$|-lock\.",
    re.IGNORECASE,
)
TEST_DATA = re.compile(r"(^|/)(tests?|specs?|(__)?fixtures?(__)?)/")
OTHER_CONFIG = re.compile(
    r"^(\.prettierrc.*|prettier\.config\..*|\.oxfmtrc.*|oxfmt\.config\..*|biome\.jsonc?)$"
)
PRETTIER_CONFIGS = {
    ".prettierrc",
    ".prettierrc.json",
    ".prettierrc.yaml",
    ".prettierrc.yml",
    ".prettierrc.toml",
    "package.json",
}
COPIED_CONFIGS = {
    ".editorconfig",
    "pyproject.toml",
    "ruff.toml",
    ".ruff.toml",
    "rustfmt.toml",
    ".rustfmt.toml",
    "Cargo.toml",
    ".clang-format",
    "_clang-format",
    ".swift-format",
    "pubspec.yaml",
    "analysis_options.yaml",
    "composer.json",
}
BIOME_SETTINGS = {"formatter", "javascript", "json", "css", "graphql"}
PRETTIER_OPTIONS = {
    "printWidth",
    "tabWidth",
    "useTabs",
    "semi",
    "singleQuote",
    "jsxSingleQuote",
    "quoteProps",
    "trailingComma",
    "bracketSpacing",
    "objectWrap",
    "bracketSameLine",
    "arrowParens",
    "proseWrap",
    "htmlWhitespaceSensitivity",
    "vueIndentScriptAndStyle",
    "endOfLine",
    "singleAttributePerLine",
    "experimentalTernaries",
    "experimentalOperatorPosition",
}


def kind_of(path):
    name = path.rpartition("/")[2]
    for kind, suffixes in SUFFIXES.items():
        is_web = battle_tools.OTHER[kind] == "prettier"
        if (name.lower() if is_web else name).endswith(suffixes):
            return kind
    return None


def clone(repo):
    root = WORK / "clones" / run.slug(repo["name"])
    if (root / ".done").exists():
        return root
    shutil.rmtree(root, ignore_errors=True)
    root.mkdir(parents=True)
    for args in (
        ["init", "-q"],
        ["fetch", "-q", "--depth", "1", repo["url"], repo["commit"]],
        ["-c", "core.autocrlf=false", "checkout", "-q", "FETCH_HEAD"],
    ):
        subprocess.run(["git", *args], cwd=root, check=True, capture_output=True)
    (root / ".done").touch()
    return root


def plain_prettier(options):
    if not isinstance(options, dict):
        return {}
    kept = {key: options[key] for key in PRETTIER_OPTIONS if key in options}
    overrides = [
        {
            **{key: part[key] for key in ("files", "excludeFiles") if key in part},
            "options": {
                key: value
                for key, value in (part.get("options") or {}).items()
                if key in PRETTIER_OPTIONS
            },
        }
        for part in options.get("overrides") or []
        if isinstance(part, dict)
    ]
    return {**kept, "overrides": overrides} if overrides else kept


def read_settings(text):
    import yaml

    try:
        return yaml.safe_load(text.replace("\t", " "))
    except yaml.YAMLError as error:
        raise ValueError(str(error)) from error


def copy_config(source, target):
    name = source.name
    if name in PRETTIER_CONFIGS:
        try:
            text = source.read_text()
            is_toml = name.endswith(".toml")
            data = tomllib.loads(text) if is_toml else read_settings(text)
        except (OSError, ValueError):
            return
        if not isinstance(data, dict):
            return
        if name == "package.json":
            if not isinstance(data.get("prettier"), dict):
                data.pop("prettier", None)
            else:
                data["prettier"] = plain_prettier(data["prettier"])
        else:
            data = plain_prettier(data)
            target = target.with_name(".prettierrc")
        text = json.dumps(data, indent=2, default=str)
    else:
        text = source.read_text(errors="replace")
        if name in ("ruff.toml", ".ruff.toml"):
            text = re.sub(r"(?m)^\s*required-version\s*=.*\n", "", text)
        if name == "pyproject.toml":
            try:
                ruff = tomllib.loads(text).get("tool", {}).get("ruff", {})
            except tomllib.TOMLDecodeError:
                return
            if "extend" in ruff:
                return
            text = re.sub(r"(?m)^\s*required-version\s*=.*\n", "", text)
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(text)


def listed(root):
    out = subprocess.run(
        ["git", "ls-files", "-z"], cwd=root, check=True, capture_output=True
    ).stdout.decode(errors="replace")
    return [path for path in sorted(out.split("\0")) if path and "\ufffd" not in path]


def usable(path, least=0, most=MAX_BYTES):
    return (
        path.name not in PRETTIER_CONFIGS | COPIED_CONFIGS
        and not OTHER_CONFIG.match(path.name)
        and path.is_file()
        and not path.is_symlink()
        and least < path.stat().st_size <= most
    )


def with_comments(text):
    bare = battle_judge.JSON_WORD.sub(battle_judge.keep_code, text)
    return json.loads(re.sub(r",(\s*[}\]])", r"\1", bare))


def prepare_biome():
    base = WORK / "in" / "biome"
    if base.exists():
        return
    for repo in battle_select.load():
        root, slug = clone(repo), run.slug(repo["name"])
        for path in listed(root):
            folder, _, name = path.rpartition("/")
            if TEST_DATA.search(path) or not re.fullmatch(r"\.?biome\.jsonc?", name):
                continue
            try:
                known = with_comments((root / path).read_text(errors="replace"))
            except ValueError:
                continue
            settings = {
                key: value for key, value in known.items() if key in BIOME_SETTINGS
            }
            for kind in battle_tools.BIOME_KINDS:
                files = [
                    file
                    for file in listed(root)
                    if file.startswith(f"{folder}/" if folder else "")
                    and kind_of(file) == kind
                    and not NOT_SOURCE.search(file)
                    and usable(root / file)
                ]
                for file in wide.spread_evenly(files, 10**9, PER_REPO):
                    target = base / kind / slug / file
                    target.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copyfile(root / file, target)
                if files:
                    target = base / kind / slug / folder / "biome.json"
                    target.write_text(json.dumps({"root": False, **settings}, indent=2))
    for folder in base.iterdir():
        (folder / "biome.json").write_text('{"root": true}')
        git_init(folder)


def prepare(repo, kinds):
    root = clone(repo)
    slug = run.slug(repo["name"])
    grouped = defaultdict(list)
    tracked = listed(root)
    for path in tracked:
        kind = kind_of(path)
        if kind in kinds and not NOT_SOURCE.search(path) and usable(root / path):
            grouped[kind].append(path)
    configs = [
        path
        for path in tracked
        if path.rpartition("/")[2] in PRETTIER_CONFIGS | COPIED_CONFIGS
    ]
    for kind, files in grouped.items():
        base = WORK / "in" / "plain" / kind / slug
        for path in configs:
            copy_config(root / path, base / path)
        for path in wide.spread_evenly(files, 10**9, PER_REPO):
            target = base / path
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(root / path, target)


def prepare_large():
    base = WORK / "in" / "large"
    if base.exists():
        return
    found = defaultdict(list)
    for repo in battle_select.load():
        root, grouped = clone(repo), defaultdict(list)
        for path in listed(root):
            kind = kind_of(path)
            if (
                kind
                and not NOT_SOURCE.search(path)
                and usable(root / path, MAX_BYTES, LARGE_BYTES)
            ):
                size = (root / path).stat().st_size
                grouped[kind].append((-size, run.slug(repo["name"]), path, root))
        for kind, files in grouped.items():
            found[kind] += sorted(files)[:LARGE_PER_REPO]
    for kind, files in found.items():
        for _, slug, path, root in sorted(files)[:LARGE_PER_KIND]:
            target = base / kind / slug / path
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(root / path, target)
            for config in listed(root):
                folder, _, name = config.rpartition("/")
                if name in PRETTIER_CONFIGS | COPIED_CONFIGS and (
                    not folder or path.startswith(f"{folder}/")
                ):
                    copy_config(root / config, base / kind / slug / config)
        git_init(base / kind)


def is_utf8(data):
    try:
        data.decode()
    except UnicodeDecodeError:
        return False
    return True


def files_in(base, kind):
    return sorted(
        str(path.relative_to(base))
        for path in base.rglob("*")
        if path.is_file()
        and kind_of(path.name) == kind
        and path.name not in PRETTIER_CONFIGS | COPIED_CONFIGS
        and not OTHER_CONFIG.match(path.name)
    )


def prepare_change(name, kind):
    plain = WORK / "in" / "plain" / kind
    base = WORK / "in" / name / kind
    if (base / ".git").exists() or not plain.exists():
        return
    settings = battle_change.SETTINGS.get(name)
    small = [
        path for path in files_in(plain, kind) if (plain / path).stat().st_size < 60_000
    ]
    base.mkdir(parents=True)
    if settings:
        (base / ".prettierrc.json").write_text(json.dumps(settings))
    for number, path in enumerate(wide.spread_evenly(small, 10**9, PER_CHANGE)):
        data = battle_change.changed(name, kind, path, (plain / path).read_bytes())
        if data:
            (base / f"{number:03}-{path.rpartition('/')[2]}").write_bytes(data)
    git_init(base)


def git_init(base):
    subprocess.run(["git", "init", "-q", str(base)], check=True)


def copied(source, target):
    shutil.rmtree(target, ignore_errors=True)
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copytree(source, target, symlinks=True)


class Runner:
    def __init__(self, tool, source, home, files):
        self.tool, self.source, self.home = tool, source, home
        self.cpu_s, self.memory, self.wall_s = 0.0, 0, 0.0
        self.crashes, self.hangs, self.said = {}, set(), []
        is_large = any((source / path).stat().st_size > MAX_BYTES for path in files)
        self.limit = LARGE_LIMIT_S if is_large else FILE_LIMIT_S

    def once(self, extra, files, limit):
        started = time.monotonic()
        log = self.home.with_suffix(f".{abs(hash(files[0])) % 10**9}.log")
        with log.open("wb") as out:
            found, expired = battle_tools.metered(
                [*self.tool.command, *extra, *files],
                limit,
                log.with_suffix(".json"),
                cwd=self.home,
                env=battle_tools.environment(self.tool),
                stdin=subprocess.DEVNULL,
                stdout=out,
                stderr=subprocess.STDOUT,
            )
        text = run.ANSI.sub("", log.read_text(errors="replace"))
        text = text.replace(f"{self.home}/", "")
        log.unlink()
        self.cpu_s += found["cpu_s"]
        self.memory = max(self.memory, found["memory_kb"])
        self.wall_s += time.monotonic() - started
        return found["code"], text, expired

    def all(self, extra, files):
        if not files:
            return
        single = len(files) == 1
        code, text, expired = self.once(extra, files, self.limit if single else LIMIT_S)
        if self.tool.gave_up(text):
            raise SystemExit(f"{self.tool.name} did not start:\n{text[:2000]}")
        if not expired and not self.tool.crashed(code, text):
            self.said.append(text)
            return
        if single:
            if expired:
                self.hangs.add(files[0])
            elif self.tool.only_refused(code, text):
                self.said.append(text)
            else:
                self.crashes[files[0]] = "\n".join(text.strip().splitlines()[:4])[:400]
        for path in files:
            shutil.copyfile(self.source / path, self.home / path)
        if not single:
            half = len(files) // 2
            self.all(extra, files[:half])
            self.all(extra, files[half:])


def format_all(tool, source, home, files):
    copied(source, home)
    runner = Runner(tool, source, home, files)
    started = time.monotonic()
    groups = tool.groups(source, files)
    size = 1 if tool.name == "rasp" else os.cpu_count()
    parts = [
        (extra, group[start::size])
        for extra, group in groups
        for start in range(size)
        if group[start:]
    ]
    chunks = [
        (extra, part[start : start + BATCH])
        for extra, part in parts
        for start in range(0, len(part), BATCH)
    ]
    with ThreadPoolExecutor(size) as pool:
        list(pool.map(lambda chunk: runner.all(*chunk), chunks))
    runner.wall_s = time.monotonic() - started
    runner.left = {}
    if tool.name == "rasp":
        runner.refused, runner.left = battle_tools.named_by_rasp(tool, source, files)
    else:
        runner.refused = tool.refused("\n".join(runner.said), files)
    return runner


def both_runs(tool, source, out, files):
    record = out / f"ran-{tool.name}.json"
    if tool.name != "rasp" and record.exists():
        known = json.loads(record.read_text())
        if known["version"] == tool.version:
            return known
    first = format_all(tool, source, out / tool.name, files)
    stopped = {*first.crashes, *first.hangs}
    done = [path for path in files if path not in stopped]
    second = format_all(tool, out / tool.name, out / f"{tool.name}-again", done)
    found = {
        "version": tool.version,
        "cpu_s": round(first.cpu_s, 2),
        "wall_s": round(first.wall_s, 2),
        "memory_mb": round(first.memory / 1024, 1),
        "crashes": first.crashes,
        "hangs": sorted(first.hangs),
        "refused": first.refused,
        "left": first.left,
        "stops_again": sorted({*second.crashes, *second.hangs}),
    }
    record.write_text(json.dumps(found, ensure_ascii=False))
    return found


def found_for(path, ran, answer, texts, again):
    before, after = texts
    found = {}
    if path in ran["crashes"]:
        found["crash"] = ran["crashes"][path]
    if path in ran["hangs"]:
        found["hang"] = True
    if path in ran["refused"] and before == after:
        found["refused"] = ran["refused"][path]
    if path in ran.get("left", {}) and before == after:
        found["left"] = ran["left"][path]
    if answer[0]:
        found["meaning"] = answer[0]
    if answer[1]:
        found["lost"] = answer[1]
    if after.count(UNREADABLE) > before.count(UNREADABLE):
        found["lost"] = "letters of another encoding"
    if path in ran["stops_again"]:
        found["again"] = "the second run stops"
    elif again != after:
        found["again"] = True
    return found


def without_a_cause(entries, texts):
    return {
        entry["path"]: texts[entry["path"]][:2]
        for entry in entries
        if entry["differs"] and entry["cause"][1] == battle_causes.LAYOUT
    }


def name_the_dialect(command, entries, texts):
    same = battle_tools.same_in_a_dialect(command, without_a_cause(entries, texts))
    for entry in entries:
        if entry["path"] in same:
            entry["cause"] = battle_causes.DIALECT, battle_causes.PURPOSE


def name_the_version(tool, source, entries, texts):
    same = battle_tools.same_in_the_version_of_rasp(
        tool, source, without_a_cause(entries, texts)
    )
    version = battle_tools.BUILT_IN[tool.name]
    for entry in entries:
        if entry["path"] in same:
            entry["cause"] = (
                f"{tool.name} {version}, which is part of rasp, prints the same",
                battle_causes.LIMIT,
            )


def source_of(name, kind):
    return WORK / "in" / ("plain" if name in battle_tools.PEERS else name) / kind


def compare(name, kind, tools, only=None):
    source = source_of(name, kind)
    files = files_in(source, kind) if source.exists() else []
    if not files:
        return
    started = time.monotonic()
    out = WORK / "out" / name / kind
    names = ["rasp", battle_tools.other(name, kind)]
    names = [tool for tool in names if only in (None, tool)]
    runs = {tool: both_runs(tools[tool], source, out, files) for tool in names}
    formatted = time.monotonic() - started
    if only:
        print(f"{name}/{kind}: {only} in {formatted:.0f}s", flush=True)
        return
    texts = {
        path: [
            (folder / path).read_bytes()
            for folder in (source, *(out / tool for tool in names))
        ]
        for path in files
    }
    jobs = [
        {
            "kind": kind,
            "before": str(source / path),
            "after": [
                str(out / tool / path) if text != texts[path][0] else None
                for tool, text in zip(names, texts[path][1:], strict=True)
            ],
        }
        for path in files
    ]
    answers = battle_judge.judge(kind, jobs, WORK / "judges")
    entries = []
    for path, answer in zip(files, answers, strict=True):
        before, *after = texts[path]
        entry = {
            "path": path,
            "valid": answer["error"] is None and is_utf8(before),
        }
        if answer["error"]:
            entry["why"] = answer["error"]
        for at, tool in enumerate(names):
            found = found_for(
                path,
                runs[tool],
                (answer["results"][at], answer["lost"][at]),
                (before, after[at]),
                (out / f"{tool}-again" / path).read_bytes(),
            )
            if found:
                entry[tool] = found
        entry["differs"] = after[0] != after[1]
        entry["unchanged"] = before == after[0] == after[1]
        if entry["differs"] and name not in battle_tools.PEERS:
            entry["cause"] = battle_causes.cause(kind, entry, names[1], texts[path])
        entries.append(entry)
    if kind == "sql":
        name_the_dialect(tools["sqruff"].command, entries, texts)
    if names[1] in battle_tools.BUILT_IN:
        name_the_version(tools[names[1]], source, entries, texts)
    about = ("version", "cpu_s", "wall_s", "memory_mb")
    result = {
        "set": name,
        "kind": kind,
        "tools": {tool: {key: runs[tool][key] for key in about} for tool in names},
        "files": entries,
    }
    dest = WORK / "results" / f"{name}-{kind}.json"
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(json.dumps(result, indent=1, ensure_ascii=False))
    print(
        f"{battle_report.line(result)}  formatted in {formatted:.0f}s, "
        f"judged in {time.monotonic() - started - formatted:.0f}s",
        flush=True,
    )


def cmd_prepare(kinds):
    marker = WORK / "in" / "plain" / ".done"
    if marker.exists():
        return
    shutil.rmtree(WORK / "in", ignore_errors=True)
    failed = []

    def one(repo):
        try:
            prepare(repo, kinds)
        except (OSError, subprocess.SubprocessError) as error:
            failed.append(f"{repo['name']}: {error}")

    with ThreadPoolExecutor(8) as pool:
        list(pool.map(one, battle_select.load()))
    for kind in kinds:
        base = WORK / "in" / "plain" / kind
        if base.exists():
            git_init(base)
    print("\n".join(failed) or "every project is there", flush=True)
    marker.touch()


def main():
    parser = argparse.ArgumentParser(
        description="Compare rasp fmt with the formatter each language expects, on projects that eval/repos.toml does not have"
    )
    parser.add_argument(
        "step",
        nargs="?",
        default="all",
        choices=("all", "select", "tools", "prepare", "run", "report"),
    )
    parser.add_argument(
        "--kinds", nargs="*", default=list(SUFFIXES), choices=list(SUFFIXES)
    )
    parser.add_argument(
        "--sets",
        nargs="*",
        default=["plain", "biome", "large", *battle_tools.PEERS, *battle_change.SETS],
    )
    parser.add_argument(
        "--others", action="store_true", help="Run only the other formatters"
    )
    args = parser.parse_args()
    if args.step == "select":
        battle_select.select()
        return
    if args.step in ("all", "tools"):
        battle_tools.install(WORK)
    if args.step in ("all", "prepare", "run"):
        cmd_prepare(list(SUFFIXES))
    if args.step in ("all", "run"):
        tools = battle_tools.located(WORK)
        for name in args.sets:
            if name == "biome":
                prepare_biome()
            if name == "large":
                prepare_large()
            for kind in args.kinds:
                if kind not in battle_tools.PEERS.get(name, (kind,)):
                    continue
                if name in battle_change.SETS:
                    prepare_change(name, kind)
                only = battle_tools.other(name, kind) if args.others else None
                compare(name, kind, tools, only)
    if args.step in ("all", "report"):
        battle_report.write(WORK / "results", battle_select.load())


if __name__ == "__main__":
    main()
