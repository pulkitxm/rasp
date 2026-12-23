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

#[test]
fn an_ignored_entry_that_moves_takes_all_its_lines_with_it() {
    check(
        "rules:\n# prettier-ignore\n- hosts:\n  - a\n  - b\n- x: 1\n",
        "rules:\n  # prettier-ignore\n  - hosts:\n    - a\n    - b\n  - x: 1\n",
    );
    check(
        "rules:\n# prettier-ignore\n- hosts:\n    - a\n    - b\n- x: 1\n",
        "rules:\n  # prettier-ignore\n  - hosts:\n      - a\n      - b\n  - x: 1\n",
    );
    check(
        "a:\n # prettier-ignore\n b:\n  c:   1\n  d: 2\n",
        "a:\n  # prettier-ignore\n  b:\n   c:   1\n   d: 2\n",
    );
    check(
        "steps:\n# prettier-ignore\n- name:   x\n  run: y\n",
        "steps:\n  # prettier-ignore\n  - name:   x\n    run: y\n",
    );
    check(
        "a:\n    # prettier-ignore\n    b:   [\n      1,\n        2]\n",
        "a:\n  # prettier-ignore\n  b:   [\n    1,\n      2]\n",
    );
}

#[test]
fn the_text_of_an_ignored_block_that_moves_keeps_its_value() {
    check(
        "a:\n    # prettier-ignore\n    b: |2\n        indented\n      z\n",
        "a:\n  # prettier-ignore\n  b: |2\n      indented\n    z\n",
    );
    check(
        "a:\n    # prettier-ignore\n    b:   |+\n      é 世\n         \n  \n\n    c: 1\n",
        "a:\n  # prettier-ignore\n  b:   |+\n    é 世\n       \n\n\n  c: 1\n",
    );
    check(
        "a:\n    # prettier-ignore\n    b: |\n     x\n   # c\n    c: 1\n",
        "a:\n  # prettier-ignore\n  b: |\n   x\n  # c\n  c: 1\n",
    );
}

#[test]
fn an_ignored_entry_that_stays_is_kept_as_it_is() {
    unchanged("a:\n  # prettier-ignore\n  b:\n#   c: 1\n     d:   1\n     e: 1\nf: 1\n");
    unchanged("# prettier-ignore\na:\n    - b:   1\n      c: \"x\n       y\"\nd: 1\n");
}

#[test]
fn an_ignored_entry_in_front_matter_and_in_a_code_block_moves_as_a_whole() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.md");
    let yaml = "rules:\n# prettier-ignore\n- hosts:\n  - a\n  - b\n";
    let moved = "rules:\n  # prettier-ignore\n  - hosts:\n    - a\n    - b\n";
    let listed = |yaml: &str| {
        let yaml = format!("  {}\n", yaml.trim_end().replace('\n', "\n  "));
        format!("- a\n\n  ```yaml\n{yaml}  ```\n")
    };
    let text = format!("---\n{yaml}---\n\n{}", listed(yaml));
    std::fs::write(&file, text).unwrap();
    for _ in 0..2 {
        let status = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .current_dir(dir.path())
            .args(["fmt", "--no-cache", "--no-config", "a.md"])
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            format!("---\n{moved}---\n\n{}", listed(moved))
        );
    }
}

#[test]
fn an_ignored_value_keeps_its_columns() {
    for (text, want) in [
        (
            "a:\n        # prettier-ignore\n        |\n    foo\n     bar\nb: 1\n",
            "a:\n  # prettier-ignore\n  |\n    foo\n     bar\nb: 1\n",
        ),
        (
            "a:\n        # prettier-ignore\n        !!str |1\n   foo\n    bar\nb: 1\n",
            "a:\n  # prettier-ignore\n  !!str |1\n   foo\n    bar\nb: 1\n",
        ),
        (
            "- k:\n        # prettier-ignore\n        >-\n    foo\n     bar\n",
            "- k:\n    # prettier-ignore\n    >-\n    foo\n     bar\n",
        ),
        (
            "# prettier-ignore\n--- |\n  foo\n    bar\n",
            "# prettier-ignore\n---\n|\n  foo\n    bar\n",
        ),
        (
            "# prettier-ignore\n--- !!map\na:   1\nb:\n    c: 1\n",
            "# prettier-ignore\n---\n!!map\na:   1\nb:\n    c: 1\n",
        ),
        (
            "---\n# prettier-ignore\n    |\n foo\n   bar\n",
            "---\n# prettier-ignore\n|\n foo\n   bar\n",
        ),
        (
            "# prettier-ignore\n--- !!seq\n- a:   1\n  b:   1\n- c\n",
            "# prettier-ignore\n---\n!!seq\n- a:   1\n  b:   1\n- c\n",
        ),
        (
            "# prettier-ignore\n--- |1\n  foo\n bar\n",
            "# prettier-ignore\n---\n|1\n  foo\n bar\n",
        ),
        (
            "---\n# prettier-ignore\n    >2\n    foo\n     bar\n  y\n",
            "---\n# prettier-ignore\n>2\n    foo\n     bar\n  y\n",
        ),
    ] {
        check(text, want);
    }
}

