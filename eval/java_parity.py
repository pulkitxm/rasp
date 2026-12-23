import argparse
import collections
import concurrent.futures
import difflib
import hashlib
import json
import os
import re
import shutil
import subprocess
import tarfile
import time
import urllib.error
import urllib.request
import zipfile
from pathlib import Path, PurePosixPath
from xml.dom import minidom
from xml.parsers.expat import ExpatError

ROOT = Path(__file__).resolve().parent.parent
CORPUS_LIST = ROOT / "crates/rasp-java/tests/corpus.txt"
PROJECTS_LIST = ROOT / "crates/rasp-java/tests/projects.txt"
TOOLS = {
    "gjf.jar": (
        "https://github.com/google/google-java-format/releases/download/v2.0.0/google-java-format-2.0.0-all-deps.jar",
        "c78feb48c549fa7114b7ea11db3b456808f7b371ffe84e6643a44dd2f9588639",
    ),
    "checkstyle.jar": (
        "https://github.com/checkstyle/checkstyle/releases/download/checkstyle-14.5.0/checkstyle-14.5.0-all.jar",
        "7c0244e749b5265b0ee0c5af17b9eedfe89cb67224b7b25403953d0fa98f2b01",
    ),
    "pmd.zip": (
        "https://github.com/pmd/pmd/releases/download/pmd_releases%2F7.30.0/pmd-dist-7.30.0-bin.zip",
        "14fbf34dbcb51e895e27c33898cd6d7e9d028b1cc22ae23a5e8b100f7538446e",
    ),
}
STYLES = {"Google": ("google", []), "AOSP": ("aosp", ["--aosp"])}
SWITCHES = {
    "--skip-sorting-imports": "sort_imports",
    "--skip-removing-unused-imports": "remove_unused_imports",
    "--skip-reflowing-long-strings": "reflow_long_strings",
    "--skip-javadoc-formatting": "format_javadoc",
}
BATCH = {"gjf": 500, "checkstyle": 500, "pmd": 1000, "rasp": 500}
SECONDS_A_BATCH = 1200
SECONDS_A_FILE = 120
PASSES = 7
GOOGLE_RULES = "/google_checks.xml"
QUICKSTART = "rulesets/java/quickstart.xml"

CHECKSTYLE_LINE = re.compile(
    r"^\[(WARN|ERROR|INFO)\] (.+?):(\d+):(?:(\d+):)? (.*) \[([^\[\]]+)\]$"
)
CHECKSTYLE_STOPPED = re.compile(r"Exception was thrown while processing (.+)")
GJF_ERROR = re.compile(r"^(.*?\.java):(?:(\d+):(\d+):)? ?error: (.*)$")
RASP_REFUSED = re.compile(r"^failed (.+?\.java)  (.+)$", re.MULTILINE)
RASP_UNLINTED = re.compile(r"could not lint (.+?\.java): ")
OFFICIAL_NOTE = re.compile(r"ran the official \w+ for .*")


def corpus_entries(folder, listing=CORPUS_LIST):
    seen, entries = set(), []
    for line in listing.read_text().splitlines():
        if not line or line.startswith("#"):
            continue
        _, artifact, version = line.split()[0].split(":")
        name = f"{artifact}-{version}"
        if not (folder / f"{name}.done").exists():
            raise SystemExit(f"{name} is not downloaded in {folder}")
        for path in sorted((folder / name).rglob("*.java")):
            relative = path.relative_to(folder / name).as_posix()
            key = (relative, hashlib.sha256(path.read_bytes()).digest())
            if key not in seen:
                seen.add(key)
                entries.append(f"{name}/{relative}")
    return entries


