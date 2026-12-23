#!/usr/bin/env python3
import argparse
import collections
import concurrent.futures
import json
import os
import pathlib
import random
import re
import shutil
import subprocess
import sys
import time
import zipfile

HERE = pathlib.Path(__file__).resolve().parent
CORPUS = HERE / "infra-corpus.json"
MIRROR = "https://proxy.golang.org"
TERRAFORM = re.compile(r"(\.tf|\.tfvars|\.tf(?:test|mock|query)\.hcl)$")
LINTED = re.compile(r"(\.tf|\.tf\.json)$")
KEEP = {
    "terraform": re.compile(
        r"(\.tf|\.tfvars|\.tf\.json|\.tfvars\.json|\.tf(?:test|mock|query)\.hcl|/\.tflint\.hcl|/\.tflint\.json)$"
    ),
    "protobuf": re.compile(
        r"(\.proto|/buf\.yaml|/buf\.work\.yaml|/buf\.mod|/buf\.lock)$"
    ),
}
BUF_CONFIGS = ("buf.yaml", "buf.work.yaml", "buf.mod")
MAX_FILE = 16 * 1024 * 1024
SETTINGS = """[files]
vendored = true

[lint.terraform]
skip_plugins = true

[lint.protobuf]
skip_plugins = true
"""


def corpus():
    return [
        {"kind": kind, "module": module, "version": version}
        for kind, modules in json.loads(CORPUS.read_text()).items()
        for module, version in modules.items()
    ]


def run(args, cwd, seconds, **env):
    try:
        return subprocess.run(
            [str(arg) for arg in args],
            cwd=cwd,
            capture_output=True,
            timeout=seconds,
            env={**os.environ, **{key: str(value) for key, value in env.items()}},
        )
    except subprocess.TimeoutExpired:
        return None


def escaped(module):
    return re.sub("[A-Z]", lambda found: "!" + found[0].lower(), module)


def fetch(entry, work):
    name = entry["module"].replace("/", "__")
    folder = work / entry["kind"] / name
    source = folder / "source"
    if (folder / "ready").exists():
        return folder
    shutil.rmtree(folder, ignore_errors=True)
    source.mkdir(parents=True)
    archive = folder / "module.zip"
    url = f"{MIRROR}/{escaped(entry['module'])}/@v/{escaped(entry['version'])}.zip"
    got = run(
        ["curl", "-sSfL", "--retry", "3", "--max-time", "90", "-o", archive, url],
        folder,
        300,
    )
    if got is None or got.returncode:
        raise RuntimeError(f"cannot download {url}")
    prefix = f"{entry['module']}@{entry['version']}/"
    wanted = KEEP[entry["kind"]]
    with zipfile.ZipFile(archive) as files:
        for item in files.infolist():
            path = item.filename.removeprefix(prefix)
            parts = pathlib.PurePosixPath(path).parts
            if (
                not wanted.search("/" + path)
                or item.file_size > MAX_FILE
                or ".." in parts
            ):
                continue
            target = source / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(files.read(item))
    archive.unlink()
    (folder / "ready").touch()
    return folder


def files_of(root, pattern):
    return {
        path.relative_to(root).as_posix(): path
        for path in sorted(root.rglob("*"))
        if path.is_file() and pattern.search(path.name)
    }


def official_format(kind, folder, tools):
    want = folder / "want"
    done = folder / "want.json"
    if done.exists():
        return want, json.loads(done.read_text())
    shutil.rmtree(want, ignore_errors=True)
    shutil.copytree(folder / "source", want)
    start = time.monotonic()
    if kind == "terraform":
        got = run(
            [tools["terraform"], "fmt", "-no-color", "-recursive", "."], want, 120
        )
        failed = got is None or got.returncode != 0
        files = files_of(want, TERRAFORM)
    else:
        for config in files_of(
            want, re.compile(r"^buf\.(yaml|work\.yaml|mod|lock)$")
        ).values():
            config.unlink()
        got = run([tools["buf"], "format", "-w", "."], want, 300)
        failed = got is None or got.returncode != 0
        files = files_of(want, re.compile(r"\.proto$"))
    seconds = time.monotonic() - start
    rejected = []
    if failed:
        for path, file in files.items():
            shutil.copyfile(folder / "source" / path, file)
            if kind == "terraform":
                got = run([tools["terraform"], "fmt", "-no-color", file], want, 20)
                failed = got is None or got.returncode != 0
            else:
                got = run([tools["buf"], "format", file], want, 60)
                failed = got is None or got.returncode != 0
                if not failed:
                    file.write_bytes(got.stdout)
            if failed:
                rejected.append(path)
    result = {"rejected": rejected, "seconds": seconds}
    done.write_text(json.dumps(result))
    return want, result


def without_plugins(text):
    return re.sub(r'(?ms)^plugin\s+"(?!terraform")[^"]+"\s*\{.*?^\}\n?', "", text)


def lint_roots(kind, folder):
    source = folder / "source"
    if kind == "terraform":
        for config in files_of(source, re.compile(r"^\.tflint\.hcl$")).values():
            text = config.read_text(errors="replace")
            config.write_text(without_plugins(text))
        return [source]
    for config in files_of(source, re.compile(r"^buf\.(yaml|mod)$")).values():
        text = config.read_text(errors="replace")
        config.write_text(
            re.sub(r"(?m)^deps:[ \t]*\n([ \t]*(-.*|#.*)?\n|[ \t]+.*\n)*", "", text)
        )
    for lock in files_of(source, re.compile(r"^buf\.lock$")).values():
        lock.unlink()
    configs = files_of(source, re.compile(r"^buf\.(yaml|work\.yaml|mod)$"))
    roots = sorted({path.parent for path in configs.values()})
    if any(
        not nearest(path, roots)
        for path in files_of(source, re.compile(r"\.proto$")).values()
    ):
        (source / "buf.yaml").write_text("version: v2\n")
        roots = [source, *roots]
    return roots


