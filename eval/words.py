#!/usr/bin/env python3
import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from collections import Counter
from concurrent.futures import FIRST_COMPLETED, ProcessPoolExecutor, wait
from pathlib import Path

BATCH = 4000
BIGGEST = 400_000
RUN_LIMIT_S = 3600
SHOWN = 12

NUMBER = re.compile(r"\.?\d(?:[eE][+-](?=\d)|[\w.])*")
TOKEN = re.compile(r"(?P<number>\.?\d(?:[eE][+-](?=\d)|[\w.])*)|(?P<word>[\w$]+)|(?P<sign>\S)")

SCRIPT = "script"
STYLE = "style"
MARKUP = "markup"
PROSE = "prose"
DATA = "data"
TREE = "tree"
QUERY = "query"

LANGUAGES = {
    "js": (SCRIPT,),
    "jsx": (SCRIPT,),
    "mjs": (SCRIPT,),
    "cjs": (SCRIPT,),
    "ts": (SCRIPT,),
    "tsx": (SCRIPT,),
    "mts": (SCRIPT,),
    "cts": (SCRIPT,),
    "vue": (MARKUP, SCRIPT, STYLE),
    "svelte": (MARKUP, SCRIPT, STYLE),
    "astro": (MARKUP, SCRIPT, STYLE),
    "html": (MARKUP, SCRIPT, STYLE),
    "htm": (MARKUP, SCRIPT, STYLE),
    "xhtml": (MARKUP, SCRIPT, STYLE),
    "hbs": (MARKUP,),
    "handlebars": (MARKUP,),
    "css": (STYLE,),
    "scss": (STYLE,),
    "less": (STYLE,),
    "graphql": (QUERY,),
    "gql": (QUERY,),
    "json": (DATA,),
    "jsonc": (DATA,),
    "json5": (DATA,),
    "md": (PROSE,),
    "mdx": (PROSE, SCRIPT, MARKUP),
    "yaml": (TREE,),
    "yml": (TREE,),
}

ALLOWED_SIGNS = {
    SCRIPT: {
        "'\"`": "the style asks for one kind of quote",
        "\\": "a quote that no longer ends its string needs no backslash",
        ",;": "the style adds and removes commas and semicolons at ends",
        "(){}": "the style adds and removes brackets that change nothing",
        "|&": "a union that is broken over lines starts with its sign",
    },
    STYLE: {
        "'\"": "the style asks for one kind of quote",
        "\\": "a quote that no longer ends its string needs no backslash",
        ",;": "the last declaration of a block ends with a semicolon",
        "()": "the style removes brackets that change nothing",
        "+": "a number needs no plus sign in front",
    },
    MARKUP: {
        "'\"": "the style asks for one kind of quote",
        ",;": "code in an attribute follows the style of code",
        "(){}": "code in an attribute follows the style of code",
    },
    PROSE: {
        "*_": "the style asks for one sign for emphasis",
        "-+*": "the style asks for one sign for lists",
        "=#": "a heading with a line below becomes a heading with a sign in front",
        "\\": "a sign that could be read as markup is escaped, others are not",
        "|:-": "the columns of a table are as wide as their widest cell",
        "<>": "the address of a link stands in brackets only when it must",
        "`~": "the style asks for one sign for code",
        "\"'()": "the title of a link stands in one kind of quote",
    },
    DATA: {
        "'\"": "the style asks for one kind of quote",
        ",": "the style asks for no comma at the end",
    },
    TREE: {
        "'\"": "the style asks for one kind of quote",
        "\\": "a quote that no longer ends its string needs no backslash",
        ",": "a list that is broken over lines ends with a comma",
        "?": "a key needs its question mark only when it is long",
    },
    QUERY: {
        '"': "a description with three quotes may need only one line",
        ",": "commas mean nothing",
        "|&": "a union that is broken over lines starts with its sign",
        "{}": "a list without an entry needs no brackets",
    },
}


def tokens(text):
    words, signs = Counter(), Counter()
    for match in TOKEN.finditer(text):
        kind = match.lastgroup
        if kind == "sign":
            signs[match[0]] += 1
        else:
            words[match[0]] += 1
    return words, signs


