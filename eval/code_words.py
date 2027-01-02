#!/usr/bin/env python3
import argparse
import collections
import functools
import itertools
import json
import os
import random
import re
import shutil
import subprocess
import sys
import tempfile
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

LANGUAGES = {
    "py": "python",
    "pyi": "python",
    "ipynb": "python",
    "rs": "rust",
    "go": "go",
    "c": "c",
    "h": "c",
    "cc": "c",
    "cpp": "c",
    "cxx": "c",
    "hpp": "c",
    "hh": "c",
    "hxx": "c",
    "ipp": "c",
    "inl": "c",
    "cu": "c",
    "cuh": "c",
    "mm": "c",
    "java": "java",
    "kt": "kotlin",
    "kts": "kotlin",
    "swift": "swift",
    "dart": "dart",
    "rb": "ruby",
    "rake": "ruby",
    "gemspec": "ruby",
    "podspec": "ruby",
    "ru": "ruby",
    "thor": "ruby",
    "jbuilder": "ruby",
    "php": "php",
    "sql": "sql",
    "sh": "shell",
    "bash": "shell",
    "zsh": "shell",
    "ksh": "shell",
    "bats": "shell",
    "toml": "toml",
    "tf": "terraform",
    "tfvars": "terraform",
    "hcl": "terraform",
    "proto": "proto",
}
NAMES = {
    "Rakefile": "rb",
    "Gemfile": "rb",
    "Vagrantfile": "rb",
    "Podfile": "rb",
    "Fastfile": "rb",
    ".bashrc": "bash",
    ".profile": "sh",
    "PKGBUILD": "sh",
    "configure": "sh",
    "Pipfile": "toml",
}
WORD = re.compile(rb"[0-9A-Za-z_\x80-\xff]+")
MARK = re.compile(rb"[^0-9A-Za-z_\x80-\xff\s]")
NUMBER = re.compile(
    rb"(?<![0-9A-Za-z_\x80-\xff])"
    rb"(?:0[xX][0-9A-Fa-f_]+|\.?[0-9][0-9_]*(?:\.(?:[0-9][0-9_]*|(?![A-Za-z_])))?)"
    rb"(?:[eEpP][+-]?[0-9_]+)?(?:[0-9A-Za-z_]|'(?=[0-9A-Fa-f]))*"
)
CONTROL = re.compile(rb"\\[abfnrtv]")
BLANKS = rb"(?:\xc2\xa0|\xe2\x80\xa8|\xef\xbb\xbf)"
OUTER_BLANKS = re.compile(
    rb"%s+(?=[ \t\f\v]*(?:[\r\n]|\Z))|(?:(?<=[\r\n])|(?<=\A))[ \t\f\v]*%s+"
    % (BLANKS, BLANKS)
)
ESCAPE = re.compile(rb"\\(?:x|u|U|N\{)[0-9A-Fa-f]+")
STRINGS = rb"\"\"\".*?\"\"\"|\"(?:\\.|[^\"\\\n])*\"|'(?:\\.|[^'\\\n])*'|`[^`]*`"
SLASH_COMMENTS = rb"//[^\n]*|/\*.*?\*/"
LEADERS = re.compile(
    rb"\A(?://[/!]*|/\*[*!]*)<?|\*+/\Z|^[ \t]*\*+(?=[ \t\r]|$)|\\[ \t]*$", re.MULTILINE
)
QUOTED = {
    "php": rb"//[^\n]*|#(?!\[)[^\n]*|/\*.*?\*/|'(?:\\.|[^'\\])*'|"
    rb"\"(?:\\.|[^\"\\])*\"|`[^`]*`",
    "sql": rb"--[^\n]*|/\*.*?\*/|'[^']*'|\"[^\"]*\"|`[^`]*`|\$(\w*)\$.*?\$\2\$",
}


