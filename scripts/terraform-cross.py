#!/usr/bin/env python3
import argparse
import collections
import concurrent.futures
import json
import os
import pathlib
import random
import re
import shutil
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
KINDS = [
    (r"^Unsupported (argument|block type)$", "unknown-argument"),
    (r"^Missing required argument$", "missing-argument"),
    (
        r"^(Invalid value for input variable|Required variable not set)$",
        "argument-type",
    ),
    (
        r"^(Reference to undeclared|Unsupported attribute$|Invalid index$"
        r"|(Missing|Unexpected) resource instance key$)",
        "unknown-reference",
    ),
]
SETTINGS = """[files]
vendored = true

[lint.terraform]
skip_plugins = true

[rules]
"terraform/unused-output" = "warn"
"terraform/unused-module" = "warn"
"""
STAGES = {
    "unknown": "unknown-argument",
    "missing": "missing-argument",
    "types": "argument-type",
    "references": "unknown-reference",
}
WORDS = ["alpha", "beta", "gamma", "delta", "zeta", "theta", "region", "subnet_ids"]


class Case:
    def __init__(self, seed):
        self.random = random.Random(seed)
        self.files = {}

    def maybe(self, chance):
        return self.random.random() < chance

    def kind(self, depth=2, inner=False):
        simple = ["string", "number", "bool", *([] if inner else ["any"])]
        if depth == 0:
            return self.random.choice(simple)
        picked = self.random.choice(
            [*simple, "list", "set", "map", "object", "tuple", "list", "object"]
        )
        if picked in simple:
            return picked
        if picked == "tuple":
            return ("tuple", [self.kind(depth - 1, inner) for _ in range(2)])
        if picked == "object":
            names = self.random.sample(["a", "b", "c", "d"], self.random.randint(1, 3))
            return (
                "object",
                [
                    (
                        name,
                        self.kind(depth - 1, inner),
                        self.random.choice([0, 0, 1, 2]),
                    )
                    for name in names
                ],
            )
        return (picked, self.kind(depth - 1, True))

    def shown(self, kind):
        if isinstance(kind, str):
            return kind
        if kind[0] == "tuple":
            return f"tuple([{', '.join(map(self.shown, kind[1]))}])"
        if kind[0] == "object":
            fields = []
            for name, inner, optional in kind[1]:
                shown = self.shown(inner)
                if optional == 1:
                    shown = f"optional({shown})"
                if optional == 2:
                    shown = f"optional({shown}, null)"
                fields.append(f"{name} = {shown}")
            return f"object({{ {', '.join(fields)} }})"
        return f"{kind[0]}({self.shown(kind[1])})"

    def literal(self, kind):
        if self.maybe(0.04):
            return "null"
        if kind == "any":
            kind = self.random.choice(["string", "number"])
        if kind == "string":
            return self.random.choice(['"x"', '"12"', '"true"', '""', '"a-${1 + 1}"'])
        if kind == "number":
            return self.random.choice(["0", "7", "1.5", "-3", "2 * 3"])
        if kind == "bool":
            return self.random.choice(["true", "false", "1 == 2"])
        if kind[0] in ("list", "set"):
            count = self.random.randint(0, 3)
            return f"[{', '.join(self.literal(kind[1]) for _ in range(count))}]"
        if kind[0] == "map":
            names = self.random.sample(["k", "l", "m"], self.random.randint(0, 2))
            items = [f"{name} = {self.literal(kind[1])}" for name in names]
            return f"{{ {', '.join(items)} }}"
        if kind[0] == "tuple":
            return f"[{', '.join(self.literal(inner) for inner in kind[1])}]"
        items = [
            f"{name} = {self.literal(inner)}"
            for name, inner, optional in kind[1]
            if not optional or self.maybe(0.5)
        ]
        if self.maybe(0.2):
            items.append('extra = "y"')
        return f"{{ {', '.join(items)} }}"

    def value(self, kind, scope):
        if self.maybe(0.35):
            kind = self.kind()
        text = self.literal(kind)
        form = self.random.randint(0, 9)
        if form == 0:
            return f"var.flag ? {text} : {self.literal(kind)}"
        if form == 1:
            name = f"typed_{len(scope['variables'])}"
            scope["variables"].append((name, self.shown(kind)))
            return f"var.{name}"
        if form == 2:
            name = f"kept_{len(scope['locals'])}"
            scope["locals"].append((name, text))
            return f"local.{name}"
        if (
            form == 3
            and text != "null"
            and not isinstance(kind, str)
            and kind[0] in ("list", "set")
        ):
            return f"tolist({text})"
        if form == 4 and not isinstance(kind, str) and kind[0] == "list":
            return f"[for item in {text} : item]"
        if form == 5:
            return f"try({text}, null)"
        return text

    def module(self, index, scope):
        unknown = self.stage == "unknown"
        folder = f"modules/child{index}"
        variables, arguments = [], []
        names = self.random.sample(WORDS, self.random.randint(1, 4))
        for name in names:
            kind = self.kind()
            lines = [f'variable "{name}" {{']
            if not self.maybe(0.1):
                lines.append(f"  type = {self.shown(kind)}")
            else:
                kind = "any"
            has_default = self.maybe(0.4) or self.stage == "references"
            if has_default:
                lines.append("  default = null")
            elif self.maybe(0.2):
                lines.append("  nullable = false")
            if self.maybe(0.1):
                lines.append("  sensitive = true")
            variables.append("\n".join([*lines, "}\n"]))
            value = self.value(kind, scope)
            is_left_out = self.maybe(0.3)
            may_be = has_default or (self.stage == "missing" and index == 0)
            if self.stage != "references" and not (is_left_out and may_be):
                arguments.append(f"  {name} = {value}")
        outputs = [
            f'output "{name}_out" {{\n  value = var.{name}\n  sensitive = true\n}}\n'
            for name in names
            if self.maybe(0.7)
        ]
        outputs.append('output "id" {\n  value = "x"\n}\n')
        main = "\n".join(variables + outputs)
        if self.maybe(0.15):
            self.files[f"{folder}/override.tf"] = (
                f'variable "{names[0]}" {{\n  default = null\n  nullable = true\n}}\n'
            )
        self.files[f"{folder}/main.tf"] = main
        repeat = self.random.choice(["", "", "count = 2", 'for_each = toset(["a"])'])
        if repeat:
            arguments.insert(0, f"  {repeat}")
        if self.maybe(0.35):
            wrong = self.random.choice(["alpa", "nothing", "regions", names[0] + "s"])
            if wrong not in names:
                arguments.append(f"  {wrong} = 1" if unknown else "")
        if self.maybe(0.08):
            arguments.append("  settings {\n  }" if unknown else "")
        self.random.shuffle(arguments)
        name = f"child{index}"
        if unknown and self.maybe(0.3):
            scope["overrides"].append(
                f'module "{name}" {{\n  {self.random.choice([names[0], "nothing"])} = 1\n}}\n'
            )
        lines = [f'module "{name}" {{', f'  source = "./{folder}"', *arguments, "}\n"]
        outs = [f"{word}_out" for word in names if f'"{word}_out"' in main]
        return name, "\n".join(lines), repeat, [*outs, "id"]

    def reference(self, scope):
        pick = self.random.choice
        call, repeat, outs = pick(scope["calls"])
        out = pick([*outs, "id", "nope", "ids"])
        step = {"": "", "c": "[0]", "f": '["a"]'}[repeat[:1]]
        if repeat and self.maybe(0.3):
            step = "[*]"
        if self.maybe(0.15):
            step = pick(["", "[0]", ".0"])
        if not repeat and self.maybe(0.1):
            return f'module.{call}["{pick(outs or ["id"])}"]'
        return pick(
            [
                "var.flag",
                "var.flags",
                "var.shape.a",
                "var.shape.b.c",
                "var.shape.missing",
                'var.shape["missing"]',
                "var.shape.b.missing",
                "var.shape.items[0].x",
                "var.shape.items[0].y",
                "var.shape.items[*].y",
                "var.loose.anything.at.all",
                "local.fixed",
                "local.fixd",
                "local.tree.leaf",
                "local.tree.loaf",
                "local.tree.deep.end",
                "local.tree.deep.start",
                "terraform_data.here.id",
                "terraform_data.there.id",
                "terraform_data.many[0].output",
                "terraform_data.many.output",
                "terraform_data.many[*].output",
                "terraform_data.many",
                "terraform_data.each.id",
                'terraform_data.each["a"].id',
                "terraform_data.here[0].id",
                'terraform_data.here["id"]',
                "terraform_data.here[local.key]",
                "terraform_data.here.0",
                "terraform_data.here[*].id",
                "data.terraform_remote_state.state.outputs.whatever",
                "data.terraform_remote_state.other.outputs",
                "null_resource.none.id",
                "module.nowhere.id",
                "path.module",
                "terraform.workspace",
                f"module.{call}{step}.{out}",
                f"module.{call}{step}.{out}",
            ]
        )

    def place(self, index, text):
        name = f"probe_{index}"

        def output(value):
            return f'output "{name}" {{\n  sensitive = true\n  value = {value}\n}}\n'

        form = self.random.randint(0, 12)
        wrapped = {
            0: f"try({text}, null)",
            1: f"var.flag ? {text} : null",
            2: f'"${{jsonencode({text})}}-x"',
            3: f"[for item in var.shape.items : {text}]",
            4: f"[for item in [{text}] : item]",
            5: f"can({text})",
            6: f'"%{{ if var.flag }}${{jsonencode({text})}}%{{ endif }}"',
            7: f"{{ key = {text} }}",
            8: f"[{text}, 1]",
        }
        if form in wrapped:
            return output(wrapped[form])
        if form == 9:
            return f"locals {{\n  {name} = {text}\n}}\n"
        if form == 10:
            return f'resource "terraform_data" "{name}" {{\n  input = {text}\n}}\n'
        if form == 11:
            return (
                f'resource "terraform_data" "{name}" {{\n  lifecycle {{\n    precondition {{\n'
                f'      condition = {text} != null\n      error_message = "x"\n    }}\n  }}\n}}\n'
            )
        return output(text)

    def write(self, folder, stage):
        self.stage = stage
        self.files = {}
        scope = {"variables": [], "locals": [], "calls": [], "overrides": []}
        blocks = []
        for index in range(self.random.randint(1, 3)):
            name, text, repeat, outs = self.module(index, scope)
            blocks.append(text)
            scope["calls"].append((name, repeat, outs))
        for index in range(self.random.randint(1, 5)):
            blocks.append(self.place(index, self.reference(scope)))
        blocks.append(
            'variable "flag" {\n  type = bool\n}\n\nvariable "loose" {\n  type = any\n}\n\n'
            'variable "shape" {\n  type = object({\n    a = string\n    b = object({ c = number })\n'
            "    items = list(object({ x = string }))\n  })\n}\n\n"
            'locals {\n  fixed = 1\n  key = "id"\n  tree = { leaf = "x", deep = { end = var.flag } }\n}\n\n'
            'resource "terraform_data" "here" {\n}\n\n'
            'resource "terraform_data" "many" {\n  count = 2\n  input = "x"\n}\n\n'
            'resource "terraform_data" "each" {\n  for_each = toset(["a"])\n}\n\n'
            'data "terraform_remote_state" "state" {\n  backend = "local"\n}\n'
        )
        blocks.extend(
            f'variable "{name}" {{\n  type = {kind}\n}}\n'
            for name, kind in scope["variables"]
        )
        blocks.extend(
            f"locals {{\n  {name} = {text}\n}}\n" for name, text in scope["locals"]
        )
        self.files["main.tf"] = "\n".join(blocks)
        if scope["overrides"]:
            self.files["main_override.tf"] = "\n".join(scope["overrides"])
        for name, text in self.files.items():
            path = folder / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)


