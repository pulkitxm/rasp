#!/usr/bin/env python3
import argparse
import hashlib
import json
import os
import re
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import time
from collections.abc import Iterable
from concurrent.futures import ThreadPoolExecutor
from itertools import product
from pathlib import Path
from queue import Queue
from threading import Timer

USAGE = """Measure how much work rasp does, and compare its speed with other tools.

  bench.py count --head target/release/rasp [--base old/rasp] [--limit 3]
      Counts instructions under valgrind on a generated project. With --base it
      fails when a command needs more than --limit percent more instructions
      than before. The order in which threads run changes the count a little,
      so a command past the limit is counted 10 more times in both binaries,
      and the lowest counts are compared. A command that the old rasp cannot
      run is reported and not compared. Also lists the size of both binaries,
      which never fails the run. fmt cold and fmt warm read no Rust files.
      fmt rust reads a few of them and also counts the programs that rasp
      starts, so that the built-in formatter is compared with the rustfmt it
      replaced. Its count is now and then 1 percent higher or lower, so the
      median of 9 runs is taken. lint reads only the Python and TypeScript
      files, as other linters are separate programs whose work is not counted.
      "check tsx cold" reads React components with no-comments and
      todo-comments turned on, as both have to tell a comment from the text
      between two tags.
      Each rasp lints once before anything is counted: the first lint on a
      machine downloads a linter, and a run beside it does not remember its
      result, which takes up to 4 percent fewer instructions.
      files keeps its answer until the end, as it would otherwise print early
      or late depending on the clock. spell cold may need 2 percent more than
      the limit: typos searches a short text once for each character, and where
      the linker puts that text changes the whole count by up to 4 percent.
      "lint one" lints a single small script, and "long line" one with thousands
      of findings on a single line, like a minified file.
      "schema tables" checks a rasp.toml that names the tables most projects
      have, as rasp builds only the parts of its schema for the tables it finds.
      "deadcode js" and every line after it run on one small application with
      twelve packages, tools in Python, translations, schemas, workflows, tasks
      and a built site. "run warm" finds every task in the cache. watch is
      stopped as soon as it has checked the whole project, and is counted with
      the rasp that it starts for that.

  bench.py race FOLDER --rasp target/release/rasp [--runs 10]
      Times rasp against ripgrep, fd and tokei on FOLDER with hyperfine, and
      times rasp check cold and repeated.

  bench.py python FOLDER... --rasp target/release/rasp --ruff ruff [--runs 5]
      Times rasp lint and rasp fmt --check against ruff on every FOLDER, cold
      and repeated, and fails when a repeated run is slower than ruff.
"""

CONFIRM = 10

COMMANDS = {
    "start": ["--version"],
    "check cold": ["check", "--quiet"],
    "check warm": ["check", "--quiet"],
    "check tsx cold": ["check", "--quiet"],
    "fmt cold": ["fmt", "--check"],
    "fmt warm": ["fmt", "--check"],
    "fmt rust": ["fmt", "--check"],
    "lint cold": ["lint", "--quiet"],
    "lint warm": ["lint", "--quiet"],
    "spell cold": ["spell", "--quiet"],
    "spell warm": ["spell", "--quiet"],
    "grep": ["grep", "-c", "TODO|FIXME"],
    "files": ["files", "--type", "f", "--max-buffer-time", "600000"],
    "loc": ["loc"],
    "lint": ["lint"],
    "lint one": ["lint", "area1/part1/file1.ts"],
    "long line": ["lint", "bundle/long.js"],
    "python lint cold": ["lint", "--no-fix"],
    "python lint warm": ["lint", "--no-fix"],
    "python fmt cold": ["fmt", "--check"],
    "python fmt warm": ["fmt", "--check"],
    "schema tables": ["schema", "validate"],
}

