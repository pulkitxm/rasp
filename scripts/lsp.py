#!/usr/bin/env python3
import argparse
import hashlib
import json
import os
import queue
import statistics
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path

USAGE = """Measure the language server on a folder that holds one project per subfolder.

  lsp.py latency PROJECTS --rasp target/release/rasp [--edits 30] [--lines 2000]
      Opens the longest file under --lines lines of every project and prints the
      time from didOpen on a new server (cold) and from didChange on a running
      one (warm) to publishDiagnostics.

  lsp.py compare PROJECTS --rasp target/release/rasp [--files 20] [--unsaved]
      Opens --files files of every project and fails when the published findings
      differ from what rasp check, rasp lint and rasp spell print for the file,
      or when the formatted text differs from what rasp fmt prints.
      With --unsaved the text comes from the editor alone: the file on disk holds
      other text while the server runs and is put back afterwards. package.json
      is left out, because the config of the project is read from it.
"""

IN_PROCESS = {
    ".py",
    ".pyi",
    ".js",
    ".mjs",
    ".cjs",
    ".jsx",
    ".ts",
    ".mts",
    ".cts",
    ".tsx",
    ".vue",
    ".svelte",
    ".astro",
    ".sql",
}
OTHERS = {
    ".go",
    ".rs",
    ".rb",
    ".java",
    ".kt",
    ".css",
    ".scss",
    ".less",
    ".html",
    ".md",
    ".json",
    ".toml",
    ".yml",
    ".yaml",
    ".php",
    ".sh",
    ".swift",
    ".dart",
    ".c",
    ".h",
    ".cpp",
    ".graphql",
}
SKIPPED = {
    ".git",
    "node_modules",
    "dist",
    "build",
    "vendor",
    "out",
    "target",
    "coverage",
    "third_party",
}
PATIENCE = 60


def files_of(project):
    for folder, folders, names in os.walk(project):
        folders[:] = sorted(f for f in folders if f not in SKIPPED)
        for name in sorted(names):
            path = Path(folder, name)
            if path.suffix in IN_PROCESS | OTHERS and not path.is_symlink():
                yield path


def text_of(path):
    try:
        with open(path, encoding="utf-8", newline="") as file:
            return file.read()
    except UnicodeDecodeError:
        return None


class Server:
    def __init__(self, rasp, folder):
        self.process = subprocess.Popen(
            [rasp, "lsp"], cwd=folder, stdin=subprocess.PIPE, stdout=subprocess.PIPE
        )
        self.messages = queue.Queue()
        threading.Thread(target=self.listen, daemon=True).start()
        self.count = 0
        self.ask(
            "initialize",
            {
                "processId": None,
                "capabilities": {"general": {"positionEncodings": ["utf-32"]}},
                "workspaceFolders": [{"uri": folder.as_uri(), "name": folder.name}],
            },
        )
        self.tell("initialized", {})

    def listen(self):
        out = self.process.stdout
        while line := out.readline():
            length = int(line.split(b":")[1])
            out.readline()
            self.messages.put((time.perf_counter(), json.loads(out.read(length))))

    def send(self, message):
        body = json.dumps({"jsonrpc": "2.0", **message}).encode()
        self.process.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        self.process.stdin.flush()

    def tell(self, method, params):
        self.send({"method": method, "params": params})

    def wait(self, wanted):
        while True:
            at, message = self.messages.get(timeout=PATIENCE)
            if wanted(message):
                return at, message

    def ask(self, method, params):
        self.count += 1
        number = self.count
        self.send({"id": number, "method": method, "params": params})
        return self.wait(lambda m: m.get("id") == number and "method" not in m)[1]

    def open(self, path, text):
        self.uri = path.as_uri()
        item = {
            "uri": self.uri,
            "languageId": path.suffix[1:],
            "version": 1,
            "text": text,
        }
        self.tell("textDocument/didOpen", {"textDocument": item})

    def published(self, version):
        at, message = self.wait(
            lambda m: (
                m.get("method") == "textDocument/publishDiagnostics"
                and m["params"]["uri"] == self.uri
                and m["params"].get("version") == version
            )
        )
        return at, message["params"]["diagnostics"]

    def close(self, path):
        self.tell("textDocument/didClose", {"textDocument": {"uri": path.as_uri()}})

    def stop(self):
        self.ask("shutdown", None)
        self.tell("exit", None)
        self.process.wait(timeout=PATIENCE)


