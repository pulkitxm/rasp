import json, pathlib, re, subprocess, sys, tempfile

root, prettier = pathlib.Path(sys.argv[1]), sys.argv[2]
rasp = root / "target/debug/rasp"
string = r'"(?:[^"\\]|\\.)*"'
named = []
for path in ["tests/markdown_meaning.rs", "crates/rasp-markdown/tests/like_github.rs"]:
    source = (root / path).read_text()
    for text in re.findall(rf"\(\s*({string}),\s*{string},?\s*\)", source):
        named.append(json.loads(text))
named = sorted(set(named))
recorded = json.loads((root / "crates/rasp-markdown/tests/cmark-gfm-0.29.0.gfm.13.json").read_text())
random = sorted(set(recorded["shown_by_github"]) - set(named))


def shown(text):
    args = ["cmark-gfm", "--to", "html", "--unsafe"]
    for name in ["table", "strikethrough", "autolink", "tagfilter", "tasklist", "footnotes"]:
        args += ["-e", name]
    html = subprocess.run(args, input=text.encode(), stdout=subprocess.PIPE, check=True).stdout.decode()
    return re.sub(r"\s+", "", html)


def by_rasp(texts, kind):
    with tempfile.TemporaryDirectory() as folder:
        folder = pathlib.Path(folder)
        for at, text in enumerate(texts):
            (folder / f"{at}.{kind}").write_text(text, newline="")
        done = subprocess.run([rasp, "fmt"], cwd=folder, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        print(done.stdout[-1500:] if kind == "mdx" else done.stdout[-100:])
        return [(folder / f"{at}.{kind}").read_bytes().decode() for at in range(len(texts))]


def by_prettier(texts, kind):
    script = f"""
      const prettier = require({json.dumps(prettier)});
      let input = ""; process.stdin.on("data", d => input += d).on("end", async () => {{
        const out = [];
        for (const text of JSON.parse(input)) out.push(await prettier.format(text, {{ parser: {json.dumps("mdx" if kind == "mdx" else "markdown")} }}).catch(() => text));
        console.log(JSON.stringify(out));
      }});"""
    done = subprocess.run(["node", "-e", script], input=json.dumps(texts), stdout=subprocess.PIPE, check=True, text=True)
    return json.loads(done.stdout)


in_mdx = [text for text in named if not re.search(r"[<{]|    ", text)]
for title, kind, texts, most in [("texts of the tests", "md", named, 99), ("texts of the tests in mdx", "mdx", in_mdx, 99)]:
    rasps, prettiers = by_rasp(texts, kind), by_prettier(texts, kind)
    changed = [at for at, text in enumerate(texts) if shown(rasps[at]) != shown(text)]
    theirs = {at for at, text in enumerate(texts) if shown(prettiers[at]) != shown(text)}
    print("==", title, len(texts), "another meaning by rasp", len(changed), "by Prettier", len(theirs), "by rasp alone", len(set(changed) - theirs))
    for at in sorted(changed, key=lambda at: (at in theirs, len(texts[at])))[:most]:
        print(repr(texts[at]), "->", repr(rasps[at]), "| also by Prettier" if at in theirs else "| rasp alone")
        print("   prettier", repr(prettiers[at]))
        print("   before", shown(texts[at])[:300])
        print("   after ", shown(rasps[at])[:300])
