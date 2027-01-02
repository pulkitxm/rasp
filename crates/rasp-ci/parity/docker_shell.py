import json
import random
import subprocess
import sys
import tempfile
from pathlib import Path

from docker_arithmetic import reference

UNREADABLE = "SC1072"
WORDS = r"""
a b.txt /tmp/x "b" 'q' $x "$x" ${x:-y} "${x%%.*}" `c` {a,b} {1..3} *.sh $((1+2)) "$'" $'a\'b'
\$x a\ b --foo=bar -x "a\"b" x=y [a-z]* a#b 100% ${x[0]} "${x[@]}" ${x//a/b} "{a," ! "$" @(a|b)
~/x é ${x#'}'} : a:b $(%s) "$(%s)" <(%s) "${x:-$(%s)}"
""".split()  # noqa: SIM905
COMMANDS = (
    r"""
sudo %s;cd %s;apt-get install -y %s;apt-get update;rm -rf %s;echo %s;curl %s;wget %s
pip install %s;npm install %s;x=%s;export y=%s;printf %s;true;test -f %s;[ -f %s ];[[ %s == b ]]
[[ -n %s && ! -d y ]];apk add %s;yum install %s;useradd %s;ln -s /bin/bash /bin/sh
set -o pipefail;tee %s;exec %s;a=1 b=2 sudo %s;eval %s;x+=(%s);arr=(%s b);gem install %s
go install %s;zypper install %s;dnf install -y %s;env sudo %s;xargs sudo;. %s;((x++));let x=1
exit 1;time sudo %s;time ! sudo %s;! sudo %s;[ a = b -o c = d ];[[ $x =~ ^a(b|c)+$ ]];[[ a < b ]];coproc sudo %s
""".replace("\n", ";")
    .strip(";")
    .split(";")
)
REDIRECTS = [
    ">f",
    "<f",
    ">>f",
    "2>f",
    "2>&1",
    ">&2",
    "&>f",
    "0<f",
    "2>&-",
    "<<<a",
    "{fd}>f",
]
SEPARATORS = ["; ", " && ", " || ", "\n", " | ", " & ", " |& ", " # c\n"]
COMPOUNDS = [
    "if {0}; then {1}; fi",
    "if {0}; then {1}; else {2}; fi",
    "for i in a b; do {0}; done",
    "for ((i=0;i<3;i++)); do {0}; done",
    "while {0}; do {1}; done",
    "until {0}; do {1}; done",
    "case $x in a) {0};; b|c) {1};; *) ;; esac",
    "{{ {0}; }}",
    "( {0} )",
    "f() {{ {0}; }}",
    "function g {{ {0}; }}",
    "coproc p {{ {0}; }}",
]


class Generator:
    def __init__(self, seed):
        self.rng = random.Random(seed)

    def redirects(self):
        chosen = [r for r in REDIRECTS if self.rng.random() < 0.05]
        return "".join(f" {redirect}" for redirect in chosen)

    def word(self, depth):
        word = self.rng.choice(WORDS)
        if "%s" in word:
            word = word.replace("%s", self.simple(depth + 1) if depth < 3 else "a")
        return word

    def simple(self, depth):
        command = self.rng.choice(COMMANDS)
        if "%s" not in command:
            return command
        words = [self.word(depth) for _ in range(self.rng.randint(1, 3))]
        single = "[" in command or "=%s" in command
        command = command.replace("%s", words[0] if single else " ".join(words))
        return command + self.redirects()

    def command(self, depth):
        if depth > 3 or self.rng.random() < 0.5:
            return self.simple(depth)
        parts = [self.script(depth + 1) for _ in range(3)]
        return self.rng.choice(COMPOUNDS).format(*parts) + self.redirects()

    def script(self, depth=0):
        script = self.command(depth)
        for _ in range(self.rng.randint(0, 2 if depth else 4)):
            script += self.rng.choice(SEPARATORS) + self.command(depth)
        return script


def is_valid(script):
    check = ["bash", "-O", "extglob", "-n"]
    run = subprocess.run(check, input=script.encode(), capture_output=True, check=False)
    return len(script) <= 1500 and run.returncode == 0 and not run.stderr


def main():
    linter = Path(sys.argv[1]).resolve()
    count, seed = int(sys.argv[2]), int(sys.argv[3])
    generator = Generator(seed)
    sources = {}
    while len(sources) < count:
        script = generator.script()
        if is_valid(script):
            sources[str(len(sources))] = script
    names = list(sources)
    wanted = {}
    lost = more = unreadable = crashes = 0
    with tempfile.TemporaryDirectory() as directory:
        for name, script in sources.items():
            body = f'FROM a:1\nSHELL ["/bin/bash", "-c"]\nRUN <<EOF\n{script}\nEOF\n'
            Path(directory, name).write_text(body, encoding="utf-8")
        for start in range(0, count, 250):
            batch = names[start : start + 250]
            wanted |= reference(directory, batch, (UNREADABLE,))
        run = subprocess.run(
            [linter, "check", *names], cwd=directory, capture_output=True, check=True
        )
    for name, findings in zip(names, json.loads(run.stdout), strict=True):
        ours = {finding[0] for finding in findings if finding[0].startswith("DL")}
        if wanted[name] is None:
            crashes += 1
        elif UNREADABLE in wanted[name]:
            unreadable += 1
        elif ours != wanted[name]:
            missing = wanted[name] - ours
            lost += bool(missing)
            more += not missing
            print(
                repr(sources[name]),
                "missing",
                sorted(missing),
                "extra",
                sorted(ours - wanted[name]),
            )
    print(
        f"{count} scripts, {crashes} crash the reference, {unreadable} it cannot read,"
        f" {lost} with a missing rule, {more} with only extra rules"
    )


if __name__ == "__main__":
    main()
