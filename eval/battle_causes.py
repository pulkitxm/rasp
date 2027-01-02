import re
from difflib import SequenceMatcher
from pathlib import Path

NAMED = Path(__file__).resolve().parent.parent / "DIVERGENCES.md"
PURPOSE, RASP, LIMIT = "on purpose", "fault of rasp", "limit of rasp"
OTHER, LAYOUT = "fault of the other", "layout"
TEMPLATE = re.compile(r"\{%|\{\{|<%|<\?")
FENCE = re.compile(r"^[\s>*+-]*(?:\d+[.)]\s+)?(`{3,}|~{3,})\s*\{?\.?([\w+#.-]*)")
END_TAG = re.compile(
    r"</(?:li|p|t[rdh]|thead|tbody|tfoot|d[dt]|option|colgroup|body|html|head|section|div)\s*>"
)


def squeezed(text):
    return "".join(text.split())


def without_line_ends(text):
    return [line.rstrip() for line in text.splitlines()]


def kotlin_imports(text):
    lines = text.splitlines()
    imports = [at for at, line in enumerate(lines) if line.startswith("import ")]
    if not imports:
        return text
    first, last = imports[0], imports[-1] + 1
    while first and lines[first - 1].lstrip().startswith(("//", "/*", "*")):
        first -= 1
    block = sorted(line for line in lines[first:last] if line.strip())
    return lines[:first], block, lines[last:]


REFUSED = (
    (r"MDX cannot read it", "file that MDX itself cannot read", PURPOSE),
    (
        r"would change the code|reads its own lines|safe to format|holds template code",
        "rasp refuses, because a new layout would change the code",
        PURPOSE,
    ),
    (r"Flow is (?:not|only partly) supported", "rasp does not read Flow", LIMIT),
    (r"Objective-C", "rasp does not format Objective-C with this config", LIMIT),
    (r"UTF-8", "file that is not UTF-8", PURPOSE),
)
DIALECT = "sqruff prints the same when it is told the dialect"
MACRO = (
    "spaces or braces at a macro",
    PURPOSE,
    "C and C++: the text that a macro quotes stays as written",
    lambda text: re.sub(r"[{}\\]", "", squeezed(text)) if "#define" in text else text,
)
NO_BRACES = (
    "no braces around the call of a macro",
    PURPOSE,
    "C and C++: the text that a macro quotes stays as written",
    lambda text: re.sub(
        r" \{\n([ \t]*[A-Z][A-Z0-9_]+ ?\([^{};]*\);)\n[ \t]*\}(?=\n)", r"\n\1", text
    ),
)
IMPORTANT = (
    "space between `!important` and the semicolon",
    PURPOSE,
    "CSS, SCSS and Less: no space between `!important` and the semicolon",
    lambda text: re.sub(r"!important\s+;", "!important;", text),
)
REWRITES = {
    "css": (IMPORTANT,),
    "scss": (
        IMPORTANT,
        (
            "list or sum in parentheses in a map",
            PURPOSE,
            "SCSS: a list in parentheses in a map gets no comma",
            lambda text: re.sub(r",\)", ")", squeezed(text)),
        ),
    ),
    "c": (MACRO, NO_BRACES),
    "cpp": (MACRO, NO_BRACES),
    "php": (
        (
            "comma that the oldest PHP of the project does not know",
            PURPOSE,
            "PHP: the project's oldest PHP version decides the syntax",
            lambda text: re.sub(r",(?=\s*\))", "", text),
        ),
    ),
    "yaml": (
        ("empty line at the end of the file", OTHER, None, str.rstrip),
        (
            "empty line in front of `---`",
            PURPOSE,
            "YAML: an empty line in front of `---` stays",
            lambda text: re.sub(r"\n+(?=\n---)", "", text),
        ),
    ),
    "typescript": (
        (
            "union on one line below its name",
            LIMIT,
            "TypeScript: in a Biome project, a union that breaks has one type on each line",
            lambda text: re.sub(r"(?<=[=:(<,])\|", "", squeezed(text)),
        ),
    ),
    "less": (
        IMPORTANT,
        (
            "space inside a mixin lookup or a second semicolon",
            PURPOSE,
            "Less: a lookup in the result of a mixin has no space",
            lambda text: squeezed(re.sub(r";(?:\s*;)+", ";", text)),
        ),
    ),
    "kotlin": (
        (
            "import next to a comment",
            PURPOSE,
            "Kotlin: an import stays below its comment",
            kotlin_imports,
        ),
        (
            "semicolon in front of `private set`, which makes the file invalid",
            OTHER,
            None,
            lambda text: re.sub(r";[ \t]*$", "", text, flags=re.MULTILINE),
        ),
    ),
    "html": (
        (
            "end tag that the page leaves out",
            PURPOSE,
            "HTML: an end tag that is left out stays left out",
            lambda text: squeezed(END_TAG.sub("", text)),
        ),
    ),
    "sql": (("spaces that line up columns, or line breaks", LAYOUT, None, squeezed),),
}


