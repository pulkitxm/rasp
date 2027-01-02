use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::Command;

const RASP: &str = env!("CARGO_BIN_EXE_rasp");

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

struct Report {
    code: Option<i32>,
    found: Vec<String>,
    all: serde_json::Value,
    err: String,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("shop");
        std::fs::create_dir_all(&root).unwrap();
        let project = Self { _dir: dir, root };
        project.git(&["init", "-q"]);
        for (path, text) in files {
            project.write(path, text);
        }
        project
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn git(&self, args: &[&str]) {
        let status = Command::new("git")
            .args(["-c", "user.name=shop", "-c", "user.email=shop@example.com"])
            .args(args)
            .current_dir(&self.root)
            .status()
            .unwrap();
        assert!(status.success(), "{args:?}");
    }

    fn run(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let output = Command::new(RASP)
            .args(args)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env("XDG_CACHE_HOME", self.root.with_file_name("cache"))
            .env_remove("GIT_DIR")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    }

    fn lint(&self, args: &[&str]) -> Report {
        let mut whole = vec!["lint", "--format", "json"];
        whole.extend(args);
        let (code, out, err) = self.run(&whole);
        let all: serde_json::Value =
            serde_json::from_str(&out).unwrap_or_else(|error| panic!("{error}: {out}{err}"));
        let found = all["diagnostics"].as_array().unwrap().iter().map(|item| {
            let text = |key: &str| item[key].as_str().unwrap().to_owned();
            format!(
                "{}:{}:{} {}",
                text("path"),
                item["line"],
                item["column"],
                text("rule").trim_start_matches("yaml/")
            )
        });
        Report {
            code,
            found: found.collect(),
            all,
            err,
        }
    }
}

fn places(text: &str) -> Vec<String> {
    places_with("", text)
}

fn places_with(table: &str, text: &str) -> Vec<String> {
    let shop = Project::new(&[("rasp.toml", table), ("a.yaml", text)]);
    let report = shop.lint(&[]);
    assert_eq!(
        report.code,
        Some(i32::from(!report.found.is_empty())),
        "{}",
        report.err
    );
    let places = report.found.iter();
    places
        .map(|place| place.trim_start_matches("a.yaml:").to_owned())
        .collect()
}

#[test]
fn the_same_key_twice_in_a_mapping_is_an_error() {
    let shop = Project::new(&[("shop.yaml", "price: 1\ncolor: red\nprice: 2\n")]);
    let (code, out, err) = shop.run(&["lint"]);
    assert_eq!(code, Some(1), "{out}{err}");
    for part in [
        "shop.yaml",
        "3:1",
        "duplicate key `price`, already set on line 1",
        "yaml/duplicate-keys",
    ] {
        assert!(out.contains(part), "{part}: {out}{err}");
    }
}

#[test]
fn keys_are_compared_as_yaml_reads_them() {
    for (text, expected) in [
        ("a: 1\n\"a\": 2\n", &["2:1 duplicate-keys"][..]),
        ("'it''s': 1\n\"it's\": 2\n", &["2:1 duplicate-keys"]),
        ("\"\\x61\": 1\na: 2\n", &["2:1 duplicate-keys"]),
        ("? a\n: 1\na: 2\n", &["3:1 duplicate-keys"]),
        ("!!str a: 1\na: 2\n", &["2:1 duplicate-keys"]),
        ("&x a: 1\n*x : 2\n", &["2:1 duplicate-keys"]),
        ("a: {b: 1, c: 2, b: 3}\n", &["1:17 duplicate-keys"]),
        ("[a, b]: 1\n[a, b]: 2\n", &["2:1 duplicate-keys"]),
        ("list:\n  - a: 1\n    a: 2\n", &["3:5 duplicate-keys"]),
        (
            "a: 1\na: 2\na: 3\n",
            &["2:1 duplicate-keys", "3:1 duplicate-keys"],
        ),
        ("a: 1\r\nb: 1\r\na: 2\r\n", &["3:1 duplicate-keys"]),
        ("\u{feff}a: 1\na: 2\n", &["2:1 duplicate-keys"]),
        ("\u{feff}{a: 1, a: 2}\n", &["1:8 duplicate-keys"]),
        ("é: {ü: 1, ü: 2}\n", &["1:11 duplicate-keys"]),
        ("--- {a: 1}\n---\na: 1\na: 2\n", &["4:1 duplicate-keys"]),
        ("x: &a\n  b: 1\n  b: 2\ny: *a\n", &["3:3 duplicate-keys"]),
    ] {
        assert_eq!(places(text), expected, "{text}");
    }
}