#[test]
fn a_comment_after_an_ignored_block_stays_out_of_its_text() {
    check(
        "jobs:\n    # prettier-ignore\n    build:\n     run: |\n      make\n     # todo\n    test: 1\n",
        "jobs:\n  # prettier-ignore\n  build:\n   run: |\n    make\n   # todo\n  test: 1\n",
    );
    check(
        "jobs:\n    # prettier-ignore\n    build:\n     - run: |\n        make\n\n       # a\n      # b\n    test: 1\n",
        "jobs:\n  # prettier-ignore\n  build:\n   - run: |\n      make\n\n     # a\n    # b\n  test: 1\n",
    );
    unchanged("# prettier-ignore\na:\n b: |\n  x\n # n\nz: 1\n");
    unchanged("# prettier-ignore\n- b: |\n   x\n # n\n- z\n");
}

#[test]
fn an_ignored_entry_that_stays_keeps_the_spaces_of_its_blank_lines() {
    unchanged(
        "a:\n  # prettier-ignore\n  b:\n  \n    c:   1\n \n    d: 1\n      \n    e: 1\n  z: 1\n",
    );
}

fn wide(text: &str, expected: &str) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.yaml");
    std::fs::write(dir.path().join("wide.json"), "{\"tabWidth\":4}").unwrap();
    std::fs::write(&file, text).unwrap();
    for _ in 0..2 {
        let status = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .current_dir(dir.path())
            .args(["fmt", "--no-cache", "--config", "wide.json", "a.yaml"])
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), expected);
    }
}

#[test]
fn a_comment_after_a_block_in_an_explicit_value_stays_out_of_its_text() {
    wide(
        "? k\n:\n     # prettier-ignore\n     - |\n       x\n # c\n",
        "k:\n    # prettier-ignore\n    - |\n      x\n    # c\n",
    );
    wide(
        "? k\n:\n     # prettier-ignore\n     a: |\n      x\n # c\nz: 1\n",
        "k:\n    # prettier-ignore\n    a: |\n     x\n    # c\nz: 1\n",
    );
    wide(
        "? - k\n: - >1-\n # c\nz: 1\n",
        "? - k\n: - >1-\n  # c\nz: 1\n",
    );
    wide(
        "? - k\n: - a: |\n     x\n # c\nz: 1\n",
        "? - k\n: - a: |\n        x\n  # c\nz: 1\n",
    );
    wide(
        "[aaaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbb]:\n  a: |\n    x\n # c\nz: 1\n",
        "[aaaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbb]:\n    a: |\n        x\n    # c\nz: 1\n",
    );
    let long = "a".repeat(45);
    wide(
        &format!("[{long}, {long}]:\n  - a: |\n      x\n # c\nz: 1\n"),
        &format!("? [\n      {long},\n      {long},\n  ]\n: - a: |\n        x\n  # c\nz: 1\n"),
    );
    wide(
        "[aaaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbb]:\n  a: |\n    x\n # c\nz: 1\n",
        "[aaaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbb]:\n    a: |\n        x\n    # c\nz: 1\n",
    );
    let long = "a".repeat(45);
    wide(
        &format!("[{long}, {long}]:\n  - a: |\n      x\n # c\nz: 1\n"),
        &format!("? [\n      {long},\n      {long},\n  ]\n: - a: |\n        x\n  # c\nz: 1\n"),
    );
    wide(
        "k:\n  - |\n    x\n # c\nz: 1\n",
        "k:\n    - |\n        x\n    # c\nz: 1\n",
    );
}

#[test]
fn an_empty_line_of_an_ignored_entry_in_markdown_stays_empty() {
    for (text, want) in [
        (
            "- a\n\n  ```yaml\n  # prettier-ignore\n  a:\n\n    b:   1\n  d: 1\n  ```\n",
            "- a\n\n  ```yaml\n  # prettier-ignore\n  a:\n\n    b:   1\n  d: 1\n  ```\n",
        ),
        (
            "> ```yaml\n> # prettier-ignore\n> a:\n>\n>   b:   1\n> d: 1\n> ```\n",
            "> ```yaml\n> # prettier-ignore\n> a:\n>\n>   b:   1\n> d: 1\n> ```\n",
        ),
        (
            "- a\n\n  ```yaml\n  z:\n      # prettier-ignore\n      a:\n\n        b:   1\n  d: 1\n  ```\n",
            "- a\n\n  ```yaml\n  z:\n    # prettier-ignore\n    a:\n\n      b:   1\n  d: 1\n  ```\n",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.md");
        std::fs::write(&file, text).unwrap();
        let status = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .current_dir(dir.path())
            .args(["fmt", "--no-cache", "--no-config", "a.md"])
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), want);
    }
}

#[test]
fn a_comment_left_of_an_ignored_entry_moves_to_its_column() {
    check(
        "a:\n    # prettier-ignore\n    b:\n      c:   1\n  # left\n      d: 1\n",
        "a:\n  # prettier-ignore\n  b:\n    c:   1\n  # left\n    d: 1\n",
    );
}

#[test]
fn three_dashes_in_an_ignored_text_do_not_become_a_document_marker() {
    check(
        "  # prettier-ignore\n  - \"x\n  ---\n  y\"\n",
        "# prettier-ignore\n- \"x\n  ---\n  y\"\n",
    );
}
