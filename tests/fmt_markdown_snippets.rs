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
fn a_python_block_with_an_included_file_stays_as_written() {
    for text in [
        "```python\n--8<-- \"docs/src/app.py\"\n```\n",
        "```py\nx=1\n--8<-- \"docs/src/app.py:setup\"\n```\n",
        "```python\nif x:\n    ---8<--- 'app.py'\n```\n",
        "- item\n\n  ```python\n  --8<-- \"app.py\"\n  ```\n",
        "> ```python\n> --8<-- \"app.py\"\n> ```\n",
        "<div>\n```python\nx=1\n```\n</div>\n\n```python\n--8<-- \"app.py\"\n```\n",
    ] {
        assert_eq!(formatted(text), text);
    }
}

#[test]
fn other_python_blocks_of_the_page_are_formatted() {
    let text = "```python\n--8<-- \"app.py\"\n```\n\n```python\ny=x--8<-1\n```\n";
    let expected = "```python\n--8<-- \"app.py\"\n```\n\n```python\ny = x - -8 < -1\n```\n";
    assert_eq!(formatted(text), expected);
}

#[test]
fn blocks_of_other_languages_with_an_included_file_stay_as_written() {
    for language in ["yaml", "html", "css", "json", "js", "markdown"] {
        let text = format!("```{language}\n--8<--\ndocs/a.txt\ndocs/b.txt\n--8<--\n```\n");
        assert_eq!(formatted(&text), text);
    }
}
