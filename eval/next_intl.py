#!/usr/bin/env python3
import argparse
import gzip
import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import threading
import time
import tomllib
import urllib.error
import urllib.parse
import urllib.request
from contextlib import contextmanager
from dataclasses import asdict, dataclass, field
from difflib import SequenceMatcher
from html.parser import HTMLParser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import next_intl_browser as browser

HERE = Path(__file__).resolve().parent
PROJECTS = HERE / "next_intl.toml"
SKIPPED = {"script", "style", "template", "noscript", "svg"}
INLINE = {
    "a",
    "abbr",
    "b",
    "bdi",
    "bdo",
    "code",
    "em",
    "i",
    "kbd",
    "mark",
    "s",
    "small",
    "span",
    "strong",
    "sub",
    "sup",
    "time",
    "u",
}
SPOKEN = ("aria-label", "alt", "placeholder", "title")
PACKAGES = ("next-intl", "use-intl")
MOST_PAGES = 60
MOST_SHOWN = 120
MOST_REDIRECTS = 5
STRANGE = ("/xx", "/xx.html", "/sitemap-xx.xml", "/favicon-xx.png")
WAIT = 90
UNKNOWN = "not explained"
LISTS = ("to do by hand, because it cannot be moved:", "different after the move:")
OFFLINE = {
    "NODE_USE_ENV_PROXY": "1",
    "HTTP_PROXY": "http://127.0.0.1:9",
    "HTTPS_PROXY": "http://127.0.0.1:9",
    "NO_PROXY": "localhost,127.0.0.1",
}


