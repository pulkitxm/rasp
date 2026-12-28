"""Check that the C formatter keeps every string that a macro makes of its argument.

cfamily-quoted-text.py WORK --tree PATH [--count 20000] [--seed 1]
    Writes random programs of macros that quote, paste and call each other,
    formats them with the example "tree" of rasp-cfamily, and compares the
    strings of "gcc -E" before and after. The exit code is 1 when one string
    is another one afterwards or when a file has no result.
"""

import argparse
import collections
import os
import random
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

NAMES = ["S", "S1", "S2", "G1", "AS", "A1", "ID", "B_S", "X2"]
PIECES = ["S", "A", "B_", "1", "2", "G"]
PASTES = ["##", "##", " ## ", " ##", "## "]
TEXTS = ["c+d", "a-b", "1<2", "c*d", "1,c+d", "a+b, 2"]
QUOTES = [
    "(x) #x",
    "(x, y) #y",
    "(x, ...) #__VA_ARGS__",
    "(...) #__VA_ARGS__",
    "(x, ...) #__VA_OPT__(x a+b, __VA_ARGS__)",
]
HEADS = {
    "name": ("", []),
    "none": ("()", []),
    "one": ("(x)", ["x"]),
    "two": ("(x, y)", ["x", "y"]),
    "many": ("(x, ...)", ["x", "__VA_ARGS__"]),
    "all": ("(...)", ["__VA_ARGS__"]),
}
STRING = re.compile(r'"(?:\\.|[^"\\])*"')
STYLE = "BasedOnStyle: LLVM\nColumnLimit: 0\n"
PROGRAMS_PER_CALL = 2000


class Program:
    def __init__(self, source):
        self.source = source
        names = NAMES[: source.randrange(3, len(NAMES))]
        kinds = ["name", "none", "one", "one", "one", "two", "many", "all"]
        self.kinds = {name: source.choice(kinds) for name in names}
        self.kinds["S"] = source.choice(["one", "one", "many"])

    def text(self):
        quotes = QUOTES[:1] if self.kinds["S"] == "one" else QUOTES[1:]
        lines = [f"#define S{self.source.choice(quotes)}"]
        for name in list(self.kinds)[1:]:
            lines.append(self.definition(name, self.kinds[name]))
            if self.source.random() < 0.1:
                other = self.definition(name, self.source.choice(list(HEADS)))
                branches = [lines.pop(), other]
                lines.append("#if 1\n{}\n#else\n{}\n#endif".format(*branches))
        self.source.shuffle(lines)
        lines += [
            f"const char *s{index}[] = {{{self.call([])}({self.source.choice(TEXTS)})}};"
            for index in range(3)
        ]
        return "\n".join(lines) + "\n"

    def definition(self, name, kind):
        head, parameters = HEADS[kind]
        return f"#define {name}{head} {self.body(parameters)}"

    def body(self, parameters):
        choice = self.source.randrange(11)
        if choice == 10 and "__VA_ARGS__" in parameters:
            return f"__VA_OPT__({self.argument(parameters, 1)}){self.maybe_called(parameters, 0.4)}"
        if choice == 9 and "__VA_ARGS__" in parameters:
            paste = self.source.choice(PASTES)
            return f"{self.source.choice(list(self.kinds))}(1,{paste}__VA_ARGS__)"
        if choice == 0 and parameters:
            return "#" + self.source.choice(parameters)
        if choice in {1, 2}:
            left = self.source.choice(parameters + PIECES[:3])
            paste = self.source.choice(PASTES)
            pasted = f"{left}{paste}{self.source.choice(parameters + PIECES)}"
            return pasted + self.maybe_called(parameters, 0.4)
        if choice == 3 and parameters:
            return self.source.choice(parameters) + self.maybe_called(parameters, 0.6)
        if choice == 4:
            return self.source.choice(list(self.kinds))
        if choice == 5:
            return f"{self.argument(parameters, 1)}, {self.argument(parameters, 1)}"
        return self.call(parameters)

    def maybe_called(self, parameters, chance):
        is_called = self.source.random() < chance
        return f"({self.argument(parameters, 1)})" if is_called else ""

    def argument(self, parameters, depth):
        choice = self.source.randrange(7)
        if choice < 2 and parameters:
            return self.pasted(parameters) or self.source.choice(parameters)
        if choice < 5:
            is_name = depth > 2 or self.source.random() < 0.6
            names = list(self.kinds)
            return (
                self.source.choice(names)
                if is_name
                else self.call(parameters, depth + 1)
            )
        return self.source.choice([*PIECES[:5], ""] if choice == 5 else TEXTS)

    def pasted(self, parameters):
        if self.source.random() < 0.7:
            return None
        paste = self.source.choice(PASTES)
        right = self.source.choice(parameters + PIECES)
        text = f"{self.source.choice(parameters)}{paste}{right}"
        return self.source.choice(
            [text, f"y[{text}]", f"y {text}+c", f"{text}{paste}_"]
        )

    def call(self, parameters, depth=0):
        name = self.source.choice([*self.kinds, *parameters])
        kind = self.kinds.get(name, "one")
        text = name
        if kind != "name":
            most = self.source.randrange(1, 4)
            count = {"none": 0, "one": 1, "two": 2}.get(kind, most)
            arguments = (self.argument(parameters, depth) for _ in range(count))
            text += f"({','.join(arguments)})"
        while self.source.random() < 0.3:
            text += f"({self.argument(parameters, depth)})"
        return text