#[test]
fn different_keys_are_never_called_equal() {
    for text in [
        "a: 1\nA: 2\n",
        "1: a\n\"1\": b\n",
        "on: a\n\"on\": b\n",
        "null: a\n\"null\": b\n",
        "!x a: 1\n!y a: 2\n",
        "a: 1\n---\na: 2\n",
        "a: {b: 1}\nc: {b: 1}\n",
        "- a: 1\n- a: 2\n",
        "[a: 1, a: 2]\n",
        "base: &base {a: 1}\nnext: {<<: *base, a: 2}\n",
        "a: &a {x: 1}\nb: &b {y: 1}\nc:\n  <<: *a\n  <<: *b\n",
        "text: |\n  a: 1\n  a: 2\n",
        "# a: 1\na: 2\n",
        "{}\n",
        "",
        "# nothing\n",
        "<%= name %>: 1\n<%= name %>: 2\n",
        "${{ if a }}:\n  b: 1\n${{ if a }}:\n  b: 2\n",
    ] {
        assert_eq!(places(text), [""; 0], "{text}");
    }
}

#[test]
fn several_merge_keys_are_duplicates_when_the_option_asks_for_it() {
    let text = "a: &a {x: 1}\nb: &b {y: 1}\nc:\n  <<: *a\n  <<: *b\n";
    let table = "[lint.yaml.rules]\nduplicate-keys = { merge_keys = true }\n";
    assert_eq!(places_with(table, text), ["5:3 duplicate-keys"]);
}

#[test]
fn a_template_is_not_plain_yaml_and_has_no_findings() {
    let shop = Project::new(&[
        ("chart/Chart.yaml", "name: shop\n"),
        (
            "chart/templates/a.yaml",
            "a: 1\n# {{ if .Values.big }}\na: {{ .Values.a }}\n",
        ),
        ("chart/templates/plain.yaml", "a: 1\na: 2\n"),
        (
            "jinja.yaml",
            "{% if big %}\na: 1\n{% else %}\na: 2\n{% endif %}\n",
        ),
        (
            "hidden.yaml",
            "# {% if big %}\na: 1\n# {% else %}\na: 2\n# {% endif %}\n",
        ),
        ("go.yaml", "a: {{ .a }}\nb: 1\nb: 2\n"),
        (
            "erb.yaml",
            "<% if big %>\na: 1\n<% else %>\na: 2\n<% end %>\n",
        ),
        (
            "ansible.yaml",
            "- name: \"{{ item }}\"\n  when: a\n  when: b\n",
        ),
    ]);
    let report = shop.lint(&[]);
    assert_eq!(
        report.found,
        [
            "ansible.yaml:3:3 duplicate-keys",
            "chart/templates/plain.yaml:2:1 duplicate-keys",
        ],
        "{}",
        report.err
    );
    let skipped: Vec<(&str, &str)> = report.all["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| {
            (
                file["path"].as_str().unwrap(),
                file["reason"].as_str().unwrap(),
            )
        })
        .collect();
    let why = "template, not plain YAML";
    assert_eq!(
        skipped,
        [
            ("chart/templates/a.yaml", why),
            ("erb.yaml", why),
            ("go.yaml", why),
            ("hidden.yaml", why),
            ("jinja.yaml", why),
        ]
    );
}