class Page(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.seen = Seen(0)
        self.parts = []
        self.hidden = []
        self.in_title = False

    def handle_starttag(self, tag, attrs):
        values = {name: value or "" for name, value in attrs}
        seen = self.seen
        if tag not in INLINE:
            self.parts.append("\n")
        if tag == "html":
            seen.lang, seen.dir = values.get("lang"), values.get("dir")
        elif tag == "title" and not self.hidden and seen.title is None:
            self.in_title, seen.title = True, ""
        elif tag == "a" and "href" in values:
            seen.links.append(values["href"])
        elif tag == "script" and values.get("src") and "nomodule" not in values:
            seen.scripts.append(values["src"])
        elif tag == "link" and values.get("hreflang"):
            seen.alternates.append(f"{values['hreflang']} {values.get('href')}")
        elif tag == "link" and values.get("rel") == "canonical":
            seen.canonical = values.get("href")
        elif tag == "meta":
            self.meta(values)
        for name in SPOKEN:
            if values.get(name) and not self.hidden:
                self.parts.append(f"\n[{name}] {' '.join(values[name].split())}\n")
        if tag in SKIPPED:
            self.hidden.append(tag)

    def handle_startendtag(self, tag, attrs):
        self.handle_starttag(tag, attrs)
        if tag in SKIPPED:
            self.hidden.pop()

    def meta(self, values):
        name = (
            values.get("name")
            or values.get("property")
            or values.get("http-equiv")
            or ""
        )
        content = values.get("content", "")
        if name == "description":
            self.seen.description = content
        elif name == "refresh":
            self.seen.location = content
        elif name.startswith(("og:", "twitter:")) and "image" not in name:
            self.seen.cards.append(f"{name} {content}")

    def handle_endtag(self, tag):
        if tag == "title":
            self.in_title = False
        if tag in self.hidden:
            while self.hidden.pop() != tag:
                continue
        if tag not in INLINE:
            self.parts.append("\n")

    def handle_data(self, data):
        if self.in_title:
            self.seen.title += data
        elif not self.hidden:
            self.parts.append(data)

    def handle_comment(self, _):
        return


@dataclass
class Seen:
    status: int
    location: str | None = None
    lang: str | None = None
    dir: str | None = None
    title: str | None = None
    description: str | None = None
    canonical: str | None = None
    text: list = field(default_factory=list)
    alternates: list = field(default_factory=list)
    cards: list = field(default_factory=list)
    links: list = field(default_factory=list)
    headers: list = field(default_factory=list)
    shown: dict = field(default_factory=dict)
    scripts: list = field(default_factory=list)
    size: int = 0

    def values(self):
        names = (
            "status", "location", "lang", "dir", "title", "description", "canonical",
            "text", "alternates", "cards", "links", "headers",
        )  # fmt: skip
        return {**{name: getattr(self, name) for name in names}, **self.shown}


def packed(data):
    return len(gzip.compress(data, 9, mtime=0))


def read_page(status, headers, body, origin):
    kind = headers.get("content-type") or ""
    content = (
        body.decode("utf-8", "replace").replace(origin, "")
        if re.search("html|xml|text|json", kind)
        else ""
    )
    if "html" in kind:
        page = Page()
        page.feed(content)
        page.close()
        seen = page.seen
        seen.text = browser.lines_of("".join(page.parts))
    else:
        seen = Seen(status, text=browser.lines_of(content.replace("><", ">\n<")))
    seen.status = status
    seen.size = packed(body)
    if headers.get("location"):
        seen.location = headers["location"].replace(origin, "") or "/"
    links = ",".join(headers.get_all("link") or []).replace(origin, "")
    name = "link on a redirect" if 300 <= status < 400 else "link"
    seen.headers += [
        f"{name}: {each}"
        for each in re.split(r",\s*(?=<)", links)
        if each and "rel=preload" not in each
    ]
    seen.headers += sorted(
        f"set-cookie: {value}" for value in headers.get_all("set-cookie") or []
    )
    return seen


class Stay(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *_):
        return None


def ask(address, headers):
    opener = urllib.request.build_opener(Stay)
    try:
        with opener.open(
            urllib.request.Request(address, headers=headers), timeout=60
        ) as answer:
            return answer.status, answer.headers, answer.read()
    except urllib.error.HTTPError as error:
        with error:
            return error.code, error.headers, error.read()


def request(origin, path, locale, cookie=None):
    headers = {"Accept-Language": locale, "User-Agent": "rasp-eval"}
    if cookie:
        headers["Cookie"] = f"{cookie}={locale}"
    return read_page(*ask(origin + path, headers), origin)


def inner(link, base):
    joined = urllib.parse.urlsplit(urllib.parse.urljoin("http://here" + base, link))
    is_file = re.search(r"\.[A-Za-z0-9]{2,5}$", joined.path)
    if (
        joined.netloc != "here"
        or is_file
        or joined.path.startswith(("/api/", "/_next/"))
    ):
        return None
    path = urllib.parse.quote(joined.path, safe="/%:@!$&'()*+,;=~-._[]")
    return path + (f"?{joined.query}" if joined.query else "")


def local(address):
    parts = urllib.parse.urlsplit(address)
    return parts.path + (f"?{parts.query}" if parts.query else "")


def language_of(path, project):
    first = (
        path.removeprefix(project.get("base", ""))
        .split("?")[0]
        .strip("/")
        .split("/")[0]
        .lower()
    )
    return next(
        (locale for locale in project["locales"] if locale.lower() == first), None
    )


def starts_of(origin, project, locale):
    cookie, base = project.get("cookie"), project.get("base", "")
    own = "" if cookie else f"/{locale}"
    asked = [
        "/",
        own or "/",
        f"{own}/no-such-page",
        *project.get("pages", []),
        "/robots.txt",
        "/sitemap.xml",
    ]
    starts = [(base + path).removesuffix("/") if base else path for path in asked]
    sitemap = request(origin, f"{base}/sitemap.xml", locale, cookie)
    named = re.findall(r"<loc>([^<]+)</loc>", "".join(sitemap.text))
    return [*starts, *(local(each) for each in named)]


def next_pages(seen, path, locale):
    for link in [*seen.links, *([seen.location] if seen.location else [])]:
        yield inner(link, path)
    for alternate in seen.alternates:
        language, _, link = alternate.partition(" ")
        if language.lower() == locale.lower():
            yield inner(local(link), path)


def crawl(origin, project):
    found, left = {}, set()
    most = project.get("most-pages", MOST_PAGES)
    for locale in project["locales"]:
        starts = starts_of(origin, project, locale)
        waiting = [
            path
            for path in dict.fromkeys(starts)
            if language_of(path, project) in (None, locale)
        ]
        known = set(waiting)
        count = 0
        while waiting:
            path = waiting.pop(0)
            if count >= most:
                left.add((locale, path))
                continue
            seen = request(origin, path, locale, project.get("cookie"))
            found[(locale, path)] = seen
            count += 1
            for target in next_pages(seen, path, locale):
                if (
                    target
                    and target not in known
                    and language_of(target, project) in (None, locale)
                ):
                    known.add(target)
                    waiting.append(target)
    return found, len(left)


def deeper_page(pages, project, locale):
    base = project.get("base", "")
    for (asked, path), seen in pages.items():
        plain = path.split("?")[0]
        rest = plain.removeprefix(base)
        if language_of(plain, project):
            rest = "/" + rest.strip("/").partition("/")[2]
        is_page = (
            seen.status == 200 and seen.scripts and not re.search(r"\.(xml|txt)$", rest)
        )
        if asked == locale and is_page and rest.strip("/"):
            return plain, rest
    return None


def strange_addresses(pages, project, locale):
    base = project.get("base", "")
    known, rest = deeper_page(pages, project, locale) or (
        f"{base}/{locale}/about",
        "/about",
    )
    yield from (base + path for path in STRANGE)
    yield from (f"{base}/{language}{rest}" for language in ("xx", "x.x"))
    yield f"{known.rstrip('/')}/no-such-page"


def next_step(seen, path):
    joined = urllib.parse.urlsplit(
        urllib.parse.urljoin("http://here" + path, seen.location or "//away")
    )
    return local(joined.geturl()) if joined.netloc == "here" else None


def ask_strange(origin, project, pages):
    found = {}
    if project.get("cookie"):
        return found
    for locale in project["locales"]:
        for path in strange_addresses(pages, project, locale):
            for _ in range(MOST_REDIRECTS):
                if path is None or (locale, path) in pages or (locale, path) in found:
                    break
                found[(locale, path)] = seen = request(origin, path, locale)
                path = next_step(seen, path)
    return found


def run(command, folder, env, log):
    with log.open("ab") as out:
        out.write(f"\n$ {command}\n".encode())
        out.flush()
        done = subprocess.run(
            command,
            shell=True,
            cwd=folder,
            env=env,
            stdout=out,
            stderr=out,
            check=False,
        )
    if done.returncode:
        tail = log.read_text("utf-8", "replace").splitlines()[-60:]
        raise Failed(f"`{command}` ended with {done.returncode}\n" + "\n".join(tail))


class Failed(Exception):
    pass


class Refused(Failed):
    pass


@contextmanager
def served(project, folder, env, log):
    port = browser.free_port()
    command = project.get("start", "npx next start -p {port}").replace(
        "{port}", str(port)
    )
    env = {**env, "PORT": str(port), **({} if project.get("online") else OFFLINE)}
    with log.open("ab") as out:
        server = subprocess.Popen(
            command,
            shell=True,
            cwd=folder,
            env=env,
            stdout=out,
            stderr=out,
            start_new_session=True,
        )
    try:
        for _ in range(WAIT * 2):
            if server.poll() is not None:
                raise Failed(
                    f"the server ended with {server.returncode}\n{log.read_text('utf-8', 'replace')[-3000:]}"
                )
            with socket.socket() as probe:
                probe.settimeout(1)
                if probe.connect_ex(("127.0.0.1", port)) == 0:
                    break
            time.sleep(0.5)
        else:
            raise Failed(f"the server did not start in {WAIT} seconds")
        yield f"http://localhost:{port}"
    finally:
        if server.poll() is None:
            os.killpg(server.pid, signal.SIGTERM)
            server.wait(timeout=30)


def to_show(pages, project):
    by_locale = {locale: [] for locale in project["locales"]}
    for (locale, path), seen in pages.items():
        if not re.search(r"\.(xml|txt)$", path):
            by_locale[locale].append((locale, path))
    each = max(1, project.get("most-shown", MOST_SHOWN) // len(by_locale))
    return {locale: keys[:each] for locale, keys in by_locale.items()}


def show(pages, project, origin, log):
    if not browser.driver():
        return
    with browser.chrome(log) as address:
        for locale, keys in to_show(pages, project).items():
            with browser.opened(address, origin, locale, project.get("cookie")) as tab:
                for key in keys:
                    pages[key].shown = tab.look(origin, key[1])


def weigh(pages, origin):
    sizes = {}
    for (_, path), seen in pages.items():
        addresses = {
            urllib.parse.urljoin(origin + path, script) for script in seen.scripts
        }
        for address in addresses - sizes.keys():
            is_own = address.startswith(origin + "/")
            sizes[address] = packed(ask(address, {})[2]) if is_own else 0
        seen.scripts = sum(sizes[address] for address in addresses)


def pages_of(project, folder, env, log, first=None):
    shutil.rmtree(folder / ".next", ignore_errors=True)
    run(project.get("build", "npx next build"), folder, env, log)
    left = 0
    with served(project, folder, env, log) as origin:
        if first is None:
            pages, left = crawl(origin, project)
            strange = ask_strange(origin, project, pages)
        else:
            pages, strange = (
                {
                    key: request(origin, key[1], key[0], project.get("cookie"))
                    for key in keys
                }
                for keys in first
            )
        weigh(pages, origin)
        show(pages, project, origin, log)
    return (pages, strange), left


def is_same(first, second, now):
    if first == second:
        return now == first
    if (
        not isinstance(first, list)
        or not isinstance(second, list)
        or not isinstance(now, list)
    ):
        return True
    pattern = ""
    for kind, start, end, other, last in SequenceMatcher(
        None, first, second, autojunk=False
    ).get_opcodes():
        if kind == "equal":
            pattern += "".join(
                re.escape(json.dumps(line) + "\n") for line in first[start:end]
            )
        else:
            low, high = sorted((end - start, last - other))
            pattern += rf"(?:[^\n]*\n){{{low},{high}}}"
    return (
        re.fullmatch(pattern, "".join(json.dumps(line) + "\n" for line in now))
        is not None
    )


def changes(first, second, now):
    old, control, new = first.values(), second.values(), now.values()
    if "not opened" in {**first.shown, **second.shown}:
        old = {
            name: value
            for name, value in old.items()
            if name not in {**first.shown, **second.shown}
        }
    return {
        name: [old[name], new.get(name)]
        for name in old
        if not is_same(old[name], control.get(name), new.get(name))
    }


def changed_pages(before, control, after):
    pages = []
    for key, seen in before.items():
        fields = changes(seen, control[key], after[key])
        if fields:
            pages.append({"locale": key[0], "path": key[1], "fields": fields})
    return pages


def noise(first, second):
    old, control = first.values(), second.values()
    return [name for name in old if old[name] != control.get(name)]


def parts(before, after):
    if not isinstance(before, list) or not isinstance(after, list):
        yield before, after
        return
    for kind, start, end, other, last in SequenceMatcher(
        None, before, after, autojunk=False
    ).get_opcodes():
        if kind != "equal":
            yield before[start:end], after[other:last]


def grouped(changed):
    groups = {}
    for each in changed:
        for name, (before, after) in each["fields"].items():
            for old, new in parts(before, after):
                key = json.dumps([name, old, new, each["locale"]], ensure_ascii=False)
                group = groups.setdefault(
                    key,
                    {
                        "field": name,
                        "before": old,
                        "after": new,
                        "pages": 0,
                        "example": each["path"],
                        "locale": each["locale"],
                    },
                )
                group["pages"] += 1
    return sorted(groups.values(), key=lambda group: -group["pages"])


def git(folder, *words):
    who = [
        "-c",
        "user.name=eval",
        "-c",
        "user.email=eval@example.com",
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "commit.gpgsign=false",
    ]
    done = subprocess.run(
        ["git", *who, *words], cwd=folder, capture_output=True, text=True, check=False
    )
    if done.returncode:
        raise Failed(f"git {words[0]} ended with {done.returncode}\n{done.stderr}")
    return done.stdout


def fetch(project, work, log):
    top = work / "code"
    if project.get("path"):
        shutil.copytree(HERE.parent / project["path"], top)
        git(top, "init", "-q")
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
        run(command, top, os.environ, log)
    if project.get("alone"):
        folder = work / "alone"
        shutil.move(top / project["folder"], folder)
        git(folder, "init", "-q")
        return folder
    return top


def edit(folder, edits):
    for each in edits:
        path = folder / each["file"]
        text = path.read_text("utf-8")
        if each["find"] not in text:
            raise Failed(f"{each['file']} does not contain {each['find']!r}")
        path.write_text(text.replace(each["find"], each["replace"]), "utf-8")


def package_places(folder, top, aside):
    for number, place in enumerate(dict.fromkeys((folder, top))):
        for name in PACKAGES:
            yield place / "node_modules" / name, aside / f"{number}-{name}"


def without_package(folder, top, aside):
    aside.mkdir(exist_ok=True)
    for path, kept in package_places(folder, top, aside):
        if os.path.lexists(path):
            path.rename(kept)


def with_package(folder, top, aside):
    for path, kept in package_places(folder, top, aside):
        if os.path.lexists(path):
            shutil.rmtree(kept, ignore_errors=True)
        elif os.path.lexists(kept):
            kept.rename(path)


def kept_pages(path, answers=None):
    if answers is not None:
        listed = [
            [[*key, asdict(seen)] for key, seen in pages.items()] for pages in answers
        ]
        path.write_text(json.dumps(listed, ensure_ascii=False), "utf-8")
    listed = json.loads(path.read_text("utf-8"))
    return [
        {(locale, at): Seen(**seen) for locale, at, seen in pages} for pages in listed
    ]


def commit_all(top):
    git(top, "add", "-A")
    git(top, "commit", "-q", "--allow-empty", "-m", "before the move")


def migrate(rasp, folder, top, work):
    commit_all(top)
    asked = [rasp, "i18n", "migrate", "--write"]
    done = subprocess.run(
        asked, cwd=folder, capture_output=True, text=True, check=False
    )
    is_refused = done.returncode != 0
    if is_refused:
        if git(top, "status", "--porcelain"):
            raise Failed(
                f"rasp i18n migrate refused the move and still changed files\n{done.stdout}{done.stderr}"
            )
        done = subprocess.run(
            [*asked, "--force"], cwd=folder, capture_output=True, text=True, check=False
        )
    said = done.stdout + done.stderr
    git(top, "add", "-A")
    diff = git(top, "diff", "--cached", "HEAD")
    (work / "migrate.txt").write_text(said, "utf-8")
    (work / "moved.diff").write_text(diff, "utf-8")
    if done.returncode or not diff:
        stopped = Refused if is_refused else Failed
        raise stopped(
            f"rasp i18n migrate ended with {done.returncode} and changed {'something' if diff else 'nothing'}\n{said}"
        )
    return said, is_refused


def left_over(said, titles=LISTS):
    left, is_listed = [], False
    for line in said.splitlines():
        if line in LISTS:
            is_listed = line in titles
        elif is_listed and line.startswith("  "):
            left.append(line.strip())
        else:
            is_listed = False
    return left


def average(pages, name):
    values = [
        getattr(seen, name)
        for seen in pages.values()
        if seen.status == 200 and seen.scripts
    ]
    return round(sum(values) / len(values)) if values else 0


def compare(name, project, rasp, work, types=None, is_again=False):
    if not (is_again and (work / "before.json").exists()):
        shutil.rmtree(work, ignore_errors=True)
        work.mkdir(parents=True)
    result = {
        "name": name,
        **{
            key: project.get(key)
            for key in ("repo", "commit", "folder", "license", "kind")
        },
        "locales": project["locales"],
        "stage": "install",
        "left": [],
        "by hand": [each["why"] for each in project.get("by-hand", [])],
        "changed": [],
    }
    try:
        with answering(project) as project:
            steps(result, project, rasp, work, types)
    except Refused as error:
        result |= {"refused": True, "left": left_over(str(error)), "error": str(error)}
    except Failed as error:
        result["error"] = str(error)
    (work / "result.json").write_text(
        json.dumps(result, indent=2, ensure_ascii=False), "utf-8"
    )
    return result


@contextmanager
def answering(project):
    if "answer" not in project:
        yield project
        return
    answer = project["answer"].encode()

    class Service(BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(200)
            self.send_header("content-type", "application/json")
            self.send_header("content-length", str(len(answer)))
            self.end_headers()
            self.wfile.write(answer)

        def log_message(self, *_):
            pass

    with ThreadingHTTPServer(("127.0.0.1", 0), Service) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        place = f"http://127.0.0.1:{server.server_port}"
        env = {
            name: value.replace("{service}", place)
            for name, value in project.get("env", {}).items()
        }
        try:
            yield {**project, "env": env}
        finally:
            server.shutdown()


def before_the_move(result, project, work, log):
    top = fetch(project, work, log)
    folder = folder_of(project, top)
    env = environment(project)
    edit(folder, project.get("edits", []))
    run(project.get("install", "npm install --no-audit --no-fund"), top, env, log)
    for command in project.get("prepare", []):
        run(command, folder, env, log)
    result["stage"] = "build before"
    first, not_fetched = pages_of(project, folder, env, log)
    before = first[0]
    if not any(seen.status == 200 and seen.scripts for seen in before.values()):
        statuses = sorted(
            {f"{path} {seen.status}" for (_, path), seen in before.items()}
        )
        raise Failed(f"no page answered with 200: {', '.join(statuses[:20])}")
    second, _ = pages_of(project, folder, env, log, first)
    commit_all(top)
    (work / "place.json").write_text(json.dumps([str(top), not_fetched]), "utf-8")
    kept_pages(work / "before.json", [*first, *second])


def folder_of(project, top):
    return top if project.get("alone") else top / project.get("folder", ".")


def environment(project):
    return {
        **os.environ,
        "NEXT_TELEMETRY_DISABLED": "1",
        "TZ": "UTC",
        **project.get("env", {}),
    }


def steps(result, project, rasp, work, types):
    log = work / "log.txt"
    if not (work / "before.json").exists():
        before_the_move(result, project, work, log)
    place, result["not fetched"] = json.loads((work / "place.json").read_text("utf-8"))
    top = Path(place)
    folder, env = folder_of(project, top), environment(project)
    git(top, "reset", "-q", "--hard")
    git(top, "clean", "-fdq")
    with_package(folder, top, work / "removed")
    *first, old_again, strange_again = kept_pages(work / "before.json")
    second = [old_again, strange_again]
    before, strange = first
    control = second[0]
    result |= {
        "pages": len(before),
        "addresses": len(strange),
        "in a browser": sum(
            bool(seen.shown)
            and "not opened" not in {**seen.shown, **control[key].shown}
            for key, seen in before.items()
        ),
        "texts": sum(len(seen.text) for seen in before.values()),
        "noise": sorted(
            {
                name
                for old, new in zip(first, second, strict=True)
                for key in old
                for name in noise(old[key], new[key])
            }
        ),
        "stage": "migrate",
    }
    said, result["refused"] = migrate(rasp, folder, top, work)
    result["left"] = left_over(said)
    edit(folder, project.get("by-hand", []))
    result["next-intl removed"] = '"next-intl"' not in (
        folder / "package.json"
    ).read_text("utf-8")
    if result["next-intl removed"]:
        without_package(folder, top, work / "removed")
    if types and project.get("types"):
        shutil.copy(types, folder / project["types"])
    result["stage"] = "build after"
    now, _ = pages_of(project, folder, env, log, first)
    after = now[0]
    differing = [changed_pages(*each) for each in zip(first, second, now, strict=True)]
    changed = [page for pages in differing for page in pages]
    result |= {
        "stage": "compared",
        "equal": len(before) - len(differing[0]),
        "equal addresses": len(strange) - len(differing[1]),
        "asked addresses": [
            {
                "locale": key[0],
                "path": key[1],
                "location": seen.location,
                "status": [seen.status, now[1][key].status],
            }
            for key, seen in strange.items()
        ],
        "javascript": [average(before, "scripts"), average(after, "scripts")],
        "html": [average(before, "size"), average(after, "size")],
        "groups": grouped(changed),
        "changed": changed,
    }


def reason_of(group, reasons, name):
    before, after = (
        json.dumps(group[side], ensure_ascii=False) for side in ("before", "after")
    )
    change = f"{group['locale']}: {before} -> {after}"
    for reason in reasons:
        is_here = (
            name in reason.get("projects", [name])
            and group["field"] in reason["fields"]
        )
        if is_here and re.fullmatch(reason["change"], change):
            return reason["why"]
    return None


def unexplained(result, reasons):
    return [
        group
        for group in result.get("groups", [])
        if not reason_of(group, reasons, result["name"])
    ]


def is_good(result, reasons):
    return outcome(result, reasons) in ("equal", "explained", "refused")


def outcome(result, reasons):
    if result.get("refused"):
        return "refused"
    if result["stage"] != "compared":
        return result["stage"]
    if not result["groups"]:
        return "equal"
    return "different" if unexplained(result, reasons) else "explained"


def report(result, reasons=()):
    lines = [f"## {result['name']}", ""]
    if result["stage"] != "compared":
        lines += [
            f"Stopped at: {result['stage']}",
            "",
            "```",
            result["error"][-6000:],
            "```",
        ]
        return "\n".join(lines)
    old, new = result["javascript"]
    lines += [
        f"{result['equal']} of {result['pages']} pages in {len(result['locales'])} languages are equal, "
        f"{result['in a browser']} of them also opened in a browser, {result['texts']} texts. "
        f"{result['equal addresses']} of {result['addresses']} addresses with an unknown language or page are equal. "
        f"JavaScript per page {old} to {new} bytes, HTML {result['html'][0]} to {result['html'][1]} bytes, gzipped. "
        f"Refused without --force: {'yes' if result['refused'] else 'no'}. next-intl removed: {'yes' if result['next-intl removed'] else 'no'}. "
        f"Changes by itself: {', '.join(result['noise']) or 'nothing'}. Not fetched: {result['not fetched']}.",
        "",
    ]
    lines += [f"- left: {each}" for each in result["left"]]
    for group in result["groups"][:60]:
        why = reason_of(group, reasons, result["name"])
        lines.append(
            f"- {group['field']} on {group['pages']} pages, such as `{group['example']}` in {group['locale']}: "
            f"`{str(group['before'])[:300]}` became `{str(group['after'])[:300]}`"
            + (f" ({why})" if why else "")
        )
    return "\n".join(lines)


def row(result, reasons):
    kept = ("name", "repo", "commit", "folder", "license", "kind")
    line = {key: result[key] for key in kept if result.get(key)}
    line["languages"] = len(result["locales"])
    line["result"] = outcome(result, reasons)
    line["left"] = result["left"]
    line["byHand"] = result["by hand"]
    line["refused"] = result.get("refused", False)
    if result["stage"] != "compared":
        line["error"] = result["error"].splitlines()[0]
        return line
    explained = {}
    for page in result["changed"]:
        for group in grouped([page]):
            why = reason_of(group, reasons, result["name"]) or UNKNOWN
            status = (
                (group["before"], group["after"])
                if group["field"] == "status"
                else None
            )
            entry = explained.setdefault(
                (why, group["field"], status), {**group, "why": why, "pages": set()}
            )
            entry["pages"].add((page["locale"], page["path"]))
    different = [
        {**entry, "pages": len(entry["pages"])} for entry in explained.values()
    ]
    line |= {
        "pages": result["pages"],
        "notFetched": result["not fetched"],
        "inBrowser": result["in a browser"],
        "texts": result["texts"],
        "equal": result["equal"],
        "addresses": result["addresses"],
        "equalAddresses": result["equal addresses"],
        "different": sorted(different, key=lambda entry: -entry["pages"]),
        "nextIntlRemoved": result["next-intl removed"],
        "javascript": dict(zip(("before", "after"), result["javascript"], strict=True)),
        "html": dict(zip(("before", "after"), result["html"], strict=True)),
    }
    return line


def only_status(page):
    fields = page["fields"]
    return (
        {**page, "fields": {"status": fields["status"]}} if "status" in fields else page
    )


def why(result, reasons):
    parts = []
    if result["stage"] in ("install", "build before"):
        return (
            f"does not build before the move either: {result['error'].splitlines()[0]}"
        )
    if result.get("refused"):
        count = len(result["to do"])
        parts.append(
            f"{count} {'thing' if count == 1 else 'things'} to do by hand, so nothing is written without --force"
        )
    if result["stage"] != "compared":
        stopped = {
            "migrate": "with --force there is nothing it can write",
            "build after": "the rest alone does not build",
        }
        parts.append(
            stopped[result["stage"]]
            if result.get("refused")
            else f"stopped at: {result['stage']}"
        )
    different = row(
        {**result, "changed": [only_status(page) for page in result["changed"]]},
        reasons,
    ).get("different", [])
    parts += [entry["why"] for entry in different if entry["why"] != UNKNOWN]
    parts += [
        f"{entry['pages']} {'address' if entry['pages'] == 1 else 'addresses'} such as {entry['example']} "
        + (
            f"answered {entry['before']} and now {entry['after']}"
            if entry["field"] == "status"
            else f"with another {entry['field']}"
        )
        for entry in different
        if entry["why"] == UNKNOWN
    ]
    if named := result.get("named") if result["stage"] == "compared" else None:
        count = len(named)
        parts.append(
            f"rasp i18n migrate names {count} {'thing that is' if count == 1 else 'things that are'} different after the move"
        )
    return "; ".join(dict.fromkeys(parts))


def refusal(result, refusals):
    if outcome(result, []) != "refused":
        return None
    for each in refusals:
        if result["name"] == each["project"] and any(
            re.search(each["line"], line) for line in result["to do"]
        ):
            return each["why"]
    return None


def with_force(result, reason):
    is_same = (
        result.get("refused") and result["stage"] == "compared" and not result["groups"]
    )
    return f"{reason} With --force every page is the same." if is_same else reason


def site(folder, reasons, refusals, run):
    entries = []
    for result in results_of(folder):
        if not result["repo"]:
            continue
        entry = {
            "project": result["repo"],
            "folder": result["folder"] or "",
            "commit": result["commit"],
            "kind": result["kind"],
            "run": run,
            "result": outcome(result, reasons),
            "pages": result.get("pages", 0),
            "languages": len(result["locales"]),
            "browser": result.get("in a browser", 0),
            "equal": result.get("equal", 0),
            "addresses": result.get("addresses", 0),
            "equalAddresses": result.get("equal addresses", 0),
            "why": with_force(
                result, refusal(result, refusals) or why(result, reasons)
            ),
        }
        if result["stage"] == "compared":
            before, after = (round(size / 1000) for size in result["javascript"])
            entry["scripts"] = {"before": before, "after": after}
        entries.append(entry)
    return sorted(
        entries, key=lambda entry: (-entry["equal"], entry["project"], entry["folder"])
    )


def results_of(folder):
    results = []
    for path in sorted(folder.rglob("result.json")):
        moved = path.with_name("migrate.txt")
        said = moved.read_text("utf-8") if moved.exists() else ""
        results.append(
            {
                **json.loads(path.read_text("utf-8")),
                "to do": left_over(said, LISTS[:1]),
                "named": left_over(said, LISTS[1:]),
            }
        )
    return results


def table(folder, reasons, rasp, commit, run=0):
    results = results_of(folder)
    unusable = [
        result for result in results if result["stage"] in ("install", "build before")
    ]
    return {
        "rasp": rasp,
        "commit": commit,
        "run": run,
        "projects": [
            row(result, reasons) for result in results if result not in unusable
        ],
        "unusable": [row(result, reasons) for result in unusable],
    }


def main():
    listed = tomllib.loads(PROJECTS.read_text("utf-8"))
    projects, reasons = listed["project"], listed.get("reason", [])
    parser = argparse.ArgumentParser(
        description="Compare a next-intl project before and after rasp i18n migrate"
    )
    parser.add_argument(
        "names", nargs="*", help="projects of next_intl.toml, all of them when empty"
    )
    parser.add_argument("--rasp", default="rasp", help="the rasp to run")
    parser.add_argument("--work", type=Path, help="an empty folder for the projects")
    parser.add_argument(
        "--types",
        type=Path,
        help="a file of type checks to build into projects that name a place for it",
    )
    parser.add_argument(
        "--again",
        action="store_true",
        help="keep the answers from before the move that an earlier run left in --work",
    )
    parser.add_argument("--list", action="store_true", help="print the names as JSON")
    parser.add_argument(
        "--table",
        type=Path,
        help="write one table from all result.json files below --work",
    )
    parser.add_argument(
        "--site",
        type=Path,
        help="write the entries of the site from all result.json files below --work",
    )
    parser.add_argument(
        "--commit", default="", help="the commit rasp was built from, for the table"
    )
    parser.add_argument(
        "--run", type=int, default=0, help="the run on GitHub the results come from"
    )
    args = parser.parse_args()
    if args.list:
        print(json.dumps(list(projects)))
        return 0
    if not args.work:
        parser.error("--work is missing")
    if args.site:
        entries = json.dumps(
            site(args.work, reasons, listed.get("refusal", []), args.run),
            indent=2,
            ensure_ascii=False,
        )
        args.site.write_text(entries + "\n", "utf-8")
        return 0
    if args.table:
        version = subprocess.run(
            [args.rasp, "--version"], capture_output=True, text=True, check=True
        ).stdout.strip()
        whole = table(args.work, reasons, version, args.commit, args.run)
        args.table.write_text(
            json.dumps(whole, indent=2, ensure_ascii=False) + "\n", "utf-8"
        )
        return 0
    unknown = [name for name in args.names if name not in projects]
    if unknown:
        parser.error(f"unknown project {', '.join(unknown)}")
    failed = False
    for name in args.names or projects:
        result = compare(
            name,
            projects[name],
            args.rasp,
            args.work.resolve() / name,
            args.types,
            args.again,
        )
        print(report(result, reasons))
        failed |= not is_good(result, reasons)
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
