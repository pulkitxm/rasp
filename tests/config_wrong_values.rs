use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Map, Value, json};

const MADE_UP: &str = "zz-made-up";

fn rasp(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_DAEMON", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = [output.stdout, output.stderr].concat();
    (
        output.status.code(),
        String::from_utf8_lossy(&said).into_owned(),
    )
}

#[derive(Clone)]
enum Step {
    Key(String),
    Item,
}

struct Keys<'s> {
    schema: &'s Value,
    seen: Vec<String>,
    found: Vec<(Vec<Step>, BTreeSet<String>)>,
    closed: Vec<Vec<Step>>,
}

impl<'s> Keys<'s> {
    fn shapes(&self, node: &'s Value) -> Vec<&'s Value> {
        if let Some(name) = node["$ref"].as_str() {
            let name = name.rsplit('/').next().unwrap();
            return self.shapes(&self.schema["$defs"][name]);
        }
        for joined in ["anyOf", "oneOf", "allOf"] {
            if let Some(parts) = node[joined].as_array() {
                let mut shapes: Vec<_> = parts.iter().flat_map(|part| self.shapes(part)).collect();
                if node.get("properties").is_some() {
                    shapes.push(node);
                }
                return shapes;
            }
        }
        vec![node]
    }

    fn kinds(shape: &Value) -> Vec<String> {
        let named = |kind: &Value| kind.as_str().unwrap_or("string").to_owned();
        match &shape["type"] {
            Value::Array(kinds) => kinds.iter().map(named).collect(),
            Value::Null if shape.get("enum").is_none() && shape.get("const").is_none() => {
                vec!["anything".to_owned()]
            }
            kind => vec![named(kind)],
        }
    }

    fn walk(&mut self, node: &'s Value, path: &[Step]) {
        if path.len() > 8 {
            return;
        }
        let shapes = self.shapes(node);
        let kinds = shapes.iter().flat_map(|shape| Self::kinds(shape)).collect();
        if !path.is_empty() {
            self.found.push((path.to_vec(), kinds));
        }
        for shape in shapes {
            let name = shape.to_string();
            if self.seen.iter().filter(|seen| **seen == name).count() > 1 {
                continue;
            }
            self.seen.push(name);
            if shape["additionalProperties"] == false {
                self.closed.push(path.to_vec());
            }
            for (key, value) in shape["properties"].as_object().into_iter().flatten() {
                self.walk(value, &[path, &[Step::Key(key.clone())]].concat());
            }
            if shape["additionalProperties"].is_object() {
                let name = ["pre-commit", "a"][usize::from(path.len() != 1)];
                let below = [path, &[Step::Key(name.to_owned())]].concat();
                self.walk(&shape["additionalProperties"], &below);
            }
            if shape["items"].is_object() {
                self.walk(&shape["items"], &[path, &[Step::Item]].concat());
            }
            drop(self.seen.pop());
        }
    }
}

fn placed(path: &[Step], value: Value) -> Value {
    path.iter().rev().fold(value, |inner, step| match step {
        Step::Item => json!([inner]),
        Step::Key(key) => Value::Object(Map::from_iter([(key.clone(), inner)])),
    })
}

fn shown(path: &[Step]) -> String {
    let steps = path.iter().map(|step| match step {
        Step::Key(key) => key.as_str(),
        Step::Item => "[]",
    });
    steps.collect::<Vec<_>>().join(".")
}

fn accepted(configs: &[(String, String)]) -> Vec<String> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let accepted = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            drop(scope.spawn(|| {
                let dir = tempfile::tempdir().unwrap();
                std::fs::create_dir_all(dir.path().join(".git")).unwrap();
                std::fs::write(dir.path().join("a.txt"), "a\n").unwrap();
                loop {
                    let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((name, config)) = configs.get(at) else {
                        return;
                    };
                    std::fs::write(dir.path().join("rasp.toml"), config).unwrap();
                    let (code, said) = rasp(dir.path(), &["check", "a.txt"]);
                    if code != Some(2)
                        || !said.contains("invalid config")
                        || said.contains("rasp schema")
                    {
                        accepted
                            .lock()
                            .unwrap()
                            .push(format!("{name}: {code:?} {said}"));
                    }
                }
            }));
        }
    });
    accepted.into_inner().unwrap()
}

