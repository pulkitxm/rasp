#![cfg(feature = "js")]

use std::process::Command;

fn fmt(name: &str, text: &str) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join(name), text).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(0), "{report}");
    let formatted = std::fs::read_to_string(dir.path().join(name)).unwrap();
    (formatted, report)
}

fn words_around_equals_signs() -> String {
    format!("{} == {}\n", "a".repeat(79), "b".repeat(79))
}

#[test]
fn a_component_may_hold_a_line_of_equals_signs() {
    for name in ["a.astro", "a.vue"] {
        let source = format!("<p>x</p >\n{}", words_around_equals_signs());
        let (first, report) = fmt(name, &format!("text\n{source}"));
        assert!(!report.contains("left unformatted"), "{name}: {report}");
        let (second, report) = fmt(name, &first);
        assert_eq!(second, first, "{name}");
        assert!(!report.contains("left unformatted"), "{name}: {report}");
    }
}

#[test]
fn a_page_whose_text_would_wrap_into_a_section_mark_stays_as_written() {
    let source = words_around_equals_signs();
    for text in [source.clone(), source.replace('\n', "\r\n")] {
        let (formatted, report) = fmt("a.html", &text);
        assert_eq!(formatted, text);
        assert!(report.contains("a.html holds template code"), "{report}");
    }
}

#[test]
fn a_page_with_a_section_mark_stays_as_written() {
    let text = "url = \"/blog\"\n==\n<p   >x</p>\n";
    let (formatted, report) = fmt("a.htm", text);
    assert_eq!(formatted, text);
    assert!(report.contains("a.htm holds template code"), "{report}");
}

#[test]
fn a_code_block_follows_the_rule_of_its_language() {
    let (formatted, _) = fmt(
        "a.md",
        "```vue\ntext\n==\n<p   >x</p>\n```\n\n```html\ntext\n==\n<p   >x</p>\n```\n",
    );
    assert_eq!(formatted.matches("<p   >x</p>").count(), 1, "{formatted}");
    assert!(formatted.ends_with("```html\ntext\n==\n<p   >x</p>\n```\n"));
}
