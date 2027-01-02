use super::{Asked, asked_in, asked_in_the_command, references};

const COMMIT: Asked = Asked {
    commit: true,
    index: false,
    tags: false,
};
const TAGS: Asked = Asked {
    commit: true,
    index: false,
    tags: true,
};
const INDEX: Asked = Asked {
    commit: true,
    index: true,
    tags: false,
};
const NOTHING: Asked = Asked {
    commit: false,
    index: false,
    tags: false,
};

#[test]
fn a_command_says_what_it_asks_git_for() {
    for (run, asked) in [
        ("git rev-parse HEAD", COMMIT),
        ("git -C app --no-pager show", COMMIT),
        ("git -c color.ui=never describe", TAGS),
        ("make && git diff --exit-code", INDEX),
        ("/usr/bin/git status", INDEX),
        ("cd \"$(git rev-parse --show-toplevel)\" && make", NOTHING),
        ("git --version", NOTHING),
        ("git clone https://example.com/a.git", NOTHING),
        ("digit log", NOTHING),
        ("legit.sh log", NOTHING),
    ] {
        assert_eq!(asked_in_the_command(run), asked, "{run}");
    }
}

#[test]
fn a_file_asks_git_only_where_it_starts_it() {
    for (name, text, asked) in [
        ("a.ts", "execSync(\"git rev-parse HEAD\")", COMMIT),
        ("a.js", "spawnSync('git', ['describe', '--tags'])", TAGS),
        ("a.rs", "Command::new(\"git\").args([\"log\"])", TAGS),
        ("a.rs", "Command::new(\"git\").arg(\"show\")", COMMIT),
        (
            "a.go",
            "exec.Command(\"git\", \"rev-parse\", \"HEAD\")",
            COMMIT,
        ),
        ("a.sh", "id=$(git rev-parse HEAD)\n", COMMIT),
        ("a.ts", "// run git log to see it\n", NOTHING),
        ("a.ts", "const text = `see the git log`;\n", NOTHING),
        ("README.md", "git log\n", NOTHING),
        ("tests/a.ts", "execSync(\"git rev-parse HEAD\")", NOTHING),
        ("a.test.ts", "execSync(\"git rev-parse HEAD\")", NOTHING),
    ] {
        assert_eq!(asked_in(name, text.as_bytes()), asked, "{name}: {text}");
    }
}

#[test]
fn the_references_of_a_command_are_found_in_its_ranges() {
    let run = "git diff --stat origin/main...HEAD~2 v1..'v2' -- src/";
    let found: Vec<&str> = references(run).collect();
    for name in ["origin/main", "HEAD", "v1", "v2"] {
        assert!(found.contains(&name), "{name}: {found:?}");
    }
}