def nearest(path, roots):
    known = set(roots)
    return next((parent for parent in path.parents if parent in known), None)


def official_lint(kind, root, name, folder, tools, shared=True):
    done = folder / f"lint-{name}.json"
    if done.exists():
        return json.loads(done.read_text())
    start = time.monotonic()
    rows, reason = [], None
    if kind == "terraform":
        config = root / ".tflint.hcl"
        args = [tools["tflint"], "--recursive", "--format=json", "--force"]
        got = run(
            args + ([f"--config={config}"] if shared and config.exists() else []),
            root,
            300,
        )
        if got is None:
            reason = "timeout"
        else:
            try:
                report = json.loads(got.stdout)
            except ValueError:
                report, reason = {}, got.stderr.decode(errors="replace")[:300]
            for issue in report.get("issues", []):
                rows.append(
                    tflint_row(issue["range"], issue["rule"]["name"], issue["message"])
                )
            for error in report.get("errors", []):
                if error.get("range"):
                    rows.append(tflint_row(error["range"], "error", error["message"]))
                else:
                    rows.append(
                        [
                            "?" + module_of(error["message"]),
                            0,
                            0,
                            "error",
                            error["message"],
                        ]
                    )
    else:
        got = run([tools["buf"], "lint", "--error-format=json"], root, 300)
        if got is None:
            reason = "timeout"
        else:
            for line in got.stdout.decode(errors="replace").splitlines():
                if line.strip():
                    row = json.loads(line)
                    rows.append(
                        [
                            row.get("path", ""),
                            row.get("start_line", 1),
                            row.get("start_column", 1),
                            row["type"],
                            row["message"],
                        ]
                    )
            if got.returncode and not rows:
                reason = got.stderr.decode(errors="replace")[:300]
    result = {"rows": rows, "reason": reason, "seconds": time.monotonic() - start}
    done.write_text(json.dumps(result))
    return result


def module_of(message):
    found = re.match(r"Failed to run in ([^;]+);", message)
    return found[1] if found else ""


def compare_stops(official, rasp, failed, total, differences):
    texts = collections.defaultdict(str)
    for row in official:
        if row[0].startswith("?"):
            texts[row[0][1:].removeprefix(".")] += row[4]
    known = {row[0] for row in rasp if row[3] == "error"}
    for folder, text in sorted(texts.items()):
        here = [row for row in rasp if os.path.dirname(row[0]) == folder]
        named = {path for path in known if path in text}
        if "Failed to initialize plugins" in text:
            total["folders where tflint needs a download for its own rules"] += 1
        elif "Failed to load TFLint config" in text and any(
            ".tflint.hcl" in message for message in [*failed, *known]
        ):
            total["folders where both reject the configuration"] += 1
        elif not named and not any(row[3] == "error" for row in here):
            total["folders where only tflint has an error"] += 1
            differences.append(
                ["folders where only tflint has an error", folder, text[:300]]
            )
        for row in here:
            shown = os.path.basename(row[0])
            pattern = rf"{re.escape(shown)}(?::| line ){row[1]}\b"
            if row[3] == "error" and re.search(pattern, text):
                total["the error the official tool stops with"] += 1
            else:
                total["only rasp, where the official tool stops"] += 1
                differences.append(["only rasp, where the official tool stops", *row])


def places_in(rows):
    found = set()
    for row in rows:
        if row[0].startswith("?"):
            for path, line, column in re.findall(
                r"; (\S[^;:\n]*):(\d+),(\d+)-", row[4]
            ):
                found.add((path, int(line), int(column), "error", ""))
    return found


def tflint_row(place, rule, message):
    start = place["start"]
    return [
        place["filename"],
        max(start["line"], 1),
        max(start["column"], 1),
        rule,
        message,
    ]


def rasp_lint(kind, root, tools, more=""):
    settings = root / "rasp.toml"
    settings.write_text(SETTINGS + more)
    start = time.monotonic()
    got = run(
        [tools["rasp"], "lint", "--output-format", "json", "."],
        root,
        300,
        RASP_OFFLINE="1",
        RASP_CACHE_DIR=tools["cache"],
    )
    seconds = time.monotonic() - start
    settings.unlink()
    if got is None:
        return {"rows": [], "crash": "timeout", "failed": [], "seconds": seconds}
    try:
        report = json.loads(got.stdout) if got.returncode in (0, 1, 2) else None
    except ValueError:
        report = None
    if report is None:
        return {
            "rows": [],
            "failed": [],
            "crash": f"exit {got.returncode}: {got.stderr.decode(errors='replace')[-300:]}",
            "seconds": seconds,
        }
    family = "tflint/" if kind == "terraform" else "buf/"
    rows = [
        [
            row["path"],
            row["line"],
            row["column"],
            row["rule"].removeprefix(family),
            row["message"],
        ]
        for row in report["diagnostics"]
        if row["rule"].startswith(family)
    ]
    return {
        "rows": rows,
        "failed": [item["message"] for item in report["failed"]],
        "seconds": seconds,
    }


