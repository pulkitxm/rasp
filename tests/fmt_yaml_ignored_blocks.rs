use std::process::Command;

fn check(text: &str, expected: &str) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.yaml");
    std::fs::write(&file, text).unwrap();
    for _ in 0..2 {
        let status = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .current_dir(dir.path())
            .args(["fmt", "--no-cache", "--no-config", "a.yaml"])
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), expected);
    }
}

fn unchanged(text: &str) {
    check(text, text);
    check(&text.replace('\n', "\r\n"), text);
    check(&format!("\u{feff}{text}"), &format!("\u{feff}{text}"));
}

#[test]
fn an_ignored_block_keeps_the_empty_lines_of_its_text() {
    unchanged("# prettier-ignore\na: |+\n  é\n\n\nb: 1\n");
    unchanged("a:\n  # prettier-ignore\n  b:   |+\n    x\n\n\nc: 1\n");
    unchanged("# prettier-ignore\n- |+\n  x\n\n- b\n");
    unchanged("# prettier-ignore\na: >+\n  x\n\n# c\nb: 1\n");
}

#[test]
fn an_ignored_block_at_the_end_of_the_file_keeps_its_empty_lines() {
    unchanged("# prettier-ignore\na: |+\n  x\n\n\n");
    unchanged("# prettier-ignore\na: |+\n  x\n");
    unchanged("# prettier-ignore\na: |+\n  x");
    unchanged("# prettier-ignore\n---\na:   |+\n  x\n\n");
}

#[test]
fn an_ignored_block_that_drops_empty_lines_ends_like_every_file() {
    unchanged("# prettier-ignore\na: |-\n  x\n\nb: 1\n");
    unchanged("# prettier-ignore\na: |-\n  x\nb: 1\n");
    for blank in ["\n\n", "\n\n\n", "\n\n\n\n"] {
        check(
            &format!("# prettier-ignore\na: |\n  x\n{blank}b: 1\n"),
            "# prettier-ignore\na: |\n  x\n\nb: 1\n",
        );
    }
    check(
        "# prettier-ignore\na: |\n  x\n\n\n",
        "# prettier-ignore\na: |\n  x\n",
    );
}

#[test]
fn an_ignored_block_keeps_every_character_of_its_text() {
    unchanged("# prettier-ignore\nk: |\n  t  \nb: 1\n");
    unchanged("# prettier-ignore\nk: |\n  t \t\n");
    unchanged("# prettier-ignore\na: |\n  x\n   \nb: 1\n");
    unchanged("# prettier-ignore\na: |+\n\n\nb: 1\n");
    unchanged("# prettier-ignore\na: |+\n\n\n");
    unchanged("x:\n  # prettier-ignore\n  a: |+\n\n\nb: 1\n");
    unchanged("---\n# prettier-ignore\n>+\n\n...\n");
    unchanged("# prettier-ignore\na: |+\n  x\n\n\n---\nb: 1\n");
}

#[test]
fn a_file_ends_with_a_line_break_when_something_follows_a_block_that_keeps_its_own() {
    unchanged("a: |+\n  x\n\n# c\n");
    unchanged("a: |+\n  x\n\n...\n");
    unchanged("a: |+\n  x\n...\n# c\n");
}
