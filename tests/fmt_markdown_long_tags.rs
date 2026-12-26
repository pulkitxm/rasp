#![cfg(feature = "js")]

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
        "{source:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::read_to_string(&path).unwrap()
}

fn becomes(source: &str, expected: &str) {
    assert_eq!(formatted(source), expected, "{source:?}");
    assert_eq!(formatted(expected), expected, "{expected:?} again");
}

#[test]
fn a_closed_tag_over_several_lines_stays_as_written() {
    for source in [
        "{{< figure\n    src=\"a\"\n>}}\n",
        "{{% note\n\n  a=\"b\"\n%}}\ntext\n",
        "{{ a\n  | b }}\ntext\n",
        "text\n{{< x\n  y\n>}}\ntext\n",
        "> {{< x\n> y\n> >}}\n",
        "{{< x\n# y\n>}}\n\n# a\n",
        "```\n{{< x\n>}}\n```\n",
    ] {
        becomes(source, source);
    }
}

#[test]
fn a_tag_over_several_lines_moves_with_its_list_item() {
    becomes(
        "-   {{< figure\n      src=\"a\"\n    >}}\n-   b\n",
        "- {{< figure\n    src=\"a\"\n  >}}\n- b\n",
    );
    becomes(
        "1. a\n\n    {{< x\n      y\n    >}}\n\n    b\n",
        "1. a\n\n   {{< x\n     y\n   >}}\n\n   b\n",
    );
}

#[test]
fn text_beside_a_tag_over_several_lines_is_formatted() {
    becomes(
        "See  {{< x\n  y\n>}} for *a*\n",
        "See {{< x\n  y\n>}} for _a_\n",
    );
    becomes(
        "{{< x\r\n  y\r\n>}}\r\n\r\n*  a\r\n",
        "{{< x\n  y\n>}}\n\n- a\n",
    );
}

#[test]
fn a_tag_that_stays_open_gets_no_backslash() {
    for source in [
        "{{ a }\n",
        "{{\n",
        "{%\n",
        "{% raw %}\n{{ a\n{% endraw %}\n",
        "{{< a\n\n{{< b >}}\n",
        "{{% note\n\n- a\n- b\n",
    ] {
        becomes(source, source);
    }
}

#[test]
fn a_blank_line_in_the_code_of_a_footnote_settles() {
    let expected = "[^1]:\n    ```\n    a\n\n    b\n    ```\n";
    for source in [
        "[^1]:\n\n    ```\n    a\n     \n    b\n    ```\n",
        "[^1]:\n\n    ```\n    a\n          \n    b\n    ```\n",
    ] {
        becomes(source, expected);
    }
}
