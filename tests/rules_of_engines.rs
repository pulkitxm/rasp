use std::path::Path;
use std::process::Command;

struct Run {
    code: Option<i32>,
    said: String,
}

fn rasp(dir: &Path, args: &[&str]) -> Run {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .output()
        .unwrap();
    Run {
        code: out.status.code(),
        said: String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr),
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

fn lint(files: &[(&str, &str)], args: &[&str]) -> Run {
    let dir = project(files);
    let mut all = vec!["lint", "--format", "concise"];
    all.extend_from_slice(args);
    rasp(dir.path(), &all)
}

const SPREAD: (&str, &str) = ("a.js", "export const a = [...[1, 2], 3];\n");
const DEBUGGER: (&str, &str) = ("a.js", "debugger;\n");
const UNUSED: (&str, &str) = ("a.py", "import os\n");

#[test]
fn a_script_rule_is_set_by_the_name_that_rasp_prints() {
    let all = lint(&[SPREAD], &[]);
    assert!(
        all.said.contains("oxlint/unicorn/no-useless-spread"),
        "{}",
        all.said
    );
    let off = (
        "rasp.toml",
        "[rules]\n\"oxlint/unicorn/no-useless-spread\" = \"off\"\n",
    );
    let run = lint(&[SPREAD, off], &[]);
    assert_eq!(run.code, Some(0), "{}", run.said);
    assert!(!run.said.contains("no-useless-spread"), "{}", run.said);
}

#[test]
fn a_script_rule_takes_every_level() {
    for (level, code) in [("error", 1), ("warn", 0)] {
        for rule in ["eslint/no-debugger", "eslint/no-var", "node/no-new-require"] {
            let source = "var a = new require('b');\ndebugger;\nexport default a;\n";
            let config = format!("[rules]\n\"oxlint/{rule}\" = \"{level}\"\n");
            let run = lint(&[("a.js", source), ("rasp.toml", &config)], &[]);
            assert!(
                run.said.contains(level) && run.said.contains(rule),
                "{rule} {level}: {}",
                run.said
            );
            if rule != "eslint/no-debugger" {
                assert_eq!(run.code, Some(code), "{rule} {level}: {}", run.said);
            }
        }
    }
}

#[test]
fn a_rule_that_is_off_repairs_nothing() {
    let config =
        "[rules]\n\"oxlint/unicorn/no-useless-spread\" = \"off\"\n\"ruff/F401\" = \"off\"\n";
    let dir = project(&[SPREAD, UNUSED, ("rasp.toml", config)]);
    let run = rasp(dir.path(), &["lint", "--fix", "--unsafe-fixes"]);
    assert_eq!(run.code, Some(0), "{}", run.said);
    for (name, text) in [SPREAD, UNUSED] {
        let left = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(left, text);
    }
}

#[test]
fn a_python_rule_takes_every_level() {
    for (rule, source, is_on) in [
        ("F401", "import os\n", true),
        ("D103", "def a():\n    return 1\n", false),
    ] {
        let plain = lint(&[("a.py", source)], &[]);
        assert_eq!(plain.said.contains(rule), is_on, "{}", plain.said);
        for (level, code) in [("error", 1), ("warn", 0), ("off", 0)] {
            let config = format!("[rules]\n\"ruff/{rule}\" = \"{level}\"\n");
            for times in [&[][..], &["--no-cache"]] {
                let run = lint(&[("a.py", source), ("rasp.toml", &config)], times);
                assert_eq!(run.code, Some(code), "{rule} {level}: {}", run.said);
                let is_named = run.said.contains(rule);
                assert_eq!(is_named, level != "off", "{rule} {level}: {}", run.said);
            }
        }
    }
}

#[test]
fn a_level_that_changes_is_not_hidden_by_the_cache() {
    let dir = project(&[UNUSED]);
    let found = || rasp(dir.path(), &["lint"]).said.contains("F401");
    let write = |level: &str| {
        let config = format!("[rules]\n\"ruff/F401\" = \"{level}\"\n");
        std::fs::write(dir.path().join("rasp.toml"), config).unwrap();
    };
    assert!(found());
    write("off");
    assert!(!found());
    assert!(!found());
    write("warn");
    assert!(found());
    assert!(found());
}

#[test]
fn warnings_of_ruff_fail_where_warnings_are_denied() {
    let config = ("rasp.toml", "[rules]\n\"ruff/F401\" = \"warn\"\n");
    for (args, code) in [(&[][..], 0), (&["--deny-warnings"], 1)] {
        let run = lint(&[UNUSED, config], args);
        assert_eq!(run.code, Some(code), "{}", run.said);
    }
}

#[test]
fn an_override_sets_a_rule_for_some_files() {
    let config = "[rules]\n\"oxlint/eslint/no-debugger\" = \"off\"\n\"ruff/F401\" = \"off\"\n\n[[overrides]]\nfiles = [\"src/**\"]\nrules = { \"oxlint/eslint/no-debugger\" = \"error\", \"ruff/F401\" = \"warn\", \"ruff/D103\" = \"error\" }\n";
    let python = "import os\n\n\ndef a(b=[]):\n    return b\n";
    let files = [
        ("rasp.toml", config),
        ("a.js", "debugger;\n"),
        ("src/a.js", "debugger;\n"),
        ("a.py", python),
        ("src/a.py", python),
    ];
    let run = lint(&files, &[]);
    assert_eq!(run.code, Some(1), "{}", run.said);
    for rule in ["no-debugger", "F401", "D103"] {
        let lines: Vec<&str> = run
            .said
            .lines()
            .filter(|line| line.contains(rule))
            .collect();
        assert_eq!(lines.len(), 1, "{}", run.said);
        assert!(lines[0].starts_with("src/a."), "{}", run.said);
    }
}

#[test]
fn a_nested_config_sets_rules_for_its_folder() {
    let files = [
        ("rasp.toml", "[rules]\n\"ruff/F401\" = \"off\"\n"),
        (
            "part/rasp.toml",
            "[rules]\n\"ruff/F401\" = \"error\"\n\"oxlint/eslint/no-debugger\" = \"off\"\n",
        ),
        ("a.js", "debugger;\n"),
        ("part/a.js", "debugger;\n"),
        ("a.py", "import os\n"),
        ("part/a.py", "import os\n"),
    ];
    let run = lint(&files, &[]);
    assert!(!run.said.contains("part/a.js"), "{}", run.said);
    assert!(run.said.contains("a.js:1"), "{}", run.said);
    assert!(run.said.contains("part/a.py:1"), "{}", run.said);
    assert!(!run.said.contains("\na.py:1"), "{}", run.said);
}

#[test]
fn rasp_toml_has_the_last_word_over_the_config_of_a_linter() {
    let files = [
        DEBUGGER,
        UNUSED,
        (
            ".oxlintrc.json",
            "{ \"rules\": { \"no-debugger\": \"error\" } }\n",
        ),
        ("ruff.toml", "[lint]\nselect = [\"F401\"]\n"),
        (
            "rasp.toml",
            "[rules]\n\"oxlint/eslint/no-debugger\" = \"off\"\n\"ruff/F401\" = \"off\"\n",
        ),
    ];
    let run = lint(&files, &[]);
    assert_eq!(run.code, Some(0), "{}", run.said);
}

#[test]
fn the_command_line_has_the_last_word_over_rasp_toml() {
    let config = (
        "rasp.toml",
        "[rules]\n\"oxlint/eslint/no-debugger\" = \"off\"\n\"ruff/F401\" = \"off\"\n",
    );
    let run = lint(&[DEBUGGER, config], &["-D", "no-debugger"]);
    assert_eq!(run.code, Some(1), "{}", run.said);
    let run = lint(&[UNUSED, config], &["--select", "F"]);
    assert_eq!(run.code, Some(1), "{}", run.said);
}

#[test]
fn an_unknown_rule_of_an_engine_is_named_with_the_closest_one() {
    for (given, meant) in [
        (
            "oxlint/unicorn/no-useles-spread",
            "oxlint/unicorn/no-useless-spread",
        ),
        (
            "unicorn/no-useless-spread",
            "oxlint/unicorn/no-useless-spread",
        ),
        ("F401", "ruff/F401"),
        ("ruff/F4011", "ruff/F401"),
    ] {
        let config = format!("[rules]\n\"{given}\" = \"off\"\n");
        let run = lint(&[DEBUGGER, ("rasp.toml", &config)], &[]);
        assert_eq!(run.code, Some(2), "{}", run.said);
        let hint = format!("unknown rule `{given}` in [rules] (did you mean `{meant}`?)");
        assert!(run.said.contains(&hint), "{}", run.said);
    }
}

#[test]
fn a_plugin_that_the_project_does_not_name_is_turned_on_for_one_rule() {
    let config = (
        "rasp.toml",
        "[rules]\n\"oxlint/import/no-cycle\" = \"error\"\n",
    );
    let files = [
        (
            "a.js",
            "import { b } from './b.js';\nexport const a = () => b;\n",
        ),
        (
            "b.js",
            "import { a } from './a.js';\nexport const b = () => a;\n",
        ),
        config,
    ];
    let run = lint(&files, &[]);
    assert_eq!(run.code, Some(1), "{}", run.said);
    assert!(run.said.contains("no-cycle"), "{}", run.said);
}

const IN_A_CIRCLE: [(&str, &str); 2] = [
    (
        "a.js",
        "import { b } from './b.js';\nexport const a = () => b;\n",
    ),
    (
        "b.js",
        "import { a } from './a.js';\nexport const b = () => a;\n",
    ),
];

fn in_a_circle(folder: &str) -> Vec<(String, String)> {
    IN_A_CIRCLE
        .iter()
        .map(|(name, text)| (format!("{folder}/{name}"), (*text).to_owned()))
        .collect()
}

#[test]
fn a_rule_that_reads_other_files_runs_wherever_a_config_turns_it_on() {
    let rule = "\"oxlint/import/no-cycle\" = \"error\"";
    let nested = format!("[rules]\n{rule}\n");
    let for_places = format!("[[overrides]]\nfiles = [\"far/**\"]\nrules = {{ {rule} }}\n");
    for (config, text) in [
        ("part/rasp.toml", nested.as_str()),
        ("part/rasp.toml", for_places.as_str()),
        ("part/far/.rasp.toml", nested.as_str()),
        ("rasp.toml", nested.as_str()),
    ] {
        let circles = [in_a_circle("part/far"), in_a_circle("other")].concat();
        let mut files: Vec<(&str, &str)> = vec![(config, text)];
        files.extend(
            circles
                .iter()
                .map(|(path, text)| (path.as_str(), text.as_str())),
        );
        for args in [&[][..], &["part/far/a.js", "part/far/b.js"]] {
            let run = lint(&files, args);
            assert_eq!(run.code, Some(1), "{config} {text}: {}", run.said);
            assert!(
                run.said.contains("part/far/a.js:1"),
                "{config}: {}",
                run.said
            );
            let elsewhere = run.said.contains("other/a.js:1");
            assert_eq!(
                elsewhere,
                config == "rasp.toml" && args.is_empty(),
                "{}",
                run.said
            );
        }
    }
}

const FLOATING: (&str, &str) = (
    "a.ts",
    "export async function a(): Promise<void> {}\na();\n",
);

#[test]
fn a_rule_that_needs_types_is_named_when_types_are_off() {
    let rule = "\"oxlint/typescript/no-floating-promises\"";
    for level in ["error", "warn"] {
        let set = format!("[rules]\n{rule} = \"{level}\"\n");
        let for_places =
            format!("[[overrides]]\nfiles = [\"*.ts\"]\nrules = {{ {rule} = \"{level}\" }}\n");
        let places = [
            ("rasp.toml", "a.ts", &set),
            ("rasp.toml", "a.ts", &for_places),
            ("part/rasp.toml", "part/a.ts", &set),
        ];
        for (config, file, text) in places {
            for format in ["concise", "json", "default"] {
                let files = [(file, FLOATING.1), (config, text.as_str())];
                let dir = project(&files);
                let run = rasp(dir.path(), &["lint", "--format", format]);
                let code = if format == "default" { 1 } else { 2 };
                assert_eq!(run.code, Some(code), "{config} {format}: {}", run.said);
                for word in [
                    "typescript/no-floating-promises",
                    "type_aware = true",
                    "1 type-aware rule",
                ] {
                    assert!(run.said.contains(word), "{config} {format}: {}", run.said);
                }
            }
        }
    }
}

#[test]
fn a_rule_that_needs_types_costs_nothing_where_it_does_not_run() {
    let rule = "\"oxlint/typescript/no-floating-promises\"";
    let off = format!("[rules]\n{rule} = \"off\"\n");
    let elsewhere = format!("[rules]\n{rule} = \"error\"\n");
    for (config, text) in [("rasp.toml", &off), ("part/rasp.toml", &elsewhere)] {
        let files = [FLOATING, ("part/b.py", "a = 1\n"), (config, text.as_str())];
        let run = lint(&files, &[]);
        assert_eq!(run.code, Some(0), "{config}: {}", run.said);
    }
}

#[test]
fn a_rule_that_ruff_must_not_fix_is_only_reported() {
    let config = ("rasp.toml", "[rules]\n\"ruff/F401\" = \"error\"\n");
    let used = ("b.py", "import os\nimport sys\n\nprint(sys.path)\n");
    for (settings, may_fix) in [
        ("[lint]\nselect = [\"E\"]\n", true),
        ("[lint]\nselect = [\"E\"]\nunfixable = [\"F401\"]\n", false),
        ("[lint]\nselect = [\"E\"]\nunfixable = [\"F\"]\n", false),
        ("[lint]\nselect = [\"E\"]\nfixable = [\"E\"]\n", false),
        (
            "[lint]\nselect = [\"E\"]\nfixable = [\"F401\"]\nunfixable = [\"F\"]\n",
            true,
        ),
        (
            "[lint]\nselect = [\"E\"]\nunfixable = [\"F401\"]\nextend-fixable = [\"F\"]\n",
            false,
        ),
        (
            "extend = \"base/ruff.toml\"\n[lint]\nselect = [\"E\"]\n",
            false,
        ),
    ] {
        let base = ("base/ruff.toml", "[lint]\nunfixable = [\"F401\"]\n");
        let dir = project(&[config, used, base, ("ruff.toml", settings)]);
        for _ in 0..2 {
            let run = rasp(dir.path(), &["lint", "--format", "concise"]);
            assert_eq!(run.code, Some(1), "{settings}: {}", run.said);
        }
        let run = rasp(dir.path(), &["lint", "--fix", "--unsafe-fixes"]);
        assert_eq!(
            run.code,
            Some(i32::from(!may_fix)),
            "{settings}: {}",
            run.said
        );
        let left = std::fs::read_to_string(dir.path().join("b.py")).unwrap();
        assert_eq!(left == used.1, !may_fix, "{settings}: {left}");
    }
}

#[test]
fn what_must_not_be_fixed_changes_what_the_cache_shows() {
    let dir = project(&[
        ("rasp.toml", "[rules]\n\"ruff/F401\" = \"error\"\n"),
        UNUSED,
        ("ruff.toml", "[lint]\nselect = [\"E\"]\n"),
    ]);
    let shown = || rasp(dir.path(), &["lint", "--output-format", "full"]).said;
    let before = shown();
    assert!(before.contains("F401 [*]"), "{before}");
    let settings = "[lint]\nselect = [\"E\"]\nunfixable = [\"F401\"]\n";
    std::fs::write(dir.path().join("ruff.toml"), settings).unwrap();
    for _ in 0..2 {
        let after = shown();
        assert!(!after.contains("F401 [*]"), "{after}");
        assert!(after.contains("F401"), "{after}");
    }
}

#[test]
fn a_python_rule_from_standard_input_keeps_what_must_not_be_fixed() {
    use std::io::Write;
    let dir = project(&[
        ("rasp.toml", "[rules]\n\"ruff/F401\" = \"error\"\n"),
        (
            "ruff.toml",
            "[lint]\nselect = [\"E\"]\nunfixable = [\"F401\"]\n",
        ),
    ]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "--stdin-filename", "a.py", "-"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(UNUSED.1.as_bytes()).unwrap();
    drop(input);
    let out = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout), UNUSED.1);
}