#[test]
fn what_rasp_fmt_writes_passes_the_layout_rules() {
    let config = r#"[lint.yaml.rules]
braces = { max_spaces_inside = 1 }
brackets = "error"
colons = "error"
commas = "error"
comments = { min_spaces_from_content = 1 }
comments-indentation = "error"
empty-lines = "error"
hyphens = "error"
indentation = { spaces = 2, indent_sequences = "consistent" }
new-line-at-end-of-file = "error"
new-lines = "error"
trailing-spaces = "error"
"#;
    let text = "\n\na:   1    # tea\nb: {c: 1,d:   2}  # milk\ne: [ 1,2 ,3 ]\nf:\n    -   g: 1   \n        h: {}  # no\n    # bread\n    -   i\n\n\n\n\nj: >\n    text\nk: {\n  l: 1,\n  m: [ ]\n  }\n\n\n\n";
    let shop = Project::new(&[("rasp.toml", config), ("a.yaml", text)]);
    assert!(shop.lint(&[]).found.len() > 15);
    let (code, _, err) = shop.run(&["fmt"]);
    assert_eq!(code, Some(0), "{err}");
    let report = shop.lint(&[]);
    assert_eq!(report.found, [""; 0], "{}", report.err);

    for (name, value) in [("max_spaces_inside", "0"), ("min_spaces_from_content", "2")] {
        let other = config.replace(&format!("{name} = 1"), &format!("{name} = {value}"));
        shop.write("rasp.toml", &other);
        assert!(!shop.lint(&[]).found.is_empty(), "{name}");
    }
}

#[test]
fn a_broken_file_with_marks_in_its_texts_is_no_template() {
    let action = "name: shop\nruns:\n  using: composite\n  steps:\n    - run: echo ${{ inputs.name }}\n      shell: \"bash\n";
    let shop = Project::new(&[
        ("action.yml", action),
        ("play.yml", "- hosts: \"{{ shop }}\"\n  tasks: [1, 2\n"),
        ("jinja.yml", "- hosts: {{ shop }}/a\n  tasks: [1, 2\n"),
    ]);
    let report = shop.lint(&[]);
    assert_eq!(
        report.found,
        ["action.yml:6:14 syntax", "play.yml:3:1 syntax"],
        "{}",
        report.err
    );
    assert_eq!(report.all["skipped"].as_array().unwrap().len(), 1);
}

#[test]
fn a_text_that_other_programs_read_is_a_warning() {
    for (text, level) in [
        ("- args: [\n  \"a\"\n]\n", "warn"),
        ("a:\n  b: \"one\ntwo\"\n", "warn"),
        ("a: [1, 2\n", "error"),
        ("a: b: c\n", "error"),
    ] {
        let report = Project::new(&[("a.yaml", text)]).lint(&[]);
        let found = report.all["diagnostics"].as_array().unwrap();
        assert_eq!(found.len(), 1, "{text}");
        assert_eq!(found[0]["rule"], "yaml/syntax", "{text}");
        assert_eq!(found[0]["severity"], level, "{text}");
    }
}

#[test]
fn a_file_that_is_not_yaml_is_an_error_with_its_place() {
    for (text, expected) in [
        ("a: b: c\n", "1:5 syntax"),
        ("a: [1, 2\n", "2:1 syntax"),
        ("a: *b\n", "1:4 syntax"),
        ("a: 1\n\0\n", "2:1 syntax"),
        ("a: !e!x b\n", "1:4 syntax"),
        ("a: \"b\n", "1:4 syntax"),
        ("a:\n\t- b\n", "2:2 syntax"),
    ] {
        assert_eq!(places(text), [expected], "{text}");
    }
    assert_eq!(
        places("%TAG !e! tag:example.com,2000:\n---\na: !e!x b\n"),
        [""; 0]
    );
}

#[test]
fn a_comment_silences_a_line() {
    for comment in ["rasp-ignore", "rasp-ignore yaml/duplicate-keys"] {
        assert_eq!(places(&format!("a: 1\na: 2 # {comment}\n")), [""; 0]);
    }
    assert_eq!(
        places("a: 1\n# rasp-ignore-next-line yaml/duplicate-keys\na: 2\na: 3\n"),
        ["4:1 duplicate-keys"]
    );
    assert_eq!(
        places("a: 1\na: 2 # rasp-ignore yaml/no-anchors\n"),
        ["2:1 duplicate-keys"]
    );
}

