use std::path::Path;
use std::process::Command;

const JAVA: &str = "package a;\n\nclass A {\n  int fieldName;;\n}\n";
const RULES: &str = "<?xml version=\"1.0\"?>\n<!DOCTYPE module PUBLIC \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\" \"https://checkstyle.org/dtds/configuration_1_3.dtd\">\n<module name=\"Checker\"><module name=\"TreeWalker\"><module name=\"EmptyStatement\"/></module></module>\n";

fn lint(files: &[(&str, &[u8])], format: &str) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    run(
        dir.path(),
        &["lint", "--no-cache", "--output-format", format],
    )
}

fn run(root: &Path, args: &[&str]) -> (String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .arg(".")
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    (text(&output.stdout), text(&output.stderr))
}

fn rules(found: &str) -> Vec<String> {
    let value: serde_json::Value = serde_json::from_str(found).unwrap();
    let found = value["diagnostics"].as_array().unwrap().iter();
    found
        .map(|one| one["rule"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_build_that_is_not_utf8_still_chooses_the_rules() {
    let checkstyle =
        b"// caf\xe9\napply plugin: 'checkstyle'\ncheckstyle { configFile = file('my/rules.xml') }\n";
    let java = ("src/main/java/a/A.java", JAVA.as_bytes());
    let (found, told) = lint(
        &[
            java,
            ("my/rules.xml", RULES.as_bytes()),
            ("build.gradle", checkstyle),
        ],
        "json",
    );
    assert_eq!(rules(&found), ["checkstyle/EmptyStatement"], "{told}");
    let missing =
        b"// caf\xe9\napply plugin: 'checkstyle'\ncheckstyle { configFile = file('my/gone.xml') }\n";
    let (_, told) = lint(&[java, ("build.gradle", missing)], "json");
    assert!(told.contains("my/gone.xml"), "{told}");
    let pmd = b"// caf\xe9\napply plugin: 'pmd'\npmd { ruleSets = ['category/java/gone.xml'] }\n";
    let engine = ("rasp.toml", &b"[lint.java]\nengine = \"pmd\"\n"[..]);
    let (_, told) = lint(&[java, engine, ("build.gradle", pmd)], "json");
    assert!(told.contains("category/java/gone.xml"), "{told}");
}

#[test]
fn a_note_about_a_build_shows_its_control_characters() {
    let build =
        b"apply plugin: 'checkstyle'\ncheckstyle { configFile = file('\x1b[31mgone\x07.xml') }\n";
    let java = ("src/main/java/a/A.java", JAVA.as_bytes());
    let (_, told) = lint(&[java, ("build.gradle", build)], "full");
    assert!(told.contains("\\x1B[31mgone\\x07.xml"), "{told}");
    assert!(!told.contains(['\u{1b}', '\u{7}']), "{told:?}");
}
