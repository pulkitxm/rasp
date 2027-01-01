import json
import subprocess
import sys
import tempfile
from pathlib import Path

FIXTURE = Path(__file__).resolve().parent.parent / "tests/fixtures/yaml_rules/official.json"
LONG = "word " * 18
URL = "https://example.com/" + "a" * 80

DEFAULT = [
    "a: 1\n",
    "---\na: 1\n",
    "---\na: 1\n...\n",
    "a: 1\n---\nb: 1\n",
    "---\n---\n",
    "",
    "\n",
    "# only a comment\n",
    "---\n# only a comment\n",
    "---\na: 1",
    "---\na: 1\n\n",
    "---\na: 1\n\n\n\n",
    "---\na: 1\n\nb: 1\n",
    "---\na: 1\n\n\nb: 1\n",
    "---\na: 1\n\n\n\nb: 1\n",
    "---\na: 1\n\n\n\n\n\nb: 1\n",
    "\n---\na: 1\n",
    "\n\n\n---\na: 1\n",
    "---\n\na: 1\n",
    "---\n\n\n\na: 1\n",
    "---\na: |\n  x\n\n\n\n  y\n",
    "---\na: 1 \n",
    "---\na: 1\t\n",
    "---\na: |\n  text  \n  more\n",
    "---\n# comment  \na: 1\n",
    "---\na: 1\n  \nb: 1\n",
    "---\r\na: 1\r\n",
    "---\r\na: 1\nb: 1\r\n",
    "---\na: 1\r\n",
    "---\r\na: 1 \r\n",
    f"---\na: {LONG}\n",
    f"---\na: {'b' * 77}\n",
    f"---\na: {'b' * 78}\n",
    f"---\na: {'é' * 77}\n",
    f"---\na: {'é' * 78}\n",
    f"---\n- {URL}\n",
    f"---\na: {URL}\n",
    f"---\n# {URL}\na: 1\n",
    f"---\n# see {URL}\na: 1\n",
    f"---\na:\n  - b: {URL}\n",
    f"---\n#{URL}\na: 1\n",
    f"---\na: \"{URL}\"\n",
    f"---\na: |\n  {URL}\n  x {URL}\n",
    f"---\n## {URL}\na: 1\n",
    "---\na:\n  b: 1\n",
    "---\na:\n   b: 1\n",
    "---\na:\n    b: 1\n",
    "---\na:\n  b:\n     c: 1\n",
    "---\na:\n  b: 1\nc:\n    d: 1\n",
    "---\na:\n    b: 1\nc:\n  d: 1\n",
    "---\na:\n    b:\n      c: 1\n",
    "---\na:\n  b:\n      c: 1\n",
    "---\na:\n- b\n- c\n",
    "---\na:\n  - b\n  - c\n",
    "---\na:\n    - b\n",
    "---\na:\n- b\nc:\n  - d\n",
    "---\na:\n  - b\nc:\n- d\n",
    "---\na:\n  - b\nc:\n- d\ne:\n- f\n",
    "---\na:\n  b:\n  - c\nd:\n- e\n",
    "---\na:\n  b:\n  - c\nd:\n  - e\n",
    "---\n- a: 1\n  b: 2\n",
    "---\n- a:\n    b: 1\n",
    "---\n- a:\n  - b\n",
    "---\n- a:\n    - b\n",
    "---\n- - a\n  - b\n",
    "---\n-   a: 1\n    b: 1\n",
    "---\n-\n  a: 1\n",
    "---\n-\n    a: 1\n",
    "---\n  a: 1\n",
    "---\n  - a\n",
    "---\na: [\n  1,\n  2\n]\n",
    "---\na: [\n    1,\n    2\n]\n",
    "---\na: [\n  1,\n  2\n  ]\n",
    "---\na: [\n  1,\n   2\n]\n",
    "---\na: [1,\n    2]\n",
    "---\na: [1,\n  2]\n",
    "---\na: [1,\n      2]\n",
    "---\na: {\n  b: 1,\n  c: 2\n}\n",
    "---\na: {\n     b: 1,\n     c: 2\n}\n",
    "---\na: {b: 1,\n    c: 2}\n",
    "---\na: {b: 1,\n  c: 2}\n",
    "---\na:\n  [1, 2]\n",
    "---\na:\n   [1, 2]\n",
    "---\na:\n  {b: 1}\n",
    "---\na: {\n  b: [\n    1\n  ]\n}\n",
    "---\na: {\n  b: [\n      1\n  ]\n}\n",
    "---\na:\n  text over\n  lines\n",
    "---\na:\n    text\n",
    "---\na:\n  text over\n    lines\n",
    "---\na: text over\n  lines\n",
    "---\na: text over\n    lines\n",
    "---\na: \"text over\n  lines\"\n",
    "---\na: \"text over\n    lines\"\n",
    "---\na: |\n  text\n    deeper\n",
    "---\na: |\n    text\n",
    "---\na: |\n     text\n",
    "---\na: >\n  text\nb:\n    c: 1\n",
    "---\na:\n  - |\n    text\n  - b\n",
    "---\n? a\n: 1\n",
    "---\n?   a\n:   1\n",
    "---\n? a\n:\n  b: 1\n",
    "---\n? - a\n  - b\n: - c\n",
    "---\na: &x\n  b: 1\nc: *x\n",
    "---\na: &x\n    b: 1\n",
    "---\na: !t\n  b: 1\n",
    "---\na:\n  !t\n  b: 1\n",
    "---\na:\n  &x b: 1\n",
    "---\na: {}\n",
    "---\na: { }\n",
    "---\na: {  }\n",
    "---\na: {b: 1}\n",
    "---\na: { b: 1}\n",
    "---\na: {b: 1 }\n",
    "---\na: { b: 1 }\n",
    "---\na: {  b: 1  }\n",
    "---\na: {\n  }\n",
    "---\na: {b: {c: 1}}\n",
    "---\na: {b: { c: 1 } }\n",
    "---\na: []\n",
    "---\na: [ ]\n",
    "---\na: [  ]\n",
    "---\na: [1]\n",
    "---\na: [ 1]\n",
    "---\na: [1 ]\n",
    "---\na: [ 1 ]\n",
    "---\na: [  1  ]\n",
    "---\na: [[1], [ 1 ]]\n",
    "---\na: [1,  # one\n    2]\n",
    "---\na: [  # one\n  1\n]\n",
    "---\na : 1\n",
    "---\na  : 1\n",
    "---\na:  1\n",
    "---\na:   1\nbb: 2\n",
    "---\na:\t1\n",
    "---\n? a\n:  1\n",
    "---\n?  a\n: 1\n",
    "---\na: &x 1\n*x : 2\n",
    "---\na: &x 1\n*x  : 2\n",
    "---\na: {b : 1}\n",
    "---\na: {b:  1}\n",
    "---\na: {\"b\":1}\n",
    "---\na:  |\n  b\n",
    "---\na:  # comment\n  b: 1\n",
    "---\na:    # comment\n  b: 1\n",
    "---\na:  \"b:  c\"\n",
    "---\na: [1,2]\n",
    "---\na: [1 ,2]\n",
    "---\na: [1 , 2]\n",
    "---\na: [1,  2]\n",
    "---\na: [1, 2,]\n",
    "---\na: [1, 2 ,]\n",
    "---\na: [1, 2, ]\n",
    "---\na: [1,\n    2,\n    3]\n",
    "---\na: [1\n    , 2]\n",
    "---\na: {b: 1,c: 2}\n",
    "---\n-  a\n",
    "---\n-   a\n-  b\n",
    "---\n-  - a\n",
    "---\n-\ta\n",
    "---\n-  # comment\n  a\n",
    "---\n#comment\na: 1\n",
    "---\n##comment\na: 1\n",
    "---\n## comment\na: 1\n",
    "---\n#\na: 1\n",
    "---\n######\na: 1\n",
    "---\n#!comment\na: 1\n",
    "#!/usr/bin/env shop\n---\na: 1\n",
    "---\na: 1 # comment\n",
    "---\na: 1  # comment\n",
    "---\na: 1   # comment\n",
    "---\na: 1  #comment\n",
    "---\na: 1 #comment\n",
    "---\na: 1\t# comment\n",
    "---\na: |  # comment\n  b\n",
    "---\na: | # comment\n  b\n",
    "---\na: [1, # comment\n    2]\n",
    "---\na:\n  # comment\n  b: 1\n",
    "---\na:\n# comment\n  b: 1\n",
    "---\na:\n    # comment\n  b: 1\n",
    "---\na:\n  b: 1\n  # comment\nc: 1\n",
    "---\na:\n  b: 1\n# comment\nc: 1\n",
    "---\na:\n  b: 1\n # comment\nc: 1\n",
    "---\na:\n  b: 1\n    # comment\nc: 1\n",
    "---\na:\n  b: 1\n  # one\n  # two\nc: 1\n",
    "---\na:\n  b: 1\n  # one\n# two\nc: 1\n",
    "---\na:\n  b: 1\n# one\n  # two\nc: 1\n",
    "---\na:\n  - b\n  # comment\n  - c\n",
    "---\na:\n  - b\n# comment\n  - c\n",
    "---\na:\n  b: 1\n  # last\n",
    "---\na:\n  b: 1\n# last\n",
    "---\na:\n  b: 1\n    # last\n",
    "---\n# one\n  # two\na: 1\n",
    "---\na:\n  b: 1\n\n  # comment\n\nc: 1\n",
    "---\na: yes\n",
    "---\na: [yes, No, ON, off]\n",
    "---\na: True\nb: TRUE\nc: true\nd: False\ne: FALSE\nf: false\n",
    "---\na: y\nb: Y\nc: n\nd: N\n",
    "---\na: \"yes\"\nb: 'no'\n",
    "---\nyes: 1\n",
    "---\non: 1\n",
    "---\ntrue: 1\nTrue: 2\n",
    "---\n? yes\n: 1\n",
    "---\na: {yes: no}\n",
    "---\na: !!bool yes\n",
    "---\na: !!str yes\n",
    "---\na: &x yes\n",
    "%YAML 1.1\n---\na: yes\n",
    "%YAML 1.2\n---\na: yes\n",
    "%YAML 1.2\n---\na: True\n",
    "---\na: |\n  yes\n",
    "---\nyes\n",
    "---\n- yes\n- yEs\n",
    "---\na: 1\na: 2\n",
    "---\na: 1\n'a': 2\n",
    "---\n1: a\n'1': b\n",
    "---\na: {b: 1, b: 2}\n",
    "---\na:\n  b: 1\n  b: 2\na: 3\n",
    "---\n- a: 1\n  a: 2\n- a: 1\n",
    "---\na: &x {c: 1}\nb: &y {d: 1}\ne:\n  <<: *x\n  <<: *y\n",
    "---\n? [a]\n: 1\n? [a]\n: 2\n",
    "---\na: 1\na: 1\na: 1\n",
    "---\n[a: 1, a: 2]\n",
    "---\nb: 1\na: 2\n",
    "---\na:\nb:\n",
    "---\na: {b: , c: }\n",
    "---\n-\n-\n",
    "---\na: 010\nb: 0o10\n",
    "---\na: .5\nb: 1e3\nc: .NaN\nd: .inf\n",
    "---\na: 'b'\nc: \"d\"\n",
    "---\na: *x\n",
    "---\na: *x\nb: &x 1\n",
    "---\na: &x 1\nb: &x 2\nc: *x\n",
    "---\na: &x 1\n",
    "---\na: &x 1\n---\nb: *x\n",
    "---\na: b: c\n",
    "---\na: [1\n",
    "---\na: 1\n b: 2\n",
    "---\na:\n\t- b\n",
    "---\na: \"b\n",
    "---\na: @b\n",
    "---\na: %b\n",
    "---\n{{ a }}: 1\n",
    "---\na: {{ b }}\n",
    "\ufeff---\na: 1\n",
    "---\na: yes  # yamllint disable-line\n",
    "---\na: yes  # yamllint disable-line rule:truthy\n",
    "---\na: yes  # yamllint disable-line rule:colons\n",
    "---\n# yamllint disable-line rule:truthy\na: yes\nb: yes\n",
    "---\n# yamllint disable rule:truthy\na: yes\nb: yes\n# yamllint enable rule:truthy\nc: yes\n",
    "---\n# yamllint disable\na: yes\nb:  1\n# yamllint enable\nc: yes\n",
    "# yamllint disable-file\n---\na: yes\n",
    "---\n# yamllint disable-file\na: yes\n",
    "---\n# yamllint disable rule:truthy rule:colons\na:  yes\n",
    "---\na:  yes  # yamllint disable-line rule:truthy rule:colons\n",
]

