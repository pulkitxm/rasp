#[path = "support/project.rs"]
mod project;

use project::Project;
use serde_json::Value;

fn misspelled() -> String {
    ["recie", "ve"].concat()
}

fn left_out(project: &Project, args: &[&str]) -> Vec<(String, String)> {
    let (_, said) = project.rasp(&[&["spell", "--format", "json"][..], args].concat());
    let (object, _) = said.rsplit_once("\n}").unwrap();
    let report: Value = serde_json::from_str(&format!("{object}\n}}")).unwrap();
    let skipped = report["skipped"].as_array().unwrap().iter();
    let mut found: Vec<(String, String)> = skipped
        .map(|file| {
            let value = |key: &str| file[key].as_str().unwrap().to_owned();
            (value("path"), value("reason"))
        })
        .collect();
    found.sort();
    found
}

fn owned(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    let pairs = pairs.iter();
    pairs
        .map(|(path, reason)| ((*path).to_owned(), (*reason).to_owned()))
        .collect()
}

#[test]
fn a_file_that_is_not_checked_has_a_true_reason() {
    let project = Project::new("");
    std::fs::remove_file(project.root().join("rasp.toml")).unwrap();
    let text = format!("description = \"{} it\"\n", misspelled());
    project.write("Cargo.toml", &format!("[package]\n{text}"));
    project.write("old/a.txt", &misspelled());
    let settings = "is where spelling settings can stand";
    let typos = "left out by typos' file policy";
    let here = [("Cargo.toml", settings)];
    assert_eq!(left_out(&project, &["Cargo.toml"]), owned(&here));
    let (code, said) = project.rasp(&["spell"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains(&format!("Cargo.toml {settings}")), "{said}");
    assert!(!said.contains("turned off"), "nothing is: {said}");

    project.write("typos.toml", "[files]\nextend-exclude = [\"old\"]\n");
    assert_eq!(
        left_out(&project, &[]),
        owned(&[here[0], ("old/a.txt", typos), ("typos.toml", settings)])
    );
    std::fs::remove_file(project.root().join("typos.toml")).unwrap();
    project.write("rasp.toml", "[spell]\nexclude = [\"old/\"]\n");
    let excluded = "is left out by `exclude` under [spell] in rasp.toml";
    assert_eq!(
        left_out(&project, &[]),
        owned(&[here[0], ("old/a.txt", excluded), ("rasp.toml", settings)])
    );
    project.write("rasp.toml", "[rules]\ntypos = \"off\"\n");
    let off = left_out(&project, &["old"]);
    assert_eq!(off, owned(&[("old/a.txt", "turned off in the config")]));
}

#[test]
fn a_translation_is_not_held_against_english() {
    let project = Project::new("[i18n]\npaths = [\"texts/{locale}.json\"]\n");
    let text = format!("{{ \"a\": \"{}\" }}\n", misspelled());
    for path in [
        "locales/en.json",
        "locales/fr.json",
        "res/values-it/strings.xml",
        "texts/de.json",
        "data/fr.json",
    ] {
        project.write(path, &text);
    }
    let reason = "is in another language than English";
    let found: Vec<_> = left_out(&project, &[])
        .into_iter()
        .filter(|(_, why)| why == reason)
        .collect();
    assert_eq!(
        found,
        owned(&[
            ("locales/fr.json", reason),
            ("res/values-it/strings.xml", reason),
            ("texts/de.json", reason)
        ])
    );
    let (code, said) = project.rasp(&["spell"]);
    assert_eq!(code, 1, "{said}");
    for checked in ["locales/en.json", "data/fr.json"] {
        assert!(said.contains(&format!("{checked}\n")), "{said}");
    }
    let named = format!("locales/fr.json {reason}, and so are 2 more");
    assert!(said.contains(&named), "{said}");
    let said = project.passes(&["spell", "locales/fr.json"]);
    assert!(said.contains(reason), "{said}");

    drop(project.git(&["add", "locales/fr.json"]));
    drop(project.passes(&["spell", "--staged"]));
    drop(project.passes(&["spell", "--fix", "locales/fr.json"]));
    let kept = std::fs::read_to_string(project.root().join("locales/fr.json")).unwrap();
    assert_eq!(kept, text);
}