#[test]
fn rules_are_switched_in_the_table_and_by_path() {
    let text = "a: &x 1\na: *x\n";
    for (table, expected) in [
        ("", &["2:1 duplicate-keys"][..]),
        ("[lint.yaml.rules]\nduplicate-keys = \"off\"\n", &[]),
        ("[rules]\nyaml = \"off\"\n", &[]),
        ("[rules]\n\"yaml/duplicate-keys\" = \"off\"\n", &[]),
        (
            "[lint.yaml.rules]\nno-anchors = \"error\"\nno-aliases = {}\n",
            &["1:4 no-anchors", "2:1 duplicate-keys", "2:4 no-aliases"],
        ),
        (
            "[rules]\n\"yaml/no-anchors\" = \"error\"\n",
            &["1:4 no-anchors", "2:1 duplicate-keys"],
        ),
        (
            "[[overrides]]\nfiles = [\"b.yaml\"]\nrules = { \"yaml/no-anchors\" = \"error\" }\n",
            &["2:1 duplicate-keys"],
        ),
        (
            "[[overrides]]\nfiles = [\"a.yaml\"]\nrules = { \"yaml/no-anchors\" = \"error\", \"yaml/duplicate-keys\" = \"off\" }\n",
            &["1:4 no-anchors"],
        ),
        ("[lint.yaml]\nexclude = [\"a.*\"]\n", &[]),
    ] {
        assert_eq!(places_with(table, text), expected, "{table}");
    }
    let shop = Project::new(&[
        (
            "rasp.toml",
            "[lint.yaml.rules]\nduplicate-keys = \"warn\"\n",
        ),
        ("a.yaml", text),
    ]);
    let report = shop.lint(&[]);
    assert_eq!(report.all["diagnostics"][0]["severity"], "warn");
    assert_eq!(report.code, Some(0), "{}", report.err);
}

#[test]
fn a_file_is_not_read_when_every_rule_is_off() {
    let reason = |table: &str| {
        let shop = Project::new(&[("rasp.toml", table)]);
        std::fs::write(shop.root.join("a.yaml"), b"a: \xff\n").unwrap();
        let report = shop.lint(&[]);
        assert_eq!(report.found, [""; 0], "{table}");
        let skipped = report.all["skipped"].as_array().unwrap();
        let of_it = skipped.iter().find(|file| file["path"] == "a.yaml");
        of_it.unwrap()["reason"].as_str().unwrap().to_owned()
    };
    let off = "turned off in the config";
    for (table, expected) in [
        ("", "not UTF-8 text"),
        (
            "[rules]\n\"yaml/syntax\" = \"off\"\n\"yaml/duplicate-keys\" = \"off\"\n",
            off,
        ),
        (
            "[lint.yaml.rules]\nsyntax = \"off\"\nduplicate-keys = \"off\"\n",
            off,
        ),
        (
            "[lint.yaml.rules]\nsyntax = \"off\"\nduplicate-keys = \"off\"\ntruthy = \"warn\"\n",
            "not UTF-8 text",
        ),
        (
            "[lint.yaml.rules]\nsyntax = \"off\"\nduplicate-keys = \"off\"\n\n[[overrides]]\nfiles = [\"a.yaml\"]\nrules = { \"yaml/syntax\" = \"error\" }\n",
            "not UTF-8 text",
        ),
    ] {
        assert_eq!(reason(table), expected, "{table}");
    }
}

#[test]
fn wrong_settings_are_refused() {
    for (table, expected) in [
        (
            "[lint.yaml.rules]\nduplicate-key = \"error\"\n",
            "duplicate-key",
        ),
        ("[lint.yaml.rules]\nsyntax = { max = 3 }\n", "max"),
        (
            "[lint.yaml.rules]\nsyntax = true\n",
            "lint.yaml.rules.syntax",
        ),
        (
            "[rules]\n\"yaml/duplicate-key\" = \"error\"\n",
            "did you mean `yaml/duplicate-keys`?",
        ),
    ] {
        let shop = Project::new(&[("rasp.toml", table), ("a.yaml", "a: 1\n")]);
        let (code, out, err) = shop.run(&["lint"]);
        assert_eq!(code, Some(2), "{out}{err}");
        assert!(err.contains(expected), "{table}: {err}");
    }
}