def rasp_format(kind, folder, tools):
    got_folder = folder / "got"
    shutil.rmtree(got_folder, ignore_errors=True)
    shutil.copytree(folder / "source", got_folder)
    pattern = TERRAFORM if kind == "terraform" else re.compile(r"\.proto$")
    paths = [folder_path for folder_path in files_of(got_folder, pattern)]
    if not paths:
        return got_folder, {"rejected": [], "seconds": 0.0, "unstable": []}
    (got_folder / "rasp.toml").write_text(SETTINGS)
    command = [tools["rasp"], "fmt", "--no-cache", "."]
    env = {"RASP_OFFLINE": "1", "RASP_CACHE_DIR": tools["cache"]}
    start = time.monotonic()
    first = run(command, got_folder, 300, **env)
    seconds = time.monotonic() - start
    before = {path: (got_folder / path).read_bytes() for path in paths}
    if first is None:
        return got_folder, {
            "rejected": {},
            "seconds": seconds,
            "unstable": [],
            "crash": "timeout",
        }
    second = run(command, got_folder, 300, **env)
    unstable = [
        path for path in paths if (got_folder / path).read_bytes() != before[path]
    ]
    if second is None or second.returncode != first.returncode:
        unstable.append("the exit code")
    shown = (first.stdout + first.stderr).decode(errors="replace")
    known = set(paths)
    places = {
        path: [int(line or 0), int(column or 0)]
        for path, line, column in re.findall(
            r"(?m)^failed (.+?)  (?:(\d+):(\d+): )?", shown
        )
    }
    rejected = {path: place for path, place in places.items() if path in known}
    for path in re.findall(
        r"(?m)^warning: (.+?) could not be read as UTF-8 text", shown
    ):
        rejected.setdefault(path, [0, 0])
    result = {"rejected": rejected, "seconds": seconds, "unstable": unstable}
    if first.returncode not in (0, 1, 2):
        result["crash"] = f"exit {first.returncode}"
    return got_folder, result


def syntax_error(path, place, folder, tools):
    got = run(
        [
            tools["buf"],
            "build",
            folder / "source" / path,
            "--error-format=json",
            "-o",
            os.devnull,
        ],
        folder,
        60,
    )
    rows = [
        json.loads(line)
        for line in got.stderr.decode(errors="replace").splitlines()
        if line.startswith("{")
    ]
    return any(
        [row.get("start_line", 1), row.get("start_column", 1)] == place for row in rows
    )


def without_labels(line):
    if not re.match(rb"\s*[\w-]+\s.*\{\s*\}?\s*$", line):
        return line
    line = re.sub(rb"/\*.*?\*/", b"", line)
    return re.sub(rb"\s+", b" ", re.sub(rb'"[^"]*[%$][^"]*"', b"", line))


def only_loses_labels(want, got):
    want, got = want.split(b"\n"), got.split(b"\n")
    return len(want) == len(got) and all(
        left == right or without_labels(left) == without_labels(right)
        for left, right in zip(want, got)
    )


def cause_of(kind, path, folder, want, got, tools):
    if (got / path).read_bytes() == (folder / "source" / path).read_bytes():
        run(
            [tools["rasp"], "fmt", "--no-cache", path],
            got,
            60,
            RASP_OFFLINE="1",
            RASP_CACHE_DIR=tools["cache"],
        )
        if (want / path).read_bytes() == (got / path).read_bytes():
            return "identical when named, in a folder or with a name that rasp skips"
    if kind == "terraform" and only_loses_labels(
        (want / path).read_bytes(), (got / path).read_bytes()
    ):
        return "terraform fmt deletes a label with % or $, or a comment before a label"
    again = folder / "again" / path
    again.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(want / path, again)
    for _ in range(4):
        if kind == "terraform":
            run([tools["terraform"], "fmt", "-no-color", again], folder, 60)
        else:
            run([tools["buf"], "format", "-w", again], folder, 60)
        if again.read_bytes() == (got / path).read_bytes():
            return "the official tool needs more runs for the same result"
    return "different"


def compare_format(kind, folder, tools, report):
    want, official = official_format(kind, folder, tools)
    got, rasp = rasp_format(kind, folder, tools)
    pattern = TERRAFORM if kind == "terraform" else re.compile(r"\.proto$")
    counts, differences = collections.Counter(), []
    for path in files_of(folder / "source", pattern):
        reject = (path in official["rejected"], path in rasp["rejected"])
        if all(reject):
            counts["both reject"] += 1
        elif any(reject):
            kind_of = (
                "only the official tool rejects" if reject[0] else "only rasp rejects"
            )
            if (
                reject[1]
                and kind == "protobuf"
                and syntax_error(path, rasp["rejected"][path], folder, tools)
            ):
                counts[
                    "only rasp rejects, buf build names an error at the same place"
                ] += 1
                continue
            counts[kind_of] += 1
            differences.append([kind_of, path])
        elif (want / path).read_bytes() == (got / path).read_bytes():
            counts["identical"] += 1
        else:
            cause = cause_of(kind, path, folder, want, got, tools)
            counts[cause] += 1
            if cause == "different":
                differences.append([cause, path])
    differences += [["unstable", path] for path in rasp["unstable"]]
    if "crash" in rasp:
        counts["rasp crashes"] += 1
        differences.append(["rasp crashes", rasp["crash"]])
    counts["unstable"] += len(rasp["unstable"])
    report["format"] = {
        "counts": counts,
        "differences": differences,
        "seconds": [official["seconds"], rasp["seconds"]],
    }


