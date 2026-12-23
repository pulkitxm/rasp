#![expect(clippy::unwrap_used, reason = "a test stops at the first problem")]

use std::collections::BTreeSet;
use std::path::Path;
use std::time::{Duration, Instant};

use rasp_dart::config::ConfigCache;
use rasp_dart::lint::{Libraries, lint};

const CASES: &str = include_str!("names.txt");

struct Case<'a> {
    name: &'a str,
    rule: &'a str,
    files: Vec<(&'a str, String)>,
    found: BTreeSet<String>,
    is_uncertain: bool,
}

fn cases() -> Vec<Case<'static>> {
    let mut cases: Vec<Case<'_>> = Vec::new();
    for line in CASES.lines() {
        if let Some((rule, name)) = line
            .strip_prefix("=== ")
            .and_then(|head| head.split_once(" | "))
        {
            cases.push(Case {
                name,
                rule,
                files: Vec::new(),
                found: BTreeSet::new(),
                is_uncertain: false,
            });
            continue;
        }
        let case = cases.last_mut().unwrap();
        if let Some(path) = line.strip_prefix("--- ") {
            case.files.push((path, String::new()));
        } else if let Some(found) = line.strip_prefix(">>> ") {
            _ = case.found.insert(found.to_owned());
        } else if line == "???" {
            case.is_uncertain = true;
        } else {
            let source = &mut case.files.last_mut().unwrap().1;
            source.push_str(line);
            source.push('\n');
        }
    }
    cases
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn a_rule_that_cannot_know_what_a_name_means_says_so() {
    let cases = cases();
    assert!(cases.len() >= 20);
    for case in cases {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        write(
            &root,
            "pubspec.yaml",
            "name: app\nenvironment:\n  sdk: ^3.14.0\n",
        );
        let options = format!("linter:\n  rules: [{}]\n", case.rule);
        write(&root, "analysis_options.yaml", &options);
        for (path, source) in &case.files {
            write(&root, path, source);
        }
        let cache = ConfigCache::default();
        let libraries = Libraries::default();
        let mut found = BTreeSet::new();
        let mut is_uncertain = false;
        for (name, source) in &case.files {
            let path = root.join(name);
            let settings = cache.settings(&path).unwrap();
            let linted = lint(source, &path, &settings.options, &settings, &libraries).unwrap();
            is_uncertain |= linted.uncertain.contains(case.rule);
            for finding in linted.findings {
                assert_eq!(finding.rule, case.rule, "{}", case.name);
                _ = found.insert(format!("{name}:{}:{}", finding.line, finding.column));
            }
        }
        assert_eq!(found, case.found, "{}: {}", case.rule, case.name);
        assert_eq!(
            is_uncertain, case.is_uncertain,
            "{}: {}",
            case.rule, case.name
        );
    }
}

#[test]
fn a_class_with_many_fields_takes_no_longer_than_its_size() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    write(&root, "pubspec.yaml", "name: app\n");
    let rules = "unnecessary_getters_setters, unnecessary_this, recursive_getters";
    let options = format!("linter:\n  rules: [{rules}]\n");
    write(&root, "analysis_options.yaml", &options);
    let mut source = "class A {\n".to_owned();
    for index in 0..10_000 {
        source.push_str(&format!(
            "  int _x{index};\n  int get x{index} => _x{index};\n  set x{index}(int v) => _x{index} = v;\n  int m{index}() => this.x{index};\n"
        ));
    }
    source.push_str("}\n");
    let path = root.join("a.dart");
    let settings = ConfigCache::default().settings(&path).unwrap();
    let mut options = settings.options.clone();
    options.deadline = Instant::now().checked_add(Duration::from_secs(20));
    let linted = lint(&source, &path, &options, &settings, &Libraries::default()).unwrap();
    assert_eq!(linted.findings.len(), 20_000);
}