def in_comments(change, comments=SLASH_COMMENTS):
    either = re.compile(rb"(%s)|(%s)" % (STRINGS, comments), re.DOTALL)
    return functools.partial(
        either.sub, lambda found: change(found[2]) if found[2] else found[0]
    )


def once(pattern):
    line = re.compile(pattern, re.MULTILINE)

    def rewrite(text):
        seen = set()

        def first(found):
            key = b"".join(found[0].split())
            if key in seen:
                return b""
            seen.add(key)
            return found[0]

        return line.sub(first, text)

    return rewrite


def without_namespace_ends(text):
    names = set(re.findall(rb"\bnamespace[ \t]+([\w:]+)", text))
    names |= {part for name in names for part in name.split(b"::")} | {b""}
    return re.sub(
        rb"\}[ \t;]*(?://|/\*)[ \t]*([\w:]*)\.?[ \t]*(?:\*/)?$",
        lambda found: b"}" if found[1] in names else found[0],
        text,
        flags=re.MULTILINE,
    )


def without_heredoc_ends(text):
    names = set(re.findall(rb"<<-?[ \t]*\\?['\"]?(\w+)", text))
    return re.sub(
        rb"^[ \t]*(\w+)[ \t]*$",
        lambda found: b"" if found[1] in names else found[0],
        text,
        flags=re.MULTILINE,
    )


def without_unused_imports(pattern, anywhere=False):
    line = re.compile(pattern, re.MULTILINE)
    quoted = re.compile(rb"%s|%s" % (STRINGS, SLASH_COMMENTS), re.DOTALL)
    package = re.compile(rb"^[ \t]*package\s+([\w.]+)", re.MULTILINE)
    name = re.compile(rb"(?<![\w.])[A-Za-z_]\w*")

    def rewrite(text):
        code = quoted.sub(b" ", text)
        used = (
            set(WORD.findall(line.sub(b"", text)))
            if anywhere
            else set(name.findall(line.sub(b"", code)))
        )
        home = package.search(code)

        def kept(found):
            is_own = home and found["home"].rstrip(b".") == home[1]
            is_known = is_own or found["home"] == b"java.lang."
            is_used = found["name"] in used | {b"*"}
            return found[0] if is_used and not is_known else b" "

        return line.sub(kept, text)

    return rewrite


def outside_quotes(language, pattern, change):
    either = re.compile(rb"(%s)|(?:%s)" % (QUOTED[language], pattern), re.DOTALL)
    return functools.partial(
        either.sub, lambda found: found[0] if found[1] else change(found[0])
    )


def swap(pattern, replacement):
    return functools.partial(re.compile(pattern, re.MULTILINE).sub, replacement)


