import collections, concurrent.futures, json, pathlib, re, subprocess, sys, tempfile

root, rasp, prettier, source = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3], pathlib.Path(sys.argv[4])
pool = concurrent.futures.ThreadPoolExecutor(8)


said = set()


def body(text):
    return re.sub(r"\A---\r?\n.*?\r?\n---[ \t]*(\r?\n|\Z)", "", text, count=1, flags=re.S)


def shown(text):
    args = ["cmark-gfm", "--to", "html", "--unsafe"]
    for name in ["table", "strikethrough", "autolink", "tagfilter", "tasklist", "footnotes"]:
        args += ["-e", name]
    done = subprocess.run(args, input=body(text).encode(), stdout=subprocess.PIPE, check=True)
    html = done.stdout.decode(errors="replace")
    html = re.sub(r'(<pre><code class="language-[^"]*">).*?(</code></pre>)', r"\1\2", html, flags=re.S)
    return re.sub(r"\s+", "", html)


def by_rasp(texts):
    return [text for at in range(0, len(texts), 1000) for text in formatted(texts[at:at + 1000])]


def formatted(texts):
    with tempfile.TemporaryDirectory() as folder:
        folder = pathlib.Path(folder)
        for at, text in enumerate(texts):
            (folder / f"{at}.md").write_bytes(text.encode())
        done = subprocess.run([rasp, "fmt"], cwd=folder, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
        if done.returncode not in said:
            said.add(done.returncode)
            print("rasp fmt exit", done.returncode, done.stdout[-700:])
        return [(folder / f"{at}.md").read_bytes().decode() for at in range(len(texts))]


def by_prettier(texts):
    script = f"""
      const prettier = require({json.dumps(prettier)});
      let input = ""; process.stdin.on("data", d => input += d).on("end", async () => {{
        const out = [];
        for (const text of JSON.parse(input)) out.push(await prettier.format(text, {{ parser: "markdown" }}).catch(() => text));
        console.log(JSON.stringify(out));
      }});"""
    done = subprocess.run(["node", "-e", script], input=json.dumps(texts), stdout=subprocess.PIPE, check=True, text=True)
    return json.loads(done.stdout)


def changes(texts, to=by_rasp):
    after = to(texts)
    return [a != b for a, b in zip(pool.map(shown, texts), pool.map(shown, after))]


def shrink(texts):
    for split in [lambda text: text.splitlines(keepends=True), list]:
        parts = [split(text) for text in texts]
        sizes = [max(1, len(part) // 2) for part in parts]
        starts = [0] * len(parts)
        active = set(range(len(parts)))
        for _ in range(400):
            tries = []
            for at in sorted(active):
                part, size = parts[at], sizes[at]
                cuts = range(0, len(part), size)
                tries += [(at, part[:cut] + part[cut + size:]) for cut in cuts][:200]
            if not tries:
                break
            bad = changes(["".join(part) for _, part in tries])
            better = {}
            for (at, part), is_bad in zip(tries, bad):
                if is_bad and part:
                    better.setdefault(at, part)
            for at in list(active):
                if at in better:
                    parts[at] = better[at]
                    sizes[at] = min(sizes[at], max(1, len(parts[at]) // 2))
                elif sizes[at] == 1:
                    active.remove(at)
                else:
                    sizes[at] = max(1, sizes[at] // 2)
        texts = ["".join(part) for part in parts]
    return texts


def report(title, texts, names, most):
    bad = [at for at, is_bad in enumerate(changes(texts)) if is_bad]
    print(title, "changed by rasp fmt at all:", sum(a != b for a, b in zip(texts, by_rasp(texts))), flush=True)
    theirs = changes([texts[at] for at in bad], by_prettier) if bad else []
    print(f"== {title}: {len(texts)} texts, {len(bad)} with another meaning, {sum(theirs)} of them also by Prettier", flush=True)
    for at, both in list(zip(bad, theirs))[:most if names else 0]:
        print("  ", names[at], "| also by Prettier" if both else "| rasp alone")
    short = shrink([texts[at] for at in bad[:most]])
    groups = collections.Counter(short)
    found = list(groups)
    after, other = by_rasp(found), by_prettier(found)
    for text, new, old in sorted(zip(found, after, other), key=lambda row: (len(row[0]), row[0])):
        same = "same as Prettier" if new == old else f"Prettier {old!r}"
        print(f"{groups[text]}x {text!r} -> {new!r} | {same}")
        print("     before", shown(text)[:200])
        print("     after ", shown(new)[:200])
        if shown(old) == shown(text):
            print("     Prettier keeps the meaning")
    sys.stdout.flush()


string = r'"(?:[^"\\]|\\.)*"'
named = set()
for path in ["tests/markdown_meaning.rs", "crates/rasp-markdown/tests/like_github.rs"]:
    for text in re.findall(rf"\(\s*({string}),\s*{string},?\s*\)", (root / path).read_text()):
        named.add(json.loads(text))
report("texts of the tests", sorted(named), None, 99)
recorded = json.loads((root / "crates/rasp-markdown/tests/cmark-gfm-0.29.0.gfm.13.json").read_text())
report("random texts", sorted(set(recorded["shown_by_github"]) - named), None, 200)
files = []
for path in sorted(path for path in source.rglob("*.md") if path.is_file()):
    try:
        files.append((str(path.relative_to(source)), path.read_bytes().decode()))
    except UnicodeDecodeError:
        pass
report("public files", [text for _, text in files], [name for name, _ in files], 150)