def strings(path):
    run = subprocess.run(
        ["gcc", "-std=c++20", "-E", "-P", path],
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
        check=False,
    )
    return STRING.findall(run.stdout) if run.returncode == 0 else None


def check(tree, folder, source, count):
    before, after = folder / "before", folder / "after"
    for each in (before, after):
        each.mkdir(parents=True, exist_ok=True)
        for old in each.iterdir():
            old.unlink()
    (before / ".clang-format").write_text(STYLE)
    names = [f"{index}.cc" for index in range(count)]
    for name in names:
        (before / name).write_text(Program(source).text())
    report = subprocess.run(
        [tree, "settled", before, folder / "none", str(os.cpu_count())],
        input="".join(f"{name}\n" for name in names),
        stdout=subprocess.PIPE,
        env={**os.environ, "KEEP": str(after)},
        text=True,
        check=True,
    ).stdout
    refused = {
        line.split(" ")[1] for line in report.splitlines() if line.startswith("REFUSED")
    }
    formatted = {path.name for path in after.iterdir()}
    if refused | formatted != set(names):
        sys.exit(f"files without a result:\n{report[-2000:]}")
    names = sorted(formatted)
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        wanted = list(pool.map(lambda name: strings(before / name), names))
        found = list(pool.map(lambda name: strings(after / name), names))
    for name, left, right in zip(names, wanted, found, strict=True):
        if left != right:
            program = (before / name).read_text()
            sys.exit(f"{left} became {right} in\n{program}")
    return collections.Counter(
        compared=sum(map(bool, wanted)),
        invalid=wanted.count(None),
        refused=len(refused),
        changed=sum(
            (before / name).read_text() != (after / name).read_text() for name in names
        ),
    )


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("work", type=Path)
    parser.add_argument("--tree", required=True)
    parser.add_argument("--count", type=int, default=20000)
    parser.add_argument("--seed", type=int, default=1)
    options = parser.parse_args()
    source = random.Random(options.seed)
    total = collections.Counter()
    for start in range(0, options.count, PROGRAMS_PER_CALL):
        count = min(PROGRAMS_PER_CALL, options.count - start)
        total += check(options.tree, options.work, source, count)
    print(
        f"{total['compared']:,} of {options.count:,} programs make a string and keep it, "
        f"gcc stops at {total['invalid']:,}, rasp changes the layout of "
        f"{total['changed']:,} and refuses {total['refused']:,}"
    )
    if min(total["compared"], total["changed"]) < options.count / 4:
        sys.exit("too few programs were compared or formatted")
    if total["refused"] > options.count / 20:
        sys.exit("too many programs were refused")


if __name__ == "__main__":
    main()