COMMA = "the last comma of a list comes and goes with its line breaks"
STATEMENT = "every statement gets its own line"
NEEDLESS = "needless ones go, and a long value gets some"
EMPTY = "an empty statement goes"
BODY = "a short body gets or loses them"
COMMENT_SIGNS = (
    "a comment that is broken or joined has its signs on other lines",
    in_comments(functools.partial(LEADERS.sub, b" ")),
)
PYTHON_PREFIX = rb"""(?<![0-9A-Za-z_\x80-\xff])[fFbBuUrRtT]{1,2}(?=["'])"""
JOINED = rb"""["'][ \t\r\n]*(?:\\\r?\n[ \t]*)*["']"""
ALLOWED = {
    "python": {
        "marks": {
            b"'": "strings get double quotes, adjacent strings are joined",
            b'"': "strings get double quotes, adjacent strings are joined",
            b"\\": "an escape goes with its quote, a continued line gets parentheses",
            b"(": NEEDLESS,
            b")": NEEDLESS,
            b",": COMMA,
            b";": STATEMENT,
        },
        "rewrites": (
            ("u goes, f goes from a joined string", swap(PYTHON_PREFIX, b"")),
            ("adjacent strings are joined", swap(JOINED, b"")),
            ("a hard space after # is a space", swap(rb"#\xc2\xa0", b"# ")),
            (
                "a number has a digit on both sides of its point",
                swap(rb"(?<![0-9A-Za-z_.])\.(?=[0-9])", b"0."),
            ),
            (
                "a number has a digit on both sides of its point",
                swap(rb"(?<![0-9A-Za-z_.])([0-9][0-9_]*\.)(?![0-9_])", rb"\g<1>0"),
            ),
        ),
    },
    "rust": {
        "marks": {
            b",": COMMA,
            b"{": "one import loses its braces, a closure or arm body gets them",
            b"}": "one import loses its braces, a closure or arm body gets them",
            b";": "a last return, break or macro call gets one, an empty one goes",
            b"(": NEEDLESS,
            b")": NEEDLESS,
            b"|": "the first one of a pattern goes",
        },
        "rewrites": (COMMENT_SIGNS,),
    },
    "go": {
        "marks": {
            b";": STATEMENT,
            b",": COMMA,
            b"(": "needless ones around a type or value go",
            b")": "needless ones around a type or value go",
        },
        "rewrites": (COMMENT_SIGNS,),
    },
    "c": {
        "marks": {
            b"\\": "a macro is continued on other lines",
            b'"': "a long string is split",
        },
        "rewrites": (
            (
                "the end of a namespace gets a comment with its name",
                swap(
                    rb"(?i)(?://|/\*)[ \t]*(?:end[ \t]+)?(?:of[ \t]+)?"
                    rb"(?:(?:anonymous|unnamed|anon)[ \t]+)?namespace\b"
                    rb"(?:[ \t]+[\w:]+)?",
                    b"//",
                ),
            ),
            (
                "a name behind the end of a namespace becomes such a comment",
                without_namespace_ends,
            ),
            COMMENT_SIGNS,
            (
                "a long string is split",
                swap(rb"\"(?:[ \t\r\n]|\\\r?\n)*(?:@|L|u8?|U)?\"", b""),
            ),
            (
                "an include that is there twice goes",
                once(rb"^[ \t]*#[ \t]*(?:include|import)[ \t]*[^\n]*$"),
            ),
        ),
    },
    "java": {
        "marks": {
            b";": EMPTY,
            b"(": "an annotation without values and a lone lambda parameter lose them",
            b")": "an annotation without values and a lone lambda parameter lose them",
            b'"': "a long string is split",
            b"+": "a long string is split",
            b"\\": "the last line of a text block is continued",
        },
        "words": {
            b"p": "javadoc gets <p> between paragraphs and nowhere else",
            b"P": "javadoc gets <p> between paragraphs and nowhere else",
        },
        "rewrites": (
            (
                "javadoc gets <p> between paragraphs, and its list items are not closed",
                swap(rb"(?i)</?p[\s*]*/?>|</(?:li|dt|dd)[\s*]*>", b" "),
            ),
            (
                "an import that nothing uses goes",
                without_unused_imports(
                    rb"^[ \t]*import\s+(?:static\s+)?(?P<home>(?:\w+\.)*)(?P<name>\w+|\*)\s*;"
                ),
            ),
            ("an import that is there twice goes", once(rb"^[ \t]*import\s[^;]*;")),
            ("a long string is split", swap(rb"\"\s*\+\s*\"", b"")),
            ("javadoc writes <br> in small letters", swap(rb"<BR ?/?>", b"<br>")),
            COMMENT_SIGNS,
        ),
    },
    "kotlin": {
        "marks": {
            b",": COMMA,
            b"{": BODY,
            b"}": BODY,
            b"=": "a body of one return becomes an expression",
            b":": "a body of one expression says that it returns nothing",
            b"(": NEEDLESS,
            b")": NEEDLESS,
            b";": STATEMENT,
        },
        "words": {
            b"return": "a body of one return becomes an expression",
            b"Unit": "a body of one expression says that it returns nothing",
        },
        "rewrites": (
            (
                "an import that nothing uses goes",
                without_unused_imports(
                    rb"^[ \t]*import[ \t]+(?P<home>(?:[\w`]+\.)*)"
                    rb"(?:\w+[ \t]+as[ \t]+)?`?(?P<name>\w+)`?[ \t;]*$",
                    anywhere=True,
                ),
            ),
            (
                "an import that is there twice goes",
                once(rb"^[ \t]*import[ \t][^\n]*$"),
            ),
            COMMENT_SIGNS,
        ),
    },
    "swift": {
        "marks": {
            b",": COMMA,
            b";": STATEMENT,
            b"(": NEEDLESS,
            b")": NEEDLESS,
            b"{": "a getter that is the only accessor loses its own braces",
            b"}": "a getter that is the only accessor loses its own braces",
            b"[": "Array<A> is written as [A]",
            b"]": "Array<A> is written as [A]",
            b"<": "Array<A> is written as [A]",
            b">": "Array<A> is written as [A], a function without a result has no arrow",
            b"-": "a function without a result has no arrow",
            b":": "Dictionary<A, B> is written as [A: B]",
            b"?": "Optional<A> is written as A?",
            b"`": "needless ones go",
            b"!": "if let _ = a is written as if a != nil",
        },
        "words": {
            b"Array": "Array<A> is written as [A]",
            b"Dictionary": "Dictionary<A, B> is written as [A: B]",
            b"Optional": "Optional<A> is written as A?",
            b"Void": "a function without a result has no arrow, () is written as Void",
            b"get": "a getter that is the only accessor loses its name",
            b"fileprivate": "private says the same at the top of a file",
            b"nil": "if let _ = a is written as if a != nil",
            b"_": "if let _ = a is written as if a != nil",
            b"private": "private says the same at the top of a file",
            b"public": "the access of an extension moves to its members",
            b"package": "the access of an extension moves to its members",
            b"let": "every variable gets its own line",
            b"var": "every variable gets its own line",
            b"case": "cases that only fall through are joined",
            b"fallthrough": "cases that only fall through are joined",
            b"indirect": "an enum with only indirect cases is indirect itself",
            b"return": "a body of one return is written without it",
        },
        "rewrites": (
            (
                "an import that is there twice goes",
                once(rb"^[ \t]*(?:@\w+[ \t]+)*import[ \t][^\n]*$"),
            ),
            COMMENT_SIGNS,
        ),
    },
    "dart": {
        "marks": {
            b",": COMMA,
            b";": "the one behind the last value of an enum goes",
        },
    },
    "ruby": {
        "marks": {
            b"-": "<<-A is written as <<~A",
            b"~": "<<-A is written as <<~A",
            b"\\": "a continued line is joined",
            b"#": "an empty comment goes, a space that the text begins with is #{' '}",
            b"'": "a space that the text begins with is #{' '}",
            b"{": "a space that the text begins with is #{' '}",
            b"}": "a space that the text begins with is #{' '}",
        },
    },
    "php": {
        "marks": {
            b"?": "the last ?> goes",
            b">": "the last ?> goes",
            b"'": "strings get single quotes",
            b'"': "strings get single quotes",
            b"\\": "an escape goes with its quote",
            b",": COMMA,
            b";": EMPTY,
            b"(": NEEDLESS,
            b")": NEEDLESS,
        },
        "rewrites": (
            ("keywords are small", outside_quotes("php", rb"\w+", bytes.lower)),
            (
                "a comment starts with //",
                in_comments(
                    lambda text: re.sub(rb"[/*#]", b" ", text),
                    SLASH_COMMENTS + rb"|#(?!\[)[^\n]*",
                ),
            ),
        ),
    },
    "sql": {
        "marks": {},
        "rewrites": (
            (
                "keywords get the case of the file",
                outside_quotes("sql", rb"\w+", bytes.upper),
            ),
            ("a hard space is a space", outside_quotes("sql", BLANKS, lambda _: b" ")),
        ),
    },
    "shell": {
        "marks": {
            b";": "a line break ends a command as well, and the last case gets ;;",
            b"\\": "a continued line is joined, and $( needs no escapes",
            b"`": "`a` is written as $(a)",
            b"$": "`a` is written as $(a)",
            b"(": "`a` is written as $(a)",
            b")": "`a` is written as $(a)",
        },
        "rewrites": (
            ("a continued line is joined", swap(rb"\\\r?\n", b"")),
            ("a heredoc that never ends gets its end", without_heredoc_ends),
        ),
    },
    "toml": {"marks": {b",": COMMA}},
    "terraform": {
        "marks": {
            b'"': '"${a}" is written as a, and a label gets quotes',
            b"$": '"${a}" is written as a',
            b"{": '"${a}" is written as a',
            b"}": '"${a}" is written as a',
            b"(": '"${a}" of more than one line gets them',
            b")": '"${a}" of more than one line gets them',
        },
    },
    "proto": {
        "marks": {
            b";": EMPTY,
            b",": "the fields of a message value are not separated",
            b":": "a message value gets one behind its name",
            b"<": "a message value is written with braces",
            b">": "a message value is written with braces",
            b"{": "a message value is written with braces",
            b"}": "a message value is written with braces",
        },
        "rewrites": (COMMENT_SIGNS,),
    },
}
BATCH = 2000
PLACE = re.compile(r"@\d+:\d+$")
SHOWN = 12


