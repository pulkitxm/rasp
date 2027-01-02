import json
import re
import subprocess
import sys
import time
from collections import Counter, defaultdict
from pathlib import Path
from urllib.parse import unquote, urlsplit

ENDINGS = (".md", ".markdown", ".mdx", ".html", ".htm", ".txt", ".css", ".xml")
MOST_FILES = 6000
CHUNK = 200
PER_HOST = 3
LYCHEE = ["--no-progress", "--include-fragments", "--format", "json", "--verbose"]


def run(command, folder, codes=(0,)):
    done = subprocess.run(
        command, cwd=folder, capture_output=True, text=True, errors="replace"
    )
    if done.returncode not in codes:
        sys.exit(f"{command[:3]} ended with {done.returncode}: {done.stderr[-2000:]}")
    return done.stdout


def kind(text):
    if text.startswith("File not found"):
        return "no file"
    if text.startswith("Cannot find fragment"):
        return "no anchor"
    return "broken"


def of_lychee(lychee, folder, files, how):
    text = run([lychee, *how, *LYCHEE, "--", *files], folder, (0, 2))
    report = json.loads(text)
    found = {}
    for name, result in (
        ("success_map", "fine"),
        ("excluded_map", "left out"),
        ("error_map", None),
        ("timeout_map", "broken"),
    ):
        for page, links in report.get(name, {}).items():
            for link in links:
                span = link.get("span") or {}
                place = (
                    page.removeprefix("./"),
                    span.get("line", 0),
                    span.get("column", 0),
                )
                status = link["status"]["text"]
                found.setdefault(place, []).append(
                    (result or kind(status), link["url"], status)
                )
    return found


def of_rasp(rasp, folder, files, how):
    found = {}
    for line in run([rasp, how, ".", *files], folder).splitlines():
        place, target, status = line.split("\t", 2)
        page, line_number, column = place.rsplit(":", 2)
        result = status if status in ("fine", "left out") else kind(status)
        key = (page, int(line_number), int(column))
        found.setdefault(key, []).append((result, target, status))
    return found


def results(links):
    return {link[0] for link in links}


def known(folder, place, theirs, ours):
    page, line, _ = place
    targets = [link[1] for link in ours]
    if any(
        result == "broken" and "root-relative" in text for result, _, text in theirs
    ):
        return None
    if results(ours) <= {"fine", "left out"} and results(theirs) & {"no anchor"}:
        for target in targets:
            path = Path(unquote(urlsplit(target).path))
            anchor = unquote(urlsplit(target).fragment).lower()
            if path.is_dir():
                return "anchor in the README of a folder"
            if urlsplit(target).query == "plain=1":
                return "line of a file shown as text"
            if not path.is_file():
                continue
            text = path.read_text(errors="replace")
            if text.startswith("\ufeff"):
                return "page with a byte order mark"
            if re.search(r"/\*\s*#?" + re.escape(anchor), text, re.IGNORECASE):
                return "id in a comment"
            if path.suffix == ".mdx":
                return "heading behind a tag in MDX"
            if re.search(r"<h[1-6][\s>]", text, re.IGNORECASE):
                return "heading written in HTML"
    if not theirs:
        try:
            (folder / page).read_text(encoding="utf-8")
        except UnicodeDecodeError:
            return "page that is not UTF-8"
    if any(
        text.startswith("error") or url.startswith("file://") for _, url, text in theirs
    ):
        first = (folder / page).read_text(errors="replace").split("\n")[line - 1]
        if "(//" in first or '"//' in first or ": //" in first:
            return "address without a scheme"
    return None


def compare(folder, theirs, ours):
    same = 0
    explained = Counter()
    others = []
    for place in sorted(set(theirs) | set(ours)):
        left, right = theirs.get(place, []), ours.get(place, [])
        if results(left) == results(right):
            same += 1
            continue
        reason = known(folder, place, left, right)
        if reason:
            explained[reason] += 1
        else:
            others.append((place, left, right))
    return same, explained, others


def pages(folder):
    listed = run(["git", "ls-files", "-z"], folder).split("\0")
    chosen = [name for name in listed if name.lower().endswith(ENDINGS)]
    chosen = [
        name
        for name in chosen
        if (folder / name).is_file() and not (folder / name).is_symlink()
    ]
    chosen = [name for name in chosen if not re.search(r"[\[\]{}*?\n:]", name)]
    return chosen[:MOST_FILES]


