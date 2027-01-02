import ast
import io
import json
import os
import re
import subprocess
import tokenize
import warnings
from collections import Counter
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent / "battle"
WORKERS = os.cpu_count() or 4
IN_NODE = {
    "javascript",
    "typescript",
    "css",
    "scss",
    "less",
    "html",
    "markdown",
    "mdx",
    "vue",
    "svelte",
    "astro",
}
LEXERS = {"ruby": ("ruby", "lexers.rb"), "php": ("php", "lexers.php")}
GRAMMARS = {
    "javascript": "javascript",
    "css": "scss",
    "scss": "scss",
    "less": "scss",
    "vue": "vue",
    "svelte": "svelte",
    "astro": "astro",
    "html": "html",
    "yaml": "yaml",
    "json": "json",
    "graphql": "graphql",
    "go": "go",
    "rust": "rust",
    "java": "java",
    "kotlin": "kotlin",
    "swift": "swift",
    "c": "c",
    "cpp": "cpp",
    "dart": "dart",
    "shell": "bash",
    "terraform": "terraform",
}
SORTED = {
    "go": {"import_spec"},
    "rust": {"use_declaration", "mod_item", "extern_crate_declaration"},
    "java": {"import_declaration", "modifiers"},
    "kotlin": {"import_header", "import", "modifiers"},
    "swift": {"import_declaration", "modifiers"},
    "cpp": {"using_declaration"},
}
IGNORED = {
    "go": {";", ",", "(", ")"},
    "rust": {";", ",", "{", "}", "(", ")", "|"},
    "java": {";", ",", "+", "(", ")", "{", "}"},
    "kotlin": {";", ",", "{", "}", "(", ")", "return", "="},
    "swift": {";", ",", "(", ")", "var", "let"},
    "dart": {",", ";"},
    "shell": {";", "\n", ";;", "`", "$("},
    "terraform": {","},
    "graphql": {",", "|", "&"},
}
SWIFT_ACCESS = {"fileprivate": "private", "internal": ""}
ONE_STATEMENT = {
    "if_statement",
    "else_clause",
    "for_statement",
    "for_range_loop",
    "while_statement",
    "do_statement",
}
INCLUDE = re.compile(
    r"^[ \t]*#[ \t]*(?:include|import)\b[^\n]*?(?=\s*(?://|/\*|$))",
    re.MULTILINE,
)
COMMENTS = re.compile("comment", re.IGNORECASE)
SQL_WORD = re.compile(
    r"--[^\n]*|/\*.*?\*/|'(?:''|\\.|[^'\\])*'|\"[^\"]*\"|`[^`]*`|\$\w*\$|[\w.]+|\S",
    re.DOTALL,
)
JSON_WORD = re.compile(
    r"//[^\n]*|/\*.*?\*/|\"(?:\\.|[^\"\\])*\"|'(?:\\.|[^'\\])*'|[\w.+-]+|[{}\[\]:,]|\S",
    re.DOTALL,
)


def read(path):
    text = Path(path).read_bytes().decode("utf-8")
    return text.removeprefix("\ufeff").replace("\r\n", "\n").replace("\r", "\n")


def python(text):
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        tree = ast.parse(text)
    for node in ast.walk(tree):
        if isinstance(node, ast.Constant):
            node.kind = None
        if isinstance(node, ast.Delete):
            node.targets = [
                inner
                for target in node.targets
                for inner in (
                    target.elts if isinstance(target, ast.Tuple) else [target]
                )
            ]
        body = getattr(node, "body", None)
        if (
            isinstance(
                node,
                (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef, ast.Module),
            )
            and body
            and isinstance(body[0], ast.Expr)
            and isinstance(body[0].value, ast.Constant)
            and isinstance(body[0].value.value, str)
        ):
            words = body[0].value.value.split()
            body[0].value.value = " ".join(words)
    comments = [
        token.string
        for token in tokenize.generate_tokens(io.StringIO(text).readline)
        if token.type == tokenize.COMMENT
    ]
    return ast.dump(tree), comments


def yaml_events(text):
    import yaml

    try:
        return yaml_parts(yaml, text)
    except yaml.YAMLError as error:
        raise ValueError(str(error)) from error