def official(folder, tools, command):
    env = {**os.environ, "CHECKPOINT_DISABLE": "1", "TF_DATA_DIR": ".terraform"}
    got = subprocess.run(
        [tools["terraform"], *command, "-json"],
        cwd=folder,
        capture_output=True,
        timeout=120,
        env=env,
    )
    rows = []
    for line in got.stdout.decode().splitlines() if command[0] == "init" else []:
        event = json.loads(line)
        rows.extend([event["diagnostic"]] if "diagnostic" in event else [])
    if command[0] == "validate":
        if not got.stdout:
            return set(), ["crash"]
        rows = json.loads(got.stdout)["diagnostics"]
    found = collections.Counter()
    others = []
    for row in rows:
        if row["severity"] != "error":
            continue
        kind = next(
            (kind for summary, kind in KINDS if re.search(summary, row["summary"])),
            None,
        )
        if kind is None:
            others.append(row["summary"])
            continue
        place = row["range"]
        path, line, column = (
            place["filename"],
            place["start"]["line"],
            place["start"]["column"],
        )
        origin = re.search(r"defined at\s+(\S+):(\d+),(\d+)-", row["detail"])
        if kind == "argument-type" and path != "main.tf" and origin:
            path, line, column = origin[1], int(origin[2]), int(origin[3])
        if kind == "missing-argument":
            column = 0
        found[(path, line, column, kind)] = 1
    return found, others


