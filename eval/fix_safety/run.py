import argparse
import ast
import base64
import concurrent.futures
import configparser
import csv
import hashlib
import html.parser
import io
import itertools
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import warnings
import xml.etree.ElementTree
from collections import Counter
from pathlib import Path

import yaml

HERE = Path(__file__).resolve().parent
COMMANDS = {
    "check": ["check", "--fix", "--format", "json"],
    "strict": ["check", "--fix", "--format", "json"],
    "spell": ["spell", "--fix", "--format", "json"],
    "fmt": ["fmt"],
    "lint": ["lint", "--fix"],
    "deadcode": ["deadcode", "--fix"],
}
SIGNATURES = ["asc", "sig", "sign", "minisig", "p7s", "sigstore", "sigstore.json"]
LARGEST = 2 << 20
HEX = re.compile(
    rb"(?<![0-9A-Za-z])(?:[0-9a-f]{128}|[0-9a-f]{64}|[0-9a-f]{40}|[0-9a-f]{32})(?![0-9A-Za-z])",
    re.IGNORECASE,
)
BASE64 = re.compile(
    rb"(?<![0-9A-Za-z+/])(?:[0-9A-Za-z+/]{86}==|[0-9A-Za-z+/]{64}|[0-9A-Za-z+/]{43}=)(?![0-9A-Za-z+/=])"
)
SEALED = [
    re.compile(rb"ENC\[[A-Za-z0-9_-]+,[^\]\n]*\]"),
    re.compile(rb"-----BEGIN ([A-Z0-9 ]+)-----.*?-----END \1-----", re.DOTALL),
    re.compile(rb"\$ANSIBLE_VAULT;[^\n]*(?:\n[ \t]*[0-9a-f]{20,})+"),
]


class Loader(yaml.CSafeLoader):
    pass


def yaml_tree(node, seen):
    if id(node) in seen:
        return "alias"
    seen = seen | {id(node)}
    if isinstance(node, yaml.ScalarNode):
        return (node.tag, node.value)
    if isinstance(node, yaml.SequenceNode):
        return (node.tag, [yaml_tree(item, seen) for item in node.value])
    return (
        node.tag,
        [(yaml_tree(key, seen), yaml_tree(value, seen)) for key, value in node.value],
    )


def python_tree(text):
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        return ast.dump(ast.parse(text))


def ini(text):
    parser = configparser.RawConfigParser(strict=False, allow_no_value=True)
    parser.optionxform = str
    parser.read_string(text)
    return {name: dict(parser.items(name)) for name in parser.sections()}


def xml_text(text, is_between):
    text = text or ""
    return "" if is_between and not text.strip() else text.rstrip(" \n")


def xml_tree(data):
    root = xml.etree.ElementTree.fromstring(data)
    return [
        (
            node.tag,
            node.attrib,
            xml_text(node.text, len(node)),
            xml_text(node.tail, True),
        )
        for node in root.iter()
    ]


READERS = {
    ".json": lambda data: json.loads(data.decode("utf-8-sig"), object_pairs_hook=list),
    ".yml": lambda data: [
        yaml_tree(node, frozenset()) for node in yaml.compose_all(data, Loader)
    ],
    ".toml": lambda data: tomllib.loads(data.decode()),
    ".ini": lambda data: ini(data.decode()),
    ".cfg": lambda data: ini(data.decode()),
    ".xml": xml_tree,
    ".svg": xml_tree,
    ".csv": lambda data: list(csv.reader(io.StringIO(data.decode()))),
    ".py": lambda data: python_tree(data),
}
READERS[".yaml"] = READERS[".yml"]
READERS[".po"] = READERS[".pot"] = lambda data: catalogue(data)
READERS[".pyi"] = READERS[".py"]
LEXERS = {
    ".rb": ["ruby", str(HERE / "tokens.rb")],
    ".rake": ["ruby", str(HERE / "tokens.rb")],
    ".php": ["php", str(HERE / "tokens.php")],
    ".go": ["go-tokens"],
    **{
        suffix: ["node", "--stack-size=4000", str(HERE / "tokens.mjs")]
        for suffix in (".js", ".jsx", ".mjs", ".cjs", ".ts", ".tsx", ".mts", ".cts")
    },
}


RAW = r'R"(?P<tag>[^()\\\s]{0,16})\(.*?\)(?P=tag)"|b?r(?P<hashes>#+)".*?"(?P=hashes)|(?:@|\$@|@\$)"(?:[^"]|"")*"'
TOKENS = re.compile(
    rf"""(?P<skip>//[^\n]*|/\*.*?\*/|[^\S\n]+)|{RAW}|\"\"\"(?:\\.|.)*?\"\"\"|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\\n])+'|\w+|.""",
    re.DOTALL,
)
SPACES = re.compile(r"\s+")
C_LIKE = {
    ".java",
    ".kt",
    ".c",
    ".h",
    ".cc",
    ".cpp",
    ".cxx",
    ".hpp",
    ".hh",
    ".rs",
    ".css",
    ".scss",
    ".less",
    ".cs",
    ".swift",
}
PROSE = {".md", ".rst", ".txt", ".adoc", ".markdown", ".tex", ".org", ""}


