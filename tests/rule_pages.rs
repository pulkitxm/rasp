use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use regex::{Captures, Regex};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Example {
    path: String,
    config: Option<String>,
    options: Option<String>,
    #[serde(default)]
    settings: Vec<Setting>,
    finds: Option<String>,
    #[serde(default)]
    tree: bool,
    #[serde(default)]
    files: BTreeMap<String, String>,
    wrong: String,
    output: String,
    #[serde(rename = "rightPath")]
    right_path: Option<String>,
    right: Option<String>,
    legend: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Setting {
    name: String,
    text: String,
}

type Examples = BTreeMap<String, Example>;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn examples(file: &str) -> Examples {
    let path = root().join("site/src/data").join(file);
    let text = std::fs::read_to_string(&path).unwrap();
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{file}: {error}"))
}

fn rasp(folder: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(folder)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GIT_DIR")
        .output()
        .unwrap()
}

fn with_the_characters_that_marks_stand_for(text: &str) -> String {
    let named = Regex::new(r"<U\+([0-9A-F]{4})>").unwrap();
    let marked = ["<LF>", "<CR>", "<END>"]
        .iter()
        .any(|mark| text.contains(mark));
    let text = if marked {
        text.replace('\n', "")
            .replace("<CR>", "\r")
            .replace("<LF>", "\n")
            .replace("<END>", "")
    } else {
        format!("{text}\n")
    };
    named
        .replace_all(&text, |found: &Captures<'_>| {
            let code = u32::from_str_radix(&found[1], 16).unwrap();
            char::from_u32(code).unwrap().to_string()
        })
        .into_owned()
}

fn write(folder: &Path, name: &str, text: &str) {
    let path = folder.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project(
    config: &str,
    example: &Example,
    path: &str,
    text: &str,
) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("shop");
    std::fs::create_dir_all(&folder).unwrap();
    let status = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&folder)
        .status()
        .unwrap();
    assert!(status.success());
    if !config.is_empty() {
        write(&folder, "rasp.toml", &format!("{config}\n"));
    }
    for (name, text) in &example.files {
        write(&folder, name, &format!("{text}\n"));
    }
    if example.tree {
        for name in text.lines() {
            let content = if Path::new(name).extension().is_some_and(|end| end == "json") {
                "{}\n"
            } else {
                ""
            };
            write(&folder, name, content);
        }
    } else {
        write(
            &folder,
            path,
            &with_the_characters_that_marks_stand_for(text),
        );
    }
    (dir, folder)
}

fn printed(output: &[u8]) -> String {
    String::from_utf8_lossy(output)
        .replace('\\', "/")
        .lines()
        .filter(|line| !is_the_count(line))
        .collect::<Vec<_>>()
        .join("\n")
}

fn is_the_count(line: &str) -> bool {
    Regex::new(r"^\d+ errors?, \d+ warnings?, \d+ files?, ")
        .unwrap()
        .is_match(line)
}

fn faults_of(id: &str, command: &str, config: &str, example: &Example) -> Vec<String> {
    let (format, engine) = if command == "lint" {
        ("concise", "oxlint/")
    } else {
        ("compact", "")
    };
    let mut faults = Vec::new();
    let mut look = |kind: &str, path: &str, text: &str, expected: &str| {
        let (_dir, folder) = project(config, example, path, text);
        let run = rasp(&folder, &[command, "--format", format]);
        let found = printed(&run.stdout);
        if found != expected.replace('\\', "/") {
            faults.push(format!(
                "{id}, {kind} example\n  page: {expected}\n  rasp: {found}\n  {}",
                printed(&run.stderr)
            ));
        }
        if kind == "right" && run.status.code() != Some(0) {
            faults.push(format!("{id}, right example ends with {}", run.status));
        }
    };
    look("wrong", &example.path, &example.wrong, &example.output);
    let path = example.right_path.as_ref().unwrap_or(&example.path);
    let right = example.right.as_ref().unwrap_or(&example.wrong);
    look("right", path, right, "");
    if example.right.is_none() && example.right_path.is_none() {
        faults.push(format!("{id} has no right example"));
    }
    if example.output.is_empty() {
        faults.push(format!("{id}: the wrong example shows no finding"));
    }
    let own = format!("[{engine}{id}]");
    let finding = Regex::new(r":\d+:\d+: (error|warning) \[").unwrap();
    for line in example
        .output
        .lines()
        .filter(|line| finding.is_match(line) && !line.contains(&own))
    {
        if example.legend.is_none() {
            faults.push(format!("{id}: another rule speaks up: {line}"));
        }
    }
    if !example.output.contains(&own) {
        faults.push(format!("{id}: the wrong example does not show this rule"));
    }
    faults
}