def ours(folder, tools):
    got = subprocess.run(
        [tools["rasp"], "lint", "--output-format", "json", "."],
        cwd=folder,
        capture_output=True,
        timeout=120,
        env={**os.environ, "RASP_OFFLINE": "1"},
    )
    report = json.loads(got.stdout)
    if report["failed"]:
        raise ValueError(report["failed"])
    if any(row["rule"] == "tflint/error" for row in report["diagnostics"]):
        return None
    found = {}
    for row in report["diagnostics"]:
        if not row["rule"].startswith("terraform/"):
            continue
        kind = row["rule"].removeprefix("terraform/")
        kind = "unknown-reference" if kind == "unknown-attribute" else kind
        column = 0 if kind == "missing-argument" else row["column"]
        found[(row["path"], row["line"], column, kind)] = row["message"]
    return found


def check(seed, work, tools):
    results = []
    for stage in STAGES:
        folder = work / f"{seed}-{stage}"
        shutil.rmtree(folder, ignore_errors=True)
        Case(seed).write(folder, stage)
        want, others = official(folder, tools, ["init", "-backend=false"])
        is_whole = not want and not others
        if is_whole:
            want, others = official(folder, tools, ["validate"])
        got = ours(folder, tools)
        if got is None:
            results.append((stage, folder.name, None, None, others))
            continue
        only = STAGES[stage]
        others += [] if is_whole else ["init"]
        got = {
            row: text
            for row, text in got.items()
            if row[3] == only or (row not in want and not others)
        }
        want = {row for row in want if row[3] == only}
        others = [other for other in others if other != "init"]
        results.append((stage, folder.name, set(want), got, others))
    return results