def compare_lint(kind, folder, tools, report):
    total, differences = collections.Counter(), []
    source = folder / "source"
    roots = lint_roots(kind, folder)
    rasp = rasp_lint(kind, source, tools)
    seconds = [0.0, rasp["seconds"]]
    owned = collections.defaultdict(list)
    for row in rasp["rows"]:
        owned[nearest(source / row[0], roots)].append(row)
    for number, root in enumerate(roots):
        official = official_lint(kind, root, number, folder, tools)
        place = root.relative_to(source).as_posix()
        seconds[0] += official["seconds"]
        if official["reason"]:
            total["official tool stops"] += 1
            differences.append(["official tool stops", place, official["reason"]])
            continue
        own = {
            path.parent.relative_to(source).as_posix()
            for path in files_of(source, re.compile(r"^\.tflint\.(hcl|json)$")).values()
            if kind == "terraform" and path.parent != source
        }
        if own and (source / ".tflint.hcl").exists():
            nested = official_lint(kind, root, "own", folder, tools, shared=False)
            seconds[0] += nested["seconds"]
            if nested["reason"]:
                total["official tool stops"] += 1
                differences.append(["official tool stops", place, nested["reason"]])
                continue

            def has_own(row):
                return (
                    row[0][1:] if row[0].startswith("?") else os.path.dirname(row[0])
                ) in own

            official["rows"] = [row for row in official["rows"] if not has_own(row)]
            official["rows"] += [row for row in nested["rows"] if has_own(row)]
        silent = {
            row[0][1:].removeprefix(".")
            for row in official["rows"]
            if row[0].startswith("?")
        }
        uncompiled = any(row[3] == "COMPILE" for row in official["rows"])
        total["folders where tflint stops"] += len(silent)
        wanted = [
            [os.path.relpath(root / row[0], source).replace(os.sep, "/"), *row[1:]]
            for row in official["rows"]
            if not row[0].startswith("?")
            and nearest(pathlib.Path(os.path.normpath(root / row[0])), roots) == root
        ]

        if silent:
            compare_stops(
                official["rows"], owned[root], rasp["failed"], total, differences
            )

        def keys(rows):
            return {
                (*row[:4], row[4] if kind == "protobuf" else ""): row[4]
                for row in rows
                if os.path.dirname(row[0]) not in silent
            }

        want, got = keys(wanted), keys(owned[root])
        for key in places_in(official["rows"]) & (got.keys() - want.keys()):
            want[key] = ""
        more = (
            "only rasp, where buf stops at a compile error"
            if uncompiled
            else "only rasp"
        )
        total["identical"] += len(want.keys() & got.keys())
        total["only official"] += len(want.keys() - got.keys())
        total[more] += len(got.keys() - want.keys())
        differences += [
            ["only official", place, *key[:4], want[key]]
            for key in sorted(want.keys() - got.keys())
        ]
        differences += [
            [more, place, *key[:4], got[key]]
            for key in sorted(got.keys() - want.keys())
        ]
    if "crash" in rasp:
        total["rasp crashes"] += 1
        differences.append(["rasp crashes", ".", rasp["crash"]])
    mine = "tflint" if kind == "terraform" else "buf"
    lost = [message for message in rasp["failed"] if mine in message]
    total["files rasp names as not checked"] += len(lost)
    differences += [
        ["files rasp names as not checked", ".", message] for message in lost
    ]
    report["lint"] = {"counts": total, "differences": differences, "seconds": seconds}


PIECE = re.compile(r"\w+|\s+|[^\w\s]")
EXTRA = {
    "terraform": [
        "/* c */",
        "# c\n",
        "// c\n",
        "\n",
        "\t",
        "{",
        "}",
        "(",
        ")",
        "[",
        "]",
        '"',
        "${",
        "%{",
        ",",
        "=",
        "null",
        "0",
        "\r\n",
    ],
    "protobuf": [
        "/* c */",
        "// c\n",
        "\n",
        "\t",
        "{",
        "}",
        "(",
        ")",
        "[",
        "]",
        '"',
        ";",
        ",",
        "=",
        "option",
        "0",
        "\r\n",
    ],
}


def changed(text, extra, chance):
    pieces = PIECE.findall(text)
    for _ in range(chance.randint(1, 4)):
        if not pieces:
            break
        at = chance.randrange(len(pieces))
        action = chance.randrange(5)
        if action == 0:
            del pieces[at]
        elif action == 1:
            pieces.insert(at, pieces[at])
        elif action == 2:
            pieces.insert(at, chance.choice(extra))
        elif action == 3:
            other = chance.randrange(len(pieces))
            pieces[at], pieces[other] = pieces[other], pieces[at]
        else:
            pieces.insert(at, chance.choice(pieces))
    return "".join(pieces)


def random_repository(entry, work):
    kind, seed, count = entry["kind"], entry["seed"], entry["count"]
    folder = work / "random" / f"{kind}-{seed}-{count}"
    if (folder / "ready").exists():
        return folder
    shutil.rmtree(folder, ignore_errors=True)
    chance = random.Random(f"{kind}-{seed}")
    ending = "tf" if kind == "terraform" else "proto"
    known = [item for item in corpus() if item["kind"] == kind]
    done = 0
    while done < count:
        source = fetch(chance.choice(known), work) / "source"
        files = [
            path
            for path in sorted(source.rglob(f"*.{ending}"))
            if path.stat().st_size < 20000
        ]
        if not files:
            continue
        try:
            text = chance.choice(files).read_bytes().decode()
        except UnicodeDecodeError:
            continue
        target = folder / "source" / f"case{done:05}"
        target.mkdir(parents=True)
        (target / f"main.{ending}").write_bytes(
            changed(text, EXTRA[kind], chance).encode()
        )
        if kind == "protobuf":
            (target / "buf.yaml").write_text("version: v2\n")
        done += 1
    (folder / "ready").touch()
    return folder


CATEGORIES = ("FILE", "PACKAGE", "WIRE_JSON", "WIRE")
FIELD = re.compile(
    r"^(\s*)((?:repeated|optional|required)\s+)?(map\s*<[^>]*>|\.?[A-Za-z_][\w.]*)\s+(\w+)\s*=\s*(\d+)\s*(\[[^\[\]]*\])?\s*;(.*)$"
)
VALUE = re.compile(r"^(\s*)([A-Za-z_]\w*)\s*=\s*(-?\d+)\s*(\[[^\[\]]*\])?\s*;(.*)$")
RPC = re.compile(
    r"^(\s*)rpc\s+(\w+)\s*\(\s*(stream\s+)?([\w.]+)\s*\)\s*returns\s*\(\s*(stream\s+)?([\w.]+)\s*\)(.*)$"
)
OPENING = re.compile(r"^\s*(message|enum|service|oneof|extend)\s+([\w.]+)\s*\{(.*)$")
SCALARS = [
    "int32",
    "int64",
    "uint32",
    "uint64",
    "sint32",
    "sint64",
    "fixed32",
    "fixed64",
    "sfixed32",
    "sfixed64",
    "bool",
    "string",
    "bytes",
    "double",
    "float",
]
NOT_TYPES = {
    "option",
    "reserved",
    "extensions",
    "package",
    "import",
    "syntax",
    "return",
}
FILE_TEXTS = [
    "go_package",
    "java_package",
    "java_outer_classname",
    "csharp_namespace",
    "objc_class_prefix",
    "php_class_prefix",
    "php_namespace",
    "php_metadata_namespace",
    "ruby_package",
    "swift_prefix",
]
FILE_FLAGS = [
    "java_multiple_files",
    "cc_enable_arenas",
    "cc_generic_services",
    "java_generic_services",
    "py_generic_services",
    "java_string_check_utf8",
]


