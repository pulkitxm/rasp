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
import threading
import time
import zipfile

HERE = pathlib.Path(__file__).resolve().parent
CORPUS = HERE / "infra-corpus.json"
MIRROR = "https://proxy.golang.org"
RAW = "https://raw.githubusercontent.com"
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
        if kind in KEEP
        for module, version in modules.items()
    ]


def history():
    return [
        {"kind": "protobuf", "module": module, "old": old, "new": new, "breaking": True}
        for module, (old, new) in json.loads(CORPUS.read_text())["history"].items()
    ]


def run(args, cwd, seconds, **env):
    try:
        return subprocess.run(
            [str(arg) for arg in args],
            cwd=cwd,
            capture_output=True,
            timeout=seconds,
            env={**os.environ, **{key: str(value) for key, value in env.items()}},
            check=False,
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

            def has_own(row, own=own):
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

        def keys(rows, silent=silent):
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
OLDER = {"branch": "older", "tag": "older-tag", "folder": "../old"}


SHARED = {
    "amino/": "cosmos/cosmos-sdk/v0.50.13/proto/amino/",
    "buf/validate/": "bufbuild/protovalidate/v0.10.7/proto/protovalidate/buf/validate/",
    "cosmos/ics23/": "cosmos/ics23/787aaf9287086f1b6277b342705bdae46eda146b/proto/cosmos/ics23/",
    "cosmos_proto/": "cosmos/cosmos-proto/3e53812559a5f89540930b1a40f16266a73ce1c9/proto/cosmos_proto/",
    "github.com/gogo/protobuf/gogoproto/": "gogo/protobuf/v1.3.2/gogoproto/",
    "gogoproto/": "gogo/protobuf/v1.3.2/gogoproto/",
    "google/api/": "googleapis/googleapis/53f74ec4ed5e9398c6cf5d46bf1ce9f604a59d13/google/api/",
    "google/longrunning/": "googleapis/googleapis/53f74ec4ed5e9398c6cf5d46bf1ce9f604a59d13/google/longrunning/",
    "google/rpc/": "googleapis/googleapis/53f74ec4ed5e9398c6cf5d46bf1ce9f604a59d13/google/rpc/",
    "google/type/": "googleapis/googleapis/53f74ec4ed5e9398c6cf5d46bf1ce9f604a59d13/google/type/",
    "k8s.io/api/": "kubernetes/api/v0.31.0/",
    "k8s.io/apimachinery/": "kubernetes/apimachinery/v0.31.0/",
    "opencensus/": "census-instrumentation/opencensus-proto/1664cc961550be8f3058ddd29390350242f44f1f/src/opencensus/",
    "opentelemetry/": "open-telemetry/opentelemetry-proto/v1.3.2/opentelemetry/",
    "protoc-gen-openapiv2/": "grpc-ecosystem/grpc-gateway/v2.20.0/protoc-gen-openapiv2/",
    "tendermint/": "tendermint/tendermint/v0.34.24/proto/tendermint/",
    "udpa/": "cncf/xds/4d933fe32d2f72a919861d907d11184ca90a9b37/udpa/",
    "validate/": "envoyproxy/protoc-gen-validate/v1.2.1/validate/",
    "xds/": "cncf/xds/4d933fe32d2f72a919861d907d11184ca90a9b37/xds/",
}
IMPORT = re.compile(r'import\s+(?:public\s+|weak\s+)?"([^"]+)"')


def compile_errors(root, tools):
    got = run(
        [tools["buf"], "build", ".", "--error-format=json", "-o", os.devnull], root, 300
    )
    if got is None or not got.returncode:
        return []
    lines = got.stderr.decode(errors="replace").splitlines()
    rows = [json.loads(line) for line in lines if line.startswith("{")]
    return [
        (row.get("path", ""), row.get("start_line", 1), row["message"]) for row in rows
    ]


def missing_import(root, path, line, message):
    if message != "imported file does not exist":
        return None
    lines = (root / path).read_text(errors="replace").splitlines()
    found = IMPORT.search(lines[line - 1])
    return found and found[1]


def add_shared(root, path, name, tools):
    prefix = next((prefix for prefix in SHARED if name.startswith(prefix)), None)
    if prefix is None:
        return None
    kept = tools["cache"].parent / "shared" / name
    if not kept.exists():
        address = f"{RAW}/{SHARED[prefix]}{name.removeprefix(prefix)}"
        got = run(["curl", "-sSfL", "--retry", "4", address], root, 120)
        if got is None or got.returncode:
            return None
        kept.parent.mkdir(parents=True, exist_ok=True)
        part = kept.with_name(f"{kept.name}-{threading.get_ident()}")
        part.write_bytes(got.stdout)
        part.replace(kept)
    paths = []
    for config in BUF_CONFIGS:
        if (root / config).exists():
            text = (root / config).read_text(errors="replace")
            paths += re.findall(r"(?m)^\s*-\s+(?:path:\s*)?([\w./-]+)\s*$", text)
    inside = [part for part in paths if path.startswith(f"{part.rstrip('/')}/")]
    target = root / max(inside, key=len, default=".") / name
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(kept, target)
    return target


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
    for root in roots * 2:
        added = {}
        for turn in range(60):
            errors = compile_errors(root, tools)
            if not errors:
                break
            missing = [
                (path, missing_import(root, path, line, message))
                for path, line, message in errors
            ]
            lost = set()
            for path, name in missing:
                target = name and add_shared(root, path, name, tools)
                if name and (not target or added.setdefault(target, turn) != turn):
                    lost.add(path)
            if not any(name for _, name in missing):
                lost = {path for path, _ in missing if path}
            for path in lost:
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


def only_protobuf(source):
    for path in sorted(source.rglob("*"), reverse=True):
        inside = path.relative_to(source).parts
        if inside[0] == ".git":
            continue
        is_hidden = any(part.startswith(".") for part in inside)
        is_file = path.is_symlink() or not path.is_dir()
        is_wanted = KEEP["protobuf"].search(f"/{path.name}") and not path.is_symlink()
        if is_file and (is_hidden or not is_wanted):
            path.unlink()


def breaking_folders(entry, work, tools):
    folder = work / "history" / entry["module"].replace("/", "_")
    source, old = folder / "source", folder / "old"
    if not (folder / "ready").exists():
        shutil.rmtree(folder, ignore_errors=True)
        source.mkdir(parents=True)
        git(source, "init", "-q", "-b", "main")
        address = f"https://{entry['module']}"
        for name, branch in ((entry["old"], "older"), (entry["new"], "newer")):
            refs = f"refs/tags/{name}:refs/tags/{name}"
            git(source, "fetch", "-q", "--depth=1", "--no-tags", address, refs)
            git(source, "checkout", "-q", "-f", "-B", branch, f"refs/tags/{name}")
            only_protobuf(source)
            leave_out_broken(module_roots(source), tools)
            git(source, "add", "-A", "-f")
            git(source, "commit", "-q", "--no-verify", "--allow-empty", "-m", branch)
            if branch == "older":
                git(source, "tag", "older-tag")
                shutil.copytree(source, old, ignore=shutil.ignore_patterns(".git"))
        (folder / "ready").touch()
    git(source, "checkout", "-q", "-f", "newer")
    return folder, module_roots(source)


ONLY_OFFICIAL = {
    "folders where only buf stops, at a limit of its own": re.compile(
        r"no such file or directory|has a name conflict over google\.|MessageSet, which is a legacy|had no \.proto files"
    ),
    "folders where buf needs a plugin or policy that is not there": re.compile(
        r'plugin "|policy config "'
    ),
    "folders that buf accepts only in their workspace": re.compile(
        r"you must provide the workspace"
    ),
}


OWN_FILES = re.compile(
    r'"google/protobuf/\w+\.proto" was deleted|(?:package|from package) "google\.protobuf"'
)
ONLY_NOTED = "deleted imports of files that buf brings along, which rasp only counts"


def official_breaking(folder, root, number, category, form, tools):
    done = folder / f"breaking-{number}-{category}-{form}.json"
    if done.exists():
        return json.loads(done.read_text())
    place = root.relative_to(folder / "source")
    against = folder / "old" / place
    if form != "folder":
        against = (
            f"{folder / 'source/.git'}#{form}={OLDER[form]},subdir={place.as_posix()}"
        )
    start = time.monotonic()
    got = run(
        [
            tools["buf"],
            "breaking",
            ".",
            "--against",
            against,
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


def compare_breaking(folder, roots, category, form, rules, tools):
    project = folder / "source"
    total, differences = collections.Counter(), []
    rasp = rasp_lint("protobuf", project, tools, f'against = "{OLDER[form]}"\n')
    seconds = [0.0, rasp["seconds"]]
    owned = collections.defaultdict(set)
    for path, line, column, rule, message in rasp["rows"]:
        if rule in rules:
            owner = nearest(project / path, roots)
            shown = os.path.relpath(project / path, owner or project)
            shown = shown.replace(os.sep, "/")
            if (
                rule in ("FILE_NO_DELETE", "PACKAGE_NO_DELETE")
                or not (project / path).exists()
            ):
                shown = ""
            owned[owner].add((shown, line, column, rule, message))
    officials = [
        official_breaking(folder, root, number, category, form, tools)
        for number, root in enumerate(roots)
    ]
    apart = set(owned[None])
    for root, official in zip(roots, officials, strict=True):
        if official["reason"]:
            apart |= {row for row in owned[root] if not row[0]}
    unmatched = set(owned[None])
    for root, official in zip(roots, officials, strict=True):
        seconds[0] += official["seconds"]
        place = root.relative_to(project).as_posix()
        name = "the project" if place == "." else place
        stops = [
            message
            for message in rasp["failed"]
            if message.startswith(f"buf could not lint {name}: it cannot be compared")
            or " timed out after " in message
            or " of memory" in message
        ]
        if official["reason"] or stops:
            both = official["reason"] and stops
            kind = "folders where both stop" if both else "folders where one stops"
            if not stops:
                causes = ONLY_OFFICIAL.items()
                reason = official["reason"]
                kind = next((name for name, own in causes if own.search(reason)), kind)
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
            if (nearest(pathlib.Path(os.path.normpath(root / row[0])), roots) == root)
            or (not row[0] and tuple(row) not in inside)
        }
        got = owned[root] | (want & apart)
        unmatched -= want
        own_files = {row for row in want - got if OWN_FILES.search(row[4])}
        if own_files:
            total[ONLY_NOTED] += len(own_files)
            want -= own_files
        total["identical"] += len(want & got)
        total["only official"] += len(want - got)
        total["only rasp"] += len(got - want)
        differences += [["only official", place, *row] for row in sorted(want - got)]
        differences += [["only rasp", place, *row] for row in sorted(got - want)]
    if unmatched and project not in roots:
        whole = official_breaking(folder, project, "whole", category, form, tools)
        found = unmatched & {tuple(row) for row in whole["rows"]}
        total["identical"] += len(found)
        unmatched -= found
    total["only rasp"] += len(unmatched)
    differences += [["only rasp", ".", *row] for row in sorted(unmatched)]
    if "crash" in rasp:
        total["rasp crashes"] += 1
        differences.append(["rasp crashes", ".", rasp["crash"]])
    return {
        "counts": total,
        "differences": differences,
        "seconds": seconds,
    }


def check_breaking(entry, work, tools):
    folder, roots = breaking_folders(entry, work, tools)
    report = {"module": entry["module"], "kind": "protobuf", "breaking": {}}
    report["files"] = len(files_of(folder / "source", re.compile(r"\.proto$")))
    rules = breaking_rules(tools)
    for category in CATEGORIES:
        for root in roots:
            set_category(root, category)
        parts = [
            compare_breaking(folder, roots, category, form, rules, tools)
            for form in OLDER
        ]
        report["breaking"][category] = dict(zip(OLDER, parts))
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
        description="Compare rasp with terraform fmt, tflint, buf format and buf lint on public repositories at pinned versions"
    )
    parser.add_argument(
        "work",
        type=pathlib.Path,
        nargs="?",
        help="folder for the repositories and the results of the official tools",
    )
    parser.add_argument(
        "--merge",
        type=pathlib.Path,
        nargs="+",
        metavar="REPORT",
        help="only add up the reports of several runs",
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
        action="store_true",
        help="compare two versions of each repository with buf breaking instead",
    )
    parser.add_argument(
        "--count", type=int, default=200, help="how many changed files of each kind"
    )
    parser.add_argument("--jobs", type=int, default=os.cpu_count())
    parser.add_argument("--fetch", action="store_true", help="only download")
    parser.add_argument(
        "--report", type=pathlib.Path, help="where to write every difference as JSON"
    )
    options = parser.parse_args()
    if options.merge:
        return merge(options.merge)
    if not options.work:
        parser.error("the work folder is required")
    tools = {
        name: pathlib.Path(
            os.environ.get(f"RASP_PARITY_{name.upper()}")
            or shutil.which(name)
            or sys.exit(f"set RASP_PARITY_{name.upper()}")
        ).resolve()
        for name in (("buf",) if options.breaking else ("terraform", "tflint", "buf"))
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
        for entry in (history() if options.breaking else corpus())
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
    part, parts = map(int, options.shard.split("/"))
    entries = entries[part - 1 :: parts]
    job = (
        (
            lambda entry: (
                breaking_folders(entry, work, tools)
                if options.breaking
                else fetch(entry, work)
            )
        )
        if options.fetch
        else (lambda entry: check(entry, work, tools))
    )
    reports, broken = [], []
    with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
        for entry, future in [(entry, pool.submit(job, entry)) for entry in entries]:
            try:
                reports.append(future.result())
            except Exception as error:  # noqa: BLE001
                broken.append(f"{entry['module']}: {error!r}")
    for line in broken:
        print(f"could not run {line}")
    if not options.fetch:
        (summarize_breaking if options.breaking else summarize)(reports)
        if options.report:
            options.report.write_text(json.dumps(reports, indent=1))
    return 1 if broken else 0


def merge(paths):
    reports = [report for path in paths for report in json.loads(path.read_text())]
    summarize(reports)
    expected = len(corpus())
    print(f"compared {len(reports)} of {expected} repositories")
    broken = sum(
        report[part]["counts"].get(name, 0)
        for report in reports
        for part, name in (
            ("format", "rasp crashes"),
            ("format", "unstable"),
            ("lint", "rasp crashes"),
        )
    )
    return 1 if broken or len(reports) != expected else 0


def summarize_breaking(reports):
    files = sum(report["files"] for report in reports)
    print(f"breaking: {len(reports)} repositories, {files} files")
    for category in CATEGORIES:
        for form in OLDER:
            total, seconds = collections.Counter(), [0.0, 0.0]
            for report in reports:
                part = report["breaking"][category][form]
                total.update(part["counts"])
                seconds = [a + b for a, b in zip(seconds, part["seconds"])]
            shown = ", ".join(
                f"{name} {count}" for name, count in sorted(total.items())
            )
            print(
                f"  {category} {form}: {shown}; official {seconds[0]:.1f} s, rasp {seconds[1]:.1f} s"
            )
    for report in reports:
        for category, forms in report["breaking"].items():
            for form, part in forms.items():
                for difference in part["differences"][:3]:
                    row = " | ".join(str(item)[:160] for item in difference)
                    print(f"    {report['module']} {category} {form}: {row}")


def summarize(reports):
    for kind in ("terraform", "protobuf"):
        chosen = [report for report in reports if report["kind"] == kind]
        if not chosen:
            continue
        print(
            f"{kind}: {len(chosen)} repositories, {sum(report['files'] for report in chosen)} linted files"
        )
        for part in ("format", "lint"):
            total, seconds = collections.Counter(), [0.0, 0.0]
            for report in chosen:
                total.update(report[part]["counts"])
                seconds = [a + b for a, b in zip(seconds, report[part]["seconds"])]
            shown = ", ".join(
                f"{name} {count}" for name, count in sorted(total.items())
            )
            print(
                f"  {part}: {shown}; official {seconds[0]:.1f} s, rasp {seconds[1]:.1f} s"
            )
            for report in chosen:
                for difference in report[part]["differences"][:3]:
                    print(
                        f"    {report['module']}: {' | '.join(str(item)[:160] for item in difference)}"
                    )


if __name__ == "__main__":
    sys.exit(main())
