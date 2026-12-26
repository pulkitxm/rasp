use std::process::Command;

fn validate(files: &[(&str, &str)], arguments: &[&str]) -> Vec<String> {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join(".git")).unwrap();
    for (path, content) in files {
        let path = folder.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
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

#[test]
fn a_finding_names_the_line_of_its_own_list_item() {
    let schema =
        r#"{"properties": {"items": {"items": {"properties": {"port": {"type": "integer"}}}}}}"#;
    let json = "{\n  \"items\": [\n    {\"port\": 1},\n    {\"name\": \"port\", \"port\": 2},\n    {\n      \"name\": \"c\",\n      \"port\": \"x\"\n    }\n  ]\n}\n";
    let yaml = "items:\n  - port: 1\n  - name: b\n    port: 2\n  -\n    note: \"port: 5\"\n    port: x\n  - {name: d, port: y}\n---\nitems:\n  - port: 3\n  - port: z\n";
    let found = validate(
        &[("s.json", schema), ("a.json", json), ("a.yaml", yaml)],
        &["--schema", "s.json", "a.json", "a.yaml"],
    );
    let places: Vec<&str> = found
        .iter()
        .map(|found| found.split(": ").next().unwrap())
        .collect();
    assert_eq!(
        places,
        [
            "a.json:7 /items/2/port",
            "a.yaml:7 /items/2/port",
            "a.yaml:8 /items/3/port",
            "a.yaml:12 /items/1/port"
        ],
        "{found:?}"
    );
}

#[test]
fn only_the_schema_key_at_the_top_names_the_schema() {
    let strict = r#"{"properties": {"$schema": {}, "a": {"type": "integer"}}, "additionalProperties": false}"#;
    let found = validate(
        &[
            ("s.json", strict),
            ("one.json", "{\"a\": \"x\", \"$schema\": \"./s.json\"}\n"),
            (
                "nested.json",
                "{\n  \"config\": {\n    \"$schema\": \"./s.json\",\n    \"b\": 1\n  }\n}\n",
            ),
            (
                "nested.toml",
                "name = \"x\"\n[config]\n\"$schema\" = \"./s.json\"\n",
            ),
        ],
        &[],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("one.json:1 /a:"), "{found:?}");
}

#[test]
fn a_schema_may_ask_for_the_schema_key() {
    let asks = r#"{"required": ["$schema", "a"], "properties": {"$schema": {"const": "./asks.json"}, "a": {}}, "additionalProperties": false}"#;
    let strict = r#"{"properties": {"a": {"type": "integer"}}, "additionalProperties": false}"#;
    let found = validate(
        &[
            ("asks.json", asks),
            ("strict.json", strict),
            (
                "good.json",
                "{\n  \"$schema\": \"./asks.json\",\n  \"a\": 1\n}\n",
            ),
            ("bad.json", "{\n  \"$schema\": \"./asks.json\"\n}\n"),
            (
                "kept.json",
                "{\n  \"$schema\": \"./strict.json\",\n  \"a\": 1\n}\n",
            ),
            ("kept.yaml", "$schema: ./strict.json\na: 1\n"),
        ],
        &[],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("bad.json:1 ") && found[0].contains("\"a\" is a required property"),
        "{found:?}"
    );
}

#[test]
fn the_keywords_beside_a_reference_count() {
    let schema = r##"{
  "$schema": "http://json-schema.org/draft-07/schema#",
  "definitions": {
    "Map<string[]>": {"type": "object"},
    "event": {"type": "object"}
  },
  "properties": {
    "on": {"$ref": "#/definitions/event", "properties": {"types": {"type": "array"}}, "description": "x"},
    "$ref": {"type": "string"},
    "map": {"$ref": "#/definitions/Map<string[]>"},
    "sample": {"default": {"$ref": "x", "type": "y"}, "const": {"$ref": "x", "type": "y"}}
  }
}"##;
    let found = validate(
        &[
            ("s.json", schema),
            (
                "a.json",
                "{\n  \"on\": {\"types\": 1},\n  \"$ref\": \"x\",\n  \"map\": {},\n  \"sample\": {\"$ref\": \"x\", \"type\": \"y\"}\n}\n",
            ),
            ("b.json", "{\n  \"map\": 1\n}\n"),
        ],
        &["--schema", "s.json", "a.json", "b.json"],
    );
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].starts_with("a.json:2 /on/types:"), "{found:?}");
    assert!(found[1].starts_with("b.json:2 /map:"), "{found:?}");
}

#[test]
fn the_content_of_a_string_is_a_note() {
    let schema = r#"{
  "$schema": "http://json-schema.org/draft-07/schema#",
  "properties": {
    "options": {"type": "string", "contentMediaType": "application/json"},
    "data": {"type": "string", "contentEncoding": "base64"}
  }
}"#;
    let found = validate(
        &[
            ("s.json", schema),
            ("a.json", "{\"options\": \"\", \"data\": \"no base64!\"}\n"),
            ("b.json", "{\"options\": 1}\n"),
        ],
        &["--schema", "s.json", "a.json", "b.json"],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("b.json:1 /options:"), "{found:?}");
}

#[test]
fn a_star_in_a_catalog_stays_in_its_folder() {
    let catalog = r#"{"schemas": [{"name": "Site", "url": "SCHEMA", "fileMatch": ["admin/config*.yml", "**/deep/**/x.json"]}]}"#;
    let folder = tempfile::tempdir().unwrap();
    let schema = folder.path().join("s.json");
    std::fs::write(&schema, r#"{"required": ["backend"]}"#).unwrap();
    let catalog = catalog.replace("SCHEMA", &schema.to_string_lossy().replace('\\', "/"));
    let found = validate(
        &[
            ("catalog.json", &catalog),
            ("rasp.toml", "[schema]\ncatalog = \"catalog.json\"\n"),
            ("admin/config.yml", "a: 1\n"),
            ("admin/config/locales/de.yml", "de: {}\n"),
            ("a/deep/b/c/x.json", "{}\n"),
        ],
        &[],
    );
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].starts_with("a/deep/b/c/x.json:"), "{found:?}");
    assert!(found[1].starts_with("admin/config.yml:"), "{found:?}");
}

#[test]
fn a_regex_is_read_as_a_script_reads_it() {
    let found = validate(
        &[
            ("s.json", r#"{"items": {"format": "regex"}}"#),
            (
                "a.json",
                r#"["{|}", "^{{.*}}$", "a{2,3}b{4}", "[\\w-.]", "\\d{,3}", "x]", "a{", "[{]", "{é}", "(", "a{2", "[a", "x{2,1}"]"#,
            ),
        ],
        &["--schema", "s.json", "a.json"],
    );
    let places: Vec<&str> = found
        .iter()
        .map(|found| found.split(": ").next().unwrap())
        .collect();
    assert_eq!(
        places,
        ["a.json:1 /11", "a.json:1 /12", "a.json:1 /9"],
        "{found:?}"
    );
}

#[test]
fn a_yaml_file_without_any_text_has_nothing_to_check() {
    let schema = r#"{"type": "object", "required": ["a"]}"#;
    let found = validate(
        &[
            ("s.json", schema),
            ("empty.yaml", ""),
            ("blank.yaml", "\n \n"),
            ("null.yaml", "---\n"),
            ("other.yaml", "b: 1\n"),
        ],
        &[
            "--schema",
            "s.json",
            "empty.yaml",
            "blank.yaml",
            "null.yaml",
            "other.yaml",
        ],
    );
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].starts_with("null.yaml:"), "{found:?}");
    assert!(found[1].starts_with("other.yaml:"), "{found:?}");
}
