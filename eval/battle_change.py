import random
import re
import zlib

SETS = (
    "narrow",
    "wide",
    "tabs",
    "windows",
    "no-end",
    "wide-letters",
    "indent",
    "comments",
    "cut",
)
WEB = {
    "javascript",
    "typescript",
    "css",
    "scss",
    "less",
    "json",
    "markdown",
    "mdx",
    "yaml",
    "graphql",
    "html",
    "vue",
    "svelte",
    "astro",
}
INDENT_MATTERS = {"python", "yaml", "markdown", "mdx"}
C_LIKE = {
    "javascript",
    "typescript",
    "scss",
    "less",
    "go",
    "rust",
    "java",
    "kotlin",
    "swift",
    "c",
    "cpp",
    "dart",
    "php",
}
BLOCK = C_LIKE | {"css", "terraform"}
HASH = {"python", "yaml", "graphql", "ruby", "shell", "terraform"}
MARKUP = {"html", "vue", "svelte", "markdown"}
SETTINGS = {
    "narrow": {"printWidth": 40},
    "wide": {"printWidth": 160},
    "tabs": {"useTabs": True, "tabWidth": 8},
}
TOKEN = re.compile(
    r"//[^\n]*|/\*.*?\*/|\"\"\".*?\"\"\"|\"(?:\\.|[^\"\\\n])*\"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\])*`"
    r"|[\w$@#]+|\s+|=>|->|::|\?\.|&&|\|\||[-+*/%=!<>&|^]=?|.",
    re.DOTALL,
)
LETTERS = ("漢字", "かな", "한글", "é", "🎉", "👨‍👩‍👧", "ｗｉｄｅ", "עברית")


def seeded(name, path):
    return random.Random(zlib.crc32(f"{name}:{path}".encode()))


def wide_letters(text, _, chance):
    words = [
        match
        for match in re.finditer(r"(?<=[a-z] )[a-z]{3,}(?= [a-z])", text)
        if chance.random() < 0.2
    ]
    for match in reversed(words):
        letters = chance.choice(LETTERS)
        text = text[: match.start()] + letters + text[match.end() :]
    return text


def indent(text, kind, chance):
    if kind in INDENT_MATTERS:
        return re.sub(r"^( +)", lambda found: found[1] * 2, text, flags=re.MULTILINE)
    lines = text.split("\n")
    return "\n".join(
        " " * chance.randrange(12) + line.lstrip(" \t")
        if line.strip() and chance.random() < 0.3
        else line
        for line in lines
    )


def between_tokens(text, chance):
    tokens = TOKEN.findall(text)
    count = max(1, min(12, len(tokens) // 60))
    places = set(chance.sample(range(len(tokens)), min(count, len(tokens))))
    made = []
    for at, token in enumerate(tokens):
        if at in places and not tokens[at - 1].startswith("//"):
            number = len(made)
            made.append(
                f" /* added {number} */ "
                if chance.random() < 0.6
                else f" // added {number}\n"
            )
        made.append(token)
    return "".join(made)


def at_line_ends(text, chance, mark):
    lines = text.split("\n")
    for at, line in enumerate(lines):
        if line.strip() and chance.random() < 0.06:
            spaces = line[: len(line) - len(line.lstrip())]
            if chance.random() < 0.5:
                lines[at] = f"{line} {mark} added {at}"
            else:
                lines[at] = f"{spaces}{mark} added {at}\n{line}"
    return "\n".join(lines)


def comments(text, kind, chance):
    if kind in C_LIKE:
        return between_tokens(text, chance)
    if kind == "css":
        return re.sub(
            r"(?<=[;{}:,])",
            lambda _: " /* added */ " if chance.random() < 0.05 else "",
            text,
        )
    if kind in HASH:
        return at_line_ends(text, chance, "#")
    if kind == "sql":
        return at_line_ends(text, chance, "--")
    if kind in MARKUP:
        return re.sub(
            r"(?<=>)(?=\s*<)",
            lambda _: "<!-- added -->" if chance.random() < 0.05 else "",
            text,
        )
    return text


def cut(text, _, chance):
    return text[: chance.randrange(len(text) // 4, len(text) + 1)]


CHANGES = {
    "wide-letters": wide_letters,
    "indent": indent,
    "comments": comments,
    "cut": cut,
}


def changed(name, kind, path, data):
    if name in SETTINGS:
        return data if kind in WEB else None
    if name == "windows":
        return data.replace(b"\r\n", b"\n").replace(b"\n", b"\r\n")
    if name == "no-end":
        return data.rstrip()
    try:
        text = data.decode()
    except UnicodeDecodeError:
        return None
    if not text.strip():
        return None
    result = CHANGES[name](text, kind, seeded(name, path)).encode()
    return None if result == data else result