#[test]
fn a_folder_that_starts_afresh_takes_no_level_from_above() {
    let above = "[rules]\n\"oxlint/eslint/no-debugger\" = \"off\"\n\"ruff/F401\" = \"off\"\n";
    for (own, code) in [("root = true\n", 1), ("", 0)] {
        let files = [
            ("rasp.toml", above),
            ("part/rasp.toml", own),
            ("a.js", "debugger;\n"),
            ("part/a.js", "debugger;\n"),
            ("part/a.py", "import os\n"),
        ];
        let run = lint(&files, &[]);
        assert_eq!(run.code, Some(code), "{own}: {}", run.said);
        for file in ["part/a.js:1", "part/a.py:1"] {
            assert_eq!(run.said.contains(file), code == 1, "{own}: {}", run.said);
        }
        assert!(!run.said.contains("\na.js:1"), "{own}: {}", run.said);
    }
}

#[cfg(feature = "js")]
#[test]
fn a_rule_that_needs_types_is_not_missed_where_it_is_off() {
    let off = "\"oxlint/typescript/no-floating-promises\" = \"off\"\n";
    let everywhere = format!("[rules]\n{off}");
    let in_places = format!("[[overrides]]\nfiles = [\"src/**\"]\n[overrides.rules]\n{off}");
    let named = "\"rules\":{\"typescript/no-floating-promises\":\"error\"}";
    let of_root = named.to_owned();
    let of_files = format!("\"overrides\":[{{\"files\":[\"**/*.ts\"],{named}}}]");
    let of_tests = format!("\"overrides\":[{{\"files\":[\"tests/**\"],{named}}}]");
    for (on, settings, is_complete) in [
        (&of_root, "", false),
        (&of_root, everywhere.as_str(), true),
        (&of_root, in_places.as_str(), true),
        (&of_files, "", false),
        (&of_files, everywhere.as_str(), true),
        (&of_files, in_places.as_str(), true),
        (&of_tests, "", true),
    ] {
        let config = format!(
            "{{\"options\":{{\"typeAware\":true}},\"categories\":{{\"correctness\":\"off\"}},{on}}}"
        );
        let files = [
            (".oxlintrc.json", config.as_str()),
            ("rasp.toml", settings),
            ("src/a.ts", "export const a = 1;\n"),
        ];
        let run = lint(&files, &[]);
        let code = if is_complete { 0 } else { 2 };
        assert_eq!(run.code, Some(code), "{config} {settings}: {}", run.said);
    }
}