def lower(found):
    return found[0].lower()


def number(found):
    return found[0].lower().translate(None, b"_'+")


def read(text, language):
    allowed = ALLOWED[language]
    text = CONTROL.sub(rb" \\ ", OUTER_BLANKS.sub(b"", text))
    for _, rewrite in allowed.get("rewrites", ()):
        text = rewrite(text)
    text = ESCAPE.sub(lower, NUMBER.sub(number, text))
    found = Counter(WORD.findall(text)) + Counter(MARK.findall(text))
    for known in (*allowed["marks"], *allowed.get("words", ())):
        del found[known]
    return found


def difference(before, after, language):
    if before == after:
        return None
    old, new = read(before, language), read(after, language)
    lost, added = old - new, new - old
    return (lost, added) if lost or added else None


def shown(counter):
    return {
        word.decode("utf-8", "backslashreplace"): count
        for word, count in counter.most_common(SHOWN)
    }


def compare(job):
    original, formatted, language, before = job
    try:
        before = Path(original).read_bytes() if before is None else before
        after = Path(formatted).read_bytes()
    except OSError as error:
        return {"file": original, "language": language, "error": str(error)}
    found = difference(before, after, language)
    result = {"file": original, "language": language, "changed": before != after}
    if found:
        result["lost"], result["added"] = map(shown, found)
    return result