SECOND = (
    "extends: default\n"
    "rules:\n"
    "  document-start: disable\n"
    "  line-length: disable\n"
    "  truthy:\n"
    "    check-keys: false\n"
    "  braces:\n"
    "    max-spaces-inside: 1\n"
    "  brackets:\n"
    "    max-spaces-inside: 1\n"
    "  indentation:\n"
    "    spaces: 2\n"
    "    indent-sequences: consistent\n"
)


def only(rule, *options):
    lines = [f"rules:\n  {rule}:\n"]
    lines += [f"    {option}\n" for option in options] or ["    level: error\n"]
    return "".join(lines)


SETTINGS = {
    "default": ("extends: default\n", DEFAULT),
    "relaxed": ("extends: relaxed\n", DEFAULT),
    "second": (SECOND, DEFAULT),
    "document-start absent": (only("document-start", "present: false"), DEFAULT[:14]),
    "document-end": (only("document-end"), DEFAULT[:14]),
    "document-end absent": (only("document-end", "present: false"), DEFAULT[:14]),
    "empty-lines 0": (only("empty-lines", "max: 0"), DEFAULT[:26]),
    "empty-lines ends": (only("empty-lines", "max: 1", "max-start: 1", "max-end: 1"), DEFAULT[:26]),
    "new-lines dos": (only("new-lines", "type: dos"), DEFAULT[:30]),
    "new-lines unix": (only("new-lines", "type: unix"), DEFAULT[:30]),
    "line-length": (only("line-length", "max: 20"), DEFAULT[:44]),
    "line-length strict": (only("line-length", "max: 20", "allow-non-breakable-words: false"), DEFAULT[:44]),
    "line-length mappings": (only("line-length", "max: 20", "allow-non-breakable-inline-mappings: true"), DEFAULT[:44]),
    "indentation 4": (only("indentation", "spaces: 4"), DEFAULT),
    "indentation no sequences": (only("indentation", "spaces: 2", "indent-sequences: false"), DEFAULT),
    "indentation whatever": (only("indentation", "spaces: consistent", "indent-sequences: whatever"), DEFAULT),
    "indentation strings": (only("indentation", "spaces: 2", "check-multi-line-strings: true"), DEFAULT),
    "braces": (only("braces", "min-spaces-inside: 1", "max-spaces-inside: 2"), DEFAULT),
    "braces empty": (only("braces", "min-spaces-inside-empty: 1", "max-spaces-inside-empty: 1"), DEFAULT),
    "braces forbidden": (only("braces", "forbid: true"), DEFAULT),
    "braces not empty": (only("braces", "forbid: non-empty"), DEFAULT),
    "brackets": (only("brackets", "min-spaces-inside: 1", "max-spaces-inside: 2"), DEFAULT),
    "brackets empty": (only("brackets", "min-spaces-inside-empty: 1", "max-spaces-inside-empty: 1"), DEFAULT),
    "brackets forbidden": (only("brackets", "forbid: true"), DEFAULT),
    "brackets not empty": (only("brackets", "forbid: non-empty"), DEFAULT),
    "colons": (only("colons", "max-spaces-before: 1", "max-spaces-after: 2"), DEFAULT),
    "commas": (only("commas", "max-spaces-before: 1", "min-spaces-after: 0", "max-spaces-after: 2"), DEFAULT),
    "hyphens": (only("hyphens", "max-spaces-after: 3"), DEFAULT),
    "comments": (only("comments", "require-starting-space: true", "ignore-shebangs: false", "min-spaces-from-content: 1"), DEFAULT),
    "comments free": (only("comments", "require-starting-space: false", "min-spaces-from-content: 3"), DEFAULT),
    "truthy": (only("truthy", "allowed-values: ['yes', 'no']"), DEFAULT),
    "key-duplicates": (only("key-duplicates", "forbid-duplicated-merge-keys: true"), DEFAULT),
    "key-ordering": (only("key-ordering"), DEFAULT + [
        "---\na: 1\nB: 2\nc: 3\n",
        "---\nB: 1\na: 2\n",
        "---\na1: 1\na10: 2\na2: 3\n",
        "---\na-b: 1\na_b: 2\na.b: 3\nab: 4\n",
        "---\né: 1\nz: 2\n",
        "---\n- b: 1\n  a: 2\n  c: 3\n",
        "---\nc: 1\na: 2\nb: 3\n",
        "---\na: {d: 1, c: 2}\n",
    ]),
    "key-ordering ignored": (only("key-ordering", "ignored-keys: ['b', '^c']"), [
        "---\nb: 1\na: 2\n",
        "---\nca: 1\na: 2\n",
        "---\nxb: 1\na: 2\n",
    ]),
    "empty-values": (only("empty-values"), DEFAULT),
    "empty-values none": (only("empty-values", "forbid-in-block-mappings: false", "forbid-in-flow-mappings: false", "forbid-in-block-sequences: false"), DEFAULT),
    "octal-values": (only("octal-values"), DEFAULT + ["---\na: 0777\nb: '0777'\nc: 08\nd: !!str 010\ne: 0o7\nf: [010]\n010: a\n"]),
    "float-values": (only("float-values", "require-numeral-before-decimal: true", "forbid-scientific-notation: true", "forbid-nan: true", "forbid-inf: true"), DEFAULT + [
        "---\na: -.5\nb: +.5\nc: 1.5e-3\nd: '.5'\ne: 1E5\nf: -.INF\ng: .nan\nh: 1.\ni: v.5\n",
    ]),
    "quoted-strings": (only("quoted-strings"), DEFAULT + ["---\na: b\nc: 1\nd: true\ne: 'f'\n"]),
    "quoted-strings single": (only("quoted-strings", "quote-type: single"), DEFAULT[-60:]),
    "quoted-strings double": (only("quoted-strings", "quote-type: double", "required: only-when-needed"), DEFAULT[-60:] + [
        "---\na: \"b\"\nc: \"1\"\nd: \"e: f\"\ng: \"true\"\nh: \"\"\ni: \"# j\"\nk: \"- l\"\nm: \"n\\n\"\n",
    ]),
    "quoted-strings free": (only("quoted-strings", "quote-type: any", "required: false", "extra-required: ['^http']"), [
        "---\na: http://example.com\nb: 'http://example.com'\nc: d\n",
    ]),
    "anchors": (only("anchors", "forbid-undeclared-aliases: true", "forbid-duplicated-anchors: true", "forbid-unused-anchors: true"), DEFAULT),
}


