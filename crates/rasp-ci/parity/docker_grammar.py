import json
import os
import random
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

from docker_mutate import reference

PIECES = [
    " ",
    " ",
    " ",
    " ",
    "  ",
    "\t",
    "\\\n",
    "\\\n  ",
    "\\\n# c\n",
    "",
    '"',
    "'",
    "=",
    ":",
    "/",
    "$x",
    "${x}",
    "${x:-1}",
    "\\",
    "\\ ",
    '\\"',
    "a",
    "b",
    "1",
    ".",
    "-",
    ",",
    "[",
    "]",
    "#",
    "@",
    "é",
]

WORDS = {
    "FROM": [
        "--platform=",
        "a",
        "a:1",
        "a:latest",
        "AS",
        "as",
        "x",
        "a@sha256:1",
        "--platform=$B",
        "scratch",
        "r.io/a",
        "r.io:5000/a:1",
        "localhost/a",
    ],
    "RUN": [
        "--mount=",
        "--mount=type=cache,target=/x",
        "--mount=type=bind,source=a,target=b",
        "--mount=type=secret,id=x",
        "--mount=type=tmpfs,target=/x",
        "--mount=type=ssh",
        "--network=host",
        "--network=none",
        "--security=insecure",
        "--x=1",
        "echo a",
        '["a", "b"]',
        '["a"',
        "cd /x",
        "<<E",
        "<<-E",
        "E",
        "\nE\n",
        "apt-get install a",
        "| cat",
        "&&",
        "--mount=type=cache",
        "ro",
        "rw",
        "sharing=shared",
        "uid=0",
        "mode=1",
    ],
    "COPY": [
        "--from=a",
        "--from=0",
        "--link",
        "--link=true",
        "--chown=a:b",
        "--chmod=1",
        "--exclude=x",
        "--parents",
        "a",
        "b/",
        "/b",
        ".",
        '["a", "b/"]',
        "<<E",
        "\nE\n",
        "a.tar.gz",
        "*",
    ],
    "ADD": [
        "--checksum=a:b",
        "--link",
        "--chown=a",
        "--keep-git-dir",
        "--keep-git-dir=true",
        "--unpack",
        "http://a/b",
        "a.tar.gz",
        "a",
        "/b/",
        '["a", "b"]',
        "<<E",
    ],
    "ENV": [
        "a=b",
        "a",
        "b",
        "PATH=$PATH:/x",
        'A="b c"',
        "A='b c'",
        "A=b\\ c",
        "a=",
        "=b",
        "B=$a",
    ],
    "LABEL": [
        "a=b",
        "a",
        '"a b"=c',
        "a.b=c",
        'a="b\\"c"',
        "io.docker.x=1",
        "A_=b",
        'x="',
    ],
    "ARG": ["a", "a=b", 'a="b c"', "TARGETPLATFORM", "a=", "=", "A=$x", '"a"'],
    "EXPOSE": [
        "80",
        "80/tcp",
        "80/udp",
        "80-90",
        "80-90/tcp",
        "$x",
        "${x}/tcp",
        "99999",
        "80/x",
        "a",
        "80/TCP",
        '"80"',
    ],
    "HEALTHCHECK": [
        "--interval=5s",
        "--timeout=1m30s",
        "--start-period=1h",
        "--start-interval=1ms",
        "--retries=3",
        "--retries=",
        "--x=1",
        "CMD",
        "cmd",
        "NONE",
        "none",
        "curl a",
        '["a"]',
        "--interval=1.5s",
        "--interval=5",
    ],
    "USER": ["root", "0", "a:b", "1:1", "$x", '"root"'],
    "WORKDIR": ["/a", "a", '"/a"', "$x", "${x}/b", "C:\\a", "/a b"],
    "VOLUME": ["/a", '["/a"]', '["/a", "/b"]', '["/a",]', "/a /b"],
    "SHELL": [
        '["a"]',
        '["/bin/bash", "-o", "pipefail", "-c"]',
        '["pwsh"]',
        "a",
        "[]",
        '["a",]',
    ],
    "CMD": ['["a", "b"]', "a b", '["a"', "[ ]", '["a\\"b"]', "['a']"],
    "ENTRYPOINT": ['["a", "b"]', "a b", '["a\\u0041"]', "[1]"],
    "STOPSIGNAL": ["SIGTERM", "9", "$x"],
    "MAINTAINER": ["a b", "a <a@b>"],
    "ONBUILD": [
        "RUN echo",
        "COPY a b",
        "ONBUILD RUN a",
        "FROM a",
        "MAINTAINER a",
        "CMD a",
        "ENV a=b",
        "ADD",
        "USER",
    ],
}


def instruction(rng):
    name = rng.choice(list(WORDS))
    spelled = rng.choice([name, name, name, name, name.lower(), name.capitalize()])
    text = spelled + rng.choice([" "] * 12 + ["  ", "\t", "", "\\\n ", " \\\n"])
    for _ in range(rng.randint(0, 4)):
        text += rng.choice(WORDS[name] if rng.random() < 0.8 else PIECES)
        text += " " if rng.random() < 0.75 else rng.choice(PIECES)
    return text.rstrip(" ") if rng.random() < 0.6 else text


def dockerfile(rng):
    body = "".join(instruction(rng) + "\n" for _ in range(rng.choice([1, 1, 2])))
    if rng.random() < 0.07:
        return body.rstrip("\n")
    heads = ["FROM a:1\n"] * 9 + ["", "# escape=`\nFROM a:1\n", "ARG x\nFROM a:1\n"]
    return rng.choice(heads) + body + rng.choice(["", "", "FROM b:1\n"])


def main():
    linter, count, seed = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    rng = random.Random(seed)
    texts = [dockerfile(rng) for _ in range(count)]
    causes = Counter()
    crashed = different = 0
    with tempfile.TemporaryDirectory() as folder:
        names = [f"f{index}" for index in range(count)]
        for name, text in zip(names, texts):
            Path(folder, name).write_bytes(text.encode())
        for start in range(0, count, 400):
            part = names[start : start + 400]
            expected = reference(folder, part)
            command = [linter, "check", *part]
            output = subprocess.run(
                command, cwd=folder, capture_output=True, check=True
            )
            for offset, found in enumerate(json.loads(output.stdout)):
                theirs = expected[part[offset]]
                if theirs is None:
                    crashed += 1
                    continue
                missing = {tuple(item) for item in theirs} - {tuple(i) for i in found}
                extra = {tuple(item) for item in found} - {tuple(i) for i in theirs}
                if missing or extra:
                    different += 1
                    causes.update({f"missing {item[0]}" for item in missing})
                    causes.update({f"extra {item[0]}" for item in extra})
                    if os.environ.get("SHOW"):
                        print(repr(texts[start + offset]), missing, extra)
    print(f"{count} files, {crashed} crash the reference, {different} different")
    for kind, times in causes.most_common(25):
        print(times, kind)


if __name__ == "__main__":
    main()
