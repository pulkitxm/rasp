import json, os, random, sys

random.seed(int(sys.argv[3]))
out = sys.argv[2]
os.makedirs(out, exist_ok=True)
names = []

def write(text):
    name = f"{out}/{len(names):05}.md"
    open(name, "w", encoding="utf-8", newline="").write(text)
    names.append(name)

examples = [one["markdown"] for one in json.load(open("spec.json", encoding="utf-8"))]
for one in examples:
    write(one)
files = [line.strip() for line in open(sys.argv[1], encoding="utf-8")]
pieces = ["", "", "  ", "\t", "***", "---", "===", "```", "~~~ js", "> ", ">", "- ", "1. ", "10) a", "  - b", "    code", "| a | b |", "|---|:-:|", "a | b", "--|--",
    "<div>", "</div>", "<!-- a -->", "<!-- markdownlint-disable MD013 -->", "<!-- markdownlint-enable -->", "[a]: #b", "[^1]: note", "text[^1] and [^2]", "[a] [b][] [c][d]", "* x *", "** y**", "_a_ __b__",
    "$$", "$a$ `b` ` c` `` `d ``", "# A", "#B", "## C ##", "#D#", "A\n==", "B\n--", "<img src='x'>", "<a name=\"x\">y</a> [z](#x)", "(a)[b]", "https://example.com a@example.com www.example.com", "[https://example.com]", "![](x.png)", "a  ", "b\\", "\\[x] [y\\] ![z]",
    "[a\nb](c)", "&copy; &#35; &nope;", "*a\nb*", "`a\nb`", "<b\nc>", "+ x\n\n\n+ y", "  1. z", "\u00a0", "\u4e2d\u6587 \U0001f600", "[x](<a b> 'c')", "[x]( y )", "::: note", ":::", "[]: x", "[a]:", "{#id}", "# A {#b-c}"]
def line(rng):
    if rng.random() < 0.5:
        return rng.choice(pieces)
    return rng.choice(rng.choice(examples).split("\n"))
for _ in range(int(sys.argv[4])):
    kind = random.random()
    if kind < 0.45:
        rows = [line(random) for _ in range(random.randint(1, 9))]
    else:
        source = open(random.choice(files), encoding="utf-8", errors="replace").read().replace("\r\n", "\n").split("\n")
        at = random.randrange(len(source))
        rows = source[at : at + random.randint(2, 25)]
    for _ in range(random.randint(0, 4)):
        at = random.randrange(len(rows) + 1)
        what = random.random()
        if what < 0.3:
            rows.insert(at, line(random))
        elif at < len(rows) and what < 0.5:
            rows.pop(at)
        elif at < len(rows) and what < 0.8:
            rows[at] = random.choice([" ", "  ", "   ", "    ", "\t", "> ", "- ", "1. ", "  > ", "* "]) + rows[at]
        elif at < len(rows) and rows[at]:
            cut = random.randrange(len(rows[at]))
            rows[at] = rows[at][:cut] + random.choice("[]()*_`<>|#!\\ \n-:$") + rows[at][cut:]
    write("\n".join(rows) + random.choice(["\n", "\n", ""]))
print("\n".join(names))