def c_like(data, lines):
    text = data.decode("utf-8", "replace").rstrip()
    found = [
        match.group()
        for match in TOKENS.finditer(text)
        if match.lastgroup != "skip" or not match.group("skip")
    ]
    return found if lines else [token for token in found if token != "\n"]


class Page(html.parser.HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=False)
        self.found, self.kept = [], 0

    def handle_starttag(self, tag, attrs):
        self.kept += tag in {"pre", "textarea"}
        self.found.append((tag, attrs))

    def handle_endtag(self, tag):
        self.kept -= tag in {"pre", "textarea"}
        self.found.append(("/", tag))

    def handle_data(self, data):
        self.found.append(data if self.kept else SPACES.sub(" ", data))


def page(data):
    reader = Page()
    reader.feed(data.decode("utf-8").rstrip())
    return reader.found


def catalogue(data):
    return b"\n".join(line.rstrip() for line in data.split(b"\n")).rstrip()


def prose_words(data):
    return data.split()


def lex(command, paths, tools):
    command = [
        str(tools / command[0]) if command[0] == "go-tokens" else command[0],
        *command[1:],
    ]
    environment = {**os.environ, "FIX_SAFETY_TYPESCRIPT": str(tools / "package.json")}
    done = subprocess.run(
        command,
        input="\n".join(paths) + "\n",
        capture_output=True,
        text=True,
        timeout=600,
        env=environment,
        check=False,
    )
    lines = done.stdout.splitlines()
    return lines if len(lines) == len(paths) else ["invalid"] * len(paths)


def shell_tree(path):
    done = subprocess.run(
        ["bash", "--norc", "--pretty-print", path],
        capture_output=True,
        timeout=30,
        check=False,
    )
    return done.stdout if done.returncode == 0 else None


def files(root):
    for folder, folders, names in os.walk(root):
        folders[:] = [name for name in folders if name != ".git"]
        for name in names:
            path = Path(folder, name)
            if path.is_file() and not path.is_symlink():
                yield path


def digests(data):
    found = set()
    for name in ["md5", "sha1", "sha256", "sha384", "sha512"]:
        value = hashlib.new(name, data)
        found.add(value.hexdigest().encode())
        found.add(base64.b64encode(value.digest()))
    return found


def known_digests(root):
    found = set()
    for path in files(root):
        if path.stat().st_size <= LARGEST:
            data = path.read_bytes()
            found.update(match.lower() for match in HEX.findall(data))
            found.update(BASE64.findall(data))
    return found


def data_change(suffix, before, after, step):
    reader = READERS.get(suffix)
    if reader is None and suffix in C_LIKE:
        reader = lambda data: c_like(data, step != "fmt")
    if reader is None and suffix in {".html", ".htm"} and step != "fmt":
        reader = page
    if reader is None:
        return None
    try:
        old = reader(before)
    except Exception:  # noqa: BLE001
        return None
    try:
        return "data changed" if old != reader(after) else "same"
    except Exception:  # noqa: BLE001
        return "no longer parses"


def squeezed(data):
    return b"".join(data.split())


def judge(step, root, original, tools):
    changed, lexed, verdicts = [], {}, {}
    hashes = None
    for path in files(original):
        rel = path.relative_to(original)
        now = root / rel
        before = path.read_bytes()
        if not now.exists():
            verdicts[str(rel)] = ["removed"]
            continue
        after = now.read_bytes()
        if before == after or rel.name in {".gitignore", ".ignore"}:
            if now.stat().st_mode != path.stat().st_mode:
                verdicts[str(rel)] = ["mode changed"]
            continue
        changed.append(rel)
        found = verdicts.setdefault(str(rel), [])
        if after == b"" and before.strip():
            found.append("emptied")
        if now.stat().st_mode != path.stat().st_mode:
            found.append("mode changed")
        if any(
            path.with_name(f"{path.name}.{extension}").exists()
            for extension in SIGNATURES
        ):
            found.append("signature broken")
        hashes = known_digests(original) if hashes is None else hashes
        if len(before) > 8 and digests(before) & hashes:
            found.append("checksum broken")
        for pattern in SEALED:
            old = [squeezed(match.group()) for match in pattern.finditer(before)]
            new = [squeezed(match.group()) for match in pattern.finditer(after)]
            if sorted(old) != sorted(new):
                found.append("sealed text changed")
        suffix = rel.suffix.lower()
        change = data_change(suffix, before, after, step)
        if change:
            found.append(change)
        elif suffix in LEXERS:
            lexed.setdefault(tuple(LEXERS[suffix]), []).append(rel)
        elif suffix in {".sh", ".bash"} or before.startswith(
            (b"#!/bin/sh", b"#!/bin/bash", b"#!/usr/bin/env bash")
        ):
            old, new = shell_tree(path), shell_tree(now)
            found.append(
                "no proof" if old is None else "same" if old == new else "code changed"
            )
        else:
            found.append(
                "prose"
                if suffix in PROSE and prose_words(before) == prose_words(after)
                else "no proof"
            )
    for command, rels in lexed.items():
        old = lex(list(command), [str(original / rel) for rel in rels], tools)
        new = lex(list(command), [str(root / rel) for rel in rels], tools)
        for rel, first, second in zip(rels, old, new, strict=True):
            verdicts[str(rel)].append(
                "no proof"
                if first == "invalid"
                else "no longer parses"
                if second == "invalid"
                else "same"
                if first == second
                else "code changed"
            )
    return changed, verdicts