#[test]
fn every_key_refuses_a_value_of_another_type_and_every_table_an_unknown_key() {
    let dir = tempfile::tempdir().unwrap();
    let (_, schema) = rasp(dir.path(), &["schema"]);
    let schema: Value = serde_json::from_str(&schema).unwrap();
    let mut keys = Keys {
        schema: &schema,
        seen: Vec::new(),
        found: Vec::new(),
        closed: Vec::new(),
    };
    keys.walk(&schema, &[]);
    let wrong = [
        ("string", json!(MADE_UP)),
        ("integer", json!(7)),
        ("boolean", json!(true)),
        ("array", json!([])),
        ("array", json!([[]])),
        ("object", json!({ MADE_UP: { MADE_UP: 1 } })),
    ];
    let mut configs = Vec::new();
    for (path, kinds) in &keys.found {
        let takes = |kind: &str| {
            kinds.contains(kind)
                || kinds.contains("anything")
                || kind == "integer" && kinds.contains("number")
        };
        let other = wrong.iter().filter(|(kind, _)| !takes(kind));
        for (_, value) in other {
            let config = toml::to_string(&placed(path, value.clone())).unwrap();
            configs.push((format!("{} = {value}", shown(path)), config));
        }
    }
    for path in &keys.closed {
        let unknown = placed(path, json!({ MADE_UP: 1 }));
        configs.push((
            format!("{}.{MADE_UP}", shown(path)),
            toml::to_string(&unknown).unwrap(),
        ));
    }
    configs.sort();
    configs.dedup();
    assert!(configs.len() > 500, "{} configs", configs.len());
    let accepted = accepted(&configs);
    assert!(accepted.is_empty(), "{}", accepted.join("\n"));
}

#[test]
fn a_value_that_may_have_two_shapes_is_refused_with_both() {
    for (config, place, said) in [
        (
            "[rules]\ntrailing-whitespace = \"loud\"",
            "[rules.trailing-whitespace]",
            "expected `off`, `warn` or `error`",
        ),
        (
            "[[overrides]]\nfiles = [\"a\"]\nrules = { trailing-whitespace = 3 }",
            "[overrides.rules.trailing-whitespace]",
            "expected `off`, `warn` or `error`",
        ),
        (
            "[tasks.a]\nrun = \"x\"\nworkspaces = 1",
            "[tasks.a.workspaces]",
            "a list of package names",
        ),
        (
            "[tasks.a]\nrun = \"x\"\ninputs = [1]",
            "[tasks.a.inputs]",
            "expected a string",
        ),
        (
            "[doctor]\npacks = [1]",
            "[doctor.packs]",
            "the name of a pack",
        ),
        (
            "[doctor.rules]\nno-debugger = [\"warn\"]",
            "[doctor.rules.no-debugger]",
            "expected one of the names",
        ),
        (
            "[hooks.commit-msg]\nconventional = 1",
            "[hooks.commit-msg.conventional]",
            "a table with the rules",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("rasp.toml"), config).unwrap();
        let (code, text) = rasp(dir.path(), &["check"]);
        assert_eq!(code, Some(2), "{text}");
        assert!(text.contains(place) && text.contains(said), "{text}");
        assert!(!text.contains("untagged"), "{text}");
        assert!(!text.contains("unit variant"), "{text}");
    }
}

#[test]
fn an_unknown_key_names_the_one_that_was_meant() {
    for (config, meant) in [
        ("[deadcode]\nentryy = []", "entry"),
        ("[spell]\nword = []", "words"),
        ("[fmt]\nprint-width = 80", "print_width"),
        ("[lint.javascript]\nrule = {}", "rules"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("rasp.toml"), config).unwrap();
        let (code, text) = rasp(dir.path(), &["check"]);
        assert_eq!(code, Some(2), "{text}");
        assert!(text.contains("unknown field"), "{text}");
        assert!(
            text.contains(&format!("(did you mean `{meant}`?)")),
            "{text}"
        );
    }
}

#[test]
fn a_rule_of_another_table_is_told_where_it_belongs() {
    for (rule, place) in [
        ("ruff/F401", "[lint.python] in rasp.toml"),
        (
            "oxlint/eslint/no-var",
            "[lint.javascript.rules] in rasp.toml",
        ),
        ("no-debugger", "[lint.javascript.rules] in rasp.toml"),
        ("biome/use-while", "[lint.javascript.rules] in rasp.toml"),
        (
            "typescript/no-explicit-any",
            "[lint.javascript.rules] in rasp.toml",
        ),
    ] {
        let project = tempfile::tempdir().unwrap();
        let settings = format!("[rules]\n\"{rule}\" = \"off\"\n");
        std::fs::write(project.path().join("rasp.toml"), settings).unwrap();
        for args in [&["check"][..], &["schema", "validate"]] {
            let (code, said) = rasp(project.path(), args);
            assert_ne!(code, Some(0), "{rule} {args:?}: {said}");
            assert!(
                said.contains(&format!("rule `{rule}` in [rules] does not belong there"))
                    && said.contains(place),
                "{rule} {args:?}: {said}"
            );
        }
    }
}