def plain_number(word):
    word = word.lower().replace("+", "")
    if word.startswith(("0x", "0b", "0o")):
        return word
    match = re.match(r"(\d*)(?:\.(\d*))?(e-?\d+)?(.*)", word, re.DOTALL)
    whole, part, power, unit = match.groups()
    part = (part or "").rstrip("0")
    power = "" if power in ("e0", "e-0") else power or ""
    if not whole and not part and not unit:
        return word
    return f"{whole.lstrip('0') or '0'}{'.' if part else ''}{part}{power}{unit}"


def plain(word, parts):
    if SCRIPT in parts or STYLE in parts:
        if NUMBER.match(word):
            return plain_number(word)
    if STYLE in parts or MARKUP in parts:
        return word.lower()
    return word


def rest(before, after):
    return before - after, after - before


def explained(lost, gained, parts):
    def read(words):
        found = Counter()
        for word, count in words.items():
            found[plain(word, parts)] += count
        return found

    return rest(read(lost), read(gained))


def allowed_signs(parts):
    return {
        sign
        for part in parts
        for group in ALLOWED_SIGNS[part]
        for sign in group
    }


def without(counted, dropped):
    return Counter({key: count for key, count in counted.items() if key not in dropped})


def compare(before, after, extension):
    if before == after:
        return None
    parts = LANGUAGES[extension]
    words, signs = tokens(before)
    new_words, new_signs = tokens(after)
    lost, gained = explained(*rest(words, new_words), parts)
    lost_signs, gained_signs = rest(signs, new_signs)
    allowed = allowed_signs(parts)
    lost_signs = without(lost_signs, allowed)
    gained_signs = without(gained_signs, allowed)
    if not (lost or gained or lost_signs or gained_signs):
        return None
    return {
        "lost": dict(lost),
        "gained": dict(gained),
        "lost_signs": dict(lost_signs),
        "gained_signs": dict(gained_signs),
    }


MARK = "kq7mark"
MARKS = {
    SCRIPT: ("/* {} */", "// {}\n", " {} "),
    STYLE: ("/* {} */", "// {}\n", " {} "),
    MARKUP: ("<!-- {} -->", " {} ", "{{/* {} */}}"),
    PROSE: (" {} ", "<!-- {} -->", "\n{}\n"),
    DATA: ("/* {} */", "// {}\n"),
    TREE: (" # {}\n", " {} ", " !{} "),
    QUERY: ("# {}\n", " {} ", ' "{}" '),
}
TEMPLATE_MARKS = ("{{{{!-- {} --}}}}", "<!-- {} -->", " {} ")
LONGEST_SAMPLE = 3000


def marks_of(kind):
    if kind in ("hbs", "handlebars"):
        return TEMPLATE_MARKS
    return tuple(dict.fromkeys(mark for part in LANGUAGES[kind] for mark in MARKS[part]))


def places(text):
    found = {0, len(text)}
    for match in TOKEN.finditer(text):
        found.update(match.span())
    return sorted(found)


