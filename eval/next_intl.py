#!/usr/bin/env python3
import argparse
import html
import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import time
import tomllib
import urllib.error
import urllib.parse
import urllib.request
from contextlib import contextmanager
from dataclasses import dataclass, field
from html.parser import HTMLParser
from pathlib import Path

HERE = Path(__file__).resolve().parent
PROJECTS = HERE / "next_intl.toml"
SKIPPED = {"script", "style", "template", "noscript"}
KEPT_HEADERS = ("location", "link", "set-cookie")
PACKAGES = ("next-intl", "use-intl")
WAIT = 90


class Page(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.lang = None
        self.text = []
        self.links = []
        self.alternates = []
        self.hidden = 0

    def handle_starttag(self, tag, attrs):
        values = dict(attrs)
        if tag in SKIPPED:
            self.hidden += 1
        elif tag == "html":
            self.lang = values.get("lang")
        elif tag == "a" and values.get("href"):
            self.links.append(values["href"])
        elif tag == "link" and values.get("hreflang"):
            self.alternates.append((values["hreflang"], values.get("href")))
        for name in ("aria-label", "alt", "placeholder", "title"):
            if values.get(name):
                self.text.append(f"[{name}] {values[name]}")

    def handle_endtag(self, tag):
        if tag in SKIPPED and self.hidden:
            self.hidden -= 1

    def handle_data(self, data):
        if not self.hidden:
            self.text.append(data)


@dataclass
class Seen:
    status: int
    lang: str | None = None
    text: list = field(default_factory=list)
    links: list = field(default_factory=list)
    alternates: list = field(default_factory=list)
    headers: dict = field(default_factory=dict)

    def differences(self, other):
        names = ("status", "lang", "text", "links", "alternates", "headers")
        return [name for name in names if getattr(self, name) != getattr(other, name)]


def visible(parts):
    lines = re.sub(r"[ \t\r\f\v]+", " ", "\n".join(parts)).split("\n")
    return [line.strip() for line in lines if line.strip()]


def read_page(status, headers, body, origin):
    seen = Seen(status)
    for name in KEPT_HEADERS:
        found = headers.get_all(name) or []
        if found:
            seen.headers[name] = [value.replace(origin, "") for value in found]
    if "html" in (headers.get("content-type") or ""):
        page = Page()
        page.feed(body.decode("utf-8", "replace"))
        seen.lang = page.lang
        seen.text = visible(page.text)
        seen.links = [html.unescape(link).replace(origin, "") for link in page.links]
        seen.alternates = [(lang, (href or "").replace(origin, "")) for lang, href in page.alternates]
    return seen


class Stay(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *_):
        return None


def request(origin, path, locale, cookie=None):
    opener = urllib.request.build_opener(Stay)
    headers = {"Accept-Language": locale, "User-Agent": "rasp-eval"}
    if cookie:
        headers["Cookie"] = f"{cookie}={locale}"
    asked = urllib.request.Request(origin + path, headers=headers)
    try:
        with opener.open(asked, timeout=60) as answer:
            return read_page(answer.status, answer.headers, answer.read(), origin)
    except urllib.error.HTTPError as error:
        with error:
            return read_page(error.code, error.headers, error.read(), origin)


def inner(link, base):
    joined = urllib.parse.urlsplit(urllib.parse.urljoin("http://here" + base, link))
    if joined.netloc != "here" or re.search(r"\.[a-z0-9]{2,5}$", joined.path) or joined.path.startswith("/api/"):
        return None
    return joined.path + (f"?{joined.query}" if joined.query else "")


def crawl(origin, project):
    found = {}
    for locale in project["locales"]:
        starts = ["/", *([] if project.get("cookie") else [f"/{locale}"]), *project.get("pages", [])]
        waiting = [(path, 0) for path in dict.fromkeys(starts)]
        known = {path for path, _ in waiting}
        while waiting and len([key for key in found if key[0] == locale]) < project.get("most-pages", 40):
            path, depth = waiting.pop(0)
            seen = request(origin, path, locale, project.get("cookie"))
            found[(locale, path)] = seen
            for link in [*seen.links, *seen.headers.get("location", [])]:
                target = inner(link, path)
                if target and target not in known and depth < project.get("depth", 2):
                    known.add(target)
                    waiting.append((target, depth + 1))
    return found


def free_port():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def run(command, folder, env, log):
    with log.open("ab") as out:
        out.write(f"\n$ {command}\n".encode())
        out.flush()
        done = subprocess.run(command, shell=True, cwd=folder, env=env, stdout=out, stderr=out, check=False)
    if done.returncode:
        tail = log.read_text("utf-8", "replace").splitlines()[-40:]
        raise SystemExit(f"`{command}` ended with {done.returncode} in {folder}\n" + "\n".join(tail))


@contextmanager
def served(project, folder, env, log):
    port = free_port()
    command = project.get("start", "npx next start").split() + ["-p", str(port)]
    with log.open("ab") as out:
        server = subprocess.Popen(command, cwd=folder, env=env, stdout=out, stderr=out, start_new_session=True)
    try:
        for _ in range(WAIT * 2):
            if server.poll() is not None:
                raise SystemExit(f"the server ended with {server.returncode}, see {log}")
            with socket.socket() as probe:
                probe.settimeout(1)
                if probe.connect_ex(("127.0.0.1", port)) == 0:
                    break
            time.sleep(0.5)
        else:
            raise SystemExit(f"the server did not start in {WAIT} seconds, see {log}")
        yield f"http://localhost:{port}"
    finally:
        os.killpg(server.pid, signal.SIGTERM)
        server.wait(timeout=30)


def pages_of(project, folder, env, log):
    shutil.rmtree(folder / ".next", ignore_errors=True)
    run(project.get("build", "npx next build"), folder, env, log)
    with served(project, folder, env, log) as origin:
        first = crawl(origin, project)
        again = {key: request(origin, key[1], key[0], project.get("cookie")) for key in first}
    steady = {key: seen for key, seen in first.items() if not seen.differences(again[key])}
    return steady, len(first) - len(steady)


def fetch(project, work):
    top = work / "code"
    if project.get("path"):
        shutil.copytree(HERE.parent / project["path"], top)
        return top
    top.mkdir(parents=True)
    commands = [
        "git init -q",
        f"git remote add origin https://github.com/{project['repo']}.git",
        f"git fetch -q --depth 1 --filter=blob:none origin {project['commit']}",
        "git checkout -q FETCH_HEAD",
    ]
    if project.get("alone"):
        commands.insert(2, f"git sparse-checkout set {project['folder']}")
    for command in commands:
        run(command, top, os.environ, work / "log.txt")
    return top / project["folder"] if project.get("alone") else top


def without_package(folder, top):
    for place in {folder, top}:
        for name in PACKAGES:
            path = place / "node_modules" / name
            if path.is_symlink():
                path.unlink()
            else:
                shutil.rmtree(path, ignore_errors=True)


def compare(name, project, rasp, work):
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    log = work / "log.txt"
    top = fetch(project, work)
    folder = top if project.get("alone") else top / project.get("folder", ".")
    env = {**os.environ, "NEXT_TELEMETRY_DISABLED": "1", **project.get("env", {})}
    run(project.get("install", "npm install --no-audit --no-fund"), top, env, log)
    for command in project.get("prepare", []):
        run(command, folder, env, log)
    before, unsteady = pages_of(project, folder, env, log)
    moved = subprocess.run(
        [rasp, "i18n", "migrate", "--write"], cwd=folder, capture_output=True, text=True, check=False
    )
    (work / "migrate.txt").write_text(moved.stdout + moved.stderr, "utf-8")
    if moved.returncode:
        raise SystemExit(f"rasp i18n migrate ended with {moved.returncode}\n{moved.stdout}{moved.stderr}")
    for command in project.get("after-migrate", []):
        run(command, folder, env, log)
    is_free = '"next-intl"' not in (folder / "package.json").read_text("utf-8")
    if is_free:
        without_package(folder, top)
    after, _ = pages_of(project, folder, env, log)
    changed = []
    for key, seen in sorted(before.items()):
        now = after.get(key, Seen(0))
        fields = seen.differences(now)
        if fields:
            changed.append({
                "locale": key[0],
                "path": key[1],
                "fields": {each: [getattr(seen, each), getattr(now, each)] for each in fields},
            })
    important = [each for each in changed if {"status", "lang", "text"} & each["fields"].keys()]
    result = {
        "name": name,
        "pages": len(before),
        "languages": len({key[0] for key in before}),
        "texts": sum(len(seen.text) for seen in before.values()),
        "unsteady": unsteady,
        "different": len(important),
        "other-differences": len(changed) - len(important),
        "next-intl-removed": is_free,
        "left": moved.stdout,
        "changed": changed,
    }
    (work / "result.json").write_text(json.dumps(result, indent=2, ensure_ascii=False), "utf-8")
    return result


def report(result):
    lines = [
        f"## {result['name']}",
        "",
        f"{result['pages']} pages in {result['languages']} languages, {result['texts']} visible texts: "
        f"{result['different']} pages with another text, status or html lang, "
        f"{result['other-differences']} with another link or header. "
        f"{result['unsteady']} pages change by themselves and were left out. "
        f"next-intl removed: {'yes' if result['next-intl-removed'] else 'no'}.",
        "",
    ]
    for each in result["changed"][:20]:
        lines.append(f"- `{each['path']}` asked for in {each['locale']}")
        for name, (before, after) in each["fields"].items():
            old, new = before, after
            if name == "text":
                old = [line for line in before if line not in after][:3]
                new = [line for line in after if line not in before][:3]
            lines.append(f"  - {name}: `{str(old)[:300]}` became `{str(new)[:300]}`")
    return "\n".join(lines)


def main():
    projects = tomllib.loads(PROJECTS.read_text("utf-8"))["project"]
    parser = argparse.ArgumentParser(description="Compare a next-intl project before and after rasp i18n migrate")
    parser.add_argument("names", nargs="*", help="projects of next_intl.toml, all of them when empty")
    parser.add_argument("--rasp", default="rasp", help="the rasp to run")
    parser.add_argument("--work", type=Path, required=True, help="an empty folder for the projects")
    parser.add_argument("--list", action="store_true", help="print the names as JSON")
    args = parser.parse_args()
    if args.list:
        print(json.dumps([name for name, project in projects.items() if "repo" in project]))
        return 0
    unknown = [name for name in args.names if name not in projects]
    if unknown:
        parser.error(f"unknown project {', '.join(unknown)}")
    failed = False
    for name in args.names or projects:
        result = compare(name, projects[name], args.rasp, args.work.resolve() / name)
        print(report(result))
        failed |= bool(result["different"]) or not result["pages"]
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