def evenly(items, limit):
    if len(items) <= limit:
        return list(items)
    return [items[i * len(items) // limit] for i in range(limit)]


def shard_of(items, shard):
    index, count = shard
    return items[index::count]


def batches(items, size):
    return [items[i : i + size] for i in range(0, len(items), size)]


def download(url, target, digest, attempts=5):
    if not target.exists():
        request = urllib.request.Request(
            url, headers={"User-Agent": "rasp-java-parity"}
        )
        for attempt in range(attempts):
            try:
                with urllib.request.urlopen(request, timeout=300) as response:
                    part = target.with_name(target.name + ".part")
                    with part.open("wb") as out:
                        shutil.copyfileobj(response, out)
                    part.rename(target)
                break
            except (urllib.error.URLError, TimeoutError, ConnectionError, OSError):
                if attempt == attempts - 1:
                    raise
                time.sleep(5 * 2**attempt)
    found = hashlib.sha256(target.read_bytes()).hexdigest()
    if found != digest:
        target.unlink()
        raise ValueError(f"{url}: sha256 {found} is not {digest}")


def fetch_tools(folder):
    folder.mkdir(parents=True, exist_ok=True)
    for name, (url, digest) in TOOLS.items():
        download(url, folder / name, digest)
    if not (folder / "pmd-bin-7.30.0").is_dir():
        with zipfile.ZipFile(folder / "pmd.zip") as archive:
            archive.extractall(folder)


def environment(**extra):
    env = dict(os.environ)
    for name in [
        "JAVA_TOOL_OPTIONS",
        "_JAVA_OPTIONS",
        "GITHUB_ACTIONS",
        "RASP_CHECKSTYLE",
        "RASP_PMD",
    ]:
        env.pop(name, None)
    env.update(LC_ALL="C.UTF-8", NO_COLOR="1", **extra)
    return env


def run(command, cwd, timeout, env=None):
    try:
        done = subprocess.run(
            command,
            cwd=cwd,
            env=env or environment(),
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=timeout,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return None, "", f"timed out after {timeout} s"
    text = lambda data: data.decode("utf-8", "replace")
    return done.returncode, text(done.stdout), text(done.stderr)


def inside(root, name):
    path = Path(name)
    if not path.is_absolute():
        path = root / path
    return Path(
        os.path.relpath(os.path.realpath(path), os.path.realpath(root))
    ).as_posix()


def reason_of(text):
    lines = [
        line
        for line in text.splitlines()
        if line.strip() and not line.startswith("\tat ")
    ]
    causes = [line for line in lines if line.startswith("Caused by: ")]
    picked = causes[-1] if causes else (lines[-1] if lines else "no output")
    return picked[:300]


class Tools:
    def __init__(self, folder, java, rasp, work, jobs):
        self.folder = folder.resolve()
        self.java = java
        self.rasp = str(Path(rasp).resolve()) if rasp else None
        self.work = work.resolve()
        self.jobs = jobs
        (self.work / "no-tools").mkdir(parents=True, exist_ok=True)

    def jvm(self, *args):
        return [self.java, "-Xmx3g", *args]

    def gjf(self, tree, files, flags, stack=()):
        outcome = {}
        for batch in batches(files, BATCH["gjf"]):
            self.gjf_batch(tree, batch, flags, list(stack), outcome)
        return outcome

    def gjf_batch(self, tree, batch, flags, stack, outcome):
        originals = {name: (tree / name).read_bytes() for name in batch}
        command = self.jvm(
            *stack, "-jar", str(self.folder / "gjf.jar"), *flags, "--replace", *batch
        )
        timeout = SECONDS_A_BATCH if len(batch) > 1 else SECONDS_A_FILE
        code, _, stderr = run(command, tree, timeout)
        errors, unexplained = gjf_errors(stderr)
        errors = {inside(tree, name): message for name, message in errors.items()}
        if code == 0 or (code is not None and errors and not unexplained):
            for name in batch:
                if name in errors:
                    outcome[name] = ("rejected", errors[name])
                else:
                    outcome[name] = ("ok", "")
            return
        for name, data in originals.items():
            (tree / name).write_bytes(data)
        if len(batch) == 1:
            status = "timeout" if code is None else "crashed"
            outcome[batch[0]] = (status, reason_of(stderr))
            return
        half = len(batch) // 2
        self.gjf_batch(tree, batch[:half], flags, stack, outcome)
        self.gjf_batch(tree, batch[half:], flags, stack, outcome)

    def checkstyle(self, tree, files, config, defines=()):
        found = collections.defaultdict(lambda: collections.defaultdict(set))
        failed, unread = {}, []
        with concurrent.futures.ThreadPoolExecutor(self.jobs) as pool:
            chunks = batches(files, BATCH["checkstyle"])
            work = lambda chunk: self.checkstyle_batch(tree, chunk, config, defines)
            for part, bad, lines in pool.map(work, chunks):
                for name, places in part.items():
                    for key, extra in places.items():
                        found[name][key] |= extra
                failed.update(bad)
                unread.extend(lines)
        return found, failed, unread

    def checkstyle_run(self, tree, files, config, defines):
        command = self.jvm(
            *defines, "-jar", str(self.folder / "checkstyle.jar"), "-c", config, *files
        )
        timeout = SECONDS_A_BATCH if len(files) > 1 else SECONDS_A_FILE
        return run(command, tree, timeout)

    def checkstyle_batch(self, tree, files, config, defines):
        found, failed, unread = {}, {}, []
        rest = list(files)
        while rest:
            code, stdout, stderr = self.checkstyle_run(tree, rest, config, defines)
            stopped = CHECKSTYLE_STOPPED.search(stderr)
            culprit = inside(tree, stopped.group(1).strip()) if stopped else None
            names = [inside(tree, name) for name in rest]
            if culprit not in names:
                culprit = None
            finished = (
                code is not None
                and "Audit done." in stdout
                and "CheckstyleException" not in stderr
            )
            if not finished and culprit is None:
                if len(rest) == 1:
                    failed[rest[0]] = reason_of(stderr or stdout)
                    break
                half = len(rest) // 2
                for chunk in (rest[:half], rest[half:]):
                    part, bad, lines = self.checkstyle_batch(
                        tree, chunk, config, defines
                    )
                    found.update(part)
                    failed.update(bad)
                    unread.extend(lines)
                break
            places, lines = checkstyle_places(tree, stdout)
            unread.extend(lines)
            end = names.index(culprit) if culprit else len(rest)
            for name in rest[:end]:
                if name in places:
                    found[name] = places[name]
            if culprit is None:
                break
            failed[rest[end]] = reason_of(stderr)
            rest = rest[end + 1 :]
        return found, failed, unread

    def pmd(self, tree, files, ruleset):
        found = collections.defaultdict(lambda: collections.defaultdict(set))
        failed, errors = {}, set()
        for batch in batches(files, BATCH["pmd"]):
            self.pmd_batch(tree, batch, ruleset, found, failed, errors)
        return found, failed, sorted(errors)

    def pmd_run(self, tree, files, ruleset):
        listing = self.work / "pmd-files.txt"
        listing.write_text("".join(f"{name}\n" for name in files))
        lib = self.folder / "pmd-bin-7.30.0/lib"
        command = self.jvm(
            "-cp",
            f"{lib}/*{os.pathsep}{lib}",
            "net.sourceforge.pmd.cli.PmdCli",
            "check",
            "--no-cache",
            "--no-progress",
            "-f",
            "json",
            "-R",
            ruleset,
            "--file-list",
            str(listing),
        )
        timeout = SECONDS_A_BATCH if len(files) > 1 else SECONDS_A_FILE
        code, stdout, stderr = run(command, tree, timeout)
        try:
            report = json.loads(stdout)
        except ValueError:
            report = None
        return code, report, stderr

    def pmd_batch(self, tree, files, ruleset, found, failed, errors):
        code, report, stderr = self.pmd_run(tree, files, ruleset)
        if code not in (0, 4, 5) or report is None:
            if len(files) == 1:
                failed[files[0]] = reason_of(stderr)
                return
            half = len(files) // 2
            self.pmd_batch(tree, files[:half], ruleset, found, failed, errors)
            self.pmd_batch(tree, files[half:], ruleset, found, failed, errors)
            return
        errors.update(
            f"{e.get('rule', '')}: {e['message'][:200]}"
            for e in report["configurationErrors"]
        )
        for error in report["processingErrors"]:
            failed[inside(tree, error["filename"])] = error["message"].splitlines()[0][
                :300
            ]
        for entry in report["files"]:
            name = inside(tree, entry["filename"])
            for v in entry["violations"]:
                key = (
                    v["beginline"],
                    v["begincolumn"],
                    v["endline"],
                    v["endcolumn"],
                    v["rule"],
                )
                severity = "error" if v["priority"] <= 2 else "warn"
                found[name][key].add((severity, v["description"]))

    def rasp_env(self):
        return environment(
            RASP_OFFLINE="1",
            RASP_NO_CACHE="1",
            RASP_TOOLS_DIR=str(self.work / "no-tools"),
        )

    def rasp_lint(self, tree, files, engine):
        found = collections.defaultdict(lambda: collections.defaultdict(set))
        result = {"found": found, "failed": {}, "notes": set(), "left_out": []}
        for batch in batches(files, BATCH["rasp"]):
            command = [self.rasp, "lint", "--output-format", "json", *batch]
            code, stdout, stderr = run(command, tree, SECONDS_A_BATCH, self.rasp_env())
            result["notes"].update(OFFICIAL_NOTE.findall(stderr))
            try:
                report = json.loads(stdout)
            except ValueError:
                reason = f"rasp exit {code}: {reason_of(stderr)}"
                result["failed"].update((name, reason) for name in batch)
                continue
            if report["filesChecked"] != len(batch):
                result["notes"].add(
                    f"rasp checked {report['filesChecked']} of {len(batch)} files"
                )
            for d in report["diagnostics"]:
                if d["rule"] == "checkstyle/config":
                    result["left_out"].append(d["message"])
                elif d["rule"].startswith(f"{engine}/"):
                    rule = d["rule"].split("/", 1)[1]
                    if engine == "pmd":
                        key = (
                            d["line"],
                            d["column"],
                            d["end_line"],
                            d["end_column"],
                            rule,
                        )
                        extra = (d["severity"], d["message"])
                    else:
                        key = (d["line"], d["column"], rule)
                        extra = (d["severity"], "")
                    found[inside(tree, d["path"])][key].add(extra)
            known = set(batch)
            for failure in report["failed"]:
                message = failure["message"]
                match = RASP_UNLINTED.search(message)
                name = inside(tree, match.group(1)) if match else None
                if name in known:
                    result["failed"][name] = message[:300]
                else:
                    result["notes"].add(f"rasp failed: {message[:300]}")
                    result["failed"].update((each, message[:300]) for each in batch)
        return result

    def rasp_fmt(self, tree, files):
        failed, notes = {}, set()
        for batch in batches(files, BATCH["rasp"]):
            code, stdout, stderr = run(
                [self.rasp, "fmt", *batch], tree, SECONDS_A_BATCH, self.rasp_env()
            )
            text = f"{stdout}\n{stderr}"
            named = {
                inside(tree, m.group(1)): m.group(2)
                for m in RASP_REFUSED.finditer(stdout)
            }
            known = set(batch)
            for name, message in named.items():
                if name in known:
                    failed[name] = message[:300]
            if code != 0 and not any(name in known for name in named):
                notes.add(f"rasp fmt exit {code}: {reason_of(text)}")
                failed.update((name, reason_of(text)) for name in batch)
        return failed, notes


def gjf_errors(stderr):
    errors, unexplained = {}, False
    for line in stderr.splitlines():
        match = GJF_ERROR.match(line)
        if match:
            place = f"{match.group(2)}:{match.group(3)}: " if match.group(2) else ""
            errors.setdefault(match.group(1), f"{place}{match.group(4)}"[:300])
        elif line.startswith(("\tat ", "error:", "Exception in", "Caused by:")):
            unexplained = True
    return errors, unexplained


def checkstyle_places(tree, stdout):
    found = collections.defaultdict(lambda: collections.defaultdict(set))
    unread, names = [], {}
    for line in stdout.splitlines():
        if line in ("Starting audit...", "Audit done.") or not line:
            continue
        match = CHECKSTYLE_LINE.match(line)
        if not match:
            if not re.match(r"Checkstyle ends with \d+ errors", line):
                unread.append(line[:300])
            continue
        level, path, row, column, _, rule = match.groups()
        name = names.get(path)
        if name is None:
            name = names[path] = inside(tree, path)
        severity = "error" if level == "ERROR" else "warn"
        found[name][(int(row), int(column or 1), rule)].add((severity, ""))
    return found, unread


def place_text(key):
    if len(key) == 5:
        return f"{key[0]}:{key[1]}-{key[2]}:{key[3]} {key[4]}"
    return f"{key[0]}:{key[1]} {key[2]}"


class Results:
    def __init__(self, part, shard):
        self.data = {
            "part": part,
            "shard": shard[0],
            "shards": shard[1],
            "complete": False,
        }
        self.counts = collections.Counter()
        self.sets = collections.defaultdict(set)
        self.differences = []
        self.notes = []

    def add(self, table, row, column, n=1):
        self.counts[(table, row, column)] += n

    def differ(self, table, file, detail):
        self.differences.append([table, file, detail])

    def note(self, table, file, detail):
        self.notes.append([table, file, detail])

    def save(self, path):
        path.parent.mkdir(parents=True, exist_ok=True)
        data = dict(self.data)
        data["counts"] = [[*key, n] for key, n in sorted(self.counts.items())]
        data["sets"] = {name: sorted(values) for name, values in self.sets.items()}
        data["differences"] = self.differences
        data["notes"] = self.notes
        path.write_text(json.dumps(data, indent=1) + "\n")


def compare_lint(results, table, row, files, official, official_failed, rasp, label=""):
    same_everything = True
    for name in files:
        results.add(table, row, "files")
        if name in official_failed:
            results.add(table, row, "official_failed")
            results.note(
                table, f"{label}{name}", f"official tool fails: {official_failed[name]}"
            )
            if name in rasp["failed"]:
                results.note(
                    table, f"{label}{name}", f"rasp also fails: {rasp['failed'][name]}"
                )
            continue
        if name in rasp["failed"]:
            results.add(table, row, "rasp_failed")
            results.differ(
                table, f"{label}{name}", f"rasp did not lint: {rasp['failed'][name]}"
            )
            same_everything = False
            continue
        want, got = official.get(name, {}), rasp["found"].get(name, {})
        for key in want.keys() | got.keys():
            results.sets[f"{table} {row} rules"].add(key[-1])
            if key not in got:
                results.add(table, row, "missing")
                results.differ(
                    table,
                    f"{label}{name}",
                    f"missing (only the official tool): {place_text(key)}",
                )
            elif key not in want:
                results.add(table, row, "extra")
                results.differ(
                    table, f"{label}{name}", f"extra (only rasp): {place_text(key)}"
                )
            else:
                results.add(table, row, "same")
                if want[key] == got[key]:
                    continue
                results.add(table, row, "differs")
                results.differ(
                    table,
                    f"{label}{name}",
                    f"{place_text(key)}: official {sorted(want[key])} rasp {sorted(got[key])}",
                )
            same_everything = False
    return same_everything


def lint_corpus(tools, results, entries, corpus, engine):
    tree = fresh(tools.work / "lint")
    copy(corpus, tree, entries)
    (tree / ".git").mkdir()
    if engine == "pmd":
        (tree / "rasp.toml").write_text('[lint.java]\nengine = "pmd"\n')
        official, failed, errors = tools.pmd(tree, entries, QUICKSTART)
        for error in errors:
            results.note("lint-pmd", "rulesets", f"configuration error: {error}")
    else:
        official, failed, unread = tools.checkstyle(tree, entries, GOOGLE_RULES)
        for line in unread:
            results.add("lint-checkstyle", "all", "unread")
            results.differ(
                "lint-checkstyle", "official output", f"line not understood: {line}"
            )
    rasp = tools.rasp_lint(tree, entries, engine)
    for note in sorted(rasp["notes"]):
        results.differ(f"lint-{engine}", "rasp", note)
    compare_lint(results, f"lint-{engine}", "all", entries, official, failed, rasp)


def fresh(path):
    shutil.rmtree(path, ignore_errors=True)
    path.mkdir(parents=True)
    return path


def copy(source, tree, files):
    for name in files:
        target = tree / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source / name, target)


def read(tree, files):
    return {name: (tree / name).read_bytes() for name in files}


def official_format(tools, source, files, flags):
    tree = fresh(tools.work / "official")
    copy(source, tree, files)
    status = tools.gjf(tree, files, flags)
    crashed = [name for name in files if status[name][0] == "crashed"]
    large = {}
    if crashed:
        stack = fresh(tools.work / "stack")
        copy(source, stack, crashed)
        again = tools.gjf(stack, crashed, flags, stack=["-Xss900m"])
        large = {
            name: (stack / name).read_bytes()
            for name in crashed
            if again[name][0] == "ok"
        }
    first = read(tree, files)
    state = {}
    running = [name for name in files if status[name][0] == "ok"]
    previous = {name: first[name] for name in running}
    for passes in range(2, PASSES + 1):
        if not running:
            break
        second = tools.gjf(tree, running, flags)
        next_round = []
        for name in running:
            kind, message = second[name]
            if kind != "ok":
                state[name] = (
                    {"refuses_own": message} if passes == 2 else {"never": message}
                )
                continue
            data = (tree / name).read_bytes()
            if data != previous[name]:
                previous[name] = data
                next_round.append(name)
                state[name] = {"unstable": True}
            elif name in state:
                state[name]["settled"] = data
        running = next_round
    for name in running:
        state[name] = {"never": f"still changes after {PASSES} runs"}
    return status, first, state, large


def rasp_format(tools, source, files, config):
    tree = fresh(tools.work / "rasp")
    copy(source, tree, files)
    (tree / ".git").mkdir()
    (tree / "rasp.toml").write_text(config)
    failed, notes = tools.rasp_fmt(tree, files)
    first = read(tree, files)
    again_failed, more = tools.rasp_fmt(tree, files)
    second = read(tree, files)
    changed = {name for name in files if first[name] != second[name]}
    changed |= {name for name in again_failed if name not in failed}
    return tree, failed, first, changed, notes | more


def shown(name, expected, actual, limit=40):
    lines = difflib.unified_diff(
        expected.decode("utf-8", "replace").splitlines(),
        actual.decode("utf-8", "replace").splitlines(),
        f"official {name}",
        f"rasp {name}",
        lineterm="",
    )
    lines = list(lines)
    more = (
        [f"... {len(lines) - limit} more lines of diff"] if len(lines) > limit else []
    )
    return "\n".join(lines[:limit] + more)


def classify(source, status, first, state, got, rejected, changed_again):
    kind = status[0]
    if kind == "timeout":
        return "not_compared"
    if kind == "crashed":
        return "official_crashes"
    if kind == "rejected":
        if rejected and got == source:
            return "both_reject"
        return "different"
    if rejected or changed_again:
        return "different"
    if state is None:
        return "identical" if got == first else "different"
    if "refuses_own" in state:
        return "official_refuses_own" if got == first else "different"
    if "never" in state:
        return "never_settles"
    if got == state.get("settled"):
        return "settled_identical"
    return "different"


def format_compare(tools, results, table, row, source, files, flags, config, label=""):
    status, first, state, large = official_format(tools, source, files, flags)
    _, failed, got, changed, notes = rasp_format(tools, source, files, config)
    for note in sorted(notes):
        results.differ(table, f"{label}rasp", note)
    for name in files:
        original = (source / name).read_bytes()
        outcome = classify(
            original,
            status[name],
            first[name],
            state.get(name),
            got[name],
            name in failed,
            name in changed,
        )
        results.add(table, row, "files")
        results.add(table, row, outcome)
        if "unstable" in state.get(name, {}) or "never" in state.get(name, {}):
            results.add(table, row, "unstable")
            if table == "fmt-binary":
                settled = {
                    "settled_identical": "identical",
                    "never_settles": "never_settles",
                }
                results.add("fmt-settled", row, "files")
                results.add("fmt-settled", row, settled.get(outcome, "other"))
        place = f"{label}{name} [{row}]"
        if outcome == "different":
            expected = (state.get(name) or {}).get("settled", first[name])
            detail = [f"official: {status[name][0]} {status[name][1]}".strip()]
            if name in failed:
                detail.append(f"rasp refuses: {failed[name]}")
            if name in changed:
                detail.append("a second rasp fmt changes the file")
            if got[name] != expected:
                detail.append(shown(name, expected, got[name]))
            results.differ(table, place, "\n".join(detail))
        elif outcome == "official_crashes":
            if name in large:
                verdict = (
                    "identical to rasp"
                    if large[name] == got[name]
                    else "not identical to rasp"
                )
            else:
                verdict = "also fails"
            results.note(
                table, place, f"official: {status[name][1]}; with -Xss900m: {verdict}"
            )
        elif outcome in ("not_compared", "never_settles", "official_refuses_own"):
            detail = status[name][1] or next(iter((state.get(name) or {}).values()), "")
            results.note(table, place, f"{outcome}: {detail}")
    return status, first


def one_run(tools, results, compare, source, files, row, style, status, first):
    expected = fresh(tools.work / "expected")
    out = fresh(tools.work / "compare-out")
    for name in files:
        target = expected / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(first[name])
    listing = tools.work / "compare-list.txt"
    listing.write_text("".join(f"{name}\n" for name in files))
    command = [
        compare,
        style,
        str(source.resolve()),
        str(expected),
        str(listing),
        str(out),
    ]
    code, _, stderr = run(command, tools.work, 7200)
    report = out / "report.txt"
    lines = report.read_text().splitlines() if report.exists() else []
    if code != 0 or not lines:
        results.differ(
            "fmt-once", f"compare [{row}]", f"compare exit {code}: {reason_of(stderr)}"
        )
    found = {}
    for line in lines:
        fields = line.split(" ", 2)
        if len(fields) > 1:
            found[fields[1].rstrip(":")] = (
                fields[0],
                fields[2] if len(fields) > 2 else "",
            )
    for name in files:
        results.add("fmt-once", row, "files")
        verdict, detail = found.get(name, ("", ""))
        kind = status[name][0]
        if not verdict or kind == "timeout":
            outcome = "not_compared"
        elif kind == "crashed":
            outcome = "official_crashes"
        elif kind == "rejected":
            outcome = "both_reject" if verdict.startswith("ERROR") else "different"
        elif verdict in ("SAME", "SAME-ONCE", "UNSTABLE", "UNSETTLED", "SECOND-ERROR"):
            outcome = "identical"
        else:
            outcome = "different"
        results.add("fmt-once", row, outcome)
        if outcome in ("different", "not_compared"):
            results.differ(
                "fmt-once",
                f"{name} [{row}]",
                f"compare: {verdict or 'no result'} {detail}".strip(),
            )


def fmt_corpus(tools, results, entries, corpus, compare):
    for row, (style, flags) in STYLES.items():
        config = f'[fmt.java]\nstyle = "{style}"\n'
        status, first = format_compare(
            tools, results, "fmt-binary", row, corpus, entries, flags, config
        )
        if compare:
            one_run(tools, results, compare, corpus, entries, row, style, status, first)


def fmt_switches(tools, results, entries, corpus):
    for flag, key in SWITCHES.items():
        config = f'[fmt.java]\nstyle = "google"\n{key} = false\n'
        format_compare(
            tools, results, "fmt-switches", flag, corpus, entries, [flag], config
        )


def safe_name(name):
    path = PurePosixPath(name)
    return not path.is_absolute() and ".." not in path.parts


def extract(archive, url, folder):
    if url.endswith(".zip"):
        with zipfile.ZipFile(archive) as packed:
            for entry in packed.infolist():
                is_link = entry.external_attr >> 28 == 0xA
                if safe_name(entry.filename) and not is_link:
                    packed.extract(entry, folder)
    else:
        with tarfile.open(archive) as packed:
            for member in packed:
                if safe_name(member.name) and (member.isfile() or member.isdir()):
                    packed.extract(member, folder, filter="data")
    entries = list(folder.iterdir())
    if len(entries) == 1 and entries[0].is_dir():
        return entries[0]
    return folder


def projects_list(path=PROJECTS_LIST):
    projects = []
    for line in path.read_text().splitlines():
        if line and not line.startswith("#"):
            name, url, digest, *rules = line.split()
            projects.append((name, url, digest, rules))
    return projects


def java_files(root):
    found = []
    for folder, _, names in os.walk(root):
        for name in names:
            path = Path(folder) / name
            if name.endswith(".java") and path.is_file() and not path.is_symlink():
                found.append(path.relative_to(root).as_posix())
    return sorted(found)


def engine_of(text):
    try:
        tag = minidom.parseString(text).documentElement.tagName
    except (ExpatError, ValueError):
        return None
    return {"module": "checkstyle", "ruleset": "pmd", "project": "pom"}.get(
        tag.split(":")[-1]
    )


def simple(name):
    name = name.rsplit(".", 1)[-1]
    return name.removesuffix("Check")


def modules(document, name=None):
    found = list(document.getElementsByTagName("module"))
    if name is None:
        return found
    exact = [node for node in found if node.getAttribute("name") == name]
    return exact or [
        node for node in found if simple(node.getAttribute("name")) == simple(name)
    ]


def properties(module):
    return [
        child
        for child in module.childNodes
        if child.nodeType == child.ELEMENT_NODE and child.tagName == "property"
    ]


def detach(node):
    node.parentNode.removeChild(node)


def repaired(text, error):
    failing = re.findall(r"cannot initialize module (\S+)", error)
    failing = failing[-1] if failing else None
    document = minidom.parseString(text)
    note = None
    if match := re.search(r"Unable to instantiate '([^']+)' class", error):
        if found := modules(document, match.group(1)):
            detach(found[0])
            note = f"rule {simple(match.group(1))}"
    elif match := re.search(r"Property '([^']+)' does not exist", error):
        for module in modules(document):
            if failing and simple(module.getAttribute("name")) == simple(failing):
                for entry in properties(module):
                    if entry.getAttribute("name") == match.group(1) and not note:
                        detach(entry)
                        note = f"property {match.group(1)}"
    elif match := re.search(
        r'Token "([^"]+)" was not found in Acceptable tokens list in check (\S+)', error
    ):
        token, owner = match.group(1), simple(match.group(2))
        for module in modules(document):
            if simple(module.getAttribute("name")) != owner or note:
                continue
            for entry in properties(module):
                kept = [t.strip() for t in entry.getAttribute("value").split(",")]
                if token in kept and not note:
                    kept = [t for t in kept if t and t != token]
                    if kept:
                        entry.setAttribute("value", ",".join(kept))
                    else:
                        detach(module)
                    note = f"token {token}"
    elif match := re.search(r"(\S+) is not allowed as a parent of (\S+)", error):
        note = move(document, simple(match.group(2)), match.group(1))
    elif match := re.search(r"(\S+) is not allowed as a child in Checker", error):
        note = move(document, simple(match.group(1)), "Checker")
    elif match := re.search(r"Property \$\{([^}]+)\} has not been set", error):
        for entry in list(document.getElementsByTagName("property")):
            if "${" + match.group(1) + "}" in entry.getAttribute("value") and not note:
                note = f"property {entry.getAttribute('name')}"
                detach(entry)
    elif match := re.search(r"Unable to find: (.+?)\s*$", error, re.MULTILINE):
        for entry in list(document.getElementsByTagName("property")):
            value = entry.getAttribute("value").rsplit("}", 1)[-1]
            if value and match.group(1).endswith(value) and not note:
                note = f"rule {simple(entry.parentNode.getAttribute('name'))}"
                detach(entry.parentNode)
    if note is None and failing:
        for module in modules(document):
            if simple(module.getAttribute("name")) == simple(failing):
                detach(module)
                note = f"rule {simple(failing)}"
                break
    if note is None:
        return None
    return document.toxml(), note


def move(document, child, parent):
    wanted = "TreeWalker" if simple(parent) == "Checker" else "Checker"
    targets, homes = modules(document, child), modules(document, wanted)
    if not targets or not homes:
        return None
    detach(targets[0])
    homes[0].appendChild(targets[0])
    return f"moved {child}"


def adapted(tools, tree, config, defines, scratch):
    probe = scratch / "Probe.java"
    probe.write_text("class Probe {}\n")
    current, notes = config, []
    data = (tree / config).read_bytes()
    try:
        text = data.decode("utf-8-sig")
    except UnicodeDecodeError:
        text = data.decode("latin-1")
    for _ in range(64):
        _, stdout, stderr = tools.checkstyle_run(tree, [str(probe)], current, defines)
        if "Audit done." in stdout:
            return current, notes, ""
        try:
            step = repaired(text, f"{stdout}\n{stderr}")
        except (ExpatError, ValueError):
            step = None
        if step is None:
            return None, notes, reason_of(stderr or stdout)
        text, note = step
        notes.append(note)
        target = scratch / "checkstyle.xml"
        target.write_text(text, encoding="utf-8")
        current = str(target)
    return None, notes, "still does not load after 64 repairs"


def tagged(node, tag):
    return [
        child
        for child in node.childNodes
        if child.nodeType == child.ELEMENT_NODE and child.tagName == tag
    ]


def text_of(node):
    return "".join(
        child.data for child in node.childNodes if child.nodeType == child.TEXT_NODE
    ).strip()


def pom_checkstyle(root, pom):
    document = minidom.parseString(pom.read_bytes())
    values = {
        entry.tagName: text_of(entry)
        for group in tagged(document.documentElement, "properties")
        for entry in group.childNodes
        if entry.nodeType == entry.ELEMENT_NODE
    }
    base = str(root.resolve())
    for name in [
        "basedir",
        "project.basedir",
        "rootDir",
        "maven.multiModuleProjectDirectory",
        "session.executionRootDirectory",
    ]:
        values[name] = base
    wanted = {
        "configLocation": "checkstyle.config.location",
        "suppressionsLocation": "checkstyle.suppressions.location",
        "headerLocation": "checkstyle.header.file",
    }

    def expanded(value):
        for _ in range(8):
            value = re.sub(
                r"\$\{([^}]+)\}", lambda m: values.get(m.group(1), m.group(0)), value
            )
        return value

    found = {}
    for plugin in document.getElementsByTagName("plugin"):
        if any(
            text_of(a) == "maven-checkstyle-plugin"
            for a in tagged(plugin, "artifactId")
        ):
            for tag in wanted:
                for node in plugin.getElementsByTagName(tag):
                    found.setdefault(tag, text_of(node))
    for tag, key in wanted.items():
        if tag not in found and key in values:
            found[tag] = values[key]
    paths = {tag: expanded(value) for tag, value in found.items() if value}
    config = paths.pop("configLocation", None)
    if config is None:
        return None
    if config.lstrip("/") in ("google_checks.xml", "sun_checks.xml"):
        config = "/" + config.lstrip("/")
    elif not (root / config).is_file():
        return None
    existing = {
        tag: str((root / value).resolve())
        for tag, value in paths.items()
        if (root / value).is_file()
    }
    return config, existing


def with_suppressions(text, suppressions):
    checker = re.search(
        r"""<module\s+name\s*=\s*["'](?:[\w.]+\.)?Checker["']\s*>""", text
    )
    if "${checkstyle.suppressions.file}" in text or not checker:
        return None
    path = (
        suppressions.replace("&", "&amp;").replace('"', "&quot;").replace("<", "&lt;")
    )
    filter_module = f'<module name="SuppressionFilter"><property name="file" value="{path}"/></module>'
    return text[: checker.end()] + filter_module + text[checker.end() :]


def declared_by_pom(tools, root, pom):
    found = pom_checkstyle(root, pom)
    if found is None:
        return None
    config, existing = found
    folder = (root / config).parent if not config.startswith("/") else root
    defines = [f"-Dconfig_loc={folder}"]
    if header := existing.get("headerLocation"):
        defines.append(f"-Dcheckstyle.header.file={header}")
    if suppressions := existing.get("suppressionsLocation"):
        defines.append(f"-Dcheckstyle.suppressions.file={suppressions}")
        if not config.startswith("/"):
            text = (root / config).read_text(encoding="utf-8", errors="replace")
            if filtered := with_suppressions(text, suppressions):
                target = fresh(tools.work / "filtered") / "checkstyle.xml"
                target.write_text(filtered, encoding="utf-8")
                config = str(target)
    return config, defines


def rules_file(tools, results, root, name, rules, files):
    table, label = "rules", f"{name}:{rules} "
    sample = evenly(files, 150)
    results.add("rules-total", "rules files", "n")
    path = root / rules
    engine = engine_of(path.read_bytes()) if path.is_file() else None
    declared = None
    if engine == "pom":
        declared = declared_by_pom(tools, root, path)
        engine = "checkstyle" if declared else "pom"
    if engine not in ("checkstyle", "pmd"):
        row = (
            "a pom.xml that names no Checkstyle file, not compared"
            if engine == "pom"
            else "rules file missing or unreadable, not compared"
        )
        results.add(table, row, "n")
        results.note(table, label.strip(), row)
        return
    if not sample:
        results.add(table, "no Java files, not compared", "n")
        results.note(table, label.strip(), "no Java files")
        return
    named = "" if declared else f"config = {json.dumps(rules)}\n"
    (root / "rasp.toml").write_text(f'[lint.java]\nengine = "{engine}"\n{named}')
    rasp = tools.rasp_lint(root, sample, engine)
    scratch = fresh(tools.work / "scratch")
    if engine == "checkstyle":
        config, defines = declared or (rules, [f"-Dconfig_loc={(root / rules).parent}"])
        if config.startswith("/") and config.lstrip("/") in (
            "google_checks.xml",
            "sun_checks.xml",
        ):
            loaded, left_out, why = config, [], ""
        else:
            loaded, left_out, why = adapted(tools, root, config, defines, scratch)
        if loaded:
            official, failed, unread = tools.checkstyle(root, sample, loaded, defines)
            for line in unread:
                results.differ(
                    table, f"{label}official output", f"line not understood: {line}"
                )
        for item in left_out:
            results.note(table, label.strip(), f"left out of the official run: {item}")
    else:
        probe = scratch / "Probe.java"
        probe.write_text("class Probe {}\n")
        code, report, stderr = tools.pmd_run(root, [str(probe)], rules)
        loaded = rules if code in (0, 4, 5) and report is not None else None
        why = reason_of(stderr)
        left_out = []
        if loaded:
            official, failed, errors = tools.pmd(root, sample, loaded)
            for error in errors:
                results.note(
                    table, label.strip(), f"official configuration error: {error}"
                )
    needs_official = [
        note for note in rasp["notes"] if note.startswith("ran the official")
    ]
    if needs_official:
        row = (
            "rasp needs the official tool and says why"
            if loaded
            else "neither can read it"
        )
        results.add(table, row, "n")
        results.note(table, label.strip(), needs_official[0])
        return
    if not loaded:
        if len(rasp["failed"]) == len(sample):
            results.add(table, "neither can read it", "n")
            results.note(
                table,
                label.strip(),
                f"official: {why}; rasp: {next(iter(rasp['failed'].values()))}",
            )
        else:
            results.add(
                table, "the official tool cannot load it, rasp does, not compared", "n"
            )
            results.differ(table, label.strip(), f"official tool cannot load: {why}")
        return
    rasp_left = len(rasp["left_out"])
    if rasp_left != len([item for item in left_out if not item.startswith("moved ")]):
        results.differ(
            table,
            label.strip(),
            f"rasp leaves out {rasp['left_out']}, the official run left out {left_out}",
        )
    same = compare_lint(
        results, "rules-places", "all", sample, official, failed, rasp, label
    )
    for note in sorted(rasp["notes"]):
        results.differ(table, label.strip(), note)
        same = False
    row = (
        "rasp reports the same places, rules and severities"
        if same
        else "rasp has every rule and the result differs"
    )
    results.add(table, row, "n")


def default_rules(tools, results, root, name, files):
    sample = evenly(files, 40)
    if not sample:
        return
    tree = fresh(tools.work / "clean")
    copy(root, tree, sample)
    (tree / ".git").mkdir()
    for engine in ("checkstyle", "pmd"):
        if engine == "pmd":
            (tree / "rasp.toml").write_text('[lint.java]\nengine = "pmd"\n')
            official, failed, _ = tools.pmd(tree, sample, QUICKSTART)
        else:
            official, failed, unread = tools.checkstyle(tree, sample, GOOGLE_RULES)
            for line in unread:
                results.differ(
                    "default", f"{name} official output", f"line not understood: {line}"
                )
        rasp = tools.rasp_lint(tree, sample, engine)
        before = results.counts[("default-places", engine, "official_failed")]
        same = compare_lint(
            results,
            "default-places",
            engine,
            sample,
            official,
            failed,
            rasp,
            f"{name}: ",
        )
        for note in sorted(rasp["notes"]):
            results.differ("default", f"{name} {engine}", note)
            same = False
        row = "equal" if same else "differ"
        if (
            same
            and results.counts[("default-places", engine, "official_failed")] > before
        ):
            row = "equal on the files the official tool can check"
        results.add("default", row, engine)


def project(tools, results, entry, downloads):
    name, url, digest, rules = entry
    results.add("projects", "projects", "n")
    folder = tools.work / "project"
    try:
        archive = downloads / f"{name}{'.zip' if url.endswith('.zip') else '.tar.gz'}"
        download(url, archive, digest)
        root = extract(archive, url, fresh(folder))
    except (
        OSError,
        ValueError,
        urllib.error.URLError,
        tarfile.TarError,
        zipfile.BadZipFile,
    ) as error:
        results.add("projects", "not downloaded or unpacked, nothing compared", "n")
        results.add("rules-total", "rules files", "n", len(rules))
        results.add("rules", "project not downloaded, not compared", "n", len(rules))
        results.note("projects", name, str(error)[:300])
        return
    archive.unlink()
    files = java_files(root)
    if not (root / ".git").exists():
        (root / ".git").mkdir()
    for path in rules:
        rules_file(tools, results, root, name, path, files)
    default_rules(tools, results, root, name, files)
    google = evenly(files, 1000)
    for row, chosen in (("Google", google), ("AOSP", google[::4])):
        if not chosen:
            continue
        style, flags = STYLES[row]
        config = f'[fmt.java]\nstyle = "{style}"\n'
        format_compare(
            tools,
            results,
            "projects-fmt",
            row,
            root,
            chosen,
            flags,
            config,
            f"{name}: ",
        )
    shutil.rmtree(folder, ignore_errors=True)


FMT_COLUMNS = [
    ("files", "Files"),
    ("identical", "Identical"),
    ("settled_identical", "Official unstable, identical to its settled output"),
    ("both_reject", "Both reject"),
    ("official_crashes", "The official tool crashes"),
    ("never_settles", "The official tool never settles"),
    ("official_refuses_own", "The official tool refuses its own output"),
    ("different", "Different"),
    ("not_compared", "Not compared"),
    ("unstable", "Official not stable"),
]
LINT_COLUMNS = [
    ("files", "Files"),
    ("rules", "Rules that occur"),
    ("same", "Same"),
    ("missing", "Missing"),
    ("extra", "Extra"),
    ("differs", "Same place, other severity or message"),
    ("official_failed", "Files where the official tool fails"),
    ("rasp_failed", "Files rasp did not lint"),
]
COUNT = [("n", "Count")]
TABLES = [
    (
        "fmt-once",
        "Formatter: one run of each tool",
        "Style",
        [FMT_COLUMNS[i] for i in (0, 1, 3, 4, 7, 8)],
    ),
    (
        "fmt-binary",
        "Formatter: `rasp fmt` against the official tool",
        "Style",
        FMT_COLUMNS,
    ),
    (
        "fmt-settled",
        "Settled output, on the files where the official tool is not stable",
        "Style",
        [
            ("files", "Files"),
            ("identical", "Identical"),
            ("never_settles", "The official tool never settles"),
            ("other", "Other"),
        ],
    ),
    ("fmt-switches", "Formatter switches", "Switch", FMT_COLUMNS),
    (
        "lint-checkstyle",
        "Lint: checkstyle, built-in Google style",
        "Corpus",
        LINT_COLUMNS,
    ),
    ("lint-pmd", "Lint: PMD quickstart", "Corpus", LINT_COLUMNS),
    ("projects", "Whole projects", "", COUNT),
    (
        "rules-total",
        "Lint with the rules files of projects, up to 150 files each",
        "",
        COUNT,
    ),
    ("rules", "Outcome per rules file", "Outcome", COUNT),
    ("rules-places", "Findings of the compared rules files", "", LINT_COLUMNS),
    (
        "default",
        "Default rules on projects, up to 40 files each: runs",
        "Outcome",
        [("checkstyle", "Checkstyle"), ("pmd", "PMD")],
    ),
    ("default-places", "Default rules on projects: findings", "Tool", LINT_COLUMNS),
    ("projects-fmt", "Formatter on projects", "Style", FMT_COLUMNS),
]
NOT_COVERED = [
    "Lexer and parser against the parser of the JDK.",
    "Randomly changed files: the safety checks and the lint tables of changed corpus files.",
    (
        "The 335 modules of `checkstyle.xml` files from Maven Central, the styles of older Checkstyle versions "
        "and the PMD rule sets measured on every sixth corpus file: those files are not pinned in the repository."
    ),
    "All speed tables.",
    "A rules file that rasp finds by itself in the default rules run: that run uses only the Java files.",
]


def merge(reports):
    counts, sets = collections.Counter(), collections.defaultdict(set)
    differences, notes, shards = [], [], collections.defaultdict(set)
    meta = collections.defaultdict(set)
    for data in reports:
        found = shards[(data["part"], data["shards"])]
        if data["complete"]:
            found.add(data["shard"])
        for table, row, column, n in data["counts"]:
            counts[(table, row, column)] += n
        for name, values in data["sets"].items():
            sets[name].update(values)
        differences.extend(data["differences"])
        notes.extend(data["notes"])
        for key in ("java", "rasp", "commit"):
            if data.get(key):
                meta[key].add(data[key])
    missing = [
        f"{part} shard {index} of {total}"
        for (part, total), found in sorted(shards.items())
        for index in range(total)
        if index not in found
    ]
    return {
        "counts": counts,
        "sets": sets,
        "differences": sorted(differences),
        "notes": sorted(notes),
        "parts": sorted({part for part, _ in shards}),
        "missing": missing,
        "meta": {key: sorted(values) for key, values in meta.items()},
    }


def table_rows(merged, table, columns):
    counts = {
        (row, column): n
        for (name, row, column), n in merged["counts"].items()
        if name == table
    }
    if columns is LINT_COLUMNS:
        for row in {row for row, _ in counts}:
            counts[(row, "rules")] = len(merged["sets"].get(f"{table} {row} rules", ()))
    return counts


def markdown(merged, expected=()):
    lines = ["# Java parity", ""]
    for key, values in merged["meta"].items():
        lines.append(f"- {key}: {', '.join(values)}")
    lines += ["- google-java-format 2.0.0, checkstyle 14.5.0, PMD 7.30.0", ""]
    absent = [part for part in expected if part not in merged["parts"]]
    if merged["missing"] or absent:
        lines += [
            "**Incomplete run. No result from:** "
            + ", ".join(merged["missing"] + absent),
            "",
        ]
    for table, title, first, columns in TABLES:
        counts = table_rows(merged, table, columns)
        if not counts:
            continue
        columns = list(columns)
        known = {key for key, _ in columns}
        columns += [(key, key) for key in sorted({c for _, c in counts} - known)]
        rows = sorted({row for row, _ in counts}, key=row_order)
        lines += [f"## {title}", ""]
        lines.append(
            "| " + " | ".join([first or " "] + [header for _, header in columns]) + " |"
        )
        lines.append("| --- |" + " ---: |" * len(columns))
        for row in rows:
            cells = [f"{counts.get((row, key), 0):,}" for key, _ in columns]
            lines.append("| " + " | ".join([row] + cells) + " |")
        lines.append("")
    lines += (
        ["## Not reproduced by this workflow", ""]
        + [f"- {item}" for item in NOT_COVERED]
        + [""]
    )
    return "\n".join(lines)


def row_order(row):
    order = {"Google": 0, "AOSP": 1}
    return (order.get(row, 2), row)


def listing(entries):
    return "".join(f"[{table}] {file}: {detail}\n" for table, file, detail in entries)


def summary_section(title, entries, budget, where):
    lines, used, shown_count = [f"## {title}: {len(entries):,}", ""], 0, 0
    if not entries:
        return "\n".join(lines)
    lines.append("````text")
    for table, file, detail in entries:
        entry = f"[{table}] {file}: {detail}"
        if used + len(entry.encode()) > budget:
            break
        lines.append(entry.replace("````", "'''"))
        used += len(entry.encode()) + 1
        shown_count += 1
    lines.append("````")
    if shown_count < len(entries):
        lines.append(
            f"{len(entries) - shown_count:,} more are only in `{where}` of the run artifact."
        )
    return "\n".join(lines + [""])


def report(results, out, summary, expected):
    reports = [json.loads(path.read_text()) for path in sorted(results.rglob("*.json"))]
    merged = merge(reports)
    out.mkdir(parents=True, exist_ok=True)
    (out / "differences.txt").write_text(listing(merged["differences"]))
    (out / "notes.txt").write_text(listing(merged["notes"]))
    tables = markdown(merged, expected)
    (out / "tables.md").write_text(tables)
    text = "\n".join(
        [
            tables,
            summary_section(
                "Differences", merged["differences"], 600_000, "differences.txt"
            ),
            summary_section(
                "Files and rules files with a note",
                merged["notes"],
                200_000,
                "notes.txt",
            ),
        ]
    )
    if summary:
        with summary.open("a") as handle:
            handle.write(text)
    print(tables)
    print(
        f"{len(merged['differences'])} differences, {len(merged['notes'])} notes, written to {out}"
    )
    absent = [part for part in expected if part not in merged["parts"]]
    return 1 if merged["missing"] or absent or not reports else 0


def parse_shard(text):
    index, count = (int(part) for part in text.split("/"))
    if not 0 <= index < count:
        raise argparse.ArgumentTypeError(f"no shard {text}")
    return index, count


def version_of(command):
    code, stdout, stderr = run(command, None, 60)
    text = (stdout or stderr).strip()
    return text.splitlines()[0] if code == 0 and text else None


def measure(args):
    tools = Tools(args.tools, args.java, args.rasp, args.work, args.jobs)
    results = Results(args.part, args.shard)
    results.data["java"] = version_of([args.java, "--version"])
    results.data["rasp"] = version_of([tools.rasp, "--version"])
    results.data["commit"] = version_of(["git", "-C", str(ROOT), "rev-parse", "HEAD"])
    if args.part == "projects":
        chosen = projects_list()
        if args.only:
            chosen = [entry for entry in chosen if entry[0] in args.only.split(",")]
        if args.limit:
            chosen = evenly(chosen, args.limit)
        downloads = args.work / "downloads"
        downloads.mkdir(parents=True, exist_ok=True)
        for entry in shard_of(chosen, args.shard):
            started = time.monotonic()
            try:
                project(tools, results, entry, downloads.resolve())
            except (OSError, ValueError, KeyError, ExpatError) as error:
                results.add("projects", "comparison stopped, not fully compared", "n")
                results.differ(
                    "projects", entry[0], f"comparison stopped: {error!r}"[:600]
                )
            results.save(args.out)
            print(f"{entry[0]} {time.monotonic() - started:.0f} s", flush=True)
        results.data["complete"] = True
        results.save(args.out)
        return 0
    if not args.corpus:
        raise SystemExit("--corpus is needed")
    corpus = args.corpus.resolve()
    entries = corpus_entries(corpus)
    print(f"{len(entries)} different files in the corpus", flush=True)
    if args.part == "fmt-switches":
        entries = evenly(entries, 3000)
    elif args.limit:
        entries = evenly(entries, args.limit)
    entries = shard_of(entries, args.shard)
    compare = str(Path(args.compare).resolve()) if args.compare else None
    if args.part == "fmt-corpus":
        fmt_corpus(tools, results, entries, corpus, compare)
    elif args.part == "fmt-switches":
        fmt_switches(tools, results, entries, corpus)
    else:
        lint_corpus(tools, results, entries, corpus, args.part.removeprefix("lint-"))
    results.data["complete"] = True
    results.save(args.out)
    print(f"{len(results.differences)} differences, {len(results.notes)} notes")
    return 0


PARTS = ["fmt-corpus", "fmt-switches", "lint-checkstyle", "lint-pmd", "projects"]


def main():
    parser = argparse.ArgumentParser(
        description="Compare the Java tools of rasp with the official ones"
    )
    commands = parser.add_subparsers(dest="command", required=True)
    fetch = commands.add_parser("tools", help="download the pinned official tools")
    fetch.add_argument("folder", type=Path)
    measured = commands.add_parser("run", help="measure one shard of one part")
    measured.add_argument("part", choices=PARTS)
    measured.add_argument("--tools", type=Path, required=True)
    measured.add_argument("--rasp", required=True)
    measured.add_argument("--java", default="java")
    measured.add_argument(
        "--compare", help="the compare example of rasp-java, for one run of each tool"
    )
    measured.add_argument(
        "--corpus", type=Path, help="filled by scripts/java-corpus.py"
    )
    measured.add_argument("--work", type=Path, required=True)
    measured.add_argument("--out", type=Path, required=True)
    measured.add_argument("--shard", type=parse_shard, default=(0, 1))
    measured.add_argument(
        "--limit", type=int, help="take only this many files or projects, evenly picked"
    )
    measured.add_argument("--only", help="projects by name, comma separated")
    measured.add_argument("--jobs", type=int, default=os.cpu_count())
    merged = commands.add_parser("report", help="merge the shards")
    merged.add_argument("--results", type=Path, required=True)
    merged.add_argument("--out", type=Path, required=True)
    merged.add_argument("--summary", type=Path)
    merged.add_argument(
        "--expect", default="", help="parts that must have a result, comma separated"
    )
    args = parser.parse_args()
    if args.command == "tools":
        fetch_tools(args.folder)
        return 0
    if args.command == "report":
        expected = [part for part in args.expect.split(",") if part]
        return report(args.results, args.out, args.summary, expected)
    return measure(args)


if __name__ == "__main__":
    raise SystemExit(main())
