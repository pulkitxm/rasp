import re
import sys
from pathlib import Path

NAME = re.compile(r"--?[A-Za-z0-9][\w-]*")


def options(text):
    found = {}
    for line in re.findall(r"^ {2}(-\S.*)$", text, re.MULTILINE):
        head = re.split(r"\s{2,}", line)[0]
        parts = re.split(r", (?=-)", head)
        names = [NAME.match(part).group() for part in parts]
        takes = parts != names
        found |= dict.fromkeys(names, "value" if takes else "plain")
    return found


def version(path):
    return tuple(int(part) for part in path.stem.split("-", 1)[1].split("."))


def main():
    rows = {}
    for path in sorted(Path(sys.argv[1]).glob("*.txt"), key=version):
        tool, number = path.stem.split("-", 1)
        for name, kind in options(path.read_text()).items():
            first, _ = rows.get((tool, name, kind), (number, number))
            rows[tool, name, kind] = (first, number)
    for key, span in sorted(rows.items()):
        print("\t".join([*key, *span]))


if __name__ == "__main__":
    main()