IN_APP = {
    "deadcode js": ["deadcode", "--lang", "js"],
    "deadcode python": ["deadcode", "--lang", "python"],
    "audit web": ["audit", "web", "dist", "--static-only"],
    "i18n check": ["i18n", "check"],
    "schema check": ["schema", "validate"],
    "run warm": ["run"],
    "plan": ["plan"],
    "ci import": ["ci", "import", "--dry-run"],
    "doctor": ["doctor"],
    "watch": ["watch"],
}

COMMANDS |= IN_APP

CHILDREN = ("fmt rust", "watch")

MEDIAN_OF = {"fmt rust": 9}

LOOKED = b"checked the whole project"

LAYOUT = {"spell cold": 2}

SOURCES = {
    "py": 'import os\n\n\ndef load_{n}(path: str) -> dict[str, int]:\n    """Read the numbers stored in a file."""\n    found = {{}}\n    with open(os.path.join(path, "part_{n}")) as lines:\n        for line in lines:\n            key, value = line.split("=")\n            found[key] = int(value) + {n}\n    return found\n',
    "ts": 'import {{ read as read{n} }} from "./read";\n\nexport interface Row{n} {{\n  id: number;\n  label: string;\n}}\n\nexport function label{n}(rows: Row{n}[]): string[] {{\n  return rows.filter((row) => row.id > {n}).map((row) => `${{row.id}}: ${{row.label}}`);\n}}\n',
    "json": '{{\n  "name": "part-{n}",\n  "private": true,\n  "values": [{n}, {n}, {n}]\n}}\n',
    "md": "# Part {n}\n\nThis part explains how the *number* {n} is used.\n\n- first item\n- second item\n",
    "css": ".part-{n} {{\n  color: red;\n  margin: 0 {n}px;\n}}\n",
    "yaml": "name: part-{n}\nsteps:\n  - run: build\n  - run: test\n",
    "rs": "pub fn part_{n}(input: &str) -> Option<usize> {{\n    // TODO: accept other separators\n    input.split(',').position(|item| item.len() > {n})\n}}\n",
    "txt": "Plain words for file {n}.   \nThe second line ends without a newline.",
}

TSX_PAGE = """import { useState } from "react";

// Shows one page and its links.
export interface Props<T> {
  rows: T[];
  title?: string;
}

export const Page%N = <T extends { id: number }>({ rows, title }: Props<T>) => {
  const [open, setOpen] = useState(false);
  /* The ratio decides which picture is shown. */
  const ratio = rows.length / 2 / window.devicePixelRatio;
  return (
    <section className={`page-%N ${open ? "is-open" : ""}`}>
      <h1>{title ?? "It's page %N"}</h1>
      {/* TODO: translate the text */}
      <p>
        Don't miss https://example.com/%N and <code>src/*.ts</code>.
      </p>
      <button type="button" onClick={() => setOpen(!open)} disabled={ratio < 1}>
        Show
      </button>
      {open && (
        <ul>
          {rows.map((row) => (
            <li key={row.id}>{row.id / 10}</li> // one row
          ))}
        </ul>
      )}
    </section>
  );
};
"""

TSX_RULES = '[rules]\nno-comments = "warn"\ntodo-comments = "warn"\n'

RUST_FILES = 16

TSX_FILES = 200

PYTHON_CONFIGS = {
    "pyproject.toml": """[project]
name = "sample"
version = "1.0.0"
requires-python = ">=3.10"

[tool.other]
extend = true

[tool.ruff]
line-length = 100
extend-exclude = ["generated", "*_pb2.py"]

[tool.ruff.lint]
select = ["E", "F", "I", "UP"]

[tool.ruff.lint.per-file-ignores]
"area0/**" = ["E501"]
"area1/**/file*.py" = ["F401"]
"**/__init__.py" = ["F401", "I001"]
""",
    "area2/pyproject.toml": "[tool.ruff]\nline-length = 80\n",
    "area3/ruff.toml": 'extend = "../pyproject.toml"\nline-length = 90\n',
}


PACKAGES = 12
MODULES = 10
LOCALES = ("en", "de", "fr", "pl")