#[test]
fn a_strict_file_has_one_document_and_no_surprises() {
    let table = "[lint.yaml.rules]\nno-anchors = \"error\"\nno-aliases = \"error\"\none-document = \"error\"\nunknown-tags = { allow = [\"!Ref\"] }\nunknown-directives = \"error\"\n";
    for (text, expected) in [
        ("a: 1\n", &[][..]),
        ("---\na: 1\n...\n", &[]),
        ("%YAML 1.2\n---\na: !!int 1\nb: !Ref c\n", &[]),
        ("a: 1\n---\nb: 2\n---\nc: 3\n", &["2:1 one-document"]),
        ("", &["1:1 one-document"]),
        ("# nothing\n", &["1:1 one-document"]),
        ("a: !Sub b\n", &["1:4 unknown-tags"]),
        ("a: !!money b\n", &["1:4 unknown-tags"]),
        ("a: !!int b\n", &["1:4 unknown-tags"]),
        ("a: !!map [1]\n", &["1:4 unknown-tags"]),
        ("a: !!str 1\nb: !!bool true\nc: !!set {d}\n", &[]),
        (
            "%TAG !! tag:example.com,2027:\n---\na: !!int 1\n",
            &["3:4 unknown-tags"],
        ),
        ("%TAG !y! tag:yaml.org,2002:\n---\na: !y!int 1\n", &[]),
        ("%YAML 1.2 b\n---\na: 1\n", &["1:1 unknown-directives"]),
        ("%YAML 1.3\n---\na: 1\n", &["1:1 unknown-directives"]),
        ("%SHOP open\n---\na: 1\n", &["1:1 unknown-directives"]),
        ("a: &b [1]\nc: *b\n", &["1:4 no-anchors", "2:4 no-aliases"]),
    ] {
        assert_eq!(places_with(table, text), expected, "{text}");
    }
}

#[test]
fn a_workflow_has_each_problem_once() {
    let head = "on: push\njobs:\n  ship:\n    runs-on: ubuntu-latest\n";
    let twice = format!("{head}    steps:\n      - run: a\n        run: b\n");
    let shop = Project::new(&[
        (".github/workflows/twice.yml", twice.as_str()),
        (".github/workflows/broken.yml", "on: push: 1\n"),
        (
            "rasp.toml",
            "[lint.yaml.rules]\none-document = \"error\"\nno-anchors = \"error\"\n",
        ),
        (
            ".github/workflows/anchor.yml",
            &format!("{head}    env: &all\n      A: b\n    steps:\n      - run: echo hi\n"),
        ),
    ]);
    let report = shop.lint(&[]);
    assert_eq!(
        report.found,
        [
            ".github/workflows/anchor.yml:5:10 actionlint/syntax-check",
            ".github/workflows/anchor.yml:5:10 no-anchors",
            ".github/workflows/broken.yml:0:8 actionlint/syntax-check",
            ".github/workflows/twice.yml:7:9 actionlint/syntax-check",
        ],
        "{}",
        report.err
    );
    shop.write("rasp.toml", "[rules]\nactionlint = \"off\"\n");
    assert_eq!(
        shop.lint(&[]).found,
        [
            ".github/workflows/broken.yml:1:9 syntax",
            ".github/workflows/twice.yml:7:9 duplicate-keys",
        ]
    );
}

#[test]
fn every_output_format_names_the_place() {
    let shop = Project::new(&[("a.yaml", "a: 1\na: 2\n")]);
    for format in [
        "full", "json", "sarif", "junit", "gitlab", "github", "concise", "unix", "pylint",
    ] {
        let (code, out, err) = shop.run(&["lint", "--format", format]);
        assert_eq!(code, Some(1), "{format}: {out}{err}");
        for part in ["a.yaml", "2", "yaml/duplicate-keys"] {
            assert!(out.contains(part), "{format} {part}: {out}{err}");
        }
    }
}

#[test]
fn staged_and_changed_files_are_checked_alone() {
    let twice = "a: 1\na: 2\n";
    let shop = Project::new(&[("old.yaml", twice), ("next.yaml", "a: 1\n")]);
    shop.git(&["add", "."]);
    shop.git(&["commit", "-q", "-m", "start"]);
    shop.write("next.yaml", twice);
    assert_eq!(
        shop.lint(&["--changed"]).found,
        ["next.yaml:2:1 duplicate-keys"]
    );
    shop.git(&["add", "next.yaml"]);
    assert_eq!(
        shop.lint(&["--staged"]).found,
        ["next.yaml:2:1 duplicate-keys"]
    );
}

