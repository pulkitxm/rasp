use std::path::Path;
use std::process::Command;

fn validate(files: &[(&str, &str)], arguments: &[&str]) -> Vec<String> {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir(folder.path().join(".git")).unwrap();
    for (path, content) in files {
        let path = folder.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).unwrap();
        std::fs::write(path, content).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["schema", "validate", "--offline", "--format", "json"])
        .args(arguments)
        .current_dir(folder.path())
        .env_remove("GITHUB_ACTIONS")
        .env_remove("CI")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let read: serde_json::Value = serde_json::from_str(&text)
        .unwrap_or_else(|_| panic!("{text}{}", String::from_utf8_lossy(&output.stderr)));
    read["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            format!(
                "{}:{} {}",
                found["path"].as_str().unwrap(),
                found["line"],
                found["message"].as_str().unwrap()
            )
        })
        .collect()
}

const SERVICE: &str = r#"{
  "$schema": "http://json-schema.org/draft-07/schema#",
  "type": "object",
  "additionalProperties": {
    "type": "object",
    "required": ["port"],
    "additionalProperties": false,
    "properties": {"port": {"type": "integer"}, "name": {"type": "string"}}
  }
}"#;

#[test]
fn a_yaml_merge_key_gives_its_values() {
    let found = validate(
        &[
            ("s.json", SERVICE),
            (
                "a.yaml",
                "base: &base\n  port: 1\n  name: base\none:\n  <<: *base\n  name: one\ntwo:\n  <<: [*base, {name: 2}]\nthree:\n  <<: *base\n  port: x\n",
            ),
        ],
        &["--schema", "s.json", "a.yaml"],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("a.yaml:11 /three/port:"), "{found:?}");
}

#[test]
fn a_yaml_tag_does_not_change_its_value() {
    let found = validate(
        &[
            (
                "s.json",
                r#"{"properties": {"a": {"type": "string"}, "b": {"type": "array"}, "null": {"type": "string"}, "111222333444555666777": {}}, "additionalProperties": false}"#,
            ),
            (
                "a.yaml",
                "a: !Ref Bucket\nb: !Join [\",\", [x]]\n~: empty\n",
            ),
            ("b.yaml", "a: !Ref {x: 1}\n"),
        ],
        &["--schema", "s.json", "a.yaml", "b.yaml"],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("b.yaml:1 /a:"), "{found:?}");
}