def marked(text, kind, most):
    where = places(text)
    if most and len(where) > most:
        where = [where[at * len(where) // most] for at in range(most)]
    for at in where:
        for mark in marks_of(kind):
            yield text[:at] + mark.format(MARK) + text[at:]


def extension(path):
    return path.suffix.lower().removeprefix(".")


def found_files(roots, languages):
    for root in roots:
        root = Path(root)
        if root.is_file():
            yield root
            continue
        for folder, folders, names in os.walk(root):
            folders[:] = sorted(name for name in folders if name != ".git")
            for name in sorted(names):
                path = Path(folder, name)
                if extension(path) in languages and not path.is_symlink():
                    yield path


def unique(paths):
    seen = set()
    for path in paths:
        try:
            if path.stat().st_size > BIGGEST:
                continue
            text = path.read_bytes()
        except OSError:
            continue
        key = hashlib.blake2b(text + extension(path).encode(), digest_size=12).digest()
        if text and key not in seen:
            seen.add(key)
            yield path


def whole_files(paths):
    for path in paths:
        yield str(path), extension(path), path


def marked_files(paths, most):
    for path in paths:
        text = path.read_bytes().decode("utf-8", "ignore")
        if len(text) > LONGEST_SAMPLE:
            continue
        for number, variant in enumerate(marked(text, extension(path), most)):
            yield f"{path} mark {number}", extension(path), variant.encode()


def batches(files):
    batch = []
    for file in files:
        batch.append(file)
        if len(batch) == BATCH:
            yield batch
            batch = []
    if batch:
        yield batch


def run_fmt(rasp, folder, threads):
    env = {
        **os.environ,
        "NO_COLOR": "1",
        "RASP_NO_CACHE": "1",
        "RASP_NO_DAEMON": "1",
        "RAYON_NUM_THREADS": str(threads),
    }
    result = subprocess.run(
        [rasp, "fmt", "."],
        cwd=folder,
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        timeout=RUN_LIMIT_S,
        check=False,
    )
    output = (result.stderr + result.stdout).decode("utf-8", "replace")
    if result.returncode not in (0, 1, 2) or "panicked at" in output:
        print(f"rasp ended with {result.returncode}: {output[-1500:]}", file=sys.stderr)


def check_batch(job):
    files, rasp, threads = job
    findings = []
    counts = Counter()
    with tempfile.TemporaryDirectory(prefix="rasp-words-") as scratch:
        copies = []
        for number, (name, kind, text) in enumerate(files):
            copy = Path(scratch, f"d{number % 64}", f"f{number}.{kind}")
            copy.parent.mkdir(exist_ok=True)
            before = text.read_bytes() if isinstance(text, Path) else text
            copy.write_bytes(before)
            copies.append((copy, name, kind, before))
        run_fmt(rasp, scratch, threads)
        for copy, name, kind, before in copies:
            counts[kind] += 1
            after = copy.read_bytes()
            if before == after:
                continue
            counts[f"{kind} changed"] += 1
            found = compare(
                before.decode("utf-8", "replace"), after.decode("utf-8", "replace"), kind
            )
            if found:
                sample = None if Path(name).is_file() else before.decode("utf-8", "replace")
                findings.append({"file": name, "text": sample, **found})
    return findings, counts


def checked(jobs, workers):
    with ProcessPoolExecutor(workers) as pool:
        running = set()
        for job in jobs:
            running.add(pool.submit(check_batch, job))
            if len(running) > workers:
                done, running = wait(running, return_when=FIRST_COMPLETED)
                yield from (one.result() for one in done)
        yield from (one.result() for one in running)


def short(counted):
    shown = [
        f"{key!r}" if count == 1 else f"{key!r} x{count}"
        for key, count in sorted(counted.items(), key=lambda item: -item[1])[:SHOWN]
    ]
    return " ".join(shown) + (" ..." if len(counted) > SHOWN else "")


def described(finding):
    parts = [
        f"{name.replace('_', ' ')} {short(finding[name])}"
        for name in ("lost", "gained", "lost_signs", "gained_signs")
        if finding[name]
    ]
    return f"{finding['file']}: {'; '.join(parts)}"


def main():
    parser = argparse.ArgumentParser(
        description="Compare the words, numbers, strings and comments of files before and after rasp fmt"
    )
    parser.add_argument("roots", nargs="+")
    parser.add_argument("--rasp", default="rasp")
    parser.add_argument("--only", help="extensions, separated by commas")
    parser.add_argument("--jobs", type=int, default=os.cpu_count())
    parser.add_argument(
        "--marks",
        type=int,
        metavar="PLACES",
        help="put a comment and a word at this many places of each small file, 0 for every place",
    )
    parser.add_argument("--json", help="write every finding to this file")
    args = parser.parse_args()
    languages = set(args.only.split(",")) if args.only else set(LANGUAGES)
    rasp = shutil.which(args.rasp) or sys.exit(f"{args.rasp} was not found")
    rasp = str(Path(rasp).resolve())
    paths = unique(found_files(args.roots, languages))
    files = whole_files(paths) if args.marks is None else marked_files(paths, args.marks)
    jobs = ((batch, rasp, 1) for batch in batches(files))
    findings, counts = [], Counter()
    for found, counted in checked(jobs, args.jobs):
        findings.extend(found)
        counts.update(counted)
    for finding in findings:
        print(described(finding))
    files = sum(count for key, count in counts.items() if " " not in key)
    print(
        f"{files} files, {sum(counts.values()) - files} changed, {len(findings)} with a difference",
        file=sys.stderr,
    )
    if args.json:
        Path(args.json).write_text(json.dumps({"counts": counts, "findings": findings}))
    return bool(findings)


if __name__ == "__main__":
    sys.exit(main())
