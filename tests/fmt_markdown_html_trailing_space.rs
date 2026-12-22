use std::process::Command;

fn formatted(source: &str) -> String {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join("a.md");
    std::fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", "a.md"])
        .current_dir(project.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::read_to_string(&path).unwrap()
}

#[test]
fn spaces_after_an_html_block_are_dropped() {
    for (source, expected) in [
        ("<br> \n\ntext\n", "<br>\n\ntext\n"),
        ("<br>  \t\n\ntext\n", "<br>\n\ntext\n"),
        ("<div>\na\n</div> \n\ntext\n", "<div>\na\n</div>\n\ntext\n"),
        ("<!-- a --> \n\ntext\n", "<!-- a -->\n\ntext\n"),
        ("> <br> \n>\n> text\n", "> <br>\n>\n> text\n"),
        ("- <br> \n\n  text\n", "- <br>\n\n  text\n"),
        ("- text\n\n  <br> \n", "- text\n\n  <br>\n"),
        (
            "<details> \n\ntext\n\n</details> \n",
            "<details>\n\ntext\n\n</details>\n",
        ),
    ] {
        assert_eq!(formatted(source), expected, "{source:?}");
    }
}

#[test]
fn spaces_inside_an_html_block_stay() {
    for source in [
        "<div> \na \n</div>\n\ntext\n",
        "<pre> \na \n\nb </pre>\n\ntext\n",
        "<br>\u{a0}\n\ntext\n",
    ] {
        assert_eq!(formatted(source), source, "{source:?}");
    }
}
