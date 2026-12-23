import fnmatch
import json
import re

TAKEN_OVER = {
    "ESLint": (
        [".eslintrc", ".eslintrc.*", "eslint.config.*", ".eslintignore"],
        r"eslint|@eslint/.+|eslint-.+|@.+/eslint-(?:plugin|config|parser).*|typescript-eslint|@typescript-eslint/.+|globals",
    ),
    "Prettier": ([], r"prettier"),
    "Husky": ([".husky/*", ".huskyrc*"], r"husky"),
    "lint-staged": (
        [".lintstagedrc*", "lint-staged.config.*"],
        r"lint-staged|nano-staged",
    ),
    "simple-git-hooks": ([".simple-git-hooks.*"], r"simple-git-hooks"),
    "lefthook": (["lefthook.y*ml", ".lefthook.y*ml"], r"lefthook"),
    "pre-commit": ([".pre-commit-config.y*ml"], r"pre-commit"),
    "Flake8": ([".flake8"], r"flake8(?:-.+)?"),
    "isort": ([".isort.cfg"], r"isort"),
    "Black": ([], r"black"),
    "Knip": (["knip.json*", "knip.ts", "knip.config.*"], r"knip"),
    "cspell": (["cspell.*", ".cspell.*"], r"cspell|@cspell/.+"),
    "codespell": ([".codespellrc"], r"codespell"),
}
KEPT = {
    "Prettier": [".prettierrc*", "prettier.config.*", ".prettierignore"],
    "ruff": ["ruff.toml", ".ruff.toml"],
    "ShellCheck": [".shellcheckrc"],
    "hadolint": [".hadolint.y*ml"],
    "clang": [".clang-format", ".clang-tidy"],
    "RuboCop": [".rubocop.yml"],
    "SwiftLint": [".swiftlint.yml"],
    "TFLint": [".tflint.hcl"],
    "EditorConfig": [".editorconfig"],
    "oxlint": [".oxlintrc.json"],
    "typos": ["typos.toml", "_typos.toml", ".typos.toml"],
    "rasp": ["rasp.toml"],
}


def group_files(names, groups):
    out = {}
    for tool, patterns in groups.items():
        found = [
            name
            for name in names
            if any(
                fnmatch.fnmatchcase(
                    name if "/" in pattern else name.split("/")[-1], pattern
                )
                for pattern in patterns
            )
        ]
        if found:
            out[tool] = sorted(found)
    return out


def config_files(names):
    taken = group_files(names, {tool: pair[0] for tool, pair in TAKEN_OVER.items()})
    return taken, group_files(names, KEPT)


def tool_of_package(name):
    for tool, (_, pattern) in TAKEN_OVER.items():
        if re.fullmatch(pattern, name):
            return tool
    return None


def dependencies(manifest):
    out = {}
    for field in ("dependencies", "devDependencies"):
        for name in manifest.get(field) or {}:
            tool = tool_of_package(name)
            if tool:
                out[name] = tool
    return out


def resolve(packages, origin, name):
    place = origin
    while True:
        key = f"{place}/node_modules/{name}" if place else f"node_modules/{name}"
        if key in packages:
            return key
        if not place:
            return None
        place = (
            place.rpartition("/node_modules/")[0] if "/node_modules/" in place else ""
        )


def reachable(packages, removed):
    queue = [key for key in packages if "node_modules/" not in key]
    seen = set(queue)
    while queue:
        key = queue.pop()
        entry = packages[key]
        own = "node_modules/" not in key
        if entry.get("link"):
            wanted = []
            if entry.get("resolved") in packages and entry["resolved"] not in seen:
                seen.add(entry["resolved"])
                queue.append(entry["resolved"])
        else:
            fields = ["dependencies", "optionalDependencies", "peerDependencies"]
            wanted = [
                name
                for field in fields + (["devDependencies"] if own else [])
                for name in entry.get(field) or {}
                if not (own and name in removed)
            ]
        for name in wanted:
            found = resolve(packages, key, name)
            if found and found not in seen:
                seen.add(found)
                queue.append(found)
    return seen


def lock_change(lock, removed):
    packages = lock.get("packages")
    if not packages:
        return None
    gone = reachable(packages, set()) - reachable(packages, set(removed))

    def size(value):
        return len(json.dumps(value, indent=2).splitlines())

    return {
        "packages": len(packages),
        "packages_gone": len(gone),
        "lines": size(lock),
        "lines_gone": sum(size(packages[key]) for key in gone),
    }