def places(lines):
    found, stack = collections.defaultdict(list), []
    for at, line in enumerate(lines):
        code = re.sub(r'//.*|"(?:[^"\\]|\\.)*"', "", line)
        opening = OPENING.match(line)
        kind = stack[-1][0] if stack else "file"
        if opening:
            stack.append((opening[1], opening[2], at))
            for _ in range(code.count("}")):
                if stack:
                    block = stack.pop()
                    found[block[0]].append((block[2], at, block[1]))
            continue
        if kind in ("message", "oneof", "extend") and (field := FIELD.match(line)):
            if field[3] not in NOT_TYPES:
                found["field"].append((at, kind))
        elif kind == "enum" and (value := VALUE.match(line)) and value[2] != "option":
            found["value"].append((at, stack[-1][2]))
        elif kind == "service" and RPC.match(line):
            end = at
            if "{" in code and code.count("{") != code.count("}"):
                stack.append(("call", "", at))
            found["rpc"].append((at, end))
            continue
        elif re.match(r"^\s*reserved\s.*;\s*$", line):
            found["reserved"].append(at)
        elif re.match(r"^\s*extensions\s.*;\s*$", line):
            found["extensions"].append(at)
        elif kind == "file" and re.match(r"^option\s+\w+\s*=.*;\s*$", line):
            found["option"].append(at)
        elif kind == "file" and re.match(r"^package\s+[\w.]+\s*;", line):
            found["package"].append(at)
        elif kind == "file" and re.match(r"^(syntax|edition)\s*=", line):
            found["syntax"].append(at)
        for _ in range(code.count("{")):
            stack.append(("other", "", at))
        for _ in range(code.count("}")):
            if stack:
                block = stack.pop()
                if block[0] != "other":
                    found[block[0]].append((block[2], at, block[1]))
    return found


def with_option(options, text):
    if options:
        return options[:-1].rstrip() + ", " + text + "]"
    return f"[{text}]"


def change_field(lines, found, chance):
    at, _ = chance.choice(found["field"])
    space, label, ty, name, number, options, rest = FIELD.match(lines[at]).groups()
    label, options = label or "", options or ""
    action = chance.randrange(11)
    if action == 0:
        lines[at] = ""
        return
    if action == 1:
        name = chance.choice([name + "_old", "old_" + name, name.upper()])
    elif action == 2:
        number = str(chance.randrange(1000, 9000))
    elif action in (3, 4):
        ty = chance.choice(SCALARS)
    elif action == 5:
        same = {
            "string": "bytes",
            "bytes": "string",
            "int32": "int64",
            "int64": "int32",
        }
        ty = same.get(ty, "string")
    elif action == 6:
        label = chance.choice(["", "repeated ", "optional ", "required "])
    elif action == 7:
        options = with_option(options, f'json_name = "{name}Old"')
    elif action == 8:
        extra = [
            "jstype = JS_STRING",
            "ctype = CORD",
            "deprecated = true",
            "default = 1",
        ]
        options = with_option(options, chance.choice(extra))
    else:
        number_of_more = chance.randrange(9000, 18000)
        more = chance.choice(SCALARS)
        lines.insert(
            at + 1, f"{space}{label}{more} removed_{name} = {number_of_more};\n"
        )
        return
    lines[at] = f"{space}{label}{ty} {name} = {number} {options};{rest}\n"


def change_value(lines, found, chance):
    at, start = chance.choice(found["value"])
    space, name, number, options, rest = VALUE.match(lines[at]).groups()
    action = chance.randrange(6)
    if action == 0:
        lines[at] = ""
    elif action == 1:
        lines[at] = f"{space}{name}_OLD = {number} {options or ''};{rest}\n"
    elif action == 2:
        number = chance.randrange(1000, 9000)
        lines[at] = f"{space}{name} = {number} {options or ''};{rest}\n"
    elif action == 3:
        lines.insert(at + 1, f"{space}{name}_ALIAS = {number};\n")
        lines.insert(start + 1, f"{space}option allow_alias = true;\n")
    else:
        number = chance.randrange(9000, 18000)
        lines.insert(at + 1, f"{space}{name}_REMOVED = {number};\n")


def change_rpc(lines, found, chance):
    at, _ = chance.choice(found["rpc"])
    space, name, asks, request, answers, response, rest = RPC.match(lines[at]).groups()
    action = chance.randrange(7)
    if action == 0:
        name += "Old"
    elif action == 1:
        asks = "" if asks else "stream "
    elif action == 2:
        answers = "" if answers else "stream "
    elif action == 3:
        request, response = response, request
    elif action == 4:
        response = request
    elif action == 5 and rest.strip() == ";":
        rest = " { option idempotency_level = IDEMPOTENT; }"
    else:
        lines.insert(at, f"{space}rpc Removed{name}({request}) returns ({response});\n")
        return
    lines[at] = (
        f"{space}rpc {name}({asks or ''}{request}) returns ({answers or ''}{response}){rest}\n"
    )