def yaml_parts(yaml, text):
    parts = []
    loader = getattr(yaml, "CParser", yaml.SafeLoader)
    for event in yaml.parse(text, Loader=loader):
        implicit = getattr(event, "implicit", None)
        parts.append(
            (
                type(event).__name__,
                getattr(event, "anchor", None),
                getattr(event, "tag", None),
                bool(implicit[0]) if isinstance(implicit, tuple) else None,
                getattr(event, "value", None),
            )
        )
    return "\n".join(map(repr, parts))


def json_words(text):
    words, comments = [], []
    for word in JSON_WORD.findall(text):
        if word.startswith(("//", "/*")):
            comments.append(word)
        elif word != ",":
            words.append(json_number(word))
    bare = re.sub(r",(\s*[}\]])", r"\1", JSON_WORD.sub(keep_code, text))
    json.loads(bare, strict=False)
    return "\x01".join(words), comments


def json_number(word):
    try:
        return repr(float(word)) if re.search(r"[.eE]", word) else word
    except ValueError:
        return word


def keep_code(match):
    return " " if match[0].startswith(("//", "/*")) else match[0]


def sql_words(text):
    words, comments = [], []
    pattern = SQL_WORD.pattern
    if "$$" in text:
        pattern = pattern.replace(r"|\\.|[^'\\]", "|[^']")
    for word in re.findall(pattern, text, re.DOTALL):
        if word.startswith(("--", "/*")):
            comments.append(word)
        elif word.lower() not in (";", "as"):
            words.append(word.lower())
    return "\x01".join(words), comments


def written(kind, word):
    if kind == "kotlin":
        return re.sub(r",(?=\s*\))", "", re.sub(r"\$\{(\w+)\}", r"$\1", word))
    if kind == "swift" and re.match(r"\d", word):
        return word.replace("_", "")
    if kind == "swift" and word in SWIFT_ACCESS:
        return SWIFT_ACCESS[word]
    return word


def use_paths(text):
    paths, stack, current = [], [], ""
    for token in re.findall(
        r"[{},;]|[^{},;]+", re.sub(r"//[^\n]*|/\*.*?\*/", "", text)
    ):
        if token == "{":
            stack.append(current)
            current = stack[-1]
        elif token in ",;}":
            if stack and current != stack[-1] or not stack and current:
                paths.append(re.sub(r"\s+", " ", current).replace(" ", ""))
            current = stack[-1] if stack else ""
            if token == "}":
                stack.pop()
                current = stack[-1] if stack else ""
        else:
            current += token.strip(" \n\t") if stack else token
            current = current.rstrip()
    return " ".join(sorted({re.sub(r"(?<=.)::self$", "", path) for path in paths}))


def is_single_block(node):
    inside = [child for child in node.named_children if "comment" not in child.type]
    return (
        node.type == "compound_statement"
        and len(inside) == 1
        and node.parent.type in ONE_STATEMENT
    )


def swift_access(node):
    modifiers = [child for child in node.children if child.type == "modifiers"]
    access = [
        child
        for parent in modifiers
        for child in parent.children
        if child.type == "visibility_modifier" and b"(" not in child.text
    ]
    return access[0].text.decode() if access else None


def handed_down(node):
    if node.type != "class_declaration" or not any(
        child.type == "extension" for child in node.children
    ):
        return None, ()
    members = [
        member.id
        for body in node.children
        if body.type == "class_body"
        for member in body.children
        if member.type.endswith("_declaration") and not swift_access(member)
    ]
    return swift_access(node), members


