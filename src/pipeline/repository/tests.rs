use super::{Asked, Listed, asked_in, asked_in_the_command};

const NOTHING: &str = "";

fn said(asked: &Asked) -> String {
    let parts = [
        (asked.commit, "commit"),
        (asked.index, "index"),
        (asked.listed == Listed::Tags, "tags"),
        (asked.listed == Listed::Everything, "all"),
    ];
    let parts = parts.iter().filter(|(is_asked, _)| *is_asked);
    let parts = parts.map(|(_, name)| *name);
    let names = asked.references.iter().map(String::as_str);
    parts.chain(names).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_command_says_what_it_asks_git_for() {
    for (run, asked) in [
        ("git rev-parse HEAD", "commit HEAD"),
        ("git -C app --no-pager show", "commit"),
        ("git -c color.ui=never describe", "commit tags"),
        ("make && git diff --exit-code", "commit index"),
        ("/usr/bin/git status", "commit index all"),
        ("cd \"$(git rev-parse --show-toplevel)\" && make", NOTHING),
        ("git --version", NOTHING),
        ("git clone https://example.com/a.git", NOTHING),
        ("digit log", NOTHING),
        ("legit.sh log", NOTHING),
    ] {
        assert_eq!(said(&asked_in_the_command(run)), asked, "{run}");
    }
}

#[test]
fn a_file_asks_git_only_where_it_starts_it() {
    for (name, text, asked) in [
        ("a.ts", "execSync(\"git rev-parse HEAD\")", "commit HEAD"),
        (
            "a.js",
            "spawnSync('git', ['describe', '--tags'])",
            "commit tags",
        ),
        (
            "a.rs",
            "Command::new(\"git\").args([\"log\"])",
            "commit tags",
        ),
        ("a.rs", "Command::new(\"git\").arg(\"show\")", "commit"),
        (
            "a.go",
            "exec.Command(\"git\", \"rev-parse\", \"HEAD\")",
            "commit HEAD",
        ),
        ("a.sh", "id=$(git rev-parse HEAD)\n", "commit HEAD"),
        ("a.ts", "// run git log to see it\n", NOTHING),
        ("a.ts", "const text = `see the git log`;\n", NOTHING),
        ("README.md", "git log\n", NOTHING),
        ("tests/a.ts", "execSync(\"git rev-parse HEAD\")", NOTHING),
        ("a.test.ts", "execSync(\"git rev-parse HEAD\")", NOTHING),
    ] {
        assert_eq!(
            said(&asked_in(name, text.as_bytes())),
            asked,
            "{name}: {text}"
        );
    }
}

#[test]
fn the_references_that_a_call_names_are_found() {
    for (run, asked) in [
        (
            "git diff --stat origin/main...HEAD~2 v1..'v2' -- src/",
            "commit index 2 HEAD origin/main v1 v2",
        ),
        ("git log --format='%h|%s' green", "commit tags green"),
        ("git log --format='%h (%s)' green", "commit tags green"),
        ("git merge-base $BASE HEAD | cat blue", "commit BASE HEAD"),
        ("git diff \\\n  green\nmake blue", "commit index green"),
        ("git log --all", "commit all"),
        ("git log --format=%D", "commit all"),
        ("git branch", "commit all"),
        ("git branch --show-current", "commit"),
        ("git rev-parse @{u}", "commit all @ u"),
        ("git status --porcelain", "commit index"),
        ("git status -sb", "commit index all"),
        ("git ls-files --exclude-standard src", "index"),
        ("git ls-files --others", "index"),
        ("git ls-files --with-tree=HEAD", "commit index"),
        ("git ls-files -- --with-tree=HEAD", "index"),
        ("git ls-files && git rev-parse HEAD", "commit index HEAD"),
    ] {
        assert_eq!(said(&asked_in_the_command(run)), asked, "{run}");
    }
}

#[test]
fn a_call_over_several_lines_is_read_to_its_end() {
    for (name, text, asked) in [
        (
            "build.rs",
            "Command::new(\"git\")\n    .args([\"diff\", \"green\"])\n    .arg(blue)\n    .output()\n    .expect(\"red\");\n",
            "commit index blue green",
        ),
        (
            "a.ts",
            "execFileSync(\"git\", [\n  \"diff\",\n  \"green\",\n], {\n  cwd: red,\n});\n",
            "commit index green",
        ),
        (
            "a.ts",
            "execSync(\"git diff \" + base).toString();\nred();\n",
            "commit index + base",
        ),
        (
            "a.py",
            "subprocess.run([\"git\", \"diff\", base], text=True)\n",
            "commit index base",
        ),
    ] {
        assert_eq!(said(&asked_in(name, text.as_bytes())), asked, "{text}");
    }
}