APP = {
    "package.json": """{
  "name": "app",
  "private": true,
  "type": "module",
  "workspaces": ["packages/*"],
  "scripts": {
    "build": "vite build --outDir dist",
    "test": "vitest run --coverage",
    "lint": "eslint . && prettier --check .",
    "types": "tsc --build && node scripts/release.mjs"
  },
  "dependencies": { "next-intl": "4.0.0", "react": "19.0.0" },
  "devDependencies": {
    "@vitest/coverage-v8": "3.0.0",
    "eslint": "9.0.0",
    "left-over": "1.0.0",
    "prettier": "3.0.0",
    "typescript": "5.9.0",
    "vite": "7.0.0",
    "vitest": "3.0.0"
  }
}
""",
    "tsconfig.json": '{ "extends": "./tsconfig.base.json", "references": [] }\n',
    "tsconfig.base.json": '{ "compilerOptions": { "strict": true, "types": ["node"] } }\n',
    "vite.config.ts": 'import { defineConfig } from "vite";\n\nexport default defineConfig({ build: { rollupOptions: { input: "src/index.ts" } } });\n',
    "vitest.config.ts": 'import { defineConfig } from "vitest/config";\n\nexport default defineConfig({ test: { include: ["packages/*/test/**/*.test.ts"] } });\n',
    "scripts/release.mjs": 'import { readFile } from "node:fs/promises";\n\nawait readFile("package.json", "utf8");\n',
    "src/index.ts": 'export { start } from "./start";\n',
    "src/start.ts": "export const start = (): number => oldFetch(1);\nexport const unused = 2;\n",
    "src/globals.d.ts": "declare const VERSION: string;\n",
    ".github/actions/setup/action.yml": "name: Setup\nruns:\n  using: composite\n  steps:\n    - run: npm ci\n      shell: bash\n",
    "schemas/service.json": """{
  "type": "object",
  "required": ["name", "port"],
  "additionalProperties": false,
  "properties": {
    "$schema": { "type": "string" },
    "name": { "type": "string", "pattern": "^[a-z0-9-]+$" },
    "port": { "type": "integer", "minimum": 1, "maximum": 65535 },
    "tags": { "type": "array", "items": { "type": "string" }, "uniqueItems": true }
  }
}
""",
    "packs/team.json": """{
  "schemaVersion": 1,
  "name": "acme/team",
  "version": "1.0.0",
  "minRasp": "0.1.5",
  "description": "The rules of one team",
  "oxlint": {
    "plugins": ["eslint", "typescript", "unicorn"],
    "categories": { "correctness": "error" },
    "rules": { "eslint/no-console": "error", "eslint/eqeqeq": "error" }
  },
  "custom": [
    { "id": "acme/no-old-api", "pattern": "oldFetch\\\\(", "message": "Use the new API", "level": "warn" }
  ],
  "meta": { "acme/no-old-api": { "category": "architecture" } }
}
""",
    "pyproject.toml": '[project]\nname = "tools"\nversion = "1.0.0"\nrequires-python = ">=3.10"\ndependencies = ["requests", "left-over"]\n',
    "rasp.toml": """root = true

[rules]
"actionlint/shellcheck" = "off"

[doctor]
packs = ["./packs/team.json"]

[i18n]
source = "en"

[[schema.mappings]]
files = ["services/*.yaml"]
schema = "schemas/service.json"

[pipelines.ci]
tasks = [{tasks}]
""",
}

TABLES = """[files]
exclude = ["dist/**"]

[fmt]
print_width = 100

[fmt.javascript]
single_quote = true

[lint]
strict = true

[lint.links]
online = true

[rules]
no-comments = "off"
"""

MODULE = """import {{ useTranslations }} from "next-intl";

import {{ helper{before} }} from "./module{before}";
import type {{ Shape{before} }} from "./module{before}";

export interface Shape{n} {{
  id: number;
  label: string;
}}

export type Unused{n} = Shape{before} | undefined;

export function helper{n}(shape: Shape{n}): string {{
  const t = useTranslations("part{package}");
  return `${{shape.id}}: ${{t("text{n}")}} ${{helper{before}({{ id: {n}, label: "x" }})}}`;
}}

export const spare{n} = (value: string): number => value.length + {n};
"""

