use std::collections::BTreeSet;
use std::path::Path;

use serde::Deserialize;
use serde_json::{Map, Value};

use super::check::{Choice, check};
use super::rules::RULES;

#[derive(Deserialize)]
struct Case {
    config: Map<String, Value>,
    text: String,
    found: Vec<String>,
}

fn recorded() -> Vec<Case> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/markdown_rules/official.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn ours(case: &Case, theirs: &BTreeSet<String>) -> BTreeSet<String> {
    let mut choice = Choice::default();
    choice.change(case.config.clone());
    let problems = check(&case.text, &choice).into_iter();
    let rows = problems.map(|problem| {
        let line = case.text.split('\n').nth(problem.line - 1).unwrap();
        let before = line.chars().take(problem.column - 1);
        let column = 1 + before.map(char::len_utf16).sum::<usize>();
        let id = RULES[problem.rule].id;
        let without_column = format!("{}: {id}", problem.line);
        if theirs.contains(&without_column) {
            without_column
        } else {
            format!("{}:{column} {id}", problem.line)
        }
    });
    rows.collect()
}

#[test]
fn the_same_places_are_found_as_by_markdownlint_0_42_2() {
    let cases = recorded();
    let mut silent: BTreeSet<&str> = RULES.iter().map(|rule| rule.id).collect();
    let mut different = Vec::new();
    for case in &cases {
        let theirs: BTreeSet<String> = case.found.iter().cloned().collect();
        for row in &theirs {
            _ = silent.remove(row.rsplit(' ').next().unwrap());
        }
        let ours = ours(case, &theirs);
        let is_known = KNOWN.iter().any(|(text, _)| *text == case.text);
        if is_known {
            assert_ne!(ours, theirs, "no longer different: {:?}", case.text);
        } else if ours != theirs {
            different.push(format!(
                "{:?}\n  markdownlint alone {:?}\n  rasp alone {:?}",
                case.text,
                theirs.difference(&ours).collect::<Vec<_>>(),
                ours.difference(&theirs).collect::<Vec<_>>()
            ));
        }
    }
    assert!(silent.is_empty(), "no finding for {silent:?}");
    assert!(
        different.is_empty(),
        "{} of {} differ\n{}",
        different.len(),
        cases.len(),
        different.join("\n")
    );
}

const KNOWN: &[(&str, &str)] = &[
    (
        "# Shop\n\n- tea\n<img src='tea.png' alt='tea'>\n",
        "a line that is one tag ends the list on GitHub, markdownlint keeps it in the item",
    ),
    (
        "# Shop\n\n>\n\n>\n",
        "markdownlint counts the line end of an empty quote to the quote",
    ),
    (
        "# Shop\n\n[tea]: #t\nPrices\n------\n\n[tea]\n",
        "markdownlint starts a heading below a definition in the line of the definition",
    ),
    (
        "# Shop\n\ntext\n\n    code\n10) ten\n",
        "a list with any number can follow indented code on GitHub, markdownlint reads text",
    ),
    (
        "# Shop\n\n:::note[title]\n\ntext\n\n:::\n",
        "markdownlint knows directives, GitHub and rasp read such a line as text",
    ),
    (
        "# Shop\n\n:::tip[**Open** on a day with `tea`, a [list of prices](/docs/shop/prices) and a lot more]\n\ntext\n\n:::\n",
        "markdownlint knows directives, GitHub and rasp read such a line as text",
    ),
];
