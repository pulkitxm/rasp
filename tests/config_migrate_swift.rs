use std::path::Path;
use std::process::{Command, Output};

const WALL: &str = "import Foundation\nstruct Wall {\nlet names = [\"red\", \"green\", \"blue\"];\nfunc paint(_ color: String, until finished: Bool, by painter: String) -> String { return color }\nfunc _prime() { let first = names.first! ; print(first) }\n}\n";

const EVERYTHING: &str = r#"{
  "version": 1,
  "lineLength": 60,
  "indentation": { "spaces": 4 },
  "tabWidth": 4,
  "maximumBlankLines": 2,
  "spacesBeforeEndOfLineComments": 1,
  "respectsExistingLineBreaks": false,
  "lineBreakBeforeControlFlowKeywords": true,
  "lineBreakBeforeEachArgument": true,
  "lineBreakBeforeEachGenericRequirement": true,
  "lineBreakBetweenDeclarationAttributes": true,
  "lineBreakAroundMultilineExpressionChainComponents": true,
  "prioritizeKeepingFunctionOutputTogether": true,
  "indentConditionalCompilationBlocks": false,
  "indentSwitchCaseLabels": true,
  "indentBlankLines": true,
  "spacesAroundRangeFormationOperators": true,
  "multiElementCollectionTrailingCommas": false,
  "multilineTrailingCommaBehavior": "neverUsed",
  "reflowMultilineStringLiterals": "always",
  "fileScopedDeclarationPrivacy": { "accessLevel": "fileprivate" },
  "noAssignmentInExpressions": { "allowedFunctions": ["pour"] },
  "orderedImports": { "includeConditionalImports": true, "shouldGroupImports": false },
  "rules": { "DoNotUseSemicolons": true, "NeverForceUnwrap": true, "NoLeadingUnderscores": true }
}
"#;

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status();
    assert!(git.unwrap().success());
    write(dir.path(), "Wall.swift", WALL);
    for (path, text) in files {
        write(dir.path(), path, text);
    }
    dir
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    let both = [output.stdout.as_slice(), output.stderr.as_slice()].concat();
    String::from_utf8(both).unwrap()
}

fn migrated(root: &Path) -> String {
    let output = rasp(root, &["config", "migrate", "--remove-sources"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    text(&output)
}

fn findings(root: &Path) -> String {
    let output = rasp(root, &["lint", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let found: Vec<String> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| {
            let rule = item["rule"].as_str().unwrap();
            rule.starts_with("swift-format/")
        })
        .map(ToString::to_string)
        .collect();
    found.join("\n")
}

fn formatted(root: &Path) -> String {
    let output = rasp(root, &["fmt", "Wall.swift"]);
    assert!(output.status.success(), "{}", text(&output));
    std::fs::read_to_string(root.join("Wall.swift")).unwrap()
}

#[test]
fn every_swift_format_setting_moves_into_rasp_toml() {
    let dir = project(&[(".swift-format", EVERYTHING)]);
    let same = project(&[(".swift-format", EVERYTHING)]);
    let out = migrated(dir.path());
    assert!(
        out.contains("removed .swift-format") && !out.contains("not imported"),
        "{out}"
    );
    assert!(!dir.path().join(".swift-format").exists());
    let config = std::fs::read_to_string(dir.path().join("rasp.toml")).unwrap();
    let config: toml::Table = config.parse().unwrap();
    let swift = config["fmt"]["swift"].as_table().unwrap();
    assert_eq!(swift.len(), 22, "{config}");
    assert_eq!(swift["print_width"].as_integer(), Some(60));
    assert_eq!(swift["tab_width"].as_integer(), Some(4));
    let rules = swift["rules"].as_table().unwrap();
    assert!(!rules.contains_key("DoNotUseSemicolons"), "{config}");
    assert_eq!(rules["OrderedImports"].as_bool(), Some(false), "{config}");
    let reported = config["rules"].as_table().unwrap();
    assert_eq!(
        reported.keys().collect::<Vec<_>>(),
        [
            "swift-format/NeverForceUnwrap",
            "swift-format/NoLeadingUnderscores"
        ]
    );
    let found = findings(dir.path());
    assert!(found.contains("NeverForceUnwrap"), "{found}");
    assert_eq!(found, findings(same.path()));
    assert_eq!(formatted(dir.path()), formatted(same.path()));
}

#[test]
fn a_second_run_finds_nothing_to_move() {
    let dir = project(&[
        (".swift-format", "{ \"indentation\": { \"spaces\": 4 } }\n"),
        (".prettierrc", "{ \"semi\": false }\n"),
    ]);
    let out = migrated(dir.path());
    assert!(!out.contains("not imported"), "{out}");
    let config = std::fs::read_to_string(dir.path().join("rasp.toml")).unwrap();
    assert!(config.contains("[fmt.swift]\ntab_width = 4\n"), "{config}");
    write(dir.path(), ".prettierrc", "{ \"semi\": false }\n");
    let out = migrated(dir.path());
    assert!(!out.contains("other settings"), "{out}");
}

#[test]
fn a_file_that_says_nothing_new_still_turns_swift_format_on() {
    let dir = project(&[(".swift-format", "{}\n")]);
    let out = migrated(dir.path());
    assert!(out.contains("removed .swift-format"), "{out}");
    let config = std::fs::read_to_string(dir.path().join("rasp.toml")).unwrap();
    assert!(
        config.contains("[fmt.swift]\nprint_width = 100\n"),
        "{config}"
    );
}

#[test]
fn what_the_table_cannot_say_keeps_the_file() {
    for (file, why) in [
        (
            "{ \"indentation\": { \"tabs\": 2 } }\n",
            "rasp indents each level with one tab",
        ),
        ("{ broken\n", "it cannot be read"),
    ] {
        let dir = project(&[(".swift-format", file)]);
        let out = migrated(dir.path());
        assert!(out.contains(why), "{out}");
        assert!(dir.path().join(".swift-format").exists(), "{out}");
    }
}

#[test]
fn a_config_in_a_folder_below_keeps_both() {
    let dir = project(&[
        (".swift-format", "{ \"indentation\": { \"spaces\": 4 } }\n"),
        (
            "shop/.swift-format",
            "{ \"indentation\": { \"spaces\": 8 } }\n",
        ),
        ("shop/Till.swift", WALL),
    ]);
    let out = migrated(dir.path());
    assert!(out.contains("would find something else"), "{out}");
    assert!(dir.path().join(".swift-format").exists(), "{out}");
    assert!(!dir.path().join("rasp.toml").exists(), "{out}");
}
