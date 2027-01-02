import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(sys.argv[1]) / "scripts"))
import bench

programs = Path(sys.argv[2]).resolve()
clones = Path(sys.argv[3]).resolve()
MARKDOWN = '[lint.markdown]\ndefault = "error"\n'
LAYOUT = "braces brackets colons commas comments comments-indentation document-end document-start empty-lines empty-values float-values hyphens indentation key-ordering line-length new-line-at-end-of-file new-lines octal-values trailing-spaces truthy no-anchors no-aliases one-document unknown-tags unknown-directives duplicate-anchors unused-anchors"
YAML = "[lint.yaml.rules]\n" + "".join(f'{rule} = "error"\n' for rule in LAYOUT.split())
STATES = [
    ("0.1.9", "v0.1.9", False),
    ("base", "base", False),
    ("yaml-lint, off", "yaml", False),
    ("markdown-lint, off", "markdown", False),
    ("markdown-lint, on", "markdown", True),
]


def made(kind: str, endings: tuple[str, ...], rules: str, on: bool, top: Path) -> Path:
    root = top / f"{kind}-{'on' if on else 'off'}"
    for path in sorted(clones.rglob("*")):
        if path.is_file() and not path.is_symlink() and path.suffix in endings:
            to = root / path.relative_to(clones)
            to.parent.mkdir(parents=True, exist_ok=True)
            to.write_bytes(path.read_bytes())
    (root / "rasp.toml").write_text(rules if on else "")
    for path in [*root.rglob("*"), root]:
        os.utime(path, (1_700_000_000, 1_700_000_000))
    return root


with tempfile.TemporaryDirectory() as folder:
    top = Path(folder).resolve()
    for kind, endings, rules in [
        ("markdown", (".md",), MARKDOWN),
        ("yaml", (".yml", ".yaml"), YAML),
    ]:
        roots = {on: made(kind, endings, rules, on, top) for on in (False, True)}
        files = sum(path.is_file() for path in roots[False].rglob("*")) - 1
        size = sum(p.stat().st_size for p in roots[False].rglob("*") if p.is_file())
        print(f"== {kind}: {files} files, {size} bytes", flush=True)
        for program in ("v0.1.9", "base", "yaml", "markdown"):
            with tempfile.TemporaryDirectory() as cache:
                bench.run([programs / program, "lint", "--quiet"], roots[False], Path(cache))
        first = None
        for name, program, on in STATES:
            command = [programs / program, "lint", "--quiet"]
            counts = []
            for _ in range(2):
                with tempfile.TemporaryDirectory() as cache:
                    counts.append(bench.instructions(command, roots[on], Path(cache), 0, False))
            took = []
            for _ in range(7):
                with tempfile.TemporaryDirectory() as cache:
                    start = time.perf_counter()
                    done = subprocess.run(
                        command,
                        cwd=roots[on],
                        env=bench.environment(Path(cache)) | {"RAYON_NUM_THREADS": "4"},
                        capture_output=True,
                        check=False,
                    )
                    took.append(time.perf_counter() - start)
            count = None if None in counts else min(counts)
            first = first or count
            more = f"{100 * (count - first) / first:+.1f}%" if count and first else "?"
            lines = done.stdout.count(b"\n")
            print(f"{name:<20} {count or 0:>16} {more:>8} {min(took):.3f} s, exit {done.returncode}, {lines} lines", flush=True)
