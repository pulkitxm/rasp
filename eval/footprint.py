import argparse
import json
import os
import re
import shutil
import struct
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

SIZE_LIMIT_PCT = 1.0
INSTRUCTIONS_LIMIT_PCT = 3.0
RUNS = 3

TYPESCRIPT = """import {{ readFile }} from "node:fs/promises";

export interface Order{n} {{
  id: string;
  lines: {{ sku: string; count: number }}[];
}}

export async function loadOrder{n}(path: string): Promise<Order{n}> {{
  const text = await readFile(path, "utf8");
  const order = JSON.parse(text) as Order{n};
  const total = order.lines.reduce((sum, line) => sum + line.count, 0);
  if (total === 0) throw new Error(`order ${{order.id}} has no lines, so it cannot be shipped today`);
  return {{ ...order, lines: order.lines.filter((line) => line.count > 0) }};
}}
"""

PYTHON = """import json
from pathlib import Path


class Order{n}:
    def __init__(self, path: Path) -> None:
        self.data = json.loads(path.read_text())

    def total(self) -> int:
        return sum(line["count"] for line in self.data["lines"] if line["count"] > 0)


def describe{n}(order: Order{n}) -> str:
    return "order {{}} has {{}} items".format(order.data["id"], order.total())
"""

CSS = """.order-{n} {{
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  color: #1a2b3c;
}}

@media (min-width: 40rem) {{
  .order-{n} > a:hover {{
    color: rgb(10 20 30 / 50%);
  }}
}}
"""

MARKDOWN = """# Order {n}

An order has an id and a list of lines.

| field | meaning |
| ----- | ------- |
| id    | text    |
| lines | list    |

- Read the order.
- Ship the order.
"""

HTML = """<!doctype html>
<html lang="en">
  <head>
    <title>Order {n}</title>
  </head>
  <body>
    <p>Order <b>{n}</b> is on its way.</p>
  </body>
</html>
"""

SQL = """SELECT
    id,
    total
FROM orders
WHERE id = {n}
"""

YAML = "order:\n  id: {n}\n  lines:\n    - sku: a\n      count: 1\n"

TREE = {
    "web/order_{n}.ts": TYPESCRIPT,
    "app/order_{n}.py": PYTHON,
    "web/order_{n}.css": CSS,
    "docs/order_{n}.md": MARKDOWN,
    "web/order_{n}.html": HTML,
    "db/order_{n}.sql": SQL,
    "conf/order_{n}.yaml": YAML,
}

COMMANDS = {
    "version": ("empty", ["--version"]),
    "files, 70 files": ("tree", ["files", "-j1"]),
    "grep, 70 files": ("tree", ["grep", "-j1", "order", "."]),
    "check, 1 file": ("ts", ["check"]),
    "check, 70 files": ("tree", ["check"]),
    "fmt --check, 1 TypeScript file": ("ts", ["fmt", "--check"]),
    "fmt --check, 1 Python file": ("py", ["fmt", "--check"]),
    "fmt --check, 70 files": ("tree", ["fmt", "--check"]),
    "lint, 1 TypeScript file": ("ts", ["lint"]),
    "lint, 1 Python file": ("py", ["lint"]),
    "lint, 30 files": ("tree", ["lint", "app", "db", "web"]),
    "spell, 70 files": ("tree", ["spell"]),
}

SECTIONS = {
    "code": (".text",),
    "read-only data": (".rodata",),
    "relocated data": (".data.rel.ro", ".got"),
    "unwind tables": (".eh_frame", ".eh_frame_hdr", ".gcc_except_table"),
}


def write_fixtures(root):
    counts = {
        "empty": (),
        "ts": ("web/order_{n}.ts",),
        "py": ("app/order_{n}.py",),
        "tree": tuple(TREE),
    }
    for name, templates in counts.items():
        for number in range(10 if name == "tree" else 1):
            for template in templates:
                path = root / name / template.format(n=number)
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(TREE[template].format(n=number))
        (root / name).mkdir(parents=True, exist_ok=True)
        subprocess.run(["git", "init", "-q", str(root / name)], check=True)


def section_sizes(binary):
    data = binary.read_bytes()
    if data[:6] != b"\x7fELF\x02\x01":
        raise SystemExit(f"{binary} is not a 64-bit little-endian ELF file")
    (offset,) = struct.unpack_from("<Q", data, 0x28)
    entry_size, count, names_index = struct.unpack_from("<HHH", data, 0x3A)
    headers = [
        struct.unpack_from("<IIQQQQ", data, offset + index * entry_size)
        for index in range(count)
    ]
    names_at = headers[names_index][4]
    sizes = {}
    for name_at, _, _, _, _, size in headers:
        end = data.index(b"\0", names_at + name_at)
        sizes[data[names_at + name_at : end].decode()] = size
    return {
        label: sum(sizes.get(name, 0) for name in names)
        for label, names in SECTIONS.items()
    }