def leaves(kind, text):
    source = text.encode()
    grammar = GRAMMARS.get(kind)
    if kind == "typescript":
        grammar = "tsx"
    import tree_sitter_language_pack

    tree = tree_sitter_language_pack.get_parser(grammar).parse(source)
    ignored, sorted_kinds = IGNORED.get(kind, set()), SORTED.get(kind, set())
    words, moved, comments = [], [], []
    inherited, spread = {}, set()

    def visit(node, into):
        if COMMENTS.search(node.type) and node.type != "comment_marker":
            comments.append(source[node.start_byte : node.end_byte].decode())
            return
        if kind == "swift":
            access, members = handed_down(node)
            if access:
                spread.add(node.id)
                inherited.update(dict.fromkeys(members, access))
            if node.id in inherited and node.children[0].type != "modifiers":
                into.extend(filter(None, [written(kind, inherited[node.id])]))
        if node.type in sorted_kinds:
            own = []
            if node.type == "modifiers" and node.parent.id in inherited:
                own.append(written(kind, inherited[node.parent.id]))
            for child in node.children:
                if (
                    child.type == "visibility_modifier"
                    and node.parent.id in spread
                    and b"(" not in child.text
                ):
                    continue
                part = []
                visit(child, part)
                own += ["\x01".join(part)] if node.type == "modifiers" else part
            if kind == "rust" and node.type == "use_declaration":
                own = [use_paths(source[node.start_byte : node.end_byte].decode())]
            if node.type == "modifiers":
                into.extend(sorted(filter(None, own)))
            elif node.type == "mod_item" and node.end_point.row != node.start_point.row:
                into.extend(own)
            else:
                moved.append(" ".join(own))
            return
        if not node.children or "string" in node.type and kind != "shell":
            word = written(kind, source[node.start_byte : node.end_byte].decode())
            if word.strip() and word not in ignored:
                into.append(word)
            return
        is_block = kind in ("c", "cpp") and is_single_block(node)
        for child in node.children:
            if not (is_block and child.type in ("{", "}")):
                visit(child, into)

    visit(tree.root_node, words)
    return tree.root_node.has_error, words, moved, comments


def with_grammar(kind, text):
    includes = []
    if kind in ("c", "cpp"):
        includes = sorted({re.sub(r"\s", "", line) for line in INCLUDE.findall(text)})
        text = INCLUDE.sub("", text)
    has_error, words, moved, comments = leaves(kind, text)
    if kind == "java":
        used = set(words)
        package = re.search(r"^\s*package\s+([\w.]+)", text, re.MULTILINE)
        known = ("java.lang", package[1] if package else "")
        moved = {
            line
            for line in moved
            if line.split()[-1] in used | {"*"}
            and line.removeprefix("import ").replace(" ", "").rpartition(".")[0]
            not in known
        }
    joined = re.sub(r"\s+", "", "\x01".join(words))
    if kind == "kotlin":
        joined = re.sub(r"(?:\x01|^):\x01Unit(?=\x01|$)", "", joined)
    if kind in ("c", "cpp", "java"):
        joined = joined.replace("\x01", "").replace("\\", "")
        joined = re.sub(r'"@?"', "", joined)
    if kind == "shell":
        joined = re.sub(r"[\x01;`\\]|\$\(|\(|\)", "", joined)
    moved = "\x01".join(sorted([*moved, *includes]))
    is_unsure = has_error and kind not in ("c", "cpp")
    return joined + "\x02" + moved, comments, is_unsure


READERS = {
    "python": python,
    "yaml": lambda text: (yaml_events(text), leaves("yaml", text)[3]),
    "json": json_words,
    "sql": sql_words,
}


STYLE_TEXTS = r'"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])*\'|url\([^)\n]*\)|(/\*.*?\*/%s)'


def comments_of(kind, text):
    if kind in ("markdown", "mdx"):
        return []
    if kind not in ("css", "scss", "less"):
        return leaves(kind, text)[3]
    pattern = STYLE_TEXTS % ("" if kind == "css" else r"|//[^\n]*")
    return [found for found in re.findall(pattern, text, re.DOTALL) if found]


def fingerprint(kind, path):
    is_unsure = False
    try:
        text = read(path)
        if kind in READERS:
            tree, comments = READERS[kind](text)
        elif kind in IN_NODE:
            tree = None
            comments = comments_of(kind, text)
        else:
            tree, comments, is_unsure = with_grammar(kind, text)
    except (
        SyntaxError,
        ValueError,
        RecursionError,
        MemoryError,
        tokenize.TokenError,
    ) as error:
        return {"error": str(error).split("\n")[0][:200]}
    found = {"tree": tree, "comments": comments}
    return {**found, "unsure": "does not parse"} if is_unsure else found


def comment_words(comments):
    text = " ".join(comments)
    return Counter(re.sub(r"[^\w]+", " ", text).split())


def lost(kind, before, after):
    if kind == "java":
        before, after = (
            [
                re.sub(r"</?(?:p|li)\s*/?>", " ", text, flags=re.IGNORECASE)
                for text in comments
            ]
            for comments in (before, after)
        )
    missing = comment_words(before) - comment_words(after)
    return " ".join(sorted(missing))[:200]


