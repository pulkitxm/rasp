import argparse
import concurrent.futures
import io
import json
import pathlib
import re
import tarfile

import yaml
from corpus import HOST, get

PACKAGES = (
    "dart_flutter_team_lints",
    "effective_dart",
    "flame_lint",
    "flint",
    "flutter_lints",
    "leancode_lint",
    "lint",
    "lints",
    "pedantic",
    "pedantic_mono",
    "serverpod_lints",
    "supabase_lints",
    "very_good_analysis",
)

FILE = re.compile(r"(?!analysis_options\.\d+\.yaml).+\.yaml")


def order(version):
    core, _, build = version.partition("+")
    return [int(part) for part in core.split(".")], build


def entries_of(options):
    rules = (options.get("linter") or {}).get("rules") or {}
    entries = {}
    if isinstance(rules, list):
        entries = {name.lower(): "" for name in rules if name}
    else:
        for name, value in rules.items():
            group = value if isinstance(value, dict) else {name: value}
            entries |= {
                rule.lower(): f"={setting}".lower() for rule, setting in group.items()
            }
    errors = (options.get("analyzer") or {}).get("errors") or {}
    entries |= {
        f"!{name.lower()}": f"={action}".lower() for name, action in errors.items()
    }
    return entries


def rest_of(options):
    rest = {key: options[key] for key in ("include", "formatter") if options.get(key)}
    exclude = (options.get("analyzer") or {}).get("exclude")
    return rest | ({"analyzer": {"exclude": exclude}} if exclude else {})


def changes(old, new):
    gone = [f"-{name}" for name in old if name not in new]
    return " ".join(
        gone + [name + value for name, value in new.items() if old.get(name) != value]
    )


def absolute(options, name):
    includes = options.get("include")
    if includes:
        includes = [includes] if isinstance(includes, str) else includes
        options["include"] = [
            uri if uri.startswith("package:") else f"package:{name}/{uri.removeprefix('./')}"
            for uri in includes
        ]
    return options


def read(name, version, dependencies):
    data = get(f"{HOST}/api/archives/{name}-{version}.tar.gz")
    files = {}
    with tarfile.open(fileobj=io.BytesIO(data)) as archive:
        for member in archive:
            path = pathlib.PurePosixPath(member.name)
            if (
                member.isfile()
                and str(path.parent) == "lib"
                and FILE.fullmatch(path.name)
            ):
                options = yaml.safe_load(archive.extractfile(member).read())
                if isinstance(options, dict) and {"linter", "include"} & options.keys():
                    files[path.name] = absolute(options, name)
    return version, {k: v for k, v in dependencies.items() if k in PACKAGES}, files


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=pathlib.Path)
    options = parser.parse_args()
    contents = []
    known = {}

    def content(options, earlier):
        entries = entries_of(options)
        rest = rest_of(options)
        identity = json.dumps([entries, rest], sort_keys=True)
        if identity not in known:
            full = changes({}, entries)
            shortest = min(
                ((changes(contents[base][0], entries), base) for base in earlier),
                key=lambda found: len(found[0]),
                default=(full, None),
            )
            entry = {"rest": rest} if rest else {}
            if len(shortest[0]) < len(full):
                entry |= {"base": shortest[1], "entries": shortest[0]}
            elif full:
                entry["entries"] = full
            known[identity] = len(contents)
            contents.append((entries, entry))
        earlier.add(known[identity])
        return known[identity]

    packages = {}
    with concurrent.futures.ThreadPoolExecutor(12) as pool:
        for name in PACKAGES:
            jobs = []
            for found in json.loads(get(f"{HOST}/api/packages/{name}"))["versions"]:
                if "-" not in found["version"]:
                    dependencies = found["pubspec"].get("dependencies") or {}
                    jobs.append(pool.submit(read, name, found["version"], dependencies))
            versions = sorted(
                (job.result() for job in jobs), key=lambda found: order(found[0])
            )
            earlier = set()
            before = {}
            packages[name] = []
            for version, needs, files in versions:
                now = {
                    file: content(options, earlier)
                    for file, options in sorted(files.items())
                }
                new = {
                    file: found
                    for file, found in now.items()
                    if before.get(file) != found
                }
                gone = {file: None for file in before if file not in now}
                packages[name].append([version, needs, new | gone])
                before = now
    lines = ",\n".join(
        json.dumps(entry, separators=(",", ":")) for _, entry in contents
    )
    names = ",\n".join(
        f"{json.dumps(name)}:{json.dumps(versions, separators=(',', ':'))}"
        for name, versions in packages.items()
    )
    options.output.write_text(
        f'{{"packages":{{\n{names}\n}},\n"files":[\n{lines}\n]}}\n'
    )


if __name__ == "__main__":
    main()