def findings(folder, command):
    done = subprocess.run(command, cwd=folder, capture_output=True, text=True, check=False)
    found = {}
    for line in done.stdout.splitlines():
        path, row, column, rest = line.split(":", 3)
        level = rest.split("]", 1)[0].strip(" [")
        rule = rest.rsplit("(", 1)[1].rstrip(")") if rest.endswith(")") else "syntax"
        found.setdefault(path.removeprefix("./"), []).append([int(row), int(column), rule, level])
    if done.returncode not in (0, 1, 2):
        raise SystemExit(f"{command} ended with {done.returncode}")
    return found


def official(program):
    report = {}
    for name, (settings, cases) in SETTINGS.items():
        with tempfile.TemporaryDirectory() as folder:
            Path(folder, ".yamllint").write_text(settings, encoding="utf-8")
            for index, text in enumerate(cases):
                Path(folder, f"{index}.yaml").write_bytes(text.encode())
            found = findings(folder, [program, "-f", "parsable", "."])
            report[name] = {
                "settings": settings,
                "cases": [[text, found.get(f"{index}.yaml", [])] for index, text in enumerate(cases)],
            }
    return report


def main():
    report = official(sys.argv[1])
    FIXTURE.parent.mkdir(parents=True, exist_ok=True)
    FIXTURE.write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