fn check_all(command: &str, examples: &[(String, String, &Example)]) {
    let workers = std::thread::available_parallelism()
        .map_or(2, std::num::NonZeroUsize::get)
        .min(8);
    let faults: Vec<String> = std::thread::scope(|scope| {
        let mut running = Vec::with_capacity(workers);
        for worker in 0..workers {
            running.push(scope.spawn(move || {
                examples
                    .iter()
                    .skip(worker)
                    .step_by(workers)
                    .flat_map(|(id, config, example)| faults_of(id, command, config, example))
                    .collect::<Vec<_>>()
            }));
        }
        running
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect()
    });
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn examples_on_the_pages_of_the_native_rules_are_what_rasp_check_finds() {
    let examples = examples("rule-examples.json");
    let rules = rasp(root(), &["rules", "--json"]);
    let rules: Value = serde_json::from_slice(&rules.stdout).unwrap();
    let rules: BTreeMap<&str, &str> = rules
        .as_array()
        .unwrap()
        .iter()
        .map(|rule| {
            (
                rule["id"].as_str().unwrap(),
                rule["recommended"].as_str().unwrap(),
            )
        })
        .collect();
    let shown: BTreeSet<&str> = examples.keys().map(String::as_str).collect();
    assert_eq!(shown, rules.keys().copied().collect());
    let listed: Vec<(String, String, &Example)> = examples
        .iter()
        .map(|(id, example)| {
            assert!(
                rules[id.as_str()] != "off" || example.config.is_some(),
                "{id} is off, so its page has to show how it is turned on"
            );
            let other = [&example.options, &example.finds];
            assert!(other.iter().all(|key| key.is_none()), "{id}");
            assert!(example.settings.is_empty(), "{id}");
            assert!(example.legend.as_ref().is_none_or(|text| !text.is_empty()));
            let config = example.config.clone().unwrap_or_default();
            (id.clone(), config, example)
        })
        .collect();
    check_all("check", &listed);
}

#[test]
fn examples_on_the_pages_of_the_rules_from_biome_are_what_rasp_lint_finds() {
    let examples = examples("biome-rules.json");
    let sources = root().join("crates/rasp-oxc-linter/src/rules/biome");
    let rules: BTreeSet<String> = std::fs::read_dir(sources)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            path.file_stem()
                .unwrap()
                .to_str()
                .unwrap()
                .replace('_', "-")
        })
        .collect();
    assert_eq!(examples.keys().cloned().collect::<BTreeSet<_>>(), rules);
    let listed: Vec<(String, String, &Example)> = examples
        .iter()
        .map(|(name, example)| {
            assert!(
                example
                    .finds
                    .as_ref()
                    .is_some_and(|text| text.ends_with('.')),
                "{name}"
            );
            assert!(example.config.is_none(), "{name}");
            for setting in &example.settings {
                assert!(
                    !setting.name.is_empty() && setting.text.ends_with('.'),
                    "{name}"
                );
            }
            let id = format!("biome/{name}");
            let level = example.options.as_ref().map_or_else(
                || "\"error\"".to_owned(),
                |options| format!("{{ level = \"error\", {options} }}"),
            );
            let config = format!("[lint.javascript.rules]\n\"{id}\" = {level}");
            (id, config, example)
        })
        .collect();
    check_all("lint", &listed);
}

#[test]
fn a_report_for_code_scanning_links_to_the_page_of_each_rule() {
    let examples = examples("rule-examples.json");
    for id in ["debug-leftovers", "css-unknown-unit"] {
        let example = &examples[id];
        let config = example.config.clone().unwrap_or_default();
        let (_dir, folder) = project(&config, example, &example.path, &example.wrong);
        let run = rasp(&folder, &["check", "--format", "sarif"]);
        let report: Value = serde_json::from_slice(&run.stdout).unwrap();
        let rules = report["runs"][0]["tool"]["driver"]["rules"]
            .as_array()
            .unwrap();
        let rule = rules.iter().find(|rule| rule["id"] == id).unwrap();
        let page = format!("https://rasp.pulkit.page/docs/rules/{id}/");
        assert_eq!(rule["helpUri"], page.as_str());
    }
}