def change_block(lines, found, chance):
    kind = chance.choice(
        [kind for kind in ("message", "enum", "service", "oneof") if found[kind]]
    )
    start, end, name = chance.choice(found[kind])
    action = chance.randrange(5)
    if action == 0:
        del lines[start : end + 1]
    elif action == 1:
        for at, line in enumerate(lines):
            lines[at] = re.sub(rf"\b{re.escape(name)}\b", name + "Old", line)
    elif action == 2 and kind in ("message", "enum"):
        low = chance.randrange(20000, 30000)
        more = [
            f"reserved {low}, {low + 5} to {low + 9};\n",
            'reserved "gone", "lost";\n',
        ]
        if chance.randrange(4) == 0:
            more = [f"reserved {low} to max;\n"]
        lines.insert(start + 1, chance.choice(more))
    elif action == 3 and kind == "message":
        low = chance.randrange(20000, 30000)
        lines.insert(start + 1, f"extensions {low} to {low + 9};\n")
    elif action == 4 and kind == "oneof":
        lines[start] = lines[end] = ""
    elif kind != "oneof":
        inside = {
            "message": "message Inner { string a = 1; } string a = 1; map<string, Inner> b = 2;",
            "enum": f"REMOVED_{name.upper()} = 0;",
            "service": "",
        }
        lines.insert(start, f"{kind} Removed{name} {{ {inside[kind]} }}\n")


def change_file(lines, found, chance):
    action = chance.randrange(5)
    if action == 0 and found["option"]:
        lines[chance.choice(found["option"])] = ""
    elif action == 1 and found["package"]:
        at = chance.choice(found["package"])
        lines[at] = re.sub(r"package\s+([\w.]+)", r"package \1.old", lines[at])
    elif action == 2 and found["syntax"]:
        at = chance.choice(found["syntax"])
        lines[at] = re.sub('"proto3"', '"proto2"', lines[at])
    elif found["syntax"]:
        at = chance.choice(found["package"] or found["syntax"])
        name = chance.choice([*FILE_TEXTS, *FILE_FLAGS, "optimize_for"])
        value = '"old"' if name in FILE_TEXTS else "true"
        value = "CODE_SIZE" if name == "optimize_for" else value
        for old in found["option"]:
            if re.match(rf"option\s+{name}\b", lines[old]):
                lines[old] = ""
        lines.insert(at + 1, f"option {name} = {value};\n")


def older(text, chance, most=5):
    lines = text.splitlines(keepends=True)
    changes = {
        "field": change_field,
        "value": change_value,
        "rpc": change_rpc,
        "message": change_block,
        "syntax": change_file,
    }
    weights = {"field": 8, "value": 4, "rpc": 4, "message": 5, "syntax": 2}
    for _ in range(chance.randint(1, most)):
        found = places(lines)
        ready = [kind for kind in changes if found[kind]]
        if not ready:
            break
        kind = chance.choices(ready, [weights[kind] for kind in ready])[0]
        if kind == "syntax" and chance.randrange(2) and found["reserved"]:
            lines[chance.choice(found["reserved"])] = ""
            continue
        changes[kind](lines, found, chance)
        lines = "".join(lines).splitlines(keepends=True)
    return "".join(lines)


def compile_errors(root, tools):
    got = run(
        [tools["buf"], "build", ".", "--error-format=json", "-o", os.devnull], root, 300
    )
    if got is None or not got.returncode:
        return None if got is None else []
    rows = [
        json.loads(line)
        for line in got.stderr.decode(errors="replace").splitlines()
        if line.startswith("{")
    ]
    return [row.get("path", "") for row in rows] or None


