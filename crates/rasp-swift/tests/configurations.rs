use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use rasp_swift::lint::lint;
use rasp_swift::lint::project::Project;
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    name: String,
    files: BTreeMap<PathBuf, String>,
    findings: Vec<String>,
}

#[test]
fn every_configuration_gives_what_swiftlint_gives() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("configurations.json")).expect("valid cases");
    let directory = tempfile::tempdir().expect("a directory");
    let directory = directory.path().canonicalize().expect("a directory");
    let mut failures = Vec::new();
    for (index, case) in cases.iter().enumerate() {
        let root = directory.join(index.to_string());
        for (path, text) in &case.files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().expect("a folder")).expect("a new folder");
            fs::write(path, text).expect("a new file");
        }
        let findings = findings(&root, &case.files);
        if findings != case.findings {
            failures.push(format!(
                "{}\n  found    {findings:#?}\n  expected {:#?}",
                case.name, case.findings
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn findings(root: &Path, files: &BTreeMap<PathBuf, String>) -> Vec<String> {
    let project = match Project::open(root) {
        Ok(project) => project,
        Err(error) => return vec![error],
    };
    let mut findings = Vec::new();
    for (path, text) in files {
        if path
            .extension()
            .is_none_or(|extension| extension != "swift")
        {
            continue;
        }
        let Some(folder) = project.folder(path).expect("a valid configuration") else {
            continue;
        };
        let found = lint(&root.join(path), text, &folder.configuration).expect("valid source");
        for violation in folder.without_known(path, text, found) {
            let location = &violation.location;
            findings.push(format!(
                "{}:{}:{} {} {}: {}",
                path.display().to_string().replace('\\', "/"),
                location.line,
                location
                    .character
                    .map_or("-".to_owned(), |character| character.to_string()),
                violation.severity.name(),
                violation.rule,
                violation.reason
            ));
        }
    }
    findings.sort();
    findings
}
