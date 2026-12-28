use std::fmt::Write as _;
use std::process::Command;

#[path = "support/work.rs"]
mod work;

const MOST_SECONDS: u64 = 10;

fn formatted(source: &str) -> String {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join("a.md");
    std::fs::write(&path, source).unwrap();
    let mut runs = Vec::new();
    for _ in 0..2 {
        let output = work::output(
            MOST_SECONDS,
            Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(["fmt", "--no-cache", "a.md"])
                .current_dir(project.path()),
        );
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
fn an_attribute_line_above_a_line_of_dashes_stays_below_its_block() {
    for source in [
        "# A\n{: .a}\n---\n",
        "# A\n{: .a}\nB\n===\n",
        "```\nx\n```\n{: .a}\n---\n",
        "---\n{: .a}\nB\n---\n",
    ] {
        assert_eq!(formatted(source), source);
    }
    assert_eq!(formatted("# A\nB\n---\n"), "# A\n\nB\n---\n");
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
        concat!("foo `{", ":ok}\n{:error, a}\n__b__` x\n"),
        concat!("a `b\n{", ":ok}\n*d* c` e\n"),
        "text <a title=\"x\n{: .y}\n*z*   q\">k</a>\n",
        "foo\n{: .x}\n\n---\n",
    ] {
        assert_eq!(formatted(source), source);
    }
}

#[test]
fn lists_apart_by_an_attribute_line_stay_two_lists() {
    for (source, expected) in [
        (
            "- one\n- two\n{: .steps}\n\n* other\n",
            "- one\n- two\n{: .steps}\n\n* other\n",
        ),
        ("* a\n{: .x}\n+ b\n", "- a\n{: .x}\n* b\n"),
        ("* a\n{: .x}\n* b\n", "- a\n{: .x}\n- b\n"),
        (
            "* a\n{: .x}\n{: .y}\n+ b\n{: .x}\n- c\n",
            "- a\n{: .x}\n{: .y}\n* b\n{: .x}\n- c\n",
        ),
        ("* a\n{: .x}\n+ b\n\n- c\n", "- a\n{: .x}\n* b\n\n- c\n"),
        ("1. a\n{: .x}\n1) b\n", "1. a\n{: .x}\n1) b\n"),
        ("1. a\n{: .x}\n\n1. b\n", "1. a\n{: .x}\n\n1. b\n"),
        (
            "- a\n{: .x}\n\ntext\n\n* b\n",
            "- a\n{: .x}\n\ntext\n\n- b\n",
        ),
        ("- a\n{: .x}\n\n+ **\n", "- a\n{: .x}\n\n- **\n"),
    ] {
        assert_eq!(formatted(source), expected, "{source:?}");
        assert_eq!(formatted(expected), expected, "{source:?}");
    }
}

#[test]
fn an_ignored_list_with_attribute_lines_stays_whole() {
    for (source, expected) in [
        (
            "<!-- prettier-ignore -->\n* a   b\n{: .x}\n* c   d\n{: .y}\n* e   f\n",
            "<!-- prettier-ignore -->\n* a   b\n{: .x}\n* c   d\n{: .y}\n* e   f\n",
        ),
        (
            "<!-- prettier-ignore -->\n+ a   b\n{: .x}\n+ c   d\n\ne   f\n",
            "<!-- prettier-ignore -->\n+ a   b\n{: .x}\n+ c   d\n\ne f\n",
        ),
        (
            "<!-- prettier-ignore -->\n- a   b\n{: .x}\n\n* c   d\n",
            "<!-- prettier-ignore -->\n- a   b\n{: .x}\n\n* c d\n",
        ),
    ] {
        assert_eq!(formatted(source), expected, "{source:?}");
        assert_eq!(formatted(expected), expected, "{source:?}");
    }
}

#[test]
fn what_follows_an_attribute_line_keeps_its_meaning() {
    for (source, expected) in [
        ("foo\n{: .x}\n***\n", "foo\n{: .x}\n\n---\n"),
        ("> foo\n> {: .x}\n> ***\n", "> foo\n> {: .x}\n>\n> ---\n"),
        ("foo\n{: .x}\n2) bar\n", "foo\n{: .x} 2) bar\n"),
        ("foo\n{: .x}\n+\n", "foo\n{: .x} +\n"),
        ("foo\n{: .x}\n1. bar\n", "foo\n{: .x}\n1. bar\n"),
        ("foo\n{: .x}\n===\n", "foo\n{: .x}\n===\n"),
    ] {
        assert_eq!(formatted(source), expected, "{source:?}");
    }
}

#[test]
fn a_tag_that_never_closes_changes_no_attribute_line_and_costs_no_time() {
    for tag in ["{% include x }", "{{ page.title }", "{% raw", "{{ {% x"] {
        let mut source = format!("text\n\n{tag}\n\n");
        for n in 0..4000 {
            write!(source, "## Part {n}\n{{: #part-{n}}}\n\n").unwrap();
        }
        source.push_str("{% real %}\n");
        let after = formatted(&source);
        if tag != "{{ {% x" {
            assert_eq!(after, source, "{tag}");
        }
    }
}

#[test]
fn many_list_items_with_attribute_lines_cost_no_time() {
    let source = "- a\n{: .x}\n".repeat(20_000);
    assert_eq!(formatted(&source), source);
}

#[test]
fn a_list_with_indented_text_below_its_attribute_line_stays_as_written() {
    let list = concat!("* TOC\n{", ":toc}\n\n    Some *text*  here\n");
    assert_eq!(
        formatted(&format!("# A *b*\n\n{list}\n## C *d*\n")),
        format!("# A _b_\n\n{list}\n## C _d_\n")
    );
}

#[test]
fn an_attribute_list_without_a_colon_stays_next_to_its_block() {
    for (source, expected) in [
        (
            "> *a*\n{class=\"b c\" hidden=hidden}\n",
            "> _a_\n{class=\"b c\" hidden=hidden}\n",
        ),
        (
            "|a|b|\n|-|-|\n|1|2|\n{.wide #id}\n",
            "| a   | b   |\n| --- | --- |\n| 1   | 2   |\n{.wide #id}\n",
        ),
        (
            "* a\n* b\n{ .annotate }\n\ntext\n",
            "- a\n- b\n{ .annotate }\n\ntext\n",
        ),
        ("1. *a*\n{.x .y}\n2. b\n", "1. _a_\n{.x .y}\n2. b\n"),
        ("*a*\n{#b}\nc\n", "_a_\n{#b}\nc\n"),
        ("{.x}\n> *a*\n", "{.x}\n> _a_\n"),
        ("> *a*\n> {.q}\n", "> _a_\n> {.q}\n"),
        ("* a\n  {.b}\n* c\n", "- a\n  {.b}\n- c\n"),
    ] {
        assert_eq!(formatted(source), expected, "{source:?}");
    }
}

#[test]
fn braces_that_hold_no_attributes_are_text() {
    for line in [
        "{a}", "{#if a}", "{a=}", "{.}", "{}", "{.a\"}", "{a={b}}", "{=a}",
    ] {
        assert_eq!(
            formatted(&format!("> *a*\n{line}\n")),
            format!("> _a_\n> {line}\n")
        );
    }
}

#[test]
fn an_attribute_list_does_not_keep_the_indentation_of_later_blocks() {
    assert_eq!(formatted(" * a\n{.x}\n\n  b\n"), "- a\n{.x}\n\nb\n");
}