def total_instructions(log):
    counts = re.findall(r"I\s+refs:\s+([\d,]+)", log)
    if not counts:
        raise SystemExit(f"valgrind printed no instruction count:\n{log}")
    return sum(int(count.replace(",", "")) for count in counts)


def instructions(binary, fixtures, home, fixture, args):
    log = home / "valgrind.log"
    environment = {
        "HOME": str(home),
        "PATH": os.environ["PATH"],
        "NO_COLOR": "1",
        "RASP_NO_CACHE": "1",
        "RAYON_NUM_THREADS": "1",
        "HTTPS_PROXY": "http://127.0.0.1:9",
    }
    command = [
        "valgrind",
        "--tool=cachegrind",
        "--cache-sim=no",
        "--cachegrind-out-file=/dev/null",
    ]
    command += ["--trace-children=yes", f"--log-file={log}.%p", str(binary), *args]
    options = {
        "cwd": fixtures / fixture,
        "env": environment,
        "stdin": subprocess.DEVNULL,
    }
    result = subprocess.run(
        command, capture_output=True, text=True, check=False, **options
    )
    if result.returncode not in (0, 1):
        raise SystemExit(
            f"rasp {' '.join(args)} ended with {result.returncode}:\n{result.stdout}{result.stderr}"
        )
    return total_instructions(
        "".join(part.read_text() for part in sorted(home.glob("valgrind.log.*")))
    )


def measure(binary, commit):
    binary = binary.resolve()
    with tempfile.TemporaryDirectory() as temporary:
        root = Path(temporary)
        fixtures = root / "fixtures"
        write_fixtures(fixtures)

        def count(name):
            home = Path(tempfile.mkdtemp(dir=root))
            return instructions(binary, fixtures, home, *COMMANDS[name])

        packed = subprocess.run(
            ["xz", "-6", "-T0", "-c", str(binary)], capture_output=True, check=True
        )
        with ThreadPoolExecutor(os.cpu_count()) as pool:
            runs = [pool.map(count, COMMANDS) for _ in range(RUNS)]
            counts = {
                name: min(results)
                for name, *results in zip(COMMANDS, *runs, strict=True)
            }
        return {
            "commit": commit,
            "bytes": {
                "binary": binary.stat().st_size,
                "compressed with xz -6": len(packed.stdout),
                **section_sizes(binary),
            },
            "instructions": counts,
        }


def change(before, after):
    return 100 * (after - before) / before if before else 0.0


def rows(base, head, field, limit, unit):
    lines = []
    for name, after in head[field].items():
        before = base[field].get(name) if base else None
        if before is None:
            lines.append(f"| {name} | | {after / 1e6:,.2f} {unit} | | |")
            continue
        delta = change(before, after)
        gated = field == "instructions" or name == "binary"
        verdict = f"over {limit:g}%" if gated and delta > limit else ""
        lines.append(
            f"| {name} | {before / 1e6:,.2f} {unit} | {after / 1e6:,.2f} {unit} | {delta:+.2f}% | {verdict} |"
        )
    return lines


def report(base, head):
    title = "Size and startup"
    if base:
        intro = f"{head['commit'][:9]} against {base['commit'][:9]} on main."
    else:
        intro = f"{head['commit'][:9]}, with no binary of main to compare with."
    table = [
        "| | main | this change | difference | |",
        "| --- | ---: | ---: | ---: | --- |",
    ]
    return "\n".join(
        [
            f"## {title}",
            "",
            f"{intro} Thin LTO build for x86_64 musl. This check measures and never fails on a result.",
            "",
            *table,
            *rows(base, head, "bytes", SIZE_LIMIT_PCT, "MB"),
            "",
            f"Instructions on one worker thread without the result cache, the lowest of {RUNS} runs under cachegrind:",
            "",
            *table,
            *rows(base, head, "instructions", INSTRUCTIONS_LIMIT_PCT, "M"),
            "",
        ]
    )


def main():
    parser = argparse.ArgumentParser(
        description="Measure the size of a rasp binary and the instructions its commands take"
    )
    parser.add_argument(
        "head",
        type=Path,
        help="Folder with the rasp binary to measure and its commit.txt",
    )
    parser.add_argument(
        "--base", type=Path, help="Folder of the same shape to compare with"
    )
    parser.add_argument("--json", type=Path, help="Write the numbers to this file")
    args = parser.parse_args()
    for tool in ("git", "valgrind", "xz"):
        if shutil.which(tool) is None:
            raise SystemExit(f"{tool} is not installed")
    folders = [folder for folder in (args.base, args.head) if folder]
    results = [
        measure(folder / "rasp", (folder / "commit.txt").read_text().strip())
        for folder in folders
    ]
    if args.json:
        args.json.write_text(json.dumps(results, indent=1) + "\n")
    print(report(results[0] if args.base else None, results[-1]))


if __name__ == "__main__":
    main()