fn said_in(folder: &Path, command: &[&str]) -> String {
    let (code, text) = rasp(folder, command);
    assert_eq!(code, Some(2), "{text}");
    text.replace('\\', "/")
}

#[test]
fn a_wrong_setting_is_named_with_its_file_and_line() {
    for (config, line) in [
        ("preset = \"strict\"\n\nnope = 1\n", 3),
        ("[fmt]\nsemi = true\nprint-width = 80\n", 3),
        ("[fmt]\ntab_width = 2\nsemi = \"no\"\n", 3),
        ("[rules]\nno-em-dash = \"off\"\nmax-line = \"warn\"\n", 3),
        ("[rules]\nno-em-dash = \"off\"\nsecrets = \"loud\"\n", 3),
        (
            "[[overrides]]\nfiles = [\"a\"]\n\n[overrides.rules]\ntodo-comment = \"off\"\n",
            5,
        ),
        (
            "[[overrides]]\nfiles = [\"a\"]\nrules = {}\n\n[[overrides]]\nfile = [\"b\"]\n",
            6,
        ),
        ("[tasks.a]\nrun = \"x\"\n\n[tasks.b]\nruns = \"x\"\n", 5),
        ("[loc]\n\n[[fmt]]\nsemi = true\n", 3),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("rasp.toml"), config).unwrap();
        let text = said_in(dir.path(), &["check"]);
        assert!(
            text.contains(&format!("/rasp.toml:{line}: ")),
            "{config}\n{text}"
        );
    }
}

#[test]
fn a_line_that_is_not_certain_is_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let config = "[[overrides]]\nfiles = [\"a\"]\nrules = { secrets = \"off\" }\n\n[[overrides]]\nfiles = [\"b\"]\nrules = { secrets = 3 }\n";
    std::fs::write(dir.path().join("rasp.toml"), config).unwrap();
    let text = said_in(dir.path(), &["check"]);
    assert!(text.contains("/rasp.toml: "), "{text}");
}

#[test]
fn a_wrong_setting_further_up_is_named_where_it_stands() {
    let dir = tempfile::tempdir().unwrap();
    let inner = dir.path().join("packages/api");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join("rasp.toml"), "[fmt]\n\nprint-width = 80\n").unwrap();
    std::fs::write(inner.join("rasp.toml"), "[fmt]\nsemi = false\n").unwrap();
    let text = said_in(&inner, &["check"]);
    assert!(text.contains("/rasp.toml:3: "), "{text}");
    assert!(!text.contains("packages/api/rasp.toml"), "{text}");
}

#[test]
fn a_right_override_is_not_blamed_for_a_wrong_one_further_up() {
    let dir = tempfile::tempdir().unwrap();
    let inner = dir.path().join("packages/api");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let with =
        |level: &str| format!("[[overrides]]\nfiles = [\"a\"]\nrules = {{ secrets = {level} }}\n");
    std::fs::write(inner.join("rasp.toml"), with("\"off\"")).unwrap();
    for wrong in ["3", "\"loud\"", "{ level = \"loud\" }"] {
        std::fs::write(dir.path().join("rasp.toml"), with(wrong)).unwrap();
        let text = said_in(&inner, &["check"]);
        assert!(text.contains("/rasp.toml:3: "), "{wrong}: {text}");
        assert!(!text.contains("packages/api/rasp.toml"), "{wrong}: {text}");
    }
    let two = format!("{}\n{}", with("\"off\""), with("3"));
    std::fs::write(dir.path().join("rasp.toml"), two).unwrap();
    let text = said_in(&inner, &["check"]);
    assert!(text.contains("/rasp.toml: "), "{text}");
    assert!(!text.contains("packages/api/rasp.toml"), "{text}");
    std::fs::write(dir.path().join("rasp.toml"), with("{ lvel = \"error\" }")).unwrap();
    let text = said_in(&inner, &["check"]);
    assert!(text.contains("/rasp.toml:3: unknown option"), "{text}");
    assert!(!text.contains("packages/api/rasp.toml"), "{text}");
}

#[test]
fn a_table_that_one_command_reads_names_the_line_too() {
    for (config, command, line) in [
        ("[env]\n\nexampel = \"a\"\n", &["env", "check"][..], 3),
        (
            "[hooks.pre-commit]\n\nparalel = true\n",
            &["hooks", "list"],
            3,
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let git = Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status();
        assert!(git.unwrap().success());
        std::fs::write(dir.path().join("rasp.toml"), config).unwrap();
        let text = said_in(dir.path(), command);
        assert!(
            text.contains(&format!("/rasp.toml:{line}: ")),
            "{config}\n{text}"
        );
    }
}
