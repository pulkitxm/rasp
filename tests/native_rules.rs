use std::path::Path;
use std::process::Command;

use serde_json::Value;

struct Run {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Run {
    fn both(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
}

fn rasp(dir: &Path, args: &[&str]) -> Run {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR")
        .output()
        .unwrap();
    Run {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn compact(dir: &Path, args: &[&str]) -> Run {
    let mut all = vec!["check", "--format", "compact"];
    all.extend_from_slice(args);
    rasp(dir, &all)
}

const STRICT: &str = "preset = \"strict\"\n\n[rules]\nno-comments = \"off\"\nmax-lines = { level = \"error\", max = 3 }\n";

#[test]
fn native_rules_report_their_findings_end_to_end() {
    let dir = project(&[
        ("rasp.toml", STRICT),
        ("c.txt", "<<<<<<< HEAD\na\n=======\nb\n>>>>>>> x\n"),
        ("bad.toml", "a = [\n"),
        ("d.js", "console.log(1);\n// TODO later\n"),
    ]);
    let run = compact(dir.path(), &[]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    for line in [
        "bad.toml:1:6: error [toml-syntax] invalid TOML: unclosed array, expected `]`",
        "c.txt:1:1: error [conflict-markers] merge conflict marker",
        "c.txt:5:1: error [conflict-markers] merge conflict marker",
        "c.txt:1:1: error [max-lines] 5 lines, budget is 3",
        "d.js:1:1: error [debug-leftovers] debug leftover `console.log(`",
        "d.js:2:1: warning [todo-comments] TODO marker",
        "rasp.toml:1:1: error [max-lines] 5 lines, budget is 3",
    ] {
        assert!(
            run.stdout.lines().any(|printed| printed == line),
            "missing {line}\n{}",
            run.both()
        );
    }
}

#[test]
fn no_comments_skips_license_blocks_and_directives() {
    let dir = project(&[
        ("rasp.toml", "[rules]\nno-comments = \"error\"\n"),
        (
            "c.ts",
            "/*! MIT License */\n// eslint-disable-next-line no-console\nconsole.info(1);\n// plain comment\nconst a = 1;\n",
        ),
    ]);
    let run = compact(dir.path(), &["c.ts"]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    let findings: Vec<&str> = run
        .stdout
        .lines()
        .filter(|line| line.contains("[no-comments]"))
        .collect();
    assert_eq!(
        findings,
        ["c.ts:4:1: error [no-comments] comment found: // plain comment"],
        "{}",
        run.both()
    );
}

#[test]
fn lockfile_conflict_is_reported_on_package_json_when_it_exists() {
    let dir = project(&[
        ("web/package.json", "{\"name\":\"web\"}\n"),
        ("web/package-lock.json", "{}\n"),
        ("web/yarn.lock", "\n"),
    ]);
    let run = compact(dir.path(), &[]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    assert!(
        run.stdout.contains(
            "web/package.json:1:1: error [lockfile-conflict] lockfiles from 2 package managers: npm, yarn"
        ),
        "{}",
        run.both()
    );
}

#[test]
fn lockfile_conflict_without_package_json_points_at_a_lockfile() {
    let dir = project(&[("package-lock.json", "{}\n"), ("yarn.lock", "\n")]);
    let run = compact(dir.path(), &[]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    assert!(
        run.stdout.contains(
            "package-lock.json:1:1: error [lockfile-conflict] lockfiles from 2 package managers: npm, yarn"
        ),
        "{}",
        run.both()
    );
    assert!(!run.stdout.contains("package.json:"), "{}", run.both());
}

#[test]
fn rasp_ignore_silences_a_secret_on_its_line() {
    let token = ["ghp_", "k3J9xQ2mR7vT4wZ8pL1nB6cY5dF0hG2sA9eU"].concat();
    let dir = project(&[]);
    std::fs::write(
        dir.path().join("k.ts"),
        format!("const token = \"{token}\";\n"),
    )
    .unwrap();
    let found = compact(dir.path(), &["k.ts"]);
    assert_eq!(found.code, Some(1), "{}", found.both());
    assert!(
        found.stdout.contains("k.ts:1:16: error [secrets]"),
        "{}",
        found.both()
    );
    std::fs::write(
        dir.path().join("k.ts"),
        format!("const token = \"{token}\"; // rasp-ignore secrets\n"),
    )
    .unwrap();
    let ignored = compact(dir.path(), &["k.ts"]);
    assert_eq!(ignored.code, Some(0), "{}", ignored.both());
    assert!(!ignored.stdout.contains("[secrets]"), "{}", ignored.both());
}

#[test]
fn rules_json_lists_every_rule_and_explain_knows_each_one() {
    let dir = project(&[]);
    let run = rasp(dir.path(), &["rules", "--json"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    let rules: Value = serde_json::from_str(&run.stdout).unwrap();
    let rules = rules.as_array().unwrap();
    assert_eq!(rules.len(), 94, "{}", run.stdout);
    for rule in rules {
        for key in ["id", "summary", "recommended", "strict", "fixable"] {
            assert!(rule.get(key).is_some(), "{key} missing in {rule}");
        }
    }
    let find = |id: &str| rules.iter().find(|rule| rule["id"] == id).unwrap();
    let em_dash = find("no-em-dash");
    assert_eq!(em_dash["recommended"], "warn");
    assert_eq!(em_dash["strict"], "error");
    assert_eq!(em_dash["fixable"], true);
    assert_eq!(find("no-comments")["recommended"], "off");
    let text = rasp(dir.path(), &["rules"]);
    assert_eq!(text.code, Some(0), "{}", text.both());
    for rule in rules {
        let id = rule["id"].as_str().unwrap();
        assert!(
            text.stdout.lines().any(|line| line.starts_with(id)),
            "{id} missing from rasp rules\n{}",
            text.stdout
        );
        let explained = rasp(dir.path(), &["explain", id]);
        assert_eq!(explained.code, Some(0), "{id}: {}", explained.both());
        assert!(explained.stdout.contains(id), "{id}: {}", explained.both());
    }
}

#[test]
fn schema_validate_names_a_misspelled_rule_id() {
    let dir = project(&[("rasp.toml", "[rules]\nmax-line = \"error\"\n")]);
    let run = rasp(
        dir.path(),
        &["schema", "validate", "rasp.toml", "--format", "compact"],
    );
    assert_eq!(run.code, Some(1), "{}", run.both());
    assert!(
        run.stdout.contains(
            "rasp.toml:2:1: error [schema] /rules/max-line: unknown rule `max-line` in [rules] (did you mean `max-lines`?)"
        ),
        "{}",
        run.both()
    );
}

#[test]
fn schema_validate_names_a_misspelled_rule_id_in_overrides() {
    let dir = project(&[(
        "rasp.toml",
        "[[overrides]]\nfiles = [\"tests/**\"]\nrules = { todo-comment = \"off\" }\n",
    )]);
    let run = rasp(
        dir.path(),
        &["schema", "validate", "rasp.toml", "--format", "compact"],
    );
    assert_eq!(run.code, Some(1), "{}", run.both());
    assert!(
        run.stdout.contains(
            "/overrides/0/rules/todo-comment: unknown rule `todo-comment` in [[overrides]] rules"
        ),
        "{}",
        run.both()
    );
}

#[test]
fn schema_validate_accepts_custom_engine_and_native_rule_ids() {
    let dir = project(&[(
        "rasp.toml",
        "[rules]\nmax-lines = \"warn\"\nshellcheck = \"off\"\n\"shellcheck/SC2086\" = \"warn\"\ntypos = \"warn\"\nlodash = \"warn\"\n\n[[custom]]\nid = \"lodash\"\npattern = \"lodash\"\nmessage = \"no lodash\"\n",
    )]);
    let run = rasp(dir.path(), &["schema", "validate", "rasp.toml"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    let check = rasp(dir.path(), &["check", "-q"]);
    assert_eq!(check.code, Some(0), "{}", check.both());
}

#[test]
fn schema_validate_offline_fails_when_the_catalog_is_not_cached() {
    let dir = project(&[
        ("rasp.toml", "[schema]\ncatalog = true\n"),
        ("package.json", "{\"name\":\"x\"}\n"),
    ]);
    let run = rasp(dir.path(), &["schema", "validate", "--offline"]);
    assert_eq!(run.code, Some(2), "{}", run.both());
    assert!(
        run.stderr.contains(
            "rasp: https://www.schemastore.org/api/json/catalog.json is not cached and --offline is set"
        ),
        "{}",
        run.both()
    );
}

#[test]
fn schema_validate_offline_reports_an_uncached_schema_reference() {
    let dir = project(&[(
        "x.json",
        "{\"$schema\":\"https://example.invalid/s.json\",\"a\":1}\n",
    )]);
    let run = rasp(
        dir.path(),
        &[
            "schema",
            "validate",
            "x.json",
            "--offline",
            "--format",
            "compact",
        ],
    );
    assert_eq!(run.code, Some(1), "{}", run.both());
    assert!(
        run.stdout.contains("is not cached and --offline is set"),
        "{}",
        run.both()
    );
    assert!(run.stdout.contains("[schema-load]"), "{}", run.both());
}

#[test]
fn schema_validate_deny_warnings_fails_on_a_file_without_a_schema() {
    let dir = project(&[("plain.yaml", "a: 1\n")]);
    let plain = rasp(
        dir.path(),
        &["schema", "validate", "plain.yaml", "--format", "compact"],
    );
    assert_eq!(plain.code, Some(0), "{}", plain.both());
    assert!(
        plain
            .stdout
            .contains("plain.yaml:1:1: warning [schema-missing] No schema applies to this file"),
        "{}",
        plain.both()
    );
    let denied = rasp(
        dir.path(),
        &["schema", "validate", "plain.yaml", "--deny-warnings", "-q"],
    );
    assert_eq!(denied.code, Some(1), "{}", denied.both());
}

#[test]
fn override_options_apply_to_the_files_they_match() {
    let rust = "pub const A: u8 = 1;\n".repeat(600);
    let script = "export const a = 1;\n".repeat(600);
    let dir = project(&[
        (
            "rasp.toml",
            "[rules]\nmax-lines = { level = \"warn\", max = 800 }\n\n[[overrides]]\nfiles = [\"**/*.rs\"]\nrules = { max-lines = { level = \"error\", max = 500 } }\n",
        ),
        ("src/lib.rs", &rust),
        ("src/app.ts", &script),
    ]);
    let run = rasp(dir.path(), &["check", "--format", "compact"]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    assert!(
        run.stdout
            .contains("src/lib.rs:1:1: error [max-lines] 600 lines, budget is 500"),
        "{}",
        run.both()
    );
    assert!(!run.stdout.contains("src/app.ts"), "{}", run.both());
}

#[test]
fn comment_rules_read_markup_and_script_blocks_but_skip_literals() {
    let dir = project(&[
        ("rasp.toml", "[rules]\ntodo-comments = \"error\"\n"),
        (
            "a.vue",
            "<template>\n  <!-- TODO markup -->\n  <p>hi</p>\n</template>\n<script setup lang=\"ts\">\nconst re = /\\/\\/ TODO not a comment/;\n// TODO script\nconst s = \"// TODO in string\";\n</script>\n",
        ),
        (
            "b.js",
            "const re = /[/]\\/ TODO x/g; // FIXME real\nconst t = `// TODO tpl`;\n",
        ),
    ]);
    let run = compact(dir.path(), &["a.vue", "b.js"]);
    assert_eq!(run.code, Some(1), "{}", run.both());
    let mut findings: Vec<&str> = run
        .stdout
        .lines()
        .filter(|line| line.contains("[todo-comments]"))
        .collect();
    findings.sort_unstable();
    assert_eq!(
        findings,
        [
            "a.vue:2:3: error [todo-comments] TODO marker",
            "a.vue:7:1: error [todo-comments] TODO marker",
            "b.js:1:29: error [todo-comments] FIXME marker",
        ],
        "{}",
        run.both()
    );
}

#[test]
fn examples_and_placeholders_of_tokens_are_no_secrets() {
    let example = "16C7e42F292c6912E7710c838347Ae178B4a";
    let files = [
        ("aws.md", ["AKIA", "IOSFODNN7EXAMPLE"].concat()),
        ("session.md", ["ASIA", "IOSFODNN7EXAMPLE"].concat()),
        ("github.json", ["ghu_", example].concat()),
        ("filled.json", ["ghp_", &"X".repeat(36)].concat()),
        ("gitlab.rst", ["glpat-", &"X".repeat(20)].concat()),
        ("slack.env", ["xoxb-", "your-bot-token"].concat()),
        (
            "slack.java",
            ["xoxp-", &"X".repeat(10), "-", &"X".repeat(12)].concat(),
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    for (file, token) in &files {
        std::fs::write(dir.path().join(file), format!("token: {token}\n")).unwrap();
    }
    let run = compact(dir.path(), &["--rule", "secrets"]);
    assert_eq!(run.code, Some(0), "{}", run.both());
    assert!(!run.stdout.contains("[secrets]"), "{}", run.both());
}

#[test]
fn tokens_in_the_longer_formats_are_found_and_hidden() {
    let random = |length: usize| -> String {
        "k3J9xQ2mR7vT4wZ8pL1n"
            .chars()
            .cycle()
            .take(length)
            .collect()
    };
    let files = [
        ("refresh.env", ["ghr_", &random(76)].concat()),
        (
            "installation.env",
            [
                "ghs_",
                "1234567_",
                "eyJ",
                &random(20),
                ".",
                &random(30),
                ".",
                &random(30),
            ]
            .concat(),
        ),
        (
            "routable.env",
            ["glpat-", &random(44), ".01.", "120a3b4c5"].concat(),
        ),
        (
            "long.env",
            ["glpat-", &random(27), ".", "120a3b4c5"].concat(),
        ),
        (
            "openai.env",
            ["sk-", &random(20), "T3Blbk", "FJ", &random(20)].concat(),
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    for (file, token) in &files {
        std::fs::write(dir.path().join(file), format!("TOKEN={token}\n")).unwrap();
    }
    let run = rasp(
        dir.path(),
        &["check", "--rule", "secrets", "--format", "json"],
    );
    let report: Value = serde_json::from_str(&run.stdout).unwrap();
    for (file, token) in &files {
        let found = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .find(|found| found["path"] == *file)
            .unwrap_or_else(|| panic!("{file}: {}", run.both()));
        let (shown, rest) = token.split_at(4);
        let hidden = "*".repeat(rest.len());
        assert_eq!(found["source"], format!("TOKEN={shown}{hidden}"), "{file}");
    }
}

#[test]
fn a_debug_call_in_a_comment_is_no_leftover() {
    let dir = project(&[
        (
            "a.ts",
            "/**\n * @example\n * console.log(value);\n */\nconst a = 1; // console.log(a)\nconsole.log(a); // shown\n",
        ),
        ("b.py", "# breakpoint()\nbreakpoint()\n"),
        ("c.rb", "#   binding.pry\nbinding.pry\n"),
        ("d.rs", "/// dbg!(x)\nfn f() {\n    dbg!(1);\n}\n"),
        (
            "e.js",
            "const u = 'http://a'; console.log(u);\nconst r = /[/*]/; console.log(r);\n",
        ),
        (
            "f.svelte",
            "<!-- console.log(1) -->\n<script>\n  // console.log(2)\n  console.log(3);\n</script>\n",
        ),
    ]);
    let run = compact(dir.path(), &["--rule", "debug-leftovers"]);
    let places: Vec<&str> = run
        .stdout
        .lines()
        .filter_map(|line| line.split_once(": warning ").map(|(place, _)| place))
        .collect();
    assert_eq!(
        places,
        [
            "a.ts:6:1",
            "b.py:2:1",
            "c.rb:2:1",
            "d.rs:3:5",
            "e.js:1:23",
            "e.js:2:19",
            "f.svelte:4:3"
        ],
        "{}",
        run.both()
    );
}

#[test]
fn json_that_its_tool_reads_with_comments_is_checked_as_such() {
    let commented = "{\n  // a note\n  \"a\": [1, 2,], /* more */\n}\n";
    let names = [
        ".cspell.json",
        ".mocharc.json",
        ".oxfmtrc.json",
        "api-extractor.json",
        "appsettings.Development.json",
        "asv.conf.json",
        "bundleconfig.json",
        "tsconfig-base.json",
        "typedoc.json",
    ];
    for name in names {
        let run = compact(
            project(&[(name, commented)]).path(),
            &["--rule", "json-syntax"],
        );
        assert_eq!(run.code, Some(0), "{name}: {}", run.both());
        let broken = "{\n  // a note\n  \"a\": 1\n  \"b\": 2\n}\n";
        let run = compact(
            project(&[(name, broken)]).path(),
            &["--rule", "json-syntax"],
        );
        assert_eq!(run.code, Some(1), "{name}: {}", run.both());
        assert!(
            run.stdout.contains(&format!("{name}:3:9: error")),
            "{}",
            run.both()
        );
    }
    let run = compact(
        project(&[("package.json", commented)]).path(),
        &["--rule", "json-syntax"],
    );
    assert_eq!(run.code, Some(1), "{}", run.both());
}

#[test]
fn a_json_key_that_stands_twice_in_one_object_is_named_with_the_first() {
    let only = ["--rule", "json-duplicate-keys"];
    let named = |line: usize, column: usize, key: &str, first: usize| {
        format!(
            ":{line}:{column}: error [json-duplicate-keys] the key \"{key}\" is already on line {first} "
        )
    };
    let deep = "{\n  \"a\": [\n    { \"b\": 1, \"c\": { \"b\": 2 }, \"b\": 3 }\n  ],\n  \"a\": 1,\n  \"a\": 2\n}\n";
    for name in [
        "package.json",
        "tsconfig.json",
        "a.jsonc",
        ".vscode/settings.json",
    ] {
        for (text, places) in [
            (
                deep.to_owned(),
                vec![
                    named(3, 32, "b", 3),
                    named(5, 3, "a", 2),
                    named(6, 3, "a", 2),
                ],
            ),
            (
                format!("\u{feff}{}", deep.replace('\n', "\r\n")),
                vec![
                    named(3, 32, "b", 3),
                    named(5, 3, "a", 2),
                    named(6, 3, "a", 2),
                ],
            ),
            (
                "{\n  \"\\u0061\": 1,\n  \"a\": 2\n}\n".to_owned(),
                vec![named(3, 3, "a", 2)],
            ),
        ] {
            let run = compact(project(&[(name, &text)]).path(), &only);
            assert_eq!(run.code, Some(1), "{name}: {}", run.both());
            for place in &places {
                let place = format!("{name}{place}");
                assert!(run.stdout.contains(&place), "{place}: {}", run.both());
            }
            let found = run.stdout.matches("[json-duplicate-keys]").count();
            assert_eq!(found, places.len(), "{name}: {}", run.both());
        }
        let right = "{\n  \"//\": \"one note\",\n  \"//\": \"two notes\",\n  \"a\": { \"b\": 1 },\n  \"b\": [{ \"a\": 1 }, { \"a\": 1 }],\n  \"A\": 1\n}\n";
        for text in [right, "{ \"a\": 1, \"a\" 2 }\n", "[]\n", ""] {
            let run = compact(project(&[(name, text)]).path(), &only);
            assert_eq!(run.code, Some(0), "{name} {text:?}: {}", run.both());
        }
    }
    for key in ["_comment", "__comment", "$comment"] {
        let notes = format!("{{\n  \"{key}\": \"a\",\n  \"b\": 1,\n  \"{key}\": \"c\"\n}}\n");
        let run = compact(project(&[("a.json", &notes)]).path(), &only);
        assert_eq!(run.code, Some(0), "{}", run.both());
        let values = notes.replace("\"a\"", "1").replace("\"c\"", "2");
        let run = compact(project(&[("a.json", &values)]).path(), &only);
        assert_eq!(run.code, Some(1), "{}", run.both());
        assert!(run.stdout.contains(&named(4, 3, key, 2)), "{}", run.both());
    }
    let notes = "{\n  \"comment\": \"a\",\n  \"comment\": \"b\"\n}\n";
    for (name, code) in [(".markdownlint.json", 0), ("locales/en.json", 1)] {
        let run = compact(project(&[(name, notes)]).path(), &only);
        assert_eq!(run.code, Some(code), "{name}: {}", run.both());
    }
    let lines = "{\"a\": 1}\n{\"a\": 1, \"a\": 2}\n";
    let run = compact(project(&[("a.jsonl", lines)]).path(), &only);
    assert!(
        !run.stdout.contains("json-duplicate-keys"),
        "{}",
        run.both()
    );
}

#[test]
fn a_template_of_a_toml_file_is_checked_without_its_tags() {
    let template = "{{ range $i, $e := until 2 }}\n[routers.r{{ $e }}]\nrule = \"Host({{ $e }})\"\nweight = {{ .Weight }}\n{{ end }}\n{% if a %}\nb = 1\n{% endif %}\n";
    let broken = format!("{template}c = \n");
    let dir = project(&[
        ("good.toml", template),
        ("broken.toml", &broken),
        ("plain.toml", "a = \"{{ b }}\"\na = 2\n"),
    ]);
    let run = compact(dir.path(), &["--rule", "toml-syntax"]);
    assert!(!run.stdout.contains("good.toml"), "{}", run.both());
    for name in ["broken.toml", "plain.toml"] {
        assert!(run.stdout.contains(name), "{name}: {}", run.both());
    }
}

#[test]
fn json_with_comments_that_holds_no_value_is_no_json() {
    for text in ["", "// only a note\n", "\u{feff}\n"] {
        for name in ["appsettings.json", "cspell.json"] {
            let run = compact(project(&[(name, text)]).path(), &["--rule", "json-syntax"]);
            assert_eq!(run.code, Some(1), "{name} {text:?}: {}", run.both());
            assert!(
                run.stdout.contains("it holds no value"),
                "{name} {text:?}: {}",
                run.both()
            );
        }
    }
}

#[test]
fn a_table_with_doubled_braces_is_no_tag_of_a_template() {
    let dir = project(&[
        ("table.toml", "serde = {{ version = \"1\" }}\n"),
        ("list.toml", "points = [{{ x = 1 }}, {{ x = 2 }}]\n"),
        ("empty.toml", "a = {{ }}\n"),
        ("quoted.toml", "a = {{ \"b c\" = 1 }}\n"),
        ("part.toml", "a = {{ b.'c d'.e = 1 }}\n"),
        (
            "test.toml",
            "a = {{ x == 1 }}\nb = {{ $y = 2 }}\nc = {{ helper \"a b\" key=\"b\" }}\n",
        ),
    ]);
    let run = compact(dir.path(), &["--rule", "toml-syntax"]);
    for name in ["table", "list", "empty", "quoted", "part"].map(|name| format!("{name}.toml")) {
        assert!(run.stdout.contains(&name), "{name}: {}", run.both());
    }
    assert!(!run.stdout.contains("test.toml"), "{}", run.both());
}

#[test]
fn slashes_in_the_text_of_a_tag_hide_no_debug_call() {
    let dir = project(&[
        (
            "a.tsx",
            "export const a = (\n  <p>\n    see http://a.b {console.log(1)}\n    /* {console.log(2)} */\n    {/* console.log(3) */}\n  </p>\n); // console.log(4)\n",
        ),
        (
            "b.js",
            "export const b = <b>x // {console.log(1)}</b>;\n// console.log(2)\n",
        ),
        ("c.ts", "export const c = \"</b>\";\n// console.log(1)\n"),
    ]);
    let run = compact(dir.path(), &["--rule", "debug-leftovers"]);
    let places: Vec<&str> = run
        .stdout
        .lines()
        .filter_map(|line| line.split_once(": warning ").map(|(place, _)| place))
        .collect();
    let wanted = ["a.tsx:3:21", "a.tsx:4:9", "b.js:1:27"];
    assert_eq!(places, wanted, "{}", run.both());
}

#[test]
fn slashes_and_stars_in_the_text_of_a_tag_are_no_comment() {
    let text = "export const a = (\n  <p>Open <code>demo://user@host</code> first.</p>\n);\n\
                export const b = (\n  <p>\n    See https://example.com\n    for the TODO list.\n  </p>\n);\n\
                export const c = <p>glob src/* and */ here</p>;\n\
                export const d = <>a // b TODO</>;\n\
                export const e = <a href=\"https://example.com\" title='/* f */'>f</a>;\n\
                export const g = <p>don't {/* in braces */}</p>;\n\
                export const h = <p>{`${1 /* in a template */}`}</p>; // at the end TODO\n\
                export const i = <br /* in a tag */ />;\n";
    let generic = "export const j = <T,>(x: T) => x; // after a generic\n";
    let typed = format!("{text}{generic}");
    let broken = "const l = <p>a // b</p>; // not closed\nconst = ;\n";
    let rules = "[rules]\nno-comments = \"error\"\ntodo-comments = \"error\"\n";
    let dir = project(&[
        ("rasp.toml", rules),
        ("a.tsx", &typed),
        ("b.jsx", text),
        ("c.js", text),
        ("d.ts", "const k = \"</p>\"; // in a script\n"),
        ("e.jsx", broken),
        ("f.jsx", "const m = <p>don't {/* TODO */}</p>;\n"),
        ("g.jsx", "const n = <p>don't {/* TODO */} won't</p>;\n"),
    ]);
    let comments = |file: &str, more: &[(usize, &str)]| -> Vec<String> {
        [
            (13, "/* in braces */"),
            (14, "/* in a template */"),
            (14, "// at the end TODO"),
            (15, "/* in a tag */"),
        ]
        .iter()
        .chain(more)
        .map(|(line, comment)| format!("{file}:{line} {comment}"))
        .collect()
    };
    let wanted = [
        comments("a.tsx", &[(16, "// after a generic")]),
        comments("b.jsx", &[]),
        comments("c.js", &[]),
        vec![
            "d.ts:1 // in a script".to_owned(),
            "e.jsx:1 // b</p>; // not closed".to_owned(),
            "f.jsx:1 /* TODO */".to_owned(),
            "g.jsx:1 /* TODO */".to_owned(),
        ],
    ]
    .concat();
    let found = |run: &Run, rule: &str| -> Vec<String> {
        run.stdout
            .lines()
            .filter_map(|line| {
                let (place, comment) = line.split_once(rule)?;
                let (file, rest) = place.split_once(':')?;
                let line = rest.split(':').next()?;
                Some(format!("{file}:{line} {comment}"))
            })
            .collect()
    };
    for args in [&[][..], &["--fix"]] {
        let run = compact(dir.path(), args);
        let shown = run.both();
        assert_eq!(
            found(&run, "[no-comments] comment found: "),
            wanted,
            "{shown}"
        );
        let marked = found(&run, "[todo-comments] ");
        let places = ["a.tsx:14", "b.jsx:14", "c.js:14", "f.jsx:1", "g.jsx:1"]
            .map(|place| format!("{place} TODO marker"));
        assert_eq!(marked, places, "{shown}");
        for (file, before) in [
            ("a.tsx", typed.as_str()),
            ("b.jsx", text),
            ("c.js", text),
            ("e.jsx", broken),
        ] {
            let after = std::fs::read_to_string(dir.path().join(file)).unwrap();
            assert_eq!(after, before, "{file} was changed");
        }
    }
}

fn places(run: &Run, rule: &str) -> Vec<String> {
    let mark = format!(" error [{rule}] ");
    run.stdout
        .lines()
        .filter_map(|line| line.split_once(&mark))
        .map(|(place, _)| place.trim_end_matches(':').to_owned())
        .collect()
}

#[test]
fn a_comment_that_only_starts_like_a_directive_is_found() {
    let plain = "\
// global state of the shop
// globally unique
/** global prices */
// eslint complains about this
// v8 keeps the getter alive
// c8 and istanbul count lines
// region: the part near the door
// jshint was used before
// encoding: 'ascii',
// check=all or --check=old
// ignore: the last one
// webpack bundles this
/* in a block */
";
    let text = format!("{plain}export const price = 1;\n");
    let dir = project(&[
        ("rasp.toml", "[rules]\nno-comments = \"error\"\n"),
        ("a.ts", &text),
    ]);
    let run = compact(dir.path(), &["a.ts"]);
    let wanted: Vec<String> = (1..=plain.lines().count())
        .map(|line| format!("a.ts:{line}:1"))
        .collect();
    assert_eq!(places(&run, "no-comments"), wanted, "{}", run.both());
}

#[test]
fn a_region_of_another_language_is_kept_with_a_colon_too() {
    let text = "// region: helpers\nfn open() {}\n// endregion: helpers\n";
    let dir = project(&[
        ("rasp.toml", "[rules]\nno-comments = \"error\"\n"),
        ("a.rs", text),
    ]);
    let run = compact(dir.path(), &["a.rs"]);
    assert!(places(&run, "no-comments").is_empty(), "{}", run.both());
}

#[test]
fn a_comment_that_a_tool_of_javascript_reads_is_kept() {
    let text = "\
/**
 * Copyright (c) the shop
 *
 * @license MIT
 */
/**
 * The till.
 *
 * @flow strict
 * @jest-environment jsdom
 */
/* global till, desk:true */
/* globals lamp */
/* exported price */
/* eslint eqeqeq: \"error\", curly: 2 */
/* eslint-env browser */
/* jshint esversion: 6 */
// tslint:disable-next-line:no-any
// oxfmt-ignore
// $FlowFixMe[prop-missing] the types are wrong
// @vue-expect-error
// @vitest-environment-options { \"url\": \"https://shop.example\" }
/* node:coverage ignore next */
/// <amd-module name=\"till\" />
/** @jsxFrag Fragment */
//#region prices
//#endregion
export const price = /*#__PURE__*/ till(/* @__PURE__ */ desk());
/*@__NO_SIDE_EFFECTS__*/
export const page = () => import(/* webpackPrefetch: true */ /* turbopackIgnore: true */ \"./page\");
//# sourceMappingURL=till.js.map
";
    let dir = project(&[
        ("rasp.toml", "[rules]\nno-comments = \"error\"\n"),
        ("a.js", text),
    ]);
    let run = compact(dir.path(), &["a.js"]);
    assert!(places(&run, "no-comments").is_empty(), "{}", run.both());
}

#[test]
fn a_marker_in_a_long_comment_is_shown_on_its_own_line() {
    let text = "\
/**
 * The price of a shop.
 *
 * TODO: round it, FIXME: and add the tax
 * @returns {number} XXX which currency
 */
export const price = () => 1; /* TODO: one
  HACK: two */
";
    let dir = project(&[
        ("rasp.toml", "[rules]\ntodo-comments = \"error\"\n"),
        ("a.js", text),
    ]);
    let run = compact(dir.path(), &["a.js"]);
    assert_eq!(
        places(&run, "todo-comments"),
        ["a.js:4:4", "a.js:5:22", "a.js:7:31", "a.js:8:3"],
        "{}",
        run.both()
    );
}

#[test]
fn a_comment_is_found_in_every_place_where_it_can_stand() {
    const FILES: [&str; 5] = ["a.js", "b.jsx", "c.ts", "d.tsx", "e.vue"];
    let marks = regex::Regex::new(r"\b(C|L)\d+").unwrap();
    let from =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/script-comment-positions");
    let dir = project(&[("rasp.toml", "[rules]\nno-comments = \"error\"\n")]);
    for name in FILES {
        let text = std::fs::read_to_string(from.join(name)).unwrap();
        std::fs::write(dir.path().join(name), &text).unwrap();
        let run = rasp(dir.path(), &["check", "--format", "json", name]);
        let report: Value = serde_json::from_str(&run.stdout).unwrap();
        let wanted: Vec<(u64, &str)> = (1..)
            .zip(text.lines())
            .flat_map(|(line, text)| marks.find_iter(text).map(move |mark| (line, mark.as_str())))
            .filter(|(_, mark)| mark.starts_with('C'))
            .collect();
        let found: Vec<(u64, String)> = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|found| found["rule"] == "no-comments")
            .filter_map(|found| {
                let line = found["line"].as_u64().unwrap();
                let column = usize::try_from(found["column"].as_u64().unwrap()).unwrap();
                let text = text
                    .lines()
                    .nth(usize::try_from(line).unwrap() - 1)
                    .unwrap();
                let comment = text.get(column - 1..).unwrap();
                assert!(comment.starts_with(['/', '<']), "{name}:{line}:{column}");
                let mark = marks.find(comment)?;
                Some((line, mark.as_str().to_owned()))
            })
            .collect();
        let found: Vec<(u64, &str)> = found
            .iter()
            .map(|(line, mark)| (*line, mark.as_str()))
            .collect();
        assert_eq!(found, wanted, "{name}");
    }
}
