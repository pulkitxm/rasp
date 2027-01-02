#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use std::path::Path;

fn formatted(program: &Path, arguments: &[&str], text: &str) -> String {
    let output = prettier::format_stdin(program, arguments, "a.md", text);
    assert_eq!(output.status.code(), Some(0), "{text:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn by_rasp(text: &str) -> String {
    formatted(Path::new(env!("CARGO_BIN_EXE_rasp")), &["fmt"], text)
}

#[test]
fn a_text_that_prettier_gives_another_meaning_on_github_is_written_like_prettier() {
    for (text, written) in [
        ("|\n-|-\n-|-", "|\n\n| -   | -   |\n| --- | --- |\n"),
        ("a|||\n-|-\n-|-", "a|||\n\n| -   | -   |\n| --- | --- |\n"),
        (
            "[a]:b\na||\n-|-",
            "[a]: b\n\n| a   |     |\n| --- | --- |\n",
        ),
        ("- [ ] ", "- [ ]\n"),
        ("[^*]*", "[^_]_\n"),
        (">[^a\n !a]", "> [^a\n> !a]\n"),
        ("__http://a__", "**http://a**\n"),
        ("__www.__", "**www.**\n"),
        ("[a]:b\n---", "[a]: b\n\n---\n"),
        ("***_}_***", "_***}***_\n"),
        ("1. _\n<A>\n- ]", "1. _\n<A>\n\n- ]\n"),
    ] {
        prettier::assert_matches_prettier("a.md", text);
        assert_eq!(by_rasp(text), written, "{text:?}");
    }
}

#[test]
fn a_text_that_rasp_and_prettier_both_give_another_meaning_is_known() {
    for (text, by_rasp_today, by_prettier_today) in [
        ("*     --", "***\n", "-     --\n"),
        ("|\n$$", "|\n\n$$\n", "|\n\n$$\n$$\n"),
    ] {
        assert_eq!(by_rasp(text), by_rasp_today, "{text:?}");
        assert_eq!(
            formatted(&prettier::prettier(), &[], text),
            by_prettier_today,
            "{text:?}"
        );
    }
}
