use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;

use super::check::{Checked, check};
use super::config::Chosen;
use crate::config::Config;
use crate::diagnostic::{LineIndex, Severity};
use crate::migrate::yamllint;

type Row = (usize, usize, String, String);

#[derive(Deserialize)]
struct Recorded {
    texts: Vec<String>,
    runs: BTreeMap<String, Run>,
}

#[derive(Deserialize)]
struct Run {
    settings: String,
    cases: Vec<usize>,
    found: BTreeMap<String, BTreeSet<Row>>,
}

fn recorded() -> Recorded {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/yaml_rules/official.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn config(settings: &str) -> Option<Config> {
    let (table, is_whole) = yamllint::rules_of(settings).unwrap();
    let text = toml::to_string(&table).unwrap();
    is_whole.then(|| {
        Config::parse(&text, Path::new("rasp.toml"))
            .unwrap_or_else(|error| panic!("{settings}\n{text}\n{error:#}"))
    })
}

fn ours(text: &str, chosen: &Chosen<'_>, settings: &str) -> Option<BTreeSet<Row>> {
    let text = text.trim_start_matches('\u{feff}');
    let Checked::Problems(problems) = check(text, chosen, false) else {
        return None;
    };
    let lines = LineIndex::new(text);
    let rows = problems.into_iter().map(|problem| {
        let (line, column) = lines.position(text, problem.start);
        let rule = match problem.rule.trim_start_matches("yaml/") {
            "duplicate-keys" => "key-duplicates",
            "syntax" | "duplicate-anchors" | "unused-anchors" => "anchors",
            rule => rule,
        };
        let level = match problem.level {
            Severity::Warn => "warning",
            _ => "error",
        };
        (line, column, rule.to_owned(), level.to_owned())
    });
    let is_asked = |rule: &str| settings.contains("extends") || settings.contains(rule);
    Some(rows.filter(|row| is_asked(&row.2)).collect())
}

#[test]
fn the_same_places_are_found_as_by_yamllint() {
    let recorded = recorded();
    let mut compared = 0;
    let mut different = BTreeMap::new();
    for (name, run) in &recorded.runs {
        let Some(config) = config(&run.settings) else {
            continue;
        };
        let chosen = Chosen::new(&config);
        for case in &run.cases {
            let text = &recorded.texts[*case];
            let theirs = run
                .found
                .get(&case.to_string())
                .cloned()
                .unwrap_or_default();
            if theirs.iter().any(|row| row.2 == "syntax") {
                continue;
            }
            let Some(ours) = ours(text, &chosen, &run.settings) else {
                continue;
            };
            compared += 1;
            let show = |rows: BTreeSet<&Row>| {
                rows.into_iter()
                    .map(|(line, column, rule, level)| format!("{line}:{column} {rule} {level}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let missing = show(theirs.difference(&ours).collect());
            let added = show(ours.difference(&theirs).collect());
            if !(missing.is_empty() && added.is_empty()) {
                different
                    .entry(text.clone())
                    .or_insert_with(Vec::new)
                    .push(format!(
                        "{name}: yamllint alone [{missing}], rasp alone [{added}]"
                    ));
            }
        }
    }
    assert!(compared > 5_000, "{compared}");
    for (text, _) in KNOWN {
        assert!(
            different.remove(*text).is_some(),
            "no longer different: {text:?}"
        );
    }
    let shown: Vec<String> = different
        .iter()
        .map(|(text, lines)| format!("{text:?}\n  {}", lines.join("\n  ")))
        .collect();
    assert!(
        shown.is_empty(),
        "{} of {compared} differ\n{}",
        shown.len(),
        shown.join("\n")
    );
}

const KNOWN: &[(&str, &str)] = &[
    (
        "---",
        "yamllint names line 0 for the missing end of the document",
    ),
    (
        "---\na: 1",
        "yamllint names the line before the last one when the last line has no end",
    ),
    (
        "---\na: 1\n  ",
        "yamllint names the line before the last one when the last line has no end",
    ),
    (
        "---\na: b # c",
        "yamllint does not check a comment that ends a file without a line end",
    ),
    (
        "---\na:\n  - b\n# c",
        "yamllint names a comment at the margin that ends a file without a line end",
    ),
    (
        "---\n&x on: 1\n",
        "yamllint checks a key with an anchor although check-keys is off",
    ),
    (
        "---\n1: a\n'1': b\n",
        "a number and a text are two keys in YAML",
    ),
    (
        "---\ntrue: 1\nTrue: 2\n",
        "both keys are the same value in YAML",
    ),
    (
        "---\n? [a]\n: 1\n? [a]\n: 2\n",
        "yamllint does not compare lists as keys",
    ),
    (
        "---\n- a: [\n  1\n]\n",
        "YAML asks for more indentation than the line of the key has",
    ),
    (
        "---\na:\n  - b: [\n    1\n  ]\n",
        "YAML asks for more indentation than the line of the key has",
    ),
    (
        "---\na: {}#b\nc: 1\n",
        "a comment needs a space before it in YAML",
    ),
    (
        "---\na: yes  # yamllint disable-line\n",
        "yamllint names the missing end on a line where a comment silences every rule",
    ),
];