TOKEN = re.compile(
    rb"//[^\n]*|/\*.*?\*/|\"(?:\\\\.|[^\"\\\\\n])*\"|'(?:\\\\.|[^'\\\\\n])*'|"
    rb"[0-9A-Za-z_$\x80-\xff]+|[^\s0-9A-Za-z_$\x80-\xff]",
    re.DOTALL,
)
SLASHES = (b" /* %s, a */ ", b" // %s, a\n", b" %s ")
HASHES = (b" # %s, a\n", b" %s ")
MARKS = {
    "python": HASHES,
    "ruby": HASHES,
    "shell": HASHES,
    "toml": HASHES,
    "php": (*SLASHES, b" # %s, a\n"),
    "terraform": (*SLASHES, b" # %s, a\n"),
    "sql": (b" /* %s, a */ ", b" -- %s, a\n", b" %s "),
}

SWITCHES = {
    "python": (b" # fmt: off\n", b" # fmt: skip\n", b"\n# fmt: on\n"),
    "rust": (b" #[rustfmt::skip] ", b"#[rustfmt::skip]\n"),
    "c": (
        b" // clang-format off\n",
        b" /* clang-format off */ ",
        b"// clang-format on\n",
    ),
    "java": (b" // @formatter:off\n", b"// @formatter:on\n"),
    "kotlin": (
        b" // @formatter:off\n",
        b"// @formatter:on\n",
        b" // ktlint-disable\n",
        b'@Suppress("ktlint") ',
    ),
    "swift": (b" // swift-format-ignore\n", b"\n// swift-format-ignore-file\n"),
    "dart": (b" // dart format off\n", b"// dart format on\n"),
    "php": (b" // @mago-format-ignore-next\n", b" // @mago-format-ignore-start\n"),
    "sql": (b" -- noqa\n", b" -- noqa: disable=all\n"),
    "ruby": (b" # rubocop:disable all\n", b"\n# rubocop:disable all\n"),
    "toml": (b" # prettier-ignore\n", b"\n# prettier-ignore\n"),
    "shell": (b" # shfmt:off\n",),
}
BLOCKS = (
    b"/** %s */",
    b"/*%s*/",
    b" /*\n * %s, a\n     b\n*/ ",
    b"\n\n/* %s */\n\n",
)
LINES = (b"\n/// %s\n", b"\n//%s\n", b" /* %s */ // a\n", b"\n// %s\n// a\n\n//! b\n")
HASH_LINES = (b"\n#%s\n", b"\n## %s\n", b"\n#: %s\n#a\n\n# b\n", b"\n#! %s\n")
COMMENTS = {
    "python": HASH_LINES,
    "ruby": (*HASH_LINES, b"\n=begin\n%s\n=end\n"),
    "shell": HASH_LINES,
    "toml": HASH_LINES,
    "php": (*BLOCKS, *LINES, *HASH_LINES),
    "terraform": (*BLOCKS, *LINES, *HASH_LINES),
    "sql": (*BLOCKS, b"--%s\n", b"\n-- %s\n-- a\n\n-- b\n", b"\n# %s\n"),
}
RULERS = (
    b" // =~=~=\n",
    b" /*=~=~=*/ ",
    b"\n//\n// =~=~=\n//\n",
    b"\n\n/* =~=~= */\n\n",
)
HASH_RULERS = (b" # =~=~=\n", b"\n#\n# =~=~=\n#\n", b"\n#=~=~=\n")
ODD = (
    b"\r",
    b" \r\n",
    b"\x0c",
    b"\x0b",
    b"\xc2\xa0",
    b"\xef\xbb\xbf",
    b"\xe2\x80\xa8",
    b"\\\n",
)


