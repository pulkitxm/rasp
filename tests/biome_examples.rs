use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::{Command, Output};

use serde_json::{Value, json};

const TABLE: &str = include_str!("../crates/rasp-biome-rules/rules.txt");
const EXAMPLES: &str = include_str!("fixtures/biome-examples/examples.txt");
const MISSED: &str = include_str!("fixtures/biome-examples/missed.txt");

const GROUPS: [&str; 7] = [
    "a11y",
    "complexity",
    "correctness",
    "performance",
    "security",
    "style",
    "suspicious",
];
const DOMAINS: [&str; 12] = [
    "drizzle",
    "next",
    "playwright",
    "project",
    "qwik",
    "react",
    "reactNative",
    "solid",
    "test",
    "turborepo",
    "types",
    "vue",
];

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GIT_DIR")
        .output()
        .unwrap()
}

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn words() -> impl Iterator<Item = (&'static str, &'static str, Vec<&'static str>)> {
    TABLE.lines().filter_map(|line| {
        let mut words = line.split(' ');
        let (group, name) = words.next()?.split_once('/')?;
        Some((group, name, words.collect()))
    })
}

fn equals() -> BTreeMap<&'static str, BTreeSet<&'static str>> {
    words()
        .map(|(_, name, words)| {
            let equal = words
                .iter()
                .filter_map(|word| word.strip_prefix(['=', '>']));
            (name, equal.collect())
        })
        .collect()
}

fn every_rule_of_biome() -> String {
    let all = json!({ "preset": "all" });
    let mut rules: serde_json::Map<String, Value> = GROUPS
        .iter()
        .map(|group| ((*group).to_owned(), all.clone()))
        .collect();
    let nursery: serde_json::Map<String, Value> = words()
        .filter(|(group, ..)| *group == "nursery")
        .map(|(_, name, _)| (name.to_owned(), json!("warn")))
        .collect();
    drop(rules.insert("preset".to_owned(), json!("all")));
    drop(rules.insert("nursery".to_owned(), nursery.into()));
    let domains: serde_json::Map<String, Value> = DOMAINS
        .iter()
        .map(|name| ((*name).to_owned(), json!("all")))
        .collect();
    json!({ "linter": { "domains": domains, "rules": rules } }).to_string()
}

fn examples() -> Vec<(&'static str, String)> {
    let text = EXAMPLES.strip_prefix("=== ").unwrap();
    text.split("\n=== ")
        .map(|example| {
            let (name, code) = example.split_once('\n').unwrap();
            (
                name.trim_end(),
                format!("{}\n", code.trim_end_matches('\n')),
            )
        })
        .collect()
}

fn short(rule: &str) -> String {
    let rule = rule.strip_prefix("oxlint/").unwrap_or(rule);
    let rule = rule.strip_prefix("eslint/").unwrap_or(rule);
    rule.replace("next/", "nextjs/")
        .replace("react-hooks/", "react/")
}

#[test]
fn no_example_of_biome_is_missed_that_is_not_on_the_list() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("shop");
    std::fs::create_dir_all(&root).unwrap();
    let status = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    assert!(status.success());
    write(&root, "biome.json", &every_rule_of_biome());
    write(&root, "a.js", "export const a = 1;\n");
    let moved = rasp(&root, &["config", "migrate"]);
    assert!(moved.status.success(), "{moved:?}");
    std::fs::remove_file(root.join("biome.json")).unwrap();
    let examples = examples();
    for (name, code) in &examples {
        write(&root, &format!("examples/{name}"), code);
    }
    let output = rasp(&root, &["lint", "--format", "json", "examples"]);
    let report: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stderr)));
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for item in report["diagnostics"].as_array().unwrap() {
        let path = item["path"].as_str().unwrap().replace('\\', "/");
        let rules = found.entry(path).or_default();
        _ = rules.insert(short(item["rule"].as_str().unwrap()));
    }
    let equals = equals();
    let missed: BTreeSet<&str> = examples
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| {
            let equal = &equals[name.split_once('/').unwrap().0];
            let found = found.get(&format!("examples/{name}"));
            !found.is_some_and(|rules| rules.iter().any(|rule| equal.contains(rule.as_str())))
        })
        .collect();
    let known: BTreeSet<&str> = MISSED.lines().collect();
    let new: Vec<&&str> = missed.difference(&known).collect();
    let gone: Vec<&&str> = known.difference(&missed).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "rasp misses now: {new:#?}\nrasp finds now, so take it off the list: {gone:#?}"
    );
}

#[test]
fn a_rule_marked_as_finding_less_misses_an_example() {
    let missing: BTreeSet<&str> = MISSED
        .lines()
        .filter_map(|line| Some(line.split_once('/')?.0))
        .collect();
    for (_, name, words) in words() {
        if words.iter().any(|word| word.starts_with('>')) {
            assert!(missing.contains(name), "{name}");
        }
    }
}
