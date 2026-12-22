import argparse
import pathlib
import random
import re
import shutil

WORDS = [
    "",
    "null",
    "~",
    "true",
    "false",
    "yes",
    "0",
    "-1",
    "3.14",
    "0x1f",
    "1e999",
    "1_000",
    "[]",
    "{}",
    "[a, b]",
    "{a: 1}",
    "''",
    '""',
    "'${{ }}'",
    "${{ github }}",
    "${{ github.event.issue.title }}",
    "${{ matrix.os }}",
    "${{ foo( }}",
    "${{ 1 }} x ${{ 'a' }}",
    "${{ secrets.X || env['Y'] }}",
    "${{ fromJSON('[1,2]')[0] }}",
    "${{ format('{0} {1}', 1) }}",
    "${{ steps.*.outputs }}",
    "!!str x",
    "&anchor x",
    "*anchor",
    "*missing",
    "|",
    ">-",
    "- x",
    "? x",
    "* * * * *",
    "*/5 25 * * *",
    "@daily",
    "ubuntu-latest",
    "windows-latest",
    "ubuntu-20.04",
    "self-hosted",
    '"\\u263a"',
    "é",
    "\t",
    "2024-01-31",
    "read-all",
    "docker://alpine:",
    "./missing",
    "actions/checkout@v4",
    "actions/checkout@v1",
    "owner/repo",
    "a/b/c.yml@main",
    "bash",
    "fish",
    "always()",
    "!cancelled()",
    "github.ref == 'x'",
    "[self-hosted, linux, windows-latest]",
]
KEYS = [
    "on",
    "name",
    "run",
    "uses",
    "with",
    "env",
    "if",
    "needs",
    "strategy",
    "matrix",
    "include",
    "exclude",
    "steps",
    "id",
    "shell",
    "permissions",
    "runs-on",
    "timeout-minutes",
    "continue-on-error",
    "concurrency",
    "container",
    "services",
    "outputs",
    "secrets",
    "inputs",
    "types",
    "branches",
    "branches-ignore",
    "paths",
    "paths-ignore",
    "tags",
    "cron",
    "environment",
    "defaults",
    "working-directory",
    "unknown",
    "<<",
    "group",
    "labels",
    "fail-fast",
    "max-parallel",
    "image",
    "ports",
    "credentials",
    "snapshot",
    "workflow_call",
    "workflow_dispatch",
    "schedule",
    "required",
    "default",
    "type",
]


def mutate_line(line, rng):
    kind = rng.randrange(9)
    if kind == 0:
        return ""
    if kind == 1:
        return line + line
    if kind == 2:
        return " " * rng.randrange(1, 4) + line
    if kind == 3:
        return line[rng.randrange(1, 3) :]
    if kind == 4:
        return re.sub(r":(\s).*", lambda m: ": " + rng.choice(WORDS), line, count=1)
    if kind == 5:
        return re.sub(r"[\w-]+:", rng.choice(KEYS) + ":", line, count=1)
    if kind == 6:
        at = rng.randrange(len(line))
        return line[:at] + rng.choice("{}[]:,'\"#&*!|>%@`$-? \t\\\0é") + line[at:]
    if kind == 7:
        at = rng.randrange(len(line))
        return line[:at] + line[at + 1 :]
    indent = len(line) - len(line.lstrip(" -"))
    return line + " " * indent + rng.choice(KEYS) + ": " + rng.choice(WORDS) + "\n"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("corpus", type=pathlib.Path)
    parser.add_argument("output", type=pathlib.Path)
    parser.add_argument("--count", type=int, default=4000)
    parser.add_argument("--seed", type=int, default=1)
    args = parser.parse_args()
    rng = random.Random(args.seed)
    files = sorted(
        p
        for p in args.corpus.glob("*/.github/workflows/*.y*ml")
        if p.is_file() and p.stat().st_size < 20_000
    )
    shutil.rmtree(args.output, ignore_errors=True)
    folder = args.output / "mutated" / ".github" / "workflows"
    folder.mkdir(parents=True)
    (args.output / "mutated" / ".git").mkdir()
    (args.output / "mutated" / ".commit").write_text("mutated\n")
    for number in range(args.count):
        lines = rng.choice(files).read_bytes().decode(
            errors="surrogateescape"
        ).splitlines(keepends=True) or ["\n"]
        for _ in range(rng.choice([1, 1, 2, 4])):
            at = rng.randrange(len(lines))
            lines[at] = mutate_line(lines[at], rng) if lines[at] else "\n"
        text = "".join(lines)
        if rng.random() < 0.05:
            text = text[: rng.randrange(len(text) + 1)]
        (folder / f"{number:05}.yml").write_bytes(text.encode(errors="surrogateescape"))


if __name__ == "__main__":
    main()