LOCK = """version = 1

[[pack]]
spec = "./packs/team.json"
name = "acme/team"
version = "1.0.0"
url = "./packs/team.json"
sha256 = "{digest}"
signer = "local"
"""

PAGE = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Page {n}</title>
<link rel="stylesheet" href="/style.css">
</head>
<body>
<h1>Page {n}</h1>
<img src="/logo.svg" alt="logo" width="10" height="10">
<img src="/logo.svg" alt="logo">
{links}
</body>
</html>
"""


def app(root: Path) -> None:
    files = dict(APP)
    names = [f"job{number}" for number in range(PACKAGES)]
    quoted = ", ".join(f'"{name}"' for name in names)
    tasks = "".join(
        f'\n[tasks.{name}]\nrun = "true"\ninputs = ["packages/part{number}/**"]\n'
        + (f'deps = ["{names[number - 1]}"]\n' if number else "")
        for number, name in enumerate(names)
    )
    files["rasp.toml"] = files["rasp.toml"].replace("{tasks}", quoted) + tasks
    for number in range(PACKAGES):
        folder = f"packages/part{number}"
        needs = {f"@app/part{number - 1}": "workspace:*"} if number else {}
        manifest = {
            "name": f"@app/part{number}",
            "version": "1.0.0",
            "main": "dist/index.js",
            "types": "dist/index.d.ts",
            "exports": {".": "./dist/index.js", "./more": "./dist/module2.js"},
            "scripts": {"build": "tsc -p .", "test": "vitest run"},
            "dependencies": needs | {"next-intl": "4.0.0"},
            "devDependencies": {"typescript": "5.9.0", "vitest": "3.0.0"},
        }
        files[f"{folder}/package.json"] = json.dumps(manifest, indent=2) + "\n"
        files[f"{folder}/tsconfig.json"] = (
            '{ "extends": "../../tsconfig.base.json", "compilerOptions": { "rootDir": "src", "outDir": "dist" }, "include": ["src"] }\n'
        )
        for n in range(MODULES):
            files[f"{folder}/src/module{n}.ts"] = MODULE.format(
                n=n, before=max(n - 1, 0), package=number
            )
        files[f"{folder}/src/index.ts"] = (
            f'export * from "./module{MODULES - 2}";\nexport {{ helper1, spare1 }} from "./module1";\n'
            + (
                f'export {{ helper2 }} from "@app/part{number - 1}/more";\n'
                * bool(number)
            )
        )
        files[f"{folder}/src/shims.d.ts"] = (
            f'declare module "*.part{number}" {{\n  const text: string;\n  export default text;\n}}\n'
        )
        files[f"{folder}/src/style.css"] = SOURCES["css"].format(n=number)
        files[f"{folder}/test/module.test.ts"] = (
            'import { expect, test } from "vitest";\n\nimport { helper3 } from "../src/module3";\n\ntest("helps", () => {\n  expect(helper3({ id: 1, label: "a" })).toBeTruthy();\n});\n'
        )
        files[f"services/part{number}.yaml"] = (
            f"name: part-{number}\nport: {8000 + number}\ntags: [a, b]\n"
        )
        files[f"services/part{number}.json"] = json.dumps(
            {
                "$schema": "../schemas/service.json",
                "name": f"part-{number}",
                "port": "80" if number == 1 else 80,
            },
            indent=2,
        )
        files[f".github/workflows/part{number}.yml"] = (
            f"name: Part {number}\non: [push]\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v5\n      - uses: ./.github/actions/setup\n      - run: npx vitest run packages/part{number}\n      - run: npm run build --workspace packages/part{number}\n"
        )
        files[f"tools/part{number}.py"] = "import requests\n" + "".join(
            SOURCES["py"].format(n=10 * number + copy) for copy in range(4)
        )
        links = "".join(
            f'<p><a href="/page{to}/">Page {to}</a></p>\n' for to in range(PACKAGES + 1)
        )
        files[f"dist/page{number}/index.html"] = PAGE.format(n=number, links=links)
    files["dist/index.html"] = PAGE.format(n="home", links="")
    files["dist/style.css"] = "body{margin:0}"
    files["dist/logo.svg"] = '<svg xmlns="http://www.w3.org/2000/svg"/>'
    for locale in LOCALES:
        texts = {
            f"part{number}": {
                f"text{n}": f"{locale} text {n} for {{name}}"
                for n in range(MODULES + (locale == "en"))
            }
            for number in range(PACKAGES)
        }
        files[f"messages/{locale}.json"] = json.dumps(texts, indent=2) + "\n"
    digest = hashlib.sha256(files["packs/team.json"].encode()).hexdigest()
    files[".rasp/doctor.lock"] = LOCK.format(digest=digest)
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")


def project(root: Path, files: int, kinds: tuple[str, ...]) -> None:
    for number in range(files):
        kind = kinds[number % len(kinds)]
        folder = root / f"area{number % 7}" / f"part{number % 40}"
        folder.mkdir(parents=True, exist_ok=True)
        copies = 1 if kind in ("json", "yaml") else 1 + number % 5
        body = "".join(
            SOURCES[kind].format(n=10 * number + copy) for copy in range(copies)
        )
        (folder / f"file{number}.{kind}").write_text(body, encoding="utf-8")
        if number % 90 == 0:
            (folder / ".gitignore").write_text("*.log\n/tmp\n", encoding="utf-8")
    (root / ".gitignore").write_text("ignored/\n*.bak\n", encoding="utf-8")
    (root / "ignored").mkdir()
    (root / "ignored" / "unseen.py").write_text("x = 1\n", encoding="utf-8")
    (root / "rasp.toml").write_text("", encoding="utf-8")
    if "ts" in kinds:
        (root / "bundle").mkdir()
        (root / "bundle" / "long.js").write_text("debugger;" * 4000, encoding="utf-8")


def tsx_project(root: Path) -> None:
    root.mkdir()
    (root / "rasp.toml").write_text(TSX_RULES, encoding="utf-8")
    for number in range(TSX_FILES):
        text = TSX_PAGE.replace("%N", str(number))
        (root / f"page{number}.tsx").write_text(text, encoding="utf-8")


def environment(cache: Path) -> dict[str, str]:
    kept = {
        key: value for key, value in os.environ.items() if not key.startswith("RASP_")
    }
    if "GITHUB_STEP_SUMMARY" in kept:
        kept["GITHUB_STEP_SUMMARY"] = str(cache / "summary.md")
    kept.pop("NODE_PATH", None)
    return kept | {
        "RASP_CACHE_DIR": str(cache),
        "RAYON_NUM_THREADS": "1",
        "NO_COLOR": "1",
    }


def run(command: list, root: Path, cache: Path) -> subprocess.CompletedProcess:
    return subprocess.run(
        command,
        cwd=root,
        env=environment(cache),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        check=False,
        timeout=600,
    )


def first_look(command: list, root: Path, cache: Path) -> subprocess.CompletedProcess:
    with subprocess.Popen(
        command,
        cwd=root,
        env=environment(cache),
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
    ) as watching:
        too_long = Timer(600, watching.kill)
        too_long.start()
        looked = False
        for line in watching.stdout:
            if LOOKED in line and not looked:
                looked = True
                watching.send_signal(signal.SIGINT)
        code = watching.wait()
        too_long.cancel()
    return subprocess.CompletedProcess(command, code if looked else 2)


def instructions(
    command: list,
    root: Path,
    cache: Path,
    cpu: int,
    children: bool,
    looks: bool = False,
) -> int | None:
    counter = (
        "valgrind --tool=cachegrind --cache-sim=no --cachegrind-out-file=/dev/null"
    )
    with tempfile.TemporaryDirectory() as reports:
        watch = [
            f"--trace-children={'yes' if children else 'no'}",
            f"--log-file={reports}/%p",
        ]
        start = first_look if looks else run
        done = start(
            ["taskset", "-c", str(cpu), *counter.split(), *watch, *command],
            root,
            cache,
        )
        report = "".join(
            path.read_text(errors="replace") for path in sorted(Path(reports).iterdir())
        )
    if done.returncode not in (0, 1):
        return None
    found = re.findall(r"I\s+refs:\s+([\d,]+)", report)
    if not found:
        sys.exit(f"valgrind exited with {done.returncode}:\n{report[-2000:]}")
    return sum(int(refs.replace(",", "")) for refs in found)


def measure(
    binary: Path, name: str, root: Path, repeat: int, cpus: Queue[int]
) -> int | None:
    command = [binary, *COMMANDS[name]]
    if name == "lint":
        command += sorted(root.glob("area*/**/*.[pt][ys]"))
    counts = []
    cpu = cpus.get()
    for _ in range(max(repeat, MEDIAN_OF.get(name, 0))):
        with tempfile.TemporaryDirectory() as cache:
            if name.endswith("warm"):
                for _ in range(2):
                    run(command, root, Path(cache))
            children, looks = name in CHILDREN, name == "watch"
            counts.append(
                instructions(command, root, Path(cache), cpu, children, looks)
            )
    cpus.put(cpu)
    if None in counts:
        return None
    return statistics.median_low(counts) if name in MEDIAN_OF else min(counts)


def install_tools(binaries: Iterable[Path], root: Path) -> None:
    for binary in binaries:
        with tempfile.TemporaryDirectory() as cache:
            run([binary, *COMMANDS["lint cold"]], root, Path(cache))


def settle(root: Path) -> None:
    newest = max(path.stat().st_ctime for path in [root, *root.rglob("*")])
    time.sleep(max(0.0, newest + 2.5 - time.time()))


def size(head: Path, base: Path | None) -> str:
    after = head.stat().st_size
    if base is None:
        return f"{'binary bytes':<16} {'not measured':>15} {after:>15}"
    before = base.stat().st_size
    change = 100 * (after - before) / before
    return f"{'binary bytes':<16} {before:>15} {after:>15} {change:>+7.1f}%"


def change(found: dict, name: str) -> float | None:
    head, base = found["head", name], found.get(("base", name))
    return 100 * (head - base) / base if head and base else None


def count(options: argparse.Namespace) -> int:
    if shutil.which("valgrind") is None:
        sys.exit("bench.py count needs valgrind")
    binaries = {"head": options.head.resolve()} | (
        {"base": options.base.resolve()} if options.base else {}
    )
    with tempfile.TemporaryDirectory() as folder:
        base = Path(folder).resolve()
        every = tuple(SOURCES)
        folders = {
            "project": (every, options.files),
            "plain": (tuple(kind for kind in SOURCES if kind != "rs"), options.files),
            "python": (("py",), options.files),
            "rust": (("rs",), RUST_FILES),
        }
        for name, (kinds, files) in folders.items():
            (base / name).mkdir()
            project(base / name, files, kinds)
        for name, text in PYTHON_CONFIGS.items():
            config = base / "python" / name
            config.parent.mkdir(exist_ok=True)
            config.write_text(text, encoding="utf-8")
        tsx_project(base / "tsx")
        (base / "app").mkdir()
        app(base / "app")
        (base / "config").mkdir()
        (base / "config" / "rasp.toml").write_text(TABLES, encoding="utf-8")
        roots = {"fmt cold": "plain", "fmt warm": "plain", "fmt rust": "rust"}
        roots["schema tables"] = "config"
        roots["check tsx cold"] = "tsx"
        roots |= dict.fromkeys(IN_APP, "app")
        for path in [*base.rglob("*"), base]:
            os.utime(path, (1_700_000_000, 1_700_000_000))
        install_tools(binaries.values(), base / "project")
        settle(base)
        names = options.only or list(COMMANDS)
        cpus: Queue[int] = Queue()
        for cpu in sorted(os.sched_getaffinity(0)):
            cpus.put(cpu)

        def counted(names: list[str], repeat: int) -> dict:
            jobs = [(which, name) for name in names for which in binaries]
            with ThreadPoolExecutor(min(options.jobs, cpus.qsize())) as pool:
                counts = pool.map(
                    lambda job: measure(
                        binaries[job[0]],
                        job[1],
                        base
                        / roots.get(
                            job[1], "python" if job[1][:6] == "python" else "project"
                        ),
                        repeat,
                        cpus,
                    ),
                    jobs,
                )
                return dict(zip(jobs, counts, strict=True))

        found = counted(names, options.repeat)
        suspects = [
            name
            for name in names
            if (change(found, name) or 0) > options.limit + LAYOUT.get(name, 0)
        ]
        for job, again in counted(suspects, CONFIRM).items():
            if again or job[0] == "head":
                found[job] = again and min(found[job], again)
    slower, broken = [], []
    print(f"{'command':<16} {'base':>15} {'head':>15} {'change':>8}")
    for name in names:
        head, base = found["head", name], found.get(("base", name))
        more = change(found, name)
        if head is None:
            broken.append(f"{name} fails, so nothing was measured")
            continue
        print(
            f"{name:<16} {base or 'not measured':>15} {head:>15} {'' if more is None else f'{more:+.1f}%':>8}"
        )
        limit = options.limit + LAYOUT.get(name, 0)
        if more is not None and more > limit:
            slower.append(
                f"{name} needs {more:.1f}% more instructions, the limit is {limit:g}%"
            )
    print(size(options.head, options.base))
    for line in slower + broken:
        print(line, file=sys.stderr)
    return 1 if slower or broken else 0


def wall_times(result: dict) -> list[float]:
    return [run["time_wall_clock"]["value"] for run in result["measurements"]]


def hyperfine(
    folder: Path, runs: int, commands: dict[str, str], extra: list[str]
) -> None:
    with tempfile.TemporaryDirectory() as scratch:
        report = Path(scratch) / "report.json"
        named = [
            part for name, command in commands.items() for part in ("-n", name, command)
        ]
        subprocess.run(
            [
                "hyperfine",
                "-N",
                "-i",
                "--warmup",
                "2",
                "--runs",
                str(runs),
                "--export-json",
                report,
                *extra,
                *named,
            ],
            cwd=folder,
            check=True,
            capture_output=True,
        )
        results = json.loads(report.read_text())["results"]
    times = {result["command"]: wall_times(result) for result in results}
    fastest = min(statistics.median(found) for found in times.values())
    for command, found in times.items():
        name = next(
            (name for name, line in commands.items() if line == command), command
        )
        median = statistics.median(found)
        print(
            f"  {name:<22} median {1000 * median:8.1f} ms  min {1000 * min(found):8.1f} ms  {median / fastest:5.2f}x"
        )


def race(options: argparse.Namespace) -> int:
    rasp, folder = options.rasp.resolve(), options.folder.resolve()
    races = {
        "grep": {"rasp grep": f"{rasp} grep TODO|FIXME", "rg": "rg TODO|FIXME"},
        "files": {"rasp files": f"{rasp} files", "fd": "fd"},
        "loc": {"rasp loc": f"{rasp} loc", "tokei": "tokei"},
    }
    for title, commands in races.items():
        print(title)
        present = {
            name: line
            for name, line in commands.items()
            if name.startswith("rasp") or shutil.which(name)
        }
        hyperfine(folder, options.runs, present, [])
    print("check")
    with tempfile.TemporaryDirectory() as cache:
        hyperfine(folder, options.runs, {"start": f"{rasp} --version"}, [])
        cold = f"env RASP_NO_CACHE=1 {rasp} check --quiet"
        filled = f"env RASP_CACHE_DIR={cache}/a {rasp} check --quiet"
        hyperfine(folder, options.runs, {"cold, no cache": cold}, [])
        fresh = f"env RASP_CACHE_DIR={cache}/b {rasp} check --quiet"
        hyperfine(
            folder,
            options.runs,
            {"cold, fills the cache": fresh},
            ["--prepare", f"rm -rf {cache}/b"],
        )
        hyperfine(folder, options.runs, {"repeated": filled}, [])
    return 0


def python(options: argparse.Namespace) -> int:
    rasp, ruff = options.rasp.resolve(), shutil.which(options.ruff)
    if ruff is None:
        sys.exit(f"bench.py python needs ruff, and {options.ruff} was not found")
    jobs = {
        "lint": ("lint --no-fix", "check --no-fix"),
        "fmt": ("fmt --check", "format --check"),
    }
    slower = []
    print(f"{'folder':<20} {'run':<10} {'rasp ms':>9} {'ruff ms':>9} {'rasp/ruff':>10}")
    for folder in options.folders:
        for (name, lines), warm in product(jobs.items(), (False, True)):
            with tempfile.TemporaryDirectory() as scratch:
                report = Path(scratch) / "report.json"
                caches = [f"{scratch}/rasp", f"{scratch}/ruff"]
                commands = [
                    f"env RASP_CACHE_DIR={caches[0]} {rasp} {lines[0]}",
                    f"env RUFF_CACHE_DIR={caches[1]} {ruff} {lines[1]}",
                ]
                before = (
                    [["--warmup", "2"], []]
                    if warm
                    else [["--prepare", f"rm -rf {cache}"] for cache in caches]
                )
                call = ["hyperfine", "-N", "-i", "--runs", str(options.runs)]
                call += ["--export-json", str(report)]
                for extra, command in zip(before, commands, strict=True):
                    call += [*extra, command]
                subprocess.run(call, cwd=folder, check=True, capture_output=True)
                results = json.loads(report.read_text())["results"]
            ours, theirs = (
                1000 * statistics.median(wall_times(result)) for result in results
            )
            run_name = f"{name} {'warm' if warm else 'cold'}"
            print(
                f"{folder.resolve().name:<20} {run_name:<10} {ours:>9.1f} {theirs:>9.1f} {ours / theirs:>10.2f}"
            )
            if warm and ours > theirs:
                slower.append(f"{run_name} on {folder} is slower than ruff")
    for line in slower:
        print(line, file=sys.stderr)
    return 1 if slower else 0


def main() -> int:
    parser = argparse.ArgumentParser(
        description=USAGE, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    commands = parser.add_subparsers(dest="command", required=True)
    counting = commands.add_parser(
        "count", help="count instructions, and fail when a command got slower"
    )
    counting.add_argument("--head", type=Path, required=True)
    counting.add_argument("--base", type=Path)
    counting.add_argument("--limit", type=float, default=3)
    counting.add_argument("--files", type=int, default=900)
    counting.add_argument("--repeat", type=int, default=2)
    counting.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    counting.add_argument("--only", action="append", choices=list(COMMANDS))
    racing = commands.add_parser("race", help="time rasp against ripgrep, fd and tokei")
    racing.add_argument("folder", type=Path)
    racing.add_argument("--rasp", type=Path, required=True)
    racing.add_argument("--runs", type=int, default=10)
    against = commands.add_parser("python", help="time rasp against ruff")
    against.add_argument("folders", type=Path, nargs="+")
    against.add_argument("--rasp", type=Path, required=True)
    against.add_argument("--ruff", default="ruff")
    against.add_argument("--runs", type=int, default=5)
    options = parser.parse_args()
    run_command = {"count": count, "race": race, "python": python}
    return run_command[options.command](options)


if __name__ == "__main__":
    sys.exit(main())
