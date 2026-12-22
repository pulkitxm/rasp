use std::process::Command;

fn formatted(text: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let page = dir.path().join("page.md");
    std::fs::write(&page, text).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "page.md"])
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::read_to_string(page).unwrap()
}

#[test]
fn the_last_line_of_an_html_block_loses_its_trailing_spaces() {
    for (text, expected) in [
        (
            "<div>\nx  \n</div>   \n\npara\n",
            "<div>\nx  \n</div>\n\npara\n",
        ),
        (
            "- a\n\n  <div>\n  x\n  </div>  \n\n- b\n",
            "- a\n\n  <div>\n  x\n  </div>\n\n- b\n",
        ),
        ("<!-- x -->\t \n\npara\n", "<!-- x -->\n\npara\n"),
        ("> <div>x</div>  \n>\n> y\n", "> <div>x</div>\n>\n> y\n"),
    ] {
        assert_eq!(formatted(text), expected);
        assert_eq!(formatted(expected), expected);
    }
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