def forms_of(language, kind):
    if kind == "switches":
        return SWITCHES.get(language, ())
    if kind == "odd":
        return ODD
    if kind == "rulers":
        return {HASHES: HASH_RULERS, SLASHES: RULERS}.get(
            MARKS.get(language, SLASHES), RULERS + HASH_RULERS
        )
    if kind == "comments":
        return COMMENTS.get(language, BLOCKS + LINES)
    return MARKS.get(language, SLASHES)


def marked(path, language, forms):
    text = Path(path).read_bytes()
    found = [token.span() for token in TOKEN.finditer(text)]
    inside = {(start + end) // 2 for start, end in found if end - start > 8}
    for place in sorted({0, *(end for _, end in found), *inside}):
        for number, form in enumerate(forms):
            mark = form % (b"k%dk" % (1000 + place)) if b"%s" in form else form
            yield f"{path}@{place}:{number}", text[:place] + mark + text[place:]


def suffix_of(path):
    name = os.path.basename(path).removesuffix(".txt")
    return NAMES.get(name) or os.path.splitext(name)[1].removeprefix(".").lower()


def sources(folders):
    for folder in folders:
        for place, folders_inside, names in os.walk(folder):
            folders_inside.sort()
            for name in sorted(names):
                language = LANGUAGES.get(suffix_of(name))
                if language:
                    yield os.path.join(place, name), language


def run_batch(job):
    rasp, batch, scratch, setup = job
    with tempfile.TemporaryDirectory(dir=scratch) as home:
        root = Path(home)
        if setup:
            shutil.copytree(setup, root, dirs_exist_ok=True)
        jobs = []
        for number, (path, language, text) in enumerate(batch):
            suffix = suffix_of(PLACE.sub("", path))
            target = root / f"d{number // 200}" / f"f{number}.{suffix}"
            target.parent.mkdir(exist_ok=True)
            if text is None:
                shutil.copyfile(path, target)
            else:
                target.write_bytes(text)
            jobs.append((path, str(target), language, text))
        ended = subprocess.run(
            [rasp, "fmt", "."], cwd=root, capture_output=True, text=True, check=False
        )
        names = {
            os.path.relpath(target, root): (path, language)
            for path, target, language, _ in jobs
        }
        results = [compare(job) for job in jobs]
        output = ended.stdout + ended.stderr
        refused = {}
        for line in output.splitlines():
            for name in re.findall(r"d\d+/f\d+\.\w+", line):
                if name in names and line.startswith(("failed", "warning", "error")):
                    refused[names[name][0]] = line
        for result in results:
            if result["file"] in refused:
                result["refused"] = refused[result["file"]]
        return ended.returncode, output[-2000:], results


def spread(pool, jobs, count):
    waiting = collections.deque()
    for job in jobs:
        waiting.append(pool.submit(run_batch, job))
        if len(waiting) > count:
            yield waiting.popleft().result()
    while waiting:
        yield waiting.popleft().result()


def marked_cases(files, args):
    chosen = random.Random(args.seed)
    chosen.shuffle(files)
    taken = Counter()
    for path, language in files:
        if taken[language] < args.marks and 0 < os.path.getsize(path) <= args.largest:
            taken[language] += 1
            for name, text in marked(path, language, forms_of(language, args.kind)):
                yield name, language, text


def main(arguments=None):
    parser = argparse.ArgumentParser()
    parser.add_argument("rasp")
    parser.add_argument("folders", nargs="+")
    parser.add_argument("--only")
    parser.add_argument("--out")
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--marks", type=int, default=0)
    parser.add_argument(
        "--kind",
        choices=("words", "comments", "rulers", "switches", "odd"),
        default="words",
    )
    parser.add_argument("--largest", type=int, default=1500)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--part", default="1/1")
    parser.add_argument("--scratch")
    parser.add_argument("--setup")
    args = parser.parse_args(arguments)
    wanted = set(args.only.split(",")) if args.only else set(LANGUAGES.values())
    files = [found for found in sources(args.folders) if found[1] in wanted]
    part, parts = map(int, args.part.split("/"))
    files = files[part - 1 :: parts]
    cases = ((*found, None) for found in files)
    if args.marks:
        cases = marked_cases(files, args)
    batches = itertools.batched(cases, BATCH)
    totals, changed, refused, faults = Counter(), Counter(), Counter(), []
    with ProcessPoolExecutor(args.jobs) as pool:
        jobs = (
            (os.path.abspath(args.rasp), batch, args.scratch, args.setup)
            for batch in batches
        )
        for code, output, results in spread(pool, jobs, args.jobs):
            if code not in (0, 1, 2):
                print(f"exit {code}: {output}", file=sys.stderr)
            for result in results:
                language = result["language"]
                totals[language] += 1
                changed[language] += result.get("changed", False)
                refused[language] += "refused" in result
                if "lost" in result or "error" in result:
                    faults.append(result)
    for language in sorted(totals):
        bad = sum(fault["language"] == language for fault in faults)
        print(
            f"{language}: {totals[language]} files, {changed[language]} changed, "
            f"{refused[language]} refused, {bad} with a difference"
        )
    if args.out:
        Path(args.out).write_text("".join(json.dumps(fault) + "\n" for fault in faults))
    return int(bool(faults))


if __name__ == "__main__":
    sys.exit(main())
