use std::process::Command;

fn formatted(source: &str) -> String {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join("a.md");
    std::fs::write(&path, source).unwrap();
    let mut runs = Vec::new();
    for _ in 0..2 {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--no-cache", "a.md"])
            .current_dir(project.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{source:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        runs.push(std::fs::read_to_string(&path).unwrap());
    }
    assert_eq!(runs[0], runs[1], "second run of {source:?}");
    runs.swap_remove(0)
}

#[test]
fn an_attribute_line_stays_next_to_its_block() {
    for (source, expected) in [
        (
            concat!("* TOC\n{", ":toc}\n"),
            concat!("- TOC\n{", ":toc}\n"),
        ),
        (
            "1. a\n1. b\n{:toc .x}\n\n# T\n",
            "1. a\n1. b\n{:toc .x}\n\n# T\n",
        ),
        (
            "## A *b*\n{: #x .y}\n\ntext\n",
            "## A _b_\n{: #x .y}\n\ntext\n",
        ),
        ("text\n{: .a_b_c}\nmore\n", "text\n{: .a_b_c}\nmore\n"),
        (
            "|a|b|\n|-|-|\n|1|2|\n{: .t}\n",
            "| a   | b   |\n| --- | --- |\n| 1   | 2   |\n{: .t}\n",
        ),
        ("> q\n{: .q}\n", "> q\n{: .q}\n"),
        ("{: .note }\n> q\n", "{: .note }\n> q\n"),
        ("> *q*\n> {: .q}\n", "> _q_\n> {: .q}\n"),
        ("* a\n{: .c}\n* b\n", "- a\n{: .c}\n- b\n"),
        ("1. a\n   {: .in}\n2. b\n", "1. a\n   {: .in}\n2. b\n"),
        (
            "~~~ sh\nls\n~~~\n{: title=\"a \\} b\"}\n",
            "```sh\nls\n```\n{: title=\"a \\} b\"}\n",
        ),
        (
            "{::options toc_levels=\"1..2\" /}\n\n{:/}\n",
            "{::options toc_levels=\"1..2\" /}\n\n{:/}\n",
        ),
    ] {
        assert_eq!(formatted(source), expected, "{source:?}");
    }
}

#[test]
fn text_that_only_looks_like_an_attribute_line_is_printed_as_written() {
    for source in [
        "```\n{: .x}\n```\n",
        "    {: .x}\n    {:toc}\n",
        "text {: .x}\n",
        concat!("{", ":}\n"),
        "a `b\n{: .c}\nd` e\n",
        "<div>\n{: .x}\n</div>\n",
        "{: .x} and {: .y}\n",
    ] {
        assert_eq!(formatted(source), source);
    }
}