def offline(lychee, rasp, repository, work, web):
    folder = work / repository.replace("/", "__")
    clone = [
        "git",
        "clone",
        "-q",
        "--depth",
        "1",
        f"https://github.com/{repository}",
        str(folder),
    ]
    run(clone, work)
    folder = folder.resolve()
    head = run(["git", "rev-parse", "--short", "HEAD"], folder).strip()
    files = pages(folder)
    theirs, ours = {}, {}
    seconds = [0.0, 0.0]
    for start in range(0, len(files), CHUNK):
        part = files[start : start + CHUNK]
        begin = time.monotonic()
        theirs.update(of_lychee(lychee, folder, part, ["--offline"]))
        middle = time.monotonic()
        ours.update(of_rasp(rasp, folder, part, "--offline"))
        seconds[0] += middle - begin
        seconds[1] += time.monotonic() - middle
    same, explained, others = compare(folder, theirs, ours)
    for links in ours.values():
        web.update(
            url
            for result, url, _ in links
            if result == "left out" and url.startswith("http")
        )
    print(
        f"{repository} {head}: {len(files)} files, {len(theirs)} places, {same} the same, "
        f"{sum(explained.values())} known, {len(others)} other; "
        f"lychee {seconds[0]:.1f}s, rasp {seconds[1]:.1f}s"
    )
    for reason, count in explained.most_common():
        print(f"    known: {count} {reason}")
    for place, left, right in others[:25]:
        print(f"    {place}\n        lychee {left}\n        rasp   {right}")
    run(["rm", "-rf", str(folder)], work)
    return len(theirs), same, sum(explained.values()), len(others)


def online(lychee, rasp, work, web):
    hosts = defaultdict(list)
    for url in sorted(web):
        host = urlsplit(url).hostname or ""
        if len(hosts[host]) < PER_HOST and not re.search(r"[<>()\[\]\s{}|\\^`]", url):
            hosts[host].append(url)
    chosen = [url for urls in hosts.values() for url in urls]
    folder = work / "online"
    folder.mkdir()
    (folder / "lychee.toml").write_text("cache = false\n")

    def ask(urls):
        (folder / "a.md").write_text("".join(f"[x](<{url}>)\n" for url in urls))
        settings = [
            "--host-concurrency=1",
            "--host-request-interval=300ms",
            "--max-retries=2",
        ]
        theirs = of_lychee(lychee, folder, ["a.md"], [*settings, "--timeout=20"])
        ours = of_rasp(rasp, folder, ["a.md"], "--online")
        rows = []
        for number, url in enumerate(urls, 1):
            rows.append(
                (
                    url,
                    theirs.get(("a.md", number, 1), []),
                    ours.get(("a.md", number, 1), []),
                )
            )
        return rows

    rows = ask(chosen)
    print(f"online: {len(chosen)} links on {len(hosts)} hosts")
    print(f"    lychee {Counter(link[0] for _, left, _ in rows for link in left)}")
    print(f"    rasp   {Counter(link[0] for _, _, right in rows for link in right)}")
    differ = [row for row in rows if results(row[1]) != results(row[2])]
    print(f"online: {len(differ)} differ at first")
    time.sleep(60)
    for _ in range(2):
        differ = [
            row
            for row in ask([row[0] for row in differ])
            if results(row[1]) != results(row[2])
        ]
        print(f"online: {len(differ)} differ when asked again")
    for url, left, right in differ:
        print(
            f"    {url}\n        lychee {[link[2] for link in left]}\n        rasp   {[link[2] for link in right]}"
        )


def main():
    lychee, rasp, work = sys.argv[1], sys.argv[2], Path(sys.argv[3]).resolve()
    names = [name for name in sys.argv[4:] if name != "--online"]
    if not names:
        names = Path(__file__).with_name("repos.txt").read_text().split()
    work.mkdir(parents=True, exist_ok=True)
    web = set()
    total = Counter()
    for name in names:
        links, same, explained, others = offline(lychee, rasp, name, work, web)
        total.update(links=links, same=same, known=explained, other=others)
    print(f"offline: {dict(total)}")
    if "--online" in sys.argv:
        online(lychee, rasp, work, web)
    if total["other"]:
        sys.exit(1)


main()
