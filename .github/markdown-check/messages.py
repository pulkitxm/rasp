import json
import re
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

recorded = json.loads(Path("tests/fixtures/yaml_rules/official.json").read_text())
found = Counter()
with tempfile.TemporaryDirectory() as folder:
    for number, text in enumerate(recorded["texts"]):
        Path(folder, f"{number}.yaml").write_text(text, encoding="utf-8", newline="")
    for name, run in recorded["runs"].items():
        done = subprocess.run(
            [sys.argv[1], "-f", "parsable", "-d", run["settings"], "."],
            cwd=folder,
            capture_output=True,
            text=True,
            check=False,
        )
        for line in done.stdout.splitlines():
            said = re.search(r"\[\w+\] (.*) \(([\w-]+)\)$", line)
            if said:
                plain = re.sub(r'"[^"]*"', '"X"', re.sub(r"\d+", "N", said[1]))
                found[said[2], plain] += 1
for (rule, said), count in sorted(found.items()):
    print(f"{count:>6} {rule}: {said}")
