import os, re, subprocess, sys, tempfile
W = os.getcwd()
BASE, MAIN, HEAD = "57997f14c", "3a0216cba", sys.argv[1]
OLD, NEW = "0.1.8", "0.1.9"
STEPS = [
    ("a82e5e7dd", None), ("35f31596a", None), ("9bd59328f", None),
    ("024ff1fa0", "Configure the JavaScript linter in rasp.toml and move ESLint, oxlint and Biome configs there"),
    ("0b7ef1d2c", None),
    ("142565870", "Show rasp.toml first in the docs and suggest the setting that was meant"),
    ("c5b0f0c58", "Prove every move, cover every formatter by [fmt] and let rasp.toml deny warnings"),
    ("68d6442d6", "Find the same with moved Biome rules that are wider in the linter"),
    ("28fd726ca", "Sort imports as Biome does, with its own organizer, and name stricter rules"),
    ("f9d4a69f2", "Copy the lint rules that only Biome has and compare them with the release"),
    ("0b605750b", "Read a rasp config under any name in lint, fmt and deadcode"),
    (HEAD, "Keep fixes that can change what code does as suggestions"),
]
def git(*a, data=None, env=None, check=True):
    return subprocess.run(["git", *a], cwd=W, input=data, env={**os.environ, **(env or {})}, capture_output=True, check=check)
LINTER = "crates/rasp-oxc-linter/Cargo.toml"
def resolved(text):
    def pick(m):
        ours, theirs = m[1], m[2]
        kept = ours.replace(f"={OLD}", f"={NEW}")
        for line in theirs.splitlines():
            assert line in kept.splitlines(), line
        return kept
    text = re.sub(r"<<<<<<< [^\n]*\n(.*?)=======\n(.*?)>>>>>>> [^\n]*\n", pick, text, flags=re.S)
    assert "<<<<" not in text
    return text.replace(f'rasp-biome-organizer = {{ version = "={OLD}"', f'rasp-biome-organizer = {{ version = "={NEW}"').replace(f'rasp-biome-rules = {{ version = "={OLD}"', f'rasp-biome-rules = {{ version = "={NEW}"')
def lock(text):
    return re.sub(r'(name = "rasp-biome-(?:rules|organizer)"\nversion = )"%s"' % re.escape(OLD), r'\1"%s"' % NEW, text)
def moved(commit):
    done = git("merge-tree", "--write-tree", "--name-only", f"--merge-base={BASE}", commit, MAIN, check=False)
    lines = done.stdout.decode().splitlines()
    tree, conflicts = lines[0], []
    for line in lines[1:]:
        if not line: break
        conflicts.append(line)
    assert set(conflicts) <= {LINTER}, conflicts
    with tempfile.NamedTemporaryFile(delete=False) as f: index = f.name
    os.unlink(index)
    env = {"GIT_INDEX_FILE": index}
    git("read-tree", tree, env=env)
    for path, change in ((LINTER, resolved), ("Cargo.lock", lock)):
        before = git("show", f"{tree}:{path}").stdout.decode()
        after = change(before)
        if after != before:
            blob = git("hash-object", "-w", "--stdin", data=after.encode()).stdout.decode().strip()
            git("update-index", "--cacheinfo", f"100644,{blob},{path}", env=env)
    result = git("write-tree", env=env).stdout.decode().strip()
    os.unlink(index)
    return result
for commit, message in STEPS:
    print(moved(commit), message or git("log", "-1", "--format=%s", commit).stdout.decode().strip(), sep="\t")