def pick(project, lines):
    best = None
    for path in files_of(project):
        text = text_of(path)
        if not text or ".min." in path.name or path.suffix in {".json", ".md", ".html"}:
            continue
        count = text.count("\n")
        if count < lines and (best is None or count > best[1]):
            best = (path, count, text)
    return best


def latency(args):
    rows = []
    slow = False
    for project in projects(args.projects):
        chosen = pick(project, args.lines)
        if chosen is None:
            continue
        path, count, text = chosen
        cold = []
        for _ in range(args.starts):
            started = time.perf_counter()
            server = Server(args.rasp, project)
            server.open(path, text)
            cold.append(server.published(1)[0] - started)
            server.stop()
        server = Server(args.rasp, project)
        server.open(path, text)
        server.published(1)
        warm = []
        end = {"line": text.count("\n"), "character": len(text.rsplit("\n", 1)[-1])}
        after = {"line": end["line"], "character": end["character"] + 1}
        for turn in range(args.edits):
            time.sleep(args.pause)
            version = turn + 2
            change = {"range": {"start": end, "end": end}, "text": " "}
            if turn % 2:
                change = {"range": {"start": end, "end": after}, "text": ""}
            started = time.perf_counter()
            server.tell(
                "textDocument/didChange",
                {
                    "textDocument": {"uri": path.as_uri(), "version": version},
                    "contentChanges": [change],
                },
            )
            warm.append(server.published(version)[0] - started)
        server.stop()
        warm.sort()
        worst = warm[int(len(warm) * 0.95)]
        slow |= statistics.median(warm) > 0.1
        rows.append(
            (
                project.name,
                path.suffix[1:],
                count,
                statistics.median(cold),
                statistics.median(warm),
                worst,
            )
        )
        print(
            "{:18} {:5} {:5} lines  cold {:6.1f} ms  warm {:6.1f} ms  p95 {:6.1f} ms".format(
                *rows[-1][:3], *(1000 * value for value in rows[-1][3:])
            ),
            flush=True,
        )
    return int(slow)


def column(item, lines):
    if not item["rule"].startswith("oxlint/") or item["line"] > len(lines):
        return item["column"]
    before = lines[item["line"] - 1].encode()[: item["column"] - 1]
    return len(before.decode(errors="replace")) + 1


def report(rasp, project, command, path):
    output = subprocess.run(
        [rasp, command, "--format", "json", str(path)],
        cwd=project,
        capture_output=True,
        env={**os.environ, "RASP_NO_CACHE": "1"},
        check=False,
    )
    incomplete = output.returncode not in {0, 1}
    if not output.stdout.strip():
        return [], incomplete
    lines = (text_of(path) or "").split("\n")
    findings = [
        (item["rule"], item["line"], column(item, lines), item["message"])
        for item in json.loads(output.stdout)["diagnostics"]
    ]
    return findings, incomplete


def from_server(server, path, text):
    server.open(path, text)
    published = server.published(1)[1]
    found = sorted(
        (
            item["code"],
            item["range"]["start"]["line"] + 1,
            item["range"]["start"]["character"] + 1,
            item["message"],
        )
        for item in published
        if item["code"] != "rasp/unchecked"
    )
    unchecked = [
        item["message"] for item in published if item["code"] == "rasp/unchecked"
    ]
    answer = server.ask(
        "textDocument/formatting",
        {
            "textDocument": {"uri": path.as_uri()},
            "options": {"tabSize": 2, "insertSpaces": True},
        },
    )
    server.close(path)
    return found, unchecked, answer


@contextmanager
def replaced_on_disk(path, wanted):
    if not wanted:
        yield
        return
    saved = path.read_bytes()
    path.write_bytes(b"\n")
    try:
        yield
    finally:
        path.write_bytes(saved)