def fences(lines):
    names, name = [], None
    for line in lines:
        mark = FENCE.match(line)
        if mark:
            name = (mark[2].lower() or "text") if name is None else None
            names.append(None)
        else:
            names.append(name)
    return names


def places(theirs, ours):
    matcher = SequenceMatcher(None, theirs, ours, autojunk=False)
    return [code[1:] for code in matcher.get_opcodes() if code[0] != "equal"]


def by_place(kind, source, theirs, ours):
    theirs, ours = without_line_ends(theirs), without_line_ends(ours)
    if theirs == ours and kind in ("markdown", "mdx"):
        return (
            "spaces at the end of lines of code",
            PURPOSE,
            "Markdown: code keeps the spaces at the end of its lines",
        )
    changed = places(theirs, ours)
    if kind in ("markdown", "mdx", "svelte"):
        left, right = fences(theirs), fences(ours)
        names = {
            name
            for start, end, first, last in changed
            for name in (*left[start:end], *right[first:last])
        } - {None}
        outside = any(
            line.strip() and name is None
            for start, end, first, last in changed
            for line, name in (
                *zip(theirs[start:end], left[start:end]),
                *zip(ours[first:last], right[first:last]),
            )
        )
        if names and not outside:
            if names <= {"python", "py", "python3"}:
                return (
                    "Python in a code block",
                    PURPOSE,
                    "Markdown: Python in a code block is formatted",
                )
            if names == {"svelte"}:
                return (
                    "Svelte in a code block",
                    PURPOSE,
                    "Markdown: Svelte in a code block stays as written",
                )
            if kind != "svelte":
                return "code of another language in a code block", LAYOUT, None
    if kind in ("html", "vue", "svelte", "astro", "yaml") and all(
        any(TEMPLATE.search(line) for line in (*theirs[start:end], *ours[first:last]))
        for start, end, first, last in changed
    ):
        return (
            "lines with template tags",
            PURPOSE,
            "HTML: Django and Jinja tags stay as written",
        )
    return None


def cause(kind, entry, other, texts):
    ours, theirs = entry.get("rasp", {}), entry.get(other, {})
    if "left" in ours:
        reason = (
            re.sub(r"\S*/\S*|\bline \d+|\d+:\d+|\d+", "", ours["left"])
            .split("(")[0]
            .split(":")[0]
        )
        return f"left alone: {' '.join(reason.split())}", PURPOSE
    if {"crash", "hang"} & ours.keys():
        return "rasp stopped", RASP
    if {"crash", "hang"} & theirs.keys():
        return f"{other} stopped", OTHER
    if "refused" in theirs and "refused" not in ours:
        return f"{other} cannot read all of it", OTHER
    if "refused" in ours and "refused" not in theirs:
        for pattern, name, reason in REFUSED:
            if re.search(pattern, ours["refused"]):
                return name, reason
        return "rasp cannot read it", LIMIT if entry["valid"] else PURPOSE
    for name, text in (
        ("meaning", "changes the code"),
        ("lost", "loses text"),
        ("again", "changes it again in a second run"),
    ):
        if name in theirs and name not in ours:
            return f"{other} {text}", OTHER
        if name in ours and name not in theirs:
            return f"rasp {text}", RASP
    source, mine, yours = (text.decode(errors="replace") for text in texts)
    for name, reason, heading, rewrite in REWRITES.get(kind, ()):
        if rewrite(mine) == rewrite(yours):
            return name, reason
    place = by_place(kind, source, yours, mine)
    if place:
        return place[:2]
    if squeezed(mine) == squeezed(yours):
        return "white space or line breaks", LAYOUT
    return "other layout", LAYOUT


def headings():
    rows = [row[2] for rows in REWRITES.values() for row in rows]
    return [name for name in rows if name] + [
        "SQL: a file that ansi cannot read gets another dialect",
        "Markdown: code keeps the spaces at the end of its lines",
        "Markdown: Python in a code block is formatted",
        "Markdown: Svelte in a code block stays as written",
        "HTML: Django and Jinja tags stay as written",
    ]