#[test]
fn kept_results_follow_the_file_and_the_settings() {
    let shop = Project::new(&[("a.yaml", "a: &b 1\na: 2\n"), ("b.yaml", "a: 1\n")]);
    let first = ["a.yaml:2:1 duplicate-keys"];
    assert_eq!(shop.lint(&[]).found, first);
    assert_eq!(shop.lint(&[]).found, first);
    shop.write("rasp.toml", "[lint.yaml.rules]\nno-anchors = \"error\"\n");
    assert_eq!(
        shop.lint(&[]).found,
        ["a.yaml:1:4 no-anchors", "a.yaml:2:1 duplicate-keys"]
    );
    shop.write("rasp.toml", "");
    shop.write("a.yaml", "a: 1\n");
    shop.write("b.yaml", "a: 1\nb: 2\nb: 3\n");
    assert_eq!(shop.lint(&[]).found, ["b.yaml:3:1 duplicate-keys"]);
}

#[test]
fn layout_rules_follow_their_options_together() {
    let table = "[lint.yaml.rules]
braces = { max_spaces_inside = 1 }
brackets = { max_spaces_inside = 1 }
indentation = { spaces = 2, indent_sequences = \"consistent\" }
truthy = { check_keys = false }
document-start = \"off\"
line-length = \"off\"
";
    let long = "word ".repeat(40);
    let clean = format!(
        "on: push\na: {{ b: 1 }}\nc: {{b: 1}}\nd: [ 1, 2 ]\ne: [1, 2]\nf:\n  - 1\ng:\n  - h:\n      i: 1\nj: {}\n",
        long.trim_end()
    );
    assert_eq!(places_with(table, &clean), [""; 0]);
    let wrong = "a: {  b: 1 }\nc: [ 1  ]\nd: yes\ne:\n  - 1\nf:\n- 1\ng:\n   h: 1\n";
    assert_eq!(
        places_with(table, wrong),
        [
            "1:6 braces",
            "2:8 brackets",
            "3:4 truthy",
            "7:1 indentation",
            "9:4 indentation",
        ]
    );
}

#[test]
fn lines_may_end_with_a_lone_return() {
    let config = "[lint.yaml]\nrules = { colons = \"error\", hyphens = \"error\" }\n";
    let text = "a: 1\rb:\r  - 2\r  -\r    c: 3\r";
    let shop = Project::new(&[("rasp.toml", config), ("a.yaml", text)]);
    assert_eq!(shop.lint(&[]).found, [""; 0]);
}

#[test]
fn deep_and_large_files_end_with_an_answer() {
    let deep = format!("a: {}{}\n", "[".repeat(100_000), "]".repeat(100_000));
    let mut large = String::new();
    for number in 0..200_000 {
        writeln!(large, "key{number}: {{name: shop, size: {number}}}").unwrap();
    }
    large.push_str("key7: again\n");
    let shop = Project::new(&[("deep.yaml", &deep), ("large.yaml", &large)]);
    let report = shop.lint(&[]);
    assert_eq!(report.found, ["large.yaml:200001:1 duplicate-keys"]);
    let skipped = report.all["skipped"].as_array().unwrap();
    assert!(
        skipped.iter().any(|file| {
            let reason = file["reason"].as_str().unwrap();
            file["path"] == "deep.yaml" && reason.contains("250 levels deep")
        }),
        "{skipped:?}"
    );
}

#[test]
fn lock_files_are_left_alone() {
    let shop = Project::new(&[("pnpm-lock.yaml", "a: 1\na: 2\n"), ("a.yaml", "a: 1\n")]);
    assert_eq!(shop.lint(&[]).found, [""; 0]);
}

#[test]
fn every_shape_of_nested_yaml_ends_with_a_reason() {
    let shapes = [
        ("[", "]"),
        ("{a: ", "}"),
        ("[a: ", "]"),
        ("- ", ""),
        ("? ", ""),
        (": ", ""),
    ];
    for (open, close) in shapes {
        for levels in [120, 240, 260, 2_000, 100_000] {
            let text = format!("{}a{}\n", open.repeat(levels), close.repeat(levels));
            let report = Project::new(&[("a.yaml", &text)]).lint(&[]);
            assert_eq!(report.code, Some(0), "{open:?} {levels}: {}", report.err);
            let is_skipped = report.all["skipped"].as_array().unwrap().len() == 1;
            if levels > 250 {
                assert!(is_skipped, "{open:?} {levels}: {}", report.err);
            } else if levels <= 120 {
                assert!(!is_skipped, "{open:?} {levels}: {}", report.err);
            }
        }
    }
}