#[cfg(feature = "js")]
#[test]
fn the_config_of_oxlint_is_printed_with_the_levels_of_rasp_toml() {
    let files = [
        ("a.js", "export const a = 1;\n"),
        (
            "rasp.toml",
            "[rules]\n\"oxlint/eslint/no-debugger\" = \"off\"\n\"oxlint/eslint/no-var\" = \"error\"\n\"oxlint/import/no-cycle\" = \"warn\"\n",
        ),
    ];
    let printed = lint(&files, &["--print-config"]).said;
    let config: serde_json::Value = serde_json::from_str(&printed).unwrap();
    let level = |rule: &str| config["rules"][rule].as_str();
    assert_eq!(level("no-debugger"), Some("allow"), "{printed}");
    assert_eq!(level("no-var"), Some("deny"), "{printed}");
    assert_eq!(level("import/no-cycle"), Some("warn"), "{printed}");
    let plugins = config["plugins"].as_array().unwrap();
    assert!(plugins.iter().any(|plugin| plugin == "import"), "{printed}");

    let dir = project(&[
        ("a.js", "debugger;\nvar a = 1;\nexport { a };\n"),
        (".oxlintrc.json", &printed),
    ]);
    let run = rasp(dir.path(), &["lint", "--format", "concise"]);
    assert!(run.said.contains("no-var"), "{}", run.said);
    assert!(!run.said.contains("no-debugger"), "{}", run.said);
}

#[cfg(feature = "python")]
#[test]
fn the_settings_of_ruff_are_shown_with_the_levels_of_rasp_toml() {
    let files = [
        UNUSED,
        (
            "ruff.toml",
            "[lint]\nselect = [\"F\"]\nunfixable = [\"E711\"]\n",
        ),
        (
            "rasp.toml",
            "[rules]\n\"ruff/F401\" = \"off\"\n\"ruff/E711\" = \"error\"\n\"ruff/B006\" = \"error\"\n",
        ),
    ];
    let shown = lint(&files, &["--show-settings", "a.py"]).said;
    let (_, enabled) = shown.split_once("linter.rules.enabled = [").unwrap();
    let (enabled, fixed) = enabled.split_once("linter.rules.should_fix = [").unwrap();
    let fixed = fixed.split(']').next().unwrap();
    for (code, is_on, is_fixed) in [
        ("(F401)", false, false),
        ("(E711)", true, false),
        ("(B006)", true, true),
        ("(F841)", true, true),
    ] {
        assert_eq!(enabled.contains(code), is_on, "{code}: {shown}");
        assert_eq!(fixed.contains(code), is_fixed, "{code}: {shown}");
    }
}
