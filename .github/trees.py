import os, re, subprocess, sys, tempfile
W = os.getcwd()
BASE, MAIN, HEAD = "57997f14c", "3a0216cba", sys.argv[1]
TEMPORARY = [".github/biome-rules.py", ".github/chunks.py", ".github/moved.py", ".github/organizer.py", ".github/planted.py", ".github/trees.py", ".github/workflows/own-config-quick.yml", ".github/workflows/own-config.yml"]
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
BESIDE = ("src/migrate/own.rs", "!beside.contains(&key.as_str())", "!beside.contains(&key)")
REPAIRS = {
    "a82e5e7dd": [("src/migrate/own.rs", "    crate::config::Config::parse(&text, Path::new(crate::config::FILE_NAMES[0]))?;", "    drop(crate::config::Config::parse(&text, Path::new(crate::config::FILE_NAMES[0]))?);")],
    "35f31596a": [BESIDE, ("src/config.rs", "        self.deadcode.validate()?;\n", "        self.deadcode.validate()?;\n        self.spell.validate()?;\n")],
    "9bd59328f": [BESIDE],
    "024ff1fa0": [
        ("src/migrate/own.rs", "!beside.contains(&&**key)", "!beside.contains(&key)"),
        ("src/migrate/biome.rs", "    crate::write::amend(config, Some(&text), &doc.to_string())\n", "    Ok(crate::write::amend(config, Some(&text), &doc.to_string())?)\n"),
    ],
}
LATER = {"35f31596a": ["src/tools/actions.rs"]}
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
    git("update-index", "--force-remove", "--", *TEMPORARY, env=env)
    for path, change in ((LINTER, resolved), ("Cargo.lock", lock)):
        before = git("show", f"{tree}:{path}").stdout.decode()
        after = change(before)
        if after != before:
            blob = git("hash-object", "-w", "--stdin", data=after.encode()).stdout.decode().strip()
            git("update-index", "--cacheinfo", f"100644,{blob},{path}", env=env)
    for path, old, new in REPAIRS.get(commit, []):
        before = git("show", f"{tree}:{path}").stdout.decode()
        assert before.count(old) == 1, (commit, path, before.count(old))
        blob = git("hash-object", "-w", "--stdin", data=before.replace(old, new).encode()).stdout.decode().strip()
        git("update-index", "--cacheinfo", f"100644,{blob},{path}", env=env)
    for path in LATER.get(commit, []):
        blob = git("rev-parse", f"{MAIN}:{path}").stdout.decode().strip()
        git("update-index", "--cacheinfo", f"100644,{blob},{path}", env=env)
    result = git("write-tree", env=env).stdout.decode().strip()
    os.unlink(index)
    return result
for commit, message in STEPS:
    print(moved(commit), message or git("log", "-1", "--format=%s", commit).stdout.decode().strip(), sep="\t")