def project(job):
    source, step, rasp, work, tools = job
    name = source.name
    with tempfile.TemporaryDirectory(dir=work) as folder:
        root = Path(folder, name)
        shutil.copytree(source, root, symlinks=True, ignore_dangling_symlinks=True)
        subprocess.run(["git", "init", "-q"], cwd=root, check=True, timeout=60)
        for config in [*root.glob("**/.gitignore"), *root.glob("**/.ignore")]:
            config.write_bytes(b"")
        if step == "strict":
            Path(root, "rasp.toml").write_text('preset = "strict"\n')
        environment = {
            **os.environ,
            "RASP_NO_CACHE": "1",
            "NO_COLOR": "1",
            "RASP_OFFLINE": "1",
        }
        environment.pop("GITHUB_ACTIONS", None)
        try:
            done = subprocess.run(
                [rasp, *COMMANDS[step]],
                cwd=root,
                capture_output=True,
                timeout=900,
                env=environment,
                check=False,
            )
            code = done.returncode
        except subprocess.TimeoutExpired:
            code = "timeout"
        changed, verdicts = judge(step, root, source, tools)
        diffs = {}
        for rel, found in verdicts.items():
            if set(found) - {"same"} and Path(root, rel).exists():
                before = (
                    Path(source, rel)
                    .read_bytes()
                    .decode("utf-8", "replace")
                    .split("\n")
                )
                after = (
                    Path(root, rel).read_bytes().decode("utf-8", "replace").split("\n")
                )
                pairs = zip(before, after, strict=False)
                diffs[rel] = [pair for pair in pairs if pair[0] != pair[1]][:2]
    return {
        "project": name,
        "step": step,
        "exit": code,
        "changed": len(changed),
        "verdicts": verdicts,
        "diffs": diffs,
    }


def prepare(tools):
    tools.mkdir(parents=True, exist_ok=True)
    if not (tools / "go-tokens").exists():
        subprocess.run(
            ["go", "build", "-o", tools / "go-tokens", HERE / "tokens.go"],
            check=True,
            timeout=300,
        )
    if not (tools / "node_modules/typescript/package.json").exists():
        subprocess.run(
            [
                "npm",
                "install",
                "--prefix",
                tools,
                "--no-audit",
                "--no-fund",
                "--ignore-scripts",
                "typescript@5.9.3",
            ],
            check=True,
            timeout=300,
        )


def main():
    parser = argparse.ArgumentParser(
        description="Prove that no fixing command damages a file of a real project"
    )
    parser.add_argument("corpus", type=Path)
    parser.add_argument("--rasp", default="rasp")
    parser.add_argument("--work", type=Path, default=Path(tempfile.gettempdir()))
    parser.add_argument("--tools", type=Path, default=Path.home() / "fix-safety-tools")
    parser.add_argument("--steps", default=",".join(COMMANDS))
    parser.add_argument("--projects", default="")
    parser.add_argument("--most-files", type=int, default=10**8)
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--out", type=Path, default=Path("fix-safety.json"))
    options = parser.parse_args()
    prepare(options.tools)
    wanted = re.compile(options.projects)
    sources = []
    for path in sorted(options.corpus.iterdir()):
        if (
            path.is_dir()
            and wanted.search(path.name)
            and sum(1 for _ in itertools.islice(files(path), options.most_files + 1))
            <= options.most_files
        ):
            sources.append(path)
    jobs = [
        (source, step, options.rasp, options.work, options.tools)
        for source in sources
        for step in options.steps.split(",")
    ]
    results = []
    with concurrent.futures.ProcessPoolExecutor(options.jobs) as pool:
        for future in concurrent.futures.as_completed(
            [pool.submit(project, job) for job in jobs]
        ):
            results.append(future.result())
            options.out.write_text(json.dumps(results, indent=1))
    totals = {}
    for result in results:
        counts = totals.setdefault(result["step"], Counter())
        counts["projects"] += 1
        counts["files changed"] += result["changed"]
        counts[f"exit {result['exit']}"] += 1
        for found in result["verdicts"].values():
            counts.update(set(found))
    for step, counts in sorted(totals.items()):
        print(step, dict(sorted(counts.items())))
    return 0


if __name__ == "__main__":
    sys.exit(main())