def corpus(repository, work, rasp):
    name = repository.parent.name
    folder = work / "corpus" / name
    shutil.rmtree(folder, ignore_errors=True)
    shutil.copytree(repository, folder, symlinks=True)
    (folder / "rasp.toml").write_text(SETTINGS)
    env = {**os.environ, "RASP_OFFLINE": "1", "RASP_CACHE_DIR": str(work / "cache")}
    got = subprocess.run(
        [rasp, "lint", "--output-format", "json", "."],
        cwd=folder,
        env=env,
        capture_output=True,
        timeout=600,
    )
    shutil.rmtree(folder)
    rows = json.loads(got.stdout)["diagnostics"]
    return name, [row for row in rows if row["rule"].startswith("terraform/")]


def count_corpus(repositories, work, rasp, jobs):
    totals = collections.Counter()
    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        for name, rows in pool.map(
            lambda repository: corpus(repository, work, rasp), repositories
        ):
            for row in rows:
                totals[row["rule"]] += 1
                place = f"{row['path']}:{row['line']}:{row['column']}"
                print(f"{name} {place}: {row['rule']} {row['message']}")
    print(f"repositories: {len(repositories)}")
    for name, count in sorted(totals.items()):
        print(f"{name}: {count}")


def main():
    parser = argparse.ArgumentParser(
        description="Compare the checks of module calls and references with terraform validate on random modules"
    )
    parser.add_argument("work", type=pathlib.Path, help="folder for the modules")
    parser.add_argument(
        "--rasp", type=pathlib.Path, default=HERE.parent / "target/debug/rasp"
    )
    parser.add_argument("--count", type=int, default=200)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--jobs", type=int, default=os.cpu_count())
    parser.add_argument(
        "--corpus",
        type=pathlib.Path,
        help="count the findings in the repositories that infra-parity.py downloaded to this folder",
    )
    options = parser.parse_args()
    if options.corpus:
        repositories = sorted(options.corpus.resolve().glob("terraform/*/source"))
        work, rasp = options.work.resolve(), options.rasp.resolve()
        return count_corpus(repositories, work, rasp, options.jobs)
    terraform = os.environ.get("RASP_PARITY_TERRAFORM") or shutil.which("terraform")
    if terraform is None:
        sys.exit("set RASP_PARITY_TERRAFORM")
    tools = {
        "terraform": pathlib.Path(terraform).resolve(),
        "rasp": options.rasp.resolve(),
    }
    work = options.work.resolve()
    seeds = [f"{options.seed}-{index}" for index in range(options.count)]
    totals = collections.Counter()
    with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
        for results in pool.map(lambda seed: check(seed, work, tools), seeds):
            for stage, name, want, got, others in results:
                totals["modules"] += 1
                if got is None:
                    totals["modules that stop with tflint/error"] += 1
                    if stage in ("types", "references") and not others:
                        print(f"only in rasp: {name} stops with tflint/error")
                    continue
                if others:
                    totals["modules with an error of another kind in terraform"] += 1
                    got = {row: text for row, text in got.items() if row in want}
                for row in want & got.keys():
                    totals[f"{row[3]} equal"] += 1
                for row in sorted(want - got.keys()):
                    totals[f"{row[3]} only in terraform"] += 1
                    print(f"only in terraform: {name} {row}")
                for row in sorted(got.keys() - want):
                    totals[f"{row[3]} only in rasp"] += 1
                    print(f"only in rasp: {name} {row} {got[row]}")
    for name, count in sorted(totals.items()):
        print(f"{name}: {count}")
    return int(any("only in" in name for name in totals))


if __name__ == "__main__":
    sys.exit(main())
