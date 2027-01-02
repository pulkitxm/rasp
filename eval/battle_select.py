import json
import os
import subprocess
import time
import tomllib
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from select_repos import PROSE_NAME, PROSE_TOPICS, UNSAFE, UNSAFE_TOPICS

EVAL = Path(__file__).resolve().parent
MANIFEST = EVAL / "battle.toml"
KNOWN = ("repos.toml", "sql_repos.toml")
PER_LANGUAGE = 6
QUOTAS = {"JavaScript": 12, "TypeScript": 12, "Python": 10}
QUERIES = {"GraphQL": "topic:graphql"}
MIN_SIZE_KB = 100
MAX_SIZE_KB = 120_000
PROSE = {"Markdown", "MDX"}
LANGUAGES = (
    "JavaScript",
    "TypeScript",
    "CSS",
    "SCSS",
    "Less",
    "HTML",
    "Vue",
    "Svelte",
    "Astro",
    "Markdown",
    "MDX",
    "YAML",
    "JSON",
    "GraphQL",
    "Python",
    "Go",
    "Rust",
    "Java",
    "Kotlin",
    "Swift",
    "C",
    "C++",
    "Ruby",
    "PHP",
    "Dart",
    "Shell",
    "PLpgSQL",
    "HCL",
    "Objective-C++",
)
FIELDS = ("name", "language", "stars", "why", "url", "commit")


def known_repos():
    names = set()
    for name in KNOWN:
        listed = tomllib.loads((EVAL / name).read_text())["repo"]
        names |= {repo["name"].lower() for repo in listed}
    return names


def search(language, page):
    asked = QUERIES.get(language, f'language:"{language}"')
    query = urllib.parse.urlencode(
        {
            "q": f"{asked} stars:>20 fork:false archived:false",
            "sort": "stars",
            "per_page": 100,
            "page": page,
        }
    )
    request = urllib.request.Request(
        f"https://api.github.com/search/repositories?{query}"
    )
    token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN")
    if token:
        request.add_header("Authorization", f"Bearer {token}")
    for attempt in range(6):
        try:
            with urllib.request.urlopen(request, timeout=60) as body:
                return json.load(body)["items"]
        except OSError:
            if attempt == 5:
                raise
            time.sleep(15)
    return []


def fits(repo, language, taken):
    name, topics = repo["full_name"].lower(), set(repo.get("topics", []))
    if name in taken or name in UNSAFE or topics & UNSAFE_TOPICS:
        return False
    if not MIN_SIZE_KB <= repo["size"] <= MAX_SIZE_KB:
        return False
    prose = PROSE_NAME.search(repo["full_name"]) or topics & PROSE_TOPICS
    return language in PROSE or not prose


def choose(language, taken):
    chosen, wanted = [], QUOTAS.get(language, PER_LANGUAGE)
    for page in (1, 2, 3):
        for repo in search(language, page):
            if len(chosen) < wanted and fits(repo, language, taken):
                taken.add(repo["full_name"].lower())
                chosen.append(
                    {
                        "name": repo["full_name"],
                        "language": language,
                        "stars": repo["stargazers_count"],
                        "url": repo["html_url"],
                    }
                )
        if len(chosen) == wanted:
            break
    return chosen


def head(repo):
    listed = subprocess.run(
        ["git", "ls-remote", repo["url"], "HEAD"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    return {**repo, "commit": listed.split()[0]}


def write(repos):
    blocks = [
        "[[repo]]\n"
        + "".join(
            f"{field} = {json.dumps(repo[field])}\n"
            for field in FIELDS
            if field in repo
        )
        for repo in repos
    ]
    MANIFEST.write_text("\n".join(blocks))


def select():
    kept = [repo for repo in load() if "why" in repo]
    taken, repos = known_repos() | {repo["name"].lower() for repo in kept}, []
    for language in LANGUAGES:
        chosen = choose(language, taken)
        print(f"{language:14} {len(chosen)}", flush=True)
        repos += chosen
    with ThreadPoolExecutor(8) as pool:
        write([*pool.map(head, repos), *kept])


def load():
    return tomllib.loads(MANIFEST.read_text())["repo"]
