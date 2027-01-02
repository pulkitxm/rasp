import json
import os
import random
import subprocess
import sys
import tempfile
from pathlib import Path

HADOLINT = os.environ.get("HADOLINT", os.path.expanduser("~/parity/bin/hadolint"))
FORMS = ["echo $((%s))", "((%s))"]
STARTS = ["sudo ", "sudo", " sudo ", "(sudo ", "( sudo ) "]
PARTS = (
    """
+ - * / % ** << >> < > <= >= == != && || & | ^ ~ ! ? : , = += -= <<= |= ++ --
; ( ) (1) [1] a[1] 1 a sudo $a ${a} $(b) `b` "a" 'a' "$a" . @ # 1.5 a.b 0x1f
16#ff \\ { } [ ] $ $1 $# $? -l --x /x a-b $((1)) $[1] x: ~/a $! a#b *.x "" %s
""".split()  # noqa: SIM905
    + ["\n"]
)


def expression(rng):
    parts = [rng.choice(STARTS)]
    for _ in range(rng.randint(0, 4)):
        parts.append(rng.choice(PARTS) + rng.choice(["", " ", " "]))
    return "".join(parts)


def reference(directory, names, also=()):
    run = subprocess.run(
        [HADOLINT, "-f", "json", "--no-fail", *names],
        cwd=directory,
        capture_output=True,
        check=False,
    )
    try:
        findings = json.loads(run.stdout)
    except ValueError:
        if len(names) == 1:
            return {names[0]: None}
        middle = len(names) // 2
        first = reference(directory, names[:middle], also)
        return first | reference(directory, names[middle:], also)
    found = {name: set() for name in names}
    for finding in findings:
        if finding["code"].startswith("DL") or finding["code"] in also:
            found[finding["file"]].add(finding["code"])
    return found


def main():
    linter = Path(sys.argv[1]).resolve()
    count, seed = int(sys.argv[2]), int(sys.argv[3])
    rng = random.Random(seed)
    different = crashes = 0
    with tempfile.TemporaryDirectory() as directory:
        sources = {}
        for index in range(count):
            text = rng.choice(FORMS).replace("%s", expression(rng))
            sources[str(index)] = text
            body = f"FROM a:1\nRUN <<EOF\n{text}\nEOF\n"
            Path(directory, str(index)).write_text(body)
        names = list(sources)
        wanted = {}
        for start in range(0, count, 250):
            wanted |= reference(directory, names[start : start + 250])
        run = subprocess.run(
            [linter, "check", *names], cwd=directory, capture_output=True, check=True
        )
        for name, findings in zip(names, json.loads(run.stdout), strict=True):
            ours = {f[0] for f in findings if f[0].startswith("DL")}
            if wanted[name] is None:
                crashes += 1
            elif ours != wanted[name]:
                different += 1
                print(repr(sources[name]), sorted(wanted[name]), sorted(ours))
    print(f"{count} scripts, {crashes} crash the reference, {different} different")


if __name__ == "__main__":
    main()