def make_older(new, old, roots, chance, tools):
    files = list(files_of(old, re.compile(r"\.proto$")))
    chosen = chance.sample(files, min(len(files), max(4, min(60, len(files) // 5))))
    for path in chosen:
        try:
            text = (old / path).read_bytes().decode()
        except UnicodeDecodeError:
            continue
        (old / path).write_bytes(older(text, chance).encode())
        action = chance.randrange(12)
        if action == 0:
            (old / path).unlink()
        elif action == 1:
            moved = (old / path).with_name("old_" + pathlib.PurePosixPath(path).name)
            (old / path).rename(moved)
        elif action == 2:
            name = "removed_" + pathlib.PurePosixPath(path).name
            package = f"removed.v{chance.randrange(1, 9)}"
            extra = f'syntax = "proto3";\npackage {package};\nmessage Gone {{ string a = 1; }}\n'
            (old / path).with_name(name).write_text(extra)
    for root in roots:
        folder = old / root.relative_to(new)
        for turn in range(12):
            broken = compile_errors(folder, tools)
            if broken == []:
                break
            for path in sorted(broken or files_of(folder, re.compile(r"\.proto$"))):
                here = folder / path
                source = new / here.relative_to(old)
                if not source.exists():
                    here.unlink(missing_ok=True)
                    continue
                here.parent.mkdir(parents=True, exist_ok=True)
                here.with_name("old_" + here.name).unlink(missing_ok=True)
                text = source.read_bytes().decode(errors="replace")
                if turn < 5:
                    text = older(text, chance, 1)
                here.write_bytes(text.encode() if turn < 5 else source.read_bytes())


def module_roots(source):
    protos = files_of(source, re.compile(r"\.proto$")).values()
    configs = files_of(source, re.compile(r"^buf\.(yaml|work\.yaml|mod)$"))
    known = {path.parent for path in configs.values()}
    owners = {path: nearest(path, known) for path in protos}
    for path, owner in owners.items():
        if known and not owner:
            path.unlink()
    lint_roots("protobuf", source.parent)
    return sorted({owner for owner in owners.values() if owner} or {source})


def leave_out_broken(roots, tools):
    for root in roots:
        for _ in range(40):
            broken = compile_errors(root, tools)
            if not broken:
                break
            for path in set(broken):
                (root / path).unlink(missing_ok=True)


def set_category(root, category):
    for name in ("buf.yaml", "buf.mod"):
        config = root / name
        if not config.exists():
            continue
        text = config.read_text(errors="replace")
        text = re.sub(
            r"(?m)^breaking:.*\n(?:(?:[ \t]+.*|[ \t]*#.*|[ \t]*)\n)*", "", text + "\n"
        )
        config.write_text(f"{text}breaking:\n  use:\n    - {category}\n")


def git(folder, *args):
    settings = ["-c", "user.name=demo", "-c", "user.email=demo@example.com"]
    settings += ["-c", "core.autocrlf=false", "-c", "gc.auto=0"]
    got = run(["git", *settings, *args], folder, 300)
    if got is None or got.returncode:
        raise RuntimeError(f"git {args[0]} does not work in {folder}")


def breaking_folders(entry, work, tools):
    source = fetch(entry, work)
    folder = work / "breaking" / f"{entry['breaking']}" / source.name
    new, old = folder / "source", folder / "old"
    if not (folder / "ready").exists():
        shutil.rmtree(folder, ignore_errors=True)
        shutil.copytree(source / "source", new)
        roots = module_roots(new)
        leave_out_broken(roots, tools)
        shutil.copytree(new, old)
        chance = random.Random(f"{entry['breaking']}-{entry['module']}")
        make_older(new, old, roots, chance, tools)
        shutil.copytree(old, folder / "project")
        git(folder / "project", "init", "-q", "-b", "main")
        git(folder / "project", "add", "-A", "-f")
        git(
            folder / "project",
            "commit",
            "-q",
            "--no-verify",
            "--allow-empty",
            "-m",
            "old",
        )
        for path in files_of(folder / "project", KEEP_NAMES).values():
            if ".git" not in path.relative_to(folder / "project").parts:
                path.unlink()
        shutil.copytree(new, folder / "project", dirs_exist_ok=True)
        (folder / "ready").touch()
    return folder, module_roots(new)


ONLY_OFFICIAL = {
    "folders where only buf stops, at a limit of its own": re.compile(
        r"has a name conflict over google\.|MessageSet, which is a legacy|had no \.proto files"
    ),
    "folders where buf needs a plugin or policy that is not there": re.compile(
        r'plugin "|policy config "'
    ),
    "folders that buf accepts only in their workspace": re.compile(
        r"you must provide the workspace"
    ),
}
KEEP_NAMES = re.compile(r"\.proto$|^buf\.(yaml|work\.yaml|mod|lock)$")


def official_breaking(folder, root, number, category, tools):
    done = folder / f"breaking-{number}-{category}.json"
    if done.exists():
        return json.loads(done.read_text())
    place = root.relative_to(folder / "project")
    start = time.monotonic()
    got = run(
        [
            tools["buf"],
            "breaking",
            ".",
            "--against",
            folder / "old" / place,
            "--error-format=json",
        ],
        root,
        300,
    )
    rows, reason = [], None
    if got is None:
        reason = "timeout"
    else:
        for line in got.stdout.decode(errors="replace").splitlines():
            if line.strip():
                row = json.loads(line)
                start_of = (row.get("start_line", 1), row.get("start_column", 1))
                rows.append(
                    [row.get("path", ""), *start_of, row["type"], row["message"]]
                )
        if any(row[3] == "COMPILE" for row in rows):
            reason = "COMPILE " + next(row[4] for row in rows if row[3] == "COMPILE")
        elif got.returncode not in (0, 100):
            reason = got.stderr.decode(errors="replace")[:300]
    result = {"rows": rows, "reason": reason, "seconds": time.monotonic() - start}
    done.write_text(json.dumps(result))
    return result


def breaking_rules(tools):
    found = set()
    for version in ("v1beta1", "v1", "v2"):
        args = ["config", "ls-breaking-rules", "--version", version, "--format", "json"]
        got = run([tools["buf"], *args], tools["cache"].parent, 60)
        for line in got.stdout.decode().splitlines():
            found.add(json.loads(line)["id"])
    return found


def check_breaking(entry, work, tools):
    folder, roots = breaking_folders(entry, work, tools)
    project = folder / "project"
    roots = [project / root.relative_to(folder / "source") for root in roots]
    report = {"module": entry["module"], "kind": "protobuf", "breaking": {}}
    report["files"] = len(files_of(folder / "source", re.compile(r"\.proto$")))
    rules = breaking_rules(tools)
    for category in CATEGORIES:
        for root in roots:
            set_category(root, category)
        total, differences = collections.Counter(), []
        rasp = rasp_lint("protobuf", project, tools, 'against = "HEAD"\n')
        seconds = [0.0, rasp["seconds"]]
        owned = collections.defaultdict(set)
        for path, line, column, rule, message in rasp["rows"]:
            if rule in rules:
                owner = nearest(project / path, roots)
                shown = os.path.relpath(project / path, owner).replace(os.sep, "/")
                if (
                    rule in ("FILE_NO_DELETE", "PACKAGE_NO_DELETE")
                    or not (project / path).exists()
                ):
                    shown = ""
                owned[owner].add((shown, line, column, rule, message))
        officials = [
            official_breaking(folder, root, number, category, tools)
            for number, root in enumerate(roots)
        ]
        for root, official in zip(roots, officials, strict=True):
            seconds[0] += official["seconds"]
            place = root.relative_to(project).as_posix()
            name = "the project" if place == "." else place
            stops = [
                message
                for message in rasp["failed"]
                if message.startswith(
                    f"buf could not lint {name}: it cannot be compared"
                )
                or " timed out after " in message
                or " of memory" in message
            ]
            if official["reason"] or stops:
                both = official["reason"] and stops
                kind = "folders where both stop" if both else "folders where one stops"
                if not stops:
                    causes = ONLY_OFFICIAL.items()
                    reason = official["reason"]
                    kind = next(
                        (name for name, own in causes if own.search(reason)), kind
                    )
                total[kind] += 1
                if not both:
                    differences.append([kind, place, official["reason"], stops])
                continue
            total["folders compared"] += 1
            inside = {
                tuple(row)
                for other, result in zip(roots, officials, strict=True)
                if root in other.parents
                for row in result["rows"]
                if not row[0]
            }
            want = {
                tuple(row)
                for row in official["rows"]
                if (
                    nearest(pathlib.Path(os.path.normpath(root / row[0])), roots)
                    == root
                )
                or (not row[0] and tuple(row) not in inside)
            }
            got = owned[root]
            total["identical"] += len(want & got)
            total["only official"] += len(want - got)
            total["only rasp"] += len(got - want)
            differences += [
                ["only official", place, *row] for row in sorted(want - got)
            ]
            differences += [["only rasp", place, *row] for row in sorted(got - want)]
        if "crash" in rasp:
            total["rasp crashes"] += 1
            differences.append(["rasp crashes", ".", rasp["crash"]])
        report["breaking"][category] = {
            "counts": total,
            "differences": differences,
            "seconds": seconds,
        }
    return report


def check(entry, work, tools):
    if "breaking" in entry:
        return check_breaking(entry, work, tools)
    folder = random_repository(entry, work) if "seed" in entry else fetch(entry, work)
    report = {"module": entry["module"], "kind": entry["kind"]}
    pattern = LINTED if entry["kind"] == "terraform" else re.compile(r"\.proto$")
    report["files"] = len(files_of(folder / "source", pattern))
    compare_format(entry["kind"], folder, tools, report)
    compare_lint(entry["kind"], folder, tools, report)
    return report


def main():
    parser = argparse.ArgumentParser(
        description="Compare rasp with terraform fmt, tflint, buf format, buf lint and buf breaking on public repositories at pinned versions"
    )
    parser.add_argument(
        "work",
        type=pathlib.Path,
        help="folder for the repositories and the results of the official tools",
    )
    parser.add_argument(
        "--rasp", type=pathlib.Path, default=HERE.parent / "target/debug/rasp"
    )
    parser.add_argument("--kind", choices=["terraform", "protobuf"])
    parser.add_argument("--only", help="a part of the module path")
    parser.add_argument(
        "--shard", default="1/1", help="which part of the list to run, such as 2/8"
    )
    parser.add_argument(
        "--random",
        type=int,
        metavar="SEED",
        help="compare files of the repositories with random changes instead",
    )
    parser.add_argument(
        "--breaking",
        type=int,
        metavar="SEED",
        help="compare with buf breaking instead: each repository against an older state made with random changes",
    )
    parser.add_argument(
        "--count",
        type=int,
        default=200,
        help="how many changed files of each kind, or how many repositories with --breaking",
    )
    parser.add_argument("--jobs", type=int, default=os.cpu_count())
    parser.add_argument("--fetch", action="store_true", help="only download")
    parser.add_argument(
        "--report", type=pathlib.Path, help="where to write every difference as JSON"
    )
    options = parser.parse_args()
    tools = {
        name: pathlib.Path(
            os.environ.get(f"RASP_PARITY_{name.upper()}")
            or shutil.which(name)
            or sys.exit(f"set RASP_PARITY_{name.upper()}")
        ).resolve()
        for name in ("terraform", "tflint", "buf")
    }
    work = options.work.resolve()
    tools |= {"rasp": options.rasp.resolve(), "cache": work / "cache"}
    os.environ.update(
        {
            "CHECKPOINT_DISABLE": "1",
            "HOME": str(work / "home"),
            "XDG_CACHE_HOME": str(work / "home/cache"),
        }
    )
    (work / "home").mkdir(parents=True, exist_ok=True)
    entries = [
        entry
        for entry in corpus()
        if options.kind in (None, entry["kind"])
        and (options.only or "") in entry["module"]
    ]
    if options.random is not None:
        entries = [
            {
                "kind": kind,
                "module": f"{kind} files with random changes",
                "seed": options.random,
                "count": options.count,
            }
            for kind in ("terraform", "protobuf")
            if options.kind in (None, kind)
        ]
    if options.breaking is not None:
        entries = [entry for entry in entries if entry["kind"] == "protobuf"]
        random.Random(options.breaking).shuffle(entries)
        entries = [
            {**entry, "breaking": options.breaking}
            for entry in entries[: options.count]
        ]
    part, parts = map(int, options.shard.split("/"))
    entries = entries[part - 1 :: parts]
    job = (
        (lambda entry: fetch(entry, work))
        if options.fetch
        else (lambda entry: check(entry, work, tools))
    )
    reports, broken = [], []
    with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
        for entry, future in [(entry, pool.submit(job, entry)) for entry in entries]:
            try:
                reports.append(future.result())
            except Exception as error:
                broken.append(f"{entry['module']}: {error!r}")
    for line in broken:
        print(f"could not run {line}")
    if not options.fetch:
        summarize(reports)
        if options.report:
            options.report.write_text(json.dumps(reports, indent=1))
    return 1 if broken else 0


def summarize(reports):
    for kind in ("terraform", "protobuf"):
        chosen = [
            report
            for report in reports
            if report["kind"] == kind and (report["files"] or "breaking" not in report)
        ]
        if not chosen:
            continue
        print(
            f"{kind}: {len(chosen)} repositories, {sum(report['files'] for report in chosen)} linted files"
        )
        for part in chosen[0].get("breaking", ("format", "lint")):
            chosen_part = [report.get("breaking", report)[part] for report in chosen]
            total, seconds = collections.Counter(), [0.0, 0.0]
            for found in chosen_part:
                total.update(found["counts"])
                seconds = [a + b for a, b in zip(seconds, found["seconds"])]
            shown = ", ".join(
                f"{name} {count}" for name, count in sorted(total.items())
            )
            print(
                f"  {part}: {shown}; official {seconds[0]:.1f} s, rasp {seconds[1]:.1f} s"
            )
            for report, found in zip(chosen, chosen_part):
                for difference in found["differences"][:3]:
                    print(
                        f"    {report['module']}: {' | '.join(str(item)[:160] for item in difference)}"
                    )


if __name__ == "__main__":
    sys.exit(main())