def still_there(words, path):
    return not Counter(words.split()) - Counter(re.findall(r"\w+", read(path)))


def near(left, right):
    size = min(len(left), len(right))
    at = next((i for i in range(size) if left[i] != right[i]), size)
    start = max(0, at - 60)
    parts = [text[start : at + 80].replace("\x01", " ") for text in (left, right)]
    return "  =>  ".join(parts)


def judged_here(job):
    kind, before, after = job["kind"], job["before"], job["after"]
    first = fingerprint(kind, before)
    wrong = first.get("error") or first.get("unsure")
    if wrong:
        return {
            "error": wrong,
            "results": [None] * len(after),
            "lost": [""] * len(after),
        }
    results, gone = [], []
    for path in after:
        if path is None:
            results.append(None)
            gone.append("")
            continue
        second = fingerprint(kind, path)
        if "error" in second:
            results.append(f"BROKEN {second['error']}")
            gone.append("")
            continue
        same = first["tree"] == second["tree"]
        broken = "BROKEN " if "unsure" in second else ""
        results.append("" if same else broken + near(first["tree"], second["tree"]))
        gone.append(lost(kind, first["comments"], second["comments"]))
    return {"error": None, "results": results, "lost": gone}


def lexed(kind, paths):
    program, script = LEXERS[kind]
    done = subprocess.run(
        [program, str(HERE / script)],
        input="".join(f"{path}\n" for path in paths),
        capture_output=True,
        text=True,
        check=True,
    )
    return [json.loads(line) for line in done.stdout.splitlines()]


def judged_by_lexer(kind, jobs):
    paths = [path for job in jobs for path in (job["before"], *job["after"]) if path]
    known = dict(zip(paths, lexed(kind, paths), strict=True))
    answers = []
    for job in jobs:
        first = known[job["before"]]
        results, gone = [], []
        for path in job["after"]:
            second = known.get(path)
            if "error" in first or second is None:
                results.append(None)
                gone.append("")
            elif "error" in second:
                results.append(f"BROKEN {second['error']}")
                gone.append("")
            else:
                same = first["tree"] == second["tree"] or (
                    first.get("compiled") and first["compiled"] == second["compiled"]
                )
                results.append("" if same else near(first["tree"], second["tree"]))
                gone.append(lost(kind, first["comments"], second["comments"]))
        answers.append({"error": first.get("error"), "results": results, "lost": gone})
    return answers


def ask_node(modules, jobs):
    answers = []
    waiting = list(jobs)
    while waiting:
        done = subprocess.run(
            ["node", "--max-old-space-size=3000", str(modules / "judge.mjs")],
            input="".join(f"{json.dumps(job)}\n" for job in waiting),
            capture_output=True,
            text=True,
            check=False,
        )
        lines = done.stdout.split("\n")[:-1]
        answers += [json.loads(line) for line in lines]
        waiting = waiting[len(lines) :]
        if waiting:
            reason = (done.stderr.strip().splitlines() or ["the judge stopped"])[-1]
            answers.append({"error": reason, "results": [None] * 9})
            waiting = waiting[1:]
    return answers


def in_parts(jobs, ask):
    parts = [jobs[start::WORKERS] for start in range(WORKERS)]
    with ThreadPoolExecutor(WORKERS) as pool:
        answered = list(pool.map(lambda part: ask(part) if part else [], parts))
    merged = [None] * len(jobs)
    for start, answers in enumerate(answered):
        merged[start::WORKERS] = answers
    return merged


def judge(kind, jobs, modules):
    if not jobs:
        return []
    if kind in LEXERS:
        return in_parts(jobs, lambda part: judged_by_lexer(kind, part))
    with ProcessPoolExecutor(WORKERS) as pool:
        here = list(pool.map(judged_here, jobs, chunksize=8))
    if kind not in IN_NODE:
        return here
    there = in_parts(jobs, lambda part: ask_node(modules, part))
    return [
        {
            "error": found["error"],
            "results": found["results"][: len(job["after"])],
            "lost": [
                "" if found["error"] and after and still_there(words, after) else words
                for words, after in zip(known["lost"], job["after"], strict=True)
            ],
        }
        for job, found, known in zip(jobs, there, here, strict=True)
    ]