def compared(args, project, server, path, text):
    with replaced_on_disk(path, args.unsaved):
        found, unchecked, answer = from_server(server, path, text)
    commands = ["check", "spell"] + (["lint"] if path.suffix in IN_PROCESS else [])
    reports = [report(args.rasp, project, command, path) for command in commands]
    expected = sorted(finding for findings, _ in reports for finding in findings)
    incomplete = any(incomplete for _, incomplete in reports)
    problems = []
    if found != expected:
        problems.append(
            f"findings differ: only server {sorted(set(found) - set(expected))[:3]}, only command line {sorted(set(expected) - set(found))[:3]}"
        )
    if path.suffix in IN_PROCESS and bool(unchecked) != incomplete:
        problems.append(f"unchecked: server {unchecked}, command line {incomplete}")
    formatted = subprocess.run(
        [args.rasp, "fmt", "--stdin-filepath", str(path)],
        cwd=project,
        input=text.removeprefix("\ufeff").encode(),
        capture_output=True,
        check=False,
    )
    refused = "error" in answer
    if refused != (formatted.returncode != 0):
        problems.append(
            f"formatting refused: server {refused}, command line {formatted.returncode}"
        )
    elif (
        not refused
        and applied(text, answer["result"]).removeprefix("\ufeff")
        != formatted.stdout.decode()
    ):
        problems.append("formatted text differs")
    return len(found), problems


def applied(text, edits):
    starts = [0]
    at = 0
    while at < len(text):
        c = text[at]
        at += 1
        if c == "\r" and text[at : at + 1] == "\n":
            at += 1
        if c in "\r\n":
            starts.append(at)

    def offset(position):
        if position["line"] >= len(starts):
            return len(text)
        return starts[position["line"]] + position["character"]

    placed = sorted(
        (
            (offset(e["range"]["start"]), offset(e["range"]["end"]), e["newText"])
            for e in edits
        ),
        reverse=True,
    )
    for start, end, new in placed:
        text = text[:start] + new + text[end:]
    return text


def compare(args):
    totals = {"projects": 0, "files": 0, "findings": 0, "problems": 0}

    def one(project):
        paths = [
            path
            for path in files_of(project)
            if path.stat().st_size < 400_000
            and not (args.unsaved and path.name == "package.json")
        ]
        paths.sort(
            key=lambda path: hashlib.sha256(
                str(path.relative_to(project)).encode()
            ).digest()
        )
        lines = []
        server = Server(args.rasp, project)
        files = findings = 0
        for path in paths[: args.files]:
            text = text_of(path)
            if text is None:
                continue
            count, problems = compared(args, project, server, path, text)
            files += 1
            findings += count
            lines += [f"{path}: {problem}" for problem in problems]
        server.stop()
        return project.name, files, findings, lines

    with ThreadPoolExecutor(args.jobs) as pool:
        for name, files, findings, lines in pool.map(one, projects(args.projects)):
            totals["projects"] += 1
            totals["files"] += files
            totals["findings"] += findings
            totals["problems"] += len(lines)
            print(
                f"{name}: {files} files, {findings} findings, {len(lines)} differences",
                flush=True,
            )
            for line in lines:
                print(f"  {line}")
    print(json.dumps(totals))
    return int(totals["problems"] > 0)


def projects(folder):
    return sorted(path.resolve() for path in Path(folder).iterdir() if path.is_dir())


def main():
    parser = argparse.ArgumentParser(usage=USAGE)
    commands = parser.add_subparsers(dest="command", required=True)
    for name, run in {"latency": latency, "compare": compare}.items():
        command = commands.add_parser(name)
        command.add_argument("projects")
        command.add_argument(
            "--rasp", required=True, type=lambda path: str(Path(path).resolve())
        )
        command.set_defaults(run=run)
        if name == "latency":
            command.add_argument("--edits", type=int, default=30)
            command.add_argument("--starts", type=int, default=5)
            command.add_argument("--lines", type=int, default=2000)
            command.add_argument("--pause", type=float, default=0.3)
        else:
            command.add_argument("--files", type=int, default=20)
            command.add_argument("--jobs", type=int, default=2)
            command.add_argument("--unsaved", action="store_true")
    args = parser.parse_args()
    return args.run(args)


if __name__ == "__main__":
    sys.exit(main())
