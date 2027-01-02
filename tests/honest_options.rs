use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", dir.join(".git/rasp-cache"))
        .env("RASP_OFFLINE", "1")
        .env("RASP_NO_DAEMON", "1")
        .env_remove("CI")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .stdin(Stdio::null());
    command
}

fn rasp(dir: &Path, args: &[&str]) -> Output {
    command(dir, args).output().unwrap()
}

fn write(dir: &Path, name: &str, content: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, content) in files {
        write(dir.path(), name, content);
    }
    dir
}

fn refused(dir: &Path, args: &[&str], said: &str) {
    let output = rasp(dir, args);
    let shown = text(&output);
    assert_eq!(output.status.code(), Some(2), "{args:?}: {shown}");
    assert!(shown.contains(said), "{args:?}: {said}: {shown}");
}

fn reported(output: &Output) -> Vec<(String, u64, String)> {
    let report: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", text(output)));
    let mut found: Vec<_> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            (
                found["path"].as_str().unwrap().to_owned(),
                found["line"].as_u64().unwrap(),
                found["rule"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    found.sort();
    found
}

const COMMENTS: [(&str, &str, &str); 24] = [
    ("ts", "//", ""),
    ("js", "/*", "*/"),
    ("jsx", "{/*", "*/}"),
    ("py", "#", ""),
    ("rs", "//", ""),
    ("go", "//", ""),
    ("java", "/**", "*/"),
    ("c", "/*", "*/"),
    ("css", "/*", "*/"),
    ("html", "<!--", "-->"),
    ("vue", "<!--", "-->"),
    ("svelte", "<!--", "-->"),
    ("md", "<!--", "-->"),
    ("sql", "--", ""),
    ("lua", "--[[", "]]"),
    ("rb", "#", ""),
    ("php", "#", ""),
    ("yml", "#", ""),
    ("toml", "#", ""),
    ("hs", "{-", "-}"),
    ("ml", "(*", "*)"),
    ("jinja", "{#", "#}"),
    ("erb", "<%#", "%>"),
    ("ps1", "<#", "#>"),
];

struct Dice(u64);

impl Dice {
    const fn roll(&mut self, sides: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % sides as u64) as usize
    }

    fn id(&mut self) -> String {
        const LETTERS: [char; 21] = [
            'a', 'b', 'c', 'X', 'Y', 'Z', '0', '1', '9', '_', '_', '_', '-', '.', '/', '@', ':',
            '+', '\u{e9}', '\u{444}', '\u{4e2d}',
        ];
        let length = 1 + self.roll(8);
        let rest: String = (0..length)
            .map(|_| LETTERS[self.roll(LETTERS.len())])
            .collect();
        format!("k{rest}z")
    }
}

#[test]
fn an_ignore_comment_silences_what_it_names_and_nothing_else() {
    let mut dice = Dice(7);
    let mut ids: Vec<String> = (0..60).map(|_| dice.id()).collect();
    ids.extend(["my_rule", "_a", "a_", "UPPER_CASE", "a.b", "a--b"].map(str::to_owned));
    ids.sort();
    ids.dedup();
    let mut config =
        String::from("[[custom]]\nid = \"always_on\"\npattern = \"MARK\"\nmessage = \"always\"\n");
    for (index, id) in ids.iter().enumerate() {
        write!(
            config,
            "\n[[custom]]\nid = \"{id}\"\npattern = \"MARK{index}\\\\b\"\nmessage = \"named\"\n"
        )
        .unwrap();
    }
    let dir = project(&[("rasp.toml", &config)]);
    let mut expected = Vec::new();
    for (extension, open, close) in COMMENTS {
        let mut content = String::new();
        let mut line = 0;
        for (index, id) in ids.iter().enumerate() {
            let shape = dice.roll(6);
            let named = match shape {
                0 => format!("rasp-ignore custom/{id}"),
                1 => format!("rasp-ignore: custom/{id}"),
                2 => format!("rasp-ignore max-lines, custom/{id}"),
                3 => format!("rasp-ignore custom/{id} -- a reason"),
                4 => format!("rasp-ignore custom/{id},max-lines"),
                _ => format!("rasp-ignore-next-line custom/{id}"),
            };
            line += 1;
            if shape == 5 {
                write!(content, "{open} {named} {close}\nMARK{index}\n").unwrap();
                line += 1;
            } else {
                writeln!(content, "MARK{index} {open} {named} {close}").unwrap();
            }
            expected.push((
                format!("a.{extension}"),
                line,
                "custom/always_on".to_owned(),
            ));
            if !close.is_empty() {
                line += 1;
                writeln!(content, "MARK{index} {open} rasp-ignore custom/{id}{close}").unwrap();
                expected.push((
                    format!("a.{extension}"),
                    line,
                    "custom/always_on".to_owned(),
                ));
            }
        }
        line += 1;
        writeln!(content, "MARK0 {open} rasp-ignore {close}").unwrap();
        line += 1;
        writeln!(content, "MARK0 {open} rasp-ignore custom/_nobody_ {close}").unwrap();
        expected.push((
            format!("a.{extension}"),
            line,
            "custom/always_on".to_owned(),
        ));
        expected.push((format!("a.{extension}"), line, format!("custom/{}", ids[0])));
        write(dir.path(), &format!("a.{extension}"), &content);
    }
    expected.sort();
    let output = rasp(dir.path(), &["check", "--format", "json"]);
    let found: Vec<_> = reported(&output)
        .into_iter()
        .filter(|(path, _, rule)| path != "rasp.toml" && rule.starts_with("custom/"))
        .collect();
    let missing: Vec<_> = expected.iter().filter(|e| !found.contains(e)).collect();
    let extra: Vec<_> = found.iter().filter(|f| !expected.contains(f)).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "missing {missing:?}, extra {extra:?}"
    );
}

const CUSTOM: &str = "[[custom]]\nid = \"my_rule\"\npattern = \"foo\"\nmessage = \"no foo\"\n";

#[test]
fn check_takes_both_spellings_of_a_custom_rule_and_no_unknown_one() {
    let dir = project(&[("rasp.toml", CUSTOM), ("a.txt", "foo  \n")]);
    for spelling in ["my_rule", "custom/my_rule"] {
        let output = rasp(
            dir.path(),
            &["check", "--rule", spelling, "--format", "json"],
        );
        assert_eq!(
            output.status.code(),
            Some(1),
            "{spelling}: {}",
            text(&output)
        );
        let custom = "custom/my_rule".to_owned();
        assert!(
            reported(&output)
                .iter()
                .any(|(path, _, rule)| path == "a.txt" && *rule == custom),
            "{spelling}: {}",
            text(&output)
        );
        assert!(
            reported(&output).iter().all(|(_, _, rule)| *rule == custom),
            "{spelling}"
        );
    }
    for unknown in ["custom/nope", "nope", "custom/", "", "max-line"] {
        let output = rasp(dir.path(), &["check", "--rule", unknown]);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{unknown}: {}",
            text(&output)
        );
        assert!(
            text(&output).contains(unknown),
            "{unknown}: {}",
            text(&output)
        );
    }
}

#[test]
fn check_names_each_rule_that_only_lint_runs() {
    let dir = project(&[("a.txt", "a\n")]);
    let said =
        |rule: &str| format!("`rasp check` does not run rule `{rule}`; `rasp lint` reports it");
    for rule in ["shellcheck/SC2086", "ruff/F401", "oxlint/no-debugger"] {
        refused(dir.path(), &["check", "--rule", rule], &said(rule));
        for rules in [[rule, "secrets"], ["secrets", rule]] {
            let args = ["check", "--rule", rules[0], "--rule", rules[1]];
            let output = rasp(dir.path(), &args);
            assert_eq!(output.status.code(), Some(0), "{}", text(&output));
            assert!(text(&output).contains(&said(rule)), "{}", text(&output));
            assert!(!text(&output).contains("`secrets`"), "{}", text(&output));
        }
    }
}

#[test]
fn both_spellings_of_a_custom_rule_set_its_level() {
    for spelling in ["my_rule", "custom/my_rule"] {
        for place in [
            "[rules]",
            "[[overrides]]\nfiles = [\"*.txt\"]\n[overrides.rules]",
        ] {
            let config = format!("{CUSTOM}\n{place}\n\"{spelling}\" = \"off\"\n");
            let dir = project(&[("rasp.toml", &config), ("a.txt", "foo\n")]);
            let output = rasp(dir.path(), &["check", "a.txt"]);
            assert_eq!(output.status.code(), Some(0), "{config}: {}", text(&output));
        }
    }
}

#[test]
fn deadcode_refuses_names_it_does_not_know() {
    let dir = project(&[
        (
            "package.json",
            "{\"name\": \"a\", \"main\": \"a.js\", \"workspaces\": [\"p/*\"]}\n",
        ),
        ("a.js", "export const a = 1;\n"),
        (
            "p/one/package.json",
            "{\"name\": \"one\", \"main\": \"i.js\"}\n",
        ),
        ("p/one/i.js", "console.log(1);\n"),
        ("p/one/left.js", "console.log(2);\n"),
        (
            "p/two/package.json",
            "{\"name\": \"two\", \"main\": \"i.js\"}\n",
        ),
        ("p/two/i.js", "console.log(1);\n"),
        ("p/two/left.js", "console.log(2);\n"),
    ]);
    for option in ["--include", "--exclude", "--fix-type"] {
        refused(dir.path(), &["deadcode", option, "bogus"], "bogus");
    }
    refused(dir.path(), &["deadcode", "-W", "nope"], "nope");
    refused(dir.path(), &["deadcode", "--min-confidence", "101"], "101");
    let one = rasp(dir.path(), &["deadcode", "-W", "one"]);
    assert!(text(&one).contains("p/one/left.js"), "{}", text(&one));
    assert!(!text(&one).contains("p/two/left.js"), "{}", text(&one));
    let fix = ["deadcode", "-W", "one", "--fix", "--allow-remove-files"];
    drop(rasp(dir.path(), &fix));
    assert!(!dir.path().join("p/one/left.js").exists());
    assert!(dir.path().join("p/two/left.js").exists());
}

#[test]
fn a_byte_range_of_python_changes_only_its_statement() {
    let source = "a  =  1\nb  =  2\nc  =  3\n";
    let dir = project(&[("a.py", source), ("b.py", source), ("a.js", "a  =  1\n")]);
    let range = ["fmt", "--range-start", "9", "--range-end", "12"];
    let output = rasp(dir.path(), &[&range[..], &["a.py"]].concat());
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    let now = std::fs::read_to_string(dir.path().join("a.py")).unwrap();
    assert_eq!(now, "a  =  1\nb = 2\nc  =  3\n");
    for files in [&["a.js", "b.py"][..], &["b.py", "a.py"], &["."], &[]] {
        refused(dir.path(), &[&range[..], files].concat(), "one file");
    }
    refused(
        dir.path(),
        &["fmt", "--range", "2-2", "--check", "a.js", "b.py"],
        "one file",
    );
    let left = std::fs::read_to_string(dir.path().join("b.py")).unwrap();
    assert_eq!(left, source);
}

const PAGE: &str = "<!doctype html>\n<html lang=\"en\"><head><title>a</title><meta name=\"viewport\" content=\"width=device-width\"><meta name=\"description\" content=\"About a\"></head><body><h1>a</h1></body></html>\n";

#[test]
fn the_static_audit_refuses_what_it_cannot_do() {
    let dir = project(&[("dist/index.html", PAGE), ("empty/a.txt", "a\n")]);
    let audit = ["audit", "web", "dist", "--static-only"];
    let fine = rasp(dir.path(), &audit);
    assert_eq!(fine.status.code(), Some(0), "{}", text(&fine));
    refused(
        dir.path(),
        &["audit", "web", "empty", "--static-only"],
        "page",
    );
    for (more, said) in [
        (&["--runs", "2"][..], "--runs"),
        (&["--runs", "0"], "0"),
        (&["--form-factor", "mobile"], "--form-factor"),
        (&["--chrome", "system"], "--chrome"),
        (&["--baseline", "a.json"], "--baseline"),
        (&["--update-baseline"], "--update-baseline"),
        (&["--page", "/nope/"], "/nope/"),
    ] {
        refused(dir.path(), &[&audit[..], more].concat(), said);
    }
    for (config, said) in [
        ("[audit.web]\nruns = 0\n", "runs"),
        ("[audit.web.static.rules]\nnope = \"error\"\n", "nope"),
    ] {
        write(dir.path(), "rasp.toml", config);
        refused(dir.path(), &audit, said);
    }
}

#[test]
fn a_pack_rule_without_a_level_is_shown_as_the_error_it_is() {
    let pack = r#"{"schemaVersion": 1, "minRasp": "0.1.0", "name": "me/house", "version": "1.0.0", "custom": [{"id": "me/no-foo", "pattern": "foo", "message": "no foo", "files": ["*.txt"]}]}"#;
    let dir = project(&[
        ("house.json", pack),
        ("a.txt", "foo\n"),
        ("rasp.toml", "[doctor]\npacks = [\"./house.json\"]\n"),
    ]);
    let shown = rasp(dir.path(), &["doctor", "packs", "show", "./house.json"]);
    let row = text(&shown);
    let row = row.lines().find(|line| line.contains("no-foo")).unwrap();
    assert!(row.contains("error") && !row.contains("warn"), "{row}");
    let is_found = || text(&rasp(dir.path(), &["doctor"])).contains("1 error");
    assert!(is_found());
    for spelling in ["me/no-foo", "custom/me/no-foo"] {
        let off = format!(
            "[doctor]\npacks = [\"./house.json\"]\n[doctor.rules]\n\"{spelling}\" = \"off\"\n"
        );
        write(dir.path(), "rasp.toml", &off);
        assert!(!is_found(), "{spelling}");
    }
}

#[test]
fn the_doctor_refuses_rules_it_does_not_know() {
    let dir = project(&[("a.js", "debugger;\n")]);
    for unknown in [
        "nope",
        "ruff/ZZ999",
        "eslint/no-such-rule",
        "custom/nope",
        "ruff/",
    ] {
        write(
            dir.path(),
            "rasp.toml",
            &format!("[doctor.rules]\n\"{unknown}\" = \"off\"\n"),
        );
        refused(dir.path(), &["doctor"], unknown);
    }
    write(
        dir.path(),
        "rasp.toml",
        "[doctor.rules]\n\"eslint/no-debugger\" = \"off\"\n\"ruff/F401\" = \"off\"\nmax-lines = \"off\"\n",
    );
    let known = rasp(dir.path(), &["doctor"]);
    assert_ne!(known.status.code(), Some(2), "{}", text(&known));
}

#[test]
fn a_custom_rule_with_an_empty_list_of_files_checks_every_file() {
    let dir = project(&[
        ("a.ts", "const forbidden = 1;\n"),
        ("b.py", "forbidden = 1\n"),
    ]);
    let rule = "[[custom]]\nid = \"x\"\npattern = \"forbidden\"\nmessage = \"no\"\n";
    for files in ["", "files = []\n"] {
        write(dir.path(), "rasp.toml", &format!("{rule}{files}"));
        let output = rasp(dir.path(), &["check"]);
        assert_eq!(output.status.code(), Some(1), "{}", text(&output));
        for file in ["a.ts", "b.py"] {
            assert!(text(&output).contains(file), "{}", text(&output));
        }
    }
}

#[test]
fn values_that_name_nothing_are_refused() {
    let files: [(&str, &str); 5] = [
        (".env", "A=1\n"),
        ("locales/en.json", "{\"a\": \"Hello\"}\n"),
        ("locales/de.json", "{\"a\": \"Hallo\"}\n"),
        ("d.json", "{\"a\": 1}\n"),
        ("a.ts", "export const a = 1;\n"),
    ];
    let dir = project(&files);
    let custom = "[[custom]]\nid = \"x\"\n";
    let rows: Vec<(String, &[&str], &str)> = vec![
        ("root = \"zz\"\n".into(), &["check"], "root"),
        (
            format!("{custom}pattern = \"\"\nmessage = \"m\"\n"),
            &["check"],
            "custom.pattern",
        ),
        (
            format!("{custom}pattern = \"a\"\nmessage = \"\"\n"),
            &["check"],
            "custom.message",
        ),
        (
            format!("{custom}pattern = \"a\"\nmessage = \"m\"\nfiles = [\"\"]\n"),
            &["check"],
            "custom.files",
        ),
        (
            "[[overrides]]\nfiles = []\n".into(),
            &["check"],
            "overrides.files",
        ),
        (
            "[[overrides]]\nfiles = [\"\"]\n".into(),
            &["check"],
            "overrides.files",
        ),
        (
            "[[fmt.overrides]]\nfiles = []\n".into(),
            &["fmt", "--check"],
            "fmt.overrides.files",
        ),
        ("[files]\nexclude = [\"\"]\n".into(), &["check"], "glob"),
        (
            "[[schema.mappings]]\nfiles = \"\"\nschema = \"s.json\"\n".into(),
            &["schema", "validate"],
            "mappings.files",
        ),
        (
            "[schema]\nzz = 1\n".into(),
            &["schema", "validate", "d.json"],
            "zz",
        ),
        ("[env.vars.\"A B\"]\n".into(), &["env", "check"], "A B"),
        (
            "[env.vars.A]\nvalues = [\"1\"]\n".into(),
            &["env", "check"],
            "values",
        ),
        (
            "[env.vars.A]\npattern = \"1\"\n".into(),
            &["env", "check"],
            "pattern",
        ),
        (
            "[env.vars.A]\ntype = \"bool\"\nmin = 1\n".into(),
            &["env", "check"],
            "min",
        ),
        (
            "[env.vars.A]\ntype = \"int\"\nmin = 3\nmax = 1\n".into(),
            &["env", "check"],
            "above max",
        ),
        (
            "[env]\nexample = \"nope\"\n".into(),
            &["env", "check"],
            "nope",
        ),
        ("[i18n]\nsource = \"zz\"\n".into(), &["i18n", "check"], "zz"),
        (
            "[i18n]\nlocales = [\"zz\"]\n".into(),
            &["i18n", "check"],
            "zz",
        ),
        (
            "[i18n]\nlocales = [\"de\", \"zz\"]\n".into(),
            &["i18n", "translate", "--print-prompt"],
            "zz",
        ),
        (
            "[i18n]\npaths = [\"nope/{locale}.json\"]\n".into(),
            &["i18n", "check"],
            "nope",
        ),
        (
            "[i18n]\nkey-separator = \"\"\n".into(),
            &["i18n", "check"],
            "key-separator",
        ),
        (
            "[i18n.translate]\nbatch-size = 0\n".into(),
            &["i18n", "check"],
            "batch-size",
        ),
        (
            "[i18n.translate.agents.me]\ncommand = []\n".into(),
            &["i18n", "translate", "--list-agents"],
            "me",
        ),
    ];
    for (config, args, said) in rows {
        write(dir.path(), "rasp.toml", &config);
        let output = rasp(dir.path(), args);
        let shown = text(&output);
        assert_eq!(output.status.code(), Some(2), "{config}: {shown}");
        assert!(shown.contains(said), "{config}: {shown}");
    }
}

#[test]
fn options_that_name_nothing_are_refused() {
    let dir = project(&[
        ("locales/en.json", "{\"a\": \"Hello\"}\n"),
        ("locales/de.json", "{\"a\": \"Hallo\"}\n"),
        ("a.js", "const a = 1;\n"),
    ]);
    for (args, said) in [
        (&["fmt", "--check", "--ignore-path", "zz"][..], "zz"),
        (&["i18n", "translate", "--agent", "zz-agent"], "zz-agent"),
        (&["i18n", "translate", "--key", "zz.*"], "zz.*"),
        (&["i18n", "translate", "--apply", "zz.json"], "zz.json"),
        (&["i18n", "translate", "--batch-size", "0"], "0"),
        (&["i18n", "extract", "--function", ""], "function"),
        (&["i18n", "extract", "--function", "a b"], "a b"),
        (&["i18n", "split", "locales/en.json", "--depth", "0"], "0"),
    ] {
        refused(dir.path(), args, said);
    }
}

#[test]
fn a_locale_without_a_file_is_told_from_a_name_that_is_none() {
    let refuses = |files: &[(&str, &str)], locales: &str, args: &[&str]| {
        let config = format!("[i18n]\nlocales = [{locales}]\n");
        let dir = project(&[files, &[("rasp.toml", config.as_str())]].concat());
        let output = rasp(dir.path(), args);
        let shown = text(&output);
        let is_refused = output.status.code() == Some(2);
        assert_eq!(is_refused, shown.contains("no locale file has"), "{shown}");
        (is_refused, shown.contains("warning: found no file for fr"))
    };
    let web = [
        ("locales/en.json", "{\"a\": \"Hello\"}\n"),
        ("locales/de.json", "{\"a\": \"Hallo\"}\n"),
    ];
    let strings = "<resources>\n    <string name=\"a\">Shop</string>\n</resources>\n";
    let app = [
        ("res/values/strings.xml", strings),
        ("res/values-de/strings.xml", strings),
    ];
    let check: &[&str] = &["i18n", "check"];
    let translate: &[&str] = &["i18n", "translate", "--print-prompt"];
    let both = "\"fr\", \"de\"";
    assert_eq!(refuses(&web, both, check), (false, true));
    assert_eq!(refuses(&web, both, translate), (true, false));
    assert_eq!(refuses(&web, "\"fr\"", check), (true, false));
    assert_eq!(refuses(&web, "\"zz\", \"de\"", check), (true, false));
    assert_eq!(refuses(&app, both, check), (false, false));
    assert_eq!(refuses(&app, both, translate), (false, false));
    assert_eq!(refuses(&app, "\"zz\", \"de\"", check), (true, false));
}

#[test]
fn an_env_list_that_matches_no_file_is_said() {
    let dir = project(&[("rasp.toml", "[env]\nfiles = [\".env.nowhere\"]\n")]);
    let output = rasp(dir.path(), &["env", "check"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    assert!(text(&output).contains("no file matches `files` in [env]: .env.nowhere"));
}

fn colored(dir: &Path, name: &str, value: &str) -> bool {
    let output = command(dir, &["check"])
        .env_remove("NO_COLOR")
        .env_remove("FORCE_COLOR")
        .env_remove("CLICOLOR_FORCE")
        .env(name, value)
        .output()
        .unwrap();
    text(&output).contains('\u{1b}')
}

const OFF: [&str; 7] = ["", "0", "false", "no", "off", "FALSE", " 0 "];

#[test]
fn a_switch_that_says_no_is_off() {
    let dir = project(&[
        (
            "rasp.toml",
            &format!("{CUSTOM}\n[tasks.build]\nrun = \"echo built\"\n"),
        ),
        ("a.txt", "foo\n"),
        ("s.json", "{\"$schema\": \"http://127.0.0.1:9/s.json\"}\n"),
    ]);
    for off in OFF {
        assert!(
            !colored(dir.path(), "FORCE_COLOR", off),
            "FORCE_COLOR={off}"
        );
        assert!(
            !colored(dir.path(), "CLICOLOR_FORCE", off),
            "CLICOLOR_FORCE={off}"
        );
    }
    assert!(colored(dir.path(), "FORCE_COLOR", "1"));
    let fetched = |value: &str| {
        let args = ["schema", "validate", "s.json"];
        text(
            &command(dir.path(), &args)
                .env("RASP_OFFLINE", value)
                .output()
                .unwrap(),
        )
    };
    for on in ["1", "true", "yes"] {
        assert!(
            fetched(on).contains("RASP_OFFLINE"),
            "{on}: {}",
            fetched(on)
        );
    }
    for off in OFF {
        assert!(
            !fetched(off).contains("RASP_OFFLINE"),
            "{off}: {}",
            fetched(off)
        );
    }
    let in_actions = |value: &str| {
        let output = command(dir.path(), &["check"])
            .env("GITHUB_ACTIONS", value)
            .output();
        text(&output.unwrap()).contains("::error")
    };
    let groups = |value: &str| {
        let output = command(dir.path(), &["run", "build", "--force"])
            .env("GITHUB_ACTIONS", value)
            .output();
        text(&output.unwrap()).contains("::group::")
    };
    assert!(in_actions("true") && groups("true"));
    for off in OFF {
        assert!(!in_actions(off), "GITHUB_ACTIONS={off}");
        assert!(!groups(off), "GITHUB_ACTIONS={off}");
    }
}

#[test]
fn a_variable_that_names_no_program_is_said() {
    let dir = project(&[("dist/index.html", PAGE)]);
    let missing: PathBuf = dir.path().join("no-such-chrome");
    let output = command(dir.path(), &["audit", "web", "dist", "--chrome", "system"])
        .env("CHROME_PATH", &missing)
        .env("RASP_LIGHTHOUSE", dir.path())
        .output()
        .unwrap();
    let shown = text(&output);
    assert_eq!(output.status.code(), Some(2), "{shown}");
    let told = format!("CHROME_PATH is {}, which is not a file", missing.display());
    assert!(shown.contains(&told), "{shown}");
}

#[cfg(unix)]
#[test]
fn a_setting_of_the_daemon_that_is_no_number_is_said() {
    let dir = project(&[("dist/index.html", PAGE)]);
    for name in [
        "RASP_DAEMON_AFTER_MS",
        "RASP_DAEMON_WAIT_MS",
        "RASP_DAEMON_IDLE_SECS",
    ] {
        let output = command(dir.path(), &["check"])
            .env_remove("RASP_NO_DAEMON")
            .env(name, "soon")
            .output()
            .unwrap();
        let has_daemon = cfg!(unix);
        let expected = if has_daemon { 2 } else { 0 };
        let shown = text(&output);
        assert_eq!(output.status.code(), Some(expected), "{name}: {shown}");
        assert_eq!(shown.contains(name), has_daemon, "{shown}");
    }
}

fn accepted(output: &Output) -> String {
    let shown = text(output);
    assert_ne!(output.status.code(), Some(2), "{shown}");
    shown
}

#[test]
fn a_new_project_may_name_files_that_do_not_exist_yet() {
    let i18n = "[i18n]\nsource = \"en\"\nlocales = [\"de\"]\npaths = [\"texts/{locale}.json\"]\n";
    let dir = project(&[("rasp.toml", i18n), ("a.ts", "export const a = 1;\n")]);
    for args in [
        &["i18n", "check"][..],
        &["i18n", "extract"],
        &["i18n", "translate", "--print-prompt"],
    ] {
        let output = rasp(dir.path(), args);
        assert_eq!(output.status.code(), Some(0), "{args:?}: {}", text(&output));
        let warned = "warning: no locale file matches `paths` in [i18n]: texts/{locale}.json";
        assert_eq!(text(&output).matches(warned).count(), 1, "{args:?}");
    }
    write(dir.path(), "locales/en.json", "{\"a\": \"Hello\"}\n");
    refused(
        dir.path(),
        &["i18n", "check"],
        "found locales/{locale}.json",
    );
    for example in [".env.example", "config/env.example", ".env.sample"] {
        write(
            dir.path(),
            "rasp.toml",
            &format!("[env]\nexample = \"{example}\"\n"),
        );
        let output = rasp(dir.path(), &["env", "check"]);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output));
        let warned = format!("`example` in [env] does not exist yet: {example}");
        assert!(text(&output).contains(&warned), "{}", text(&output));
    }
    write(
        dir.path(),
        "rasp.toml",
        "[[overrides]]\nfiles = [\"later/**\"]\nrules = { no-em-dash = \"off\" }\n\n[[fmt.overrides]]\nfiles = [\"later/*.ts\"]\noptions = { semi = false }\n",
    );
    for args in [&["check"][..], &["fmt", "--check"]] {
        drop(accepted(&rasp(dir.path(), args)));
    }
}

#[test]
fn a_translation_function_may_belong_to_an_object() {
    for function in [
        "t",
        "$t",
        "i18n.t",
        "this.$t",
        "I18n.t",
        "intl.formatMessage",
    ] {
        let dir = project(&[
            ("locales/en.json", "{\"home\": {\"title\": \"Welcome\"}}\n"),
            (
                "src/page.tsx",
                "export const Page = () => <p>Hello out there</p>;\n",
            ),
        ]);
        let args = ["i18n", "extract", "--write", "--function", function];
        let shown = accepted(&rasp(dir.path(), &args));
        let page = std::fs::read_to_string(dir.path().join("src/page.tsx")).unwrap();
        assert!(page.contains(&format!("{{{function}(\"")), "{page}{shown}");
    }
    let dir = project(&[("locales/en.json", "{\"a\": \"Hello\"}\n")]);
    for wrong in [".t", "t.", "i18n..t", "1t", "t()"] {
        let args = ["i18n", "extract", "--function", wrong];
        refused(dir.path(), &args, "use one such as t, $t or i18n.t");
    }
}

#[test]
fn an_agent_is_only_needed_when_there_is_something_to_ask() {
    let dir = project(&[
        ("locales/en.json", "{\"a\": \"Hello\"}\n"),
        ("locales/de.json", "{\"a\": \"Hallo\"}\n"),
    ]);
    let translate = |agent: &str| {
        command(
            dir.path(),
            &["i18n", "translate", "--agent", agent, "--yes"],
        )
        .env("PATH", dir.path())
        .output()
        .unwrap()
    };
    for agent in ["claude", "codex", "gemini"] {
        let output = translate(agent);
        assert_eq!(output.status.code(), Some(0), "{agent}: {}", text(&output));
    }
    assert_eq!(translate("claud").status.code(), Some(2));
    write(dir.path(), "locales/de.json", "{}\n");
    let output = translate("claude");
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    assert!(text(&output).contains("agent `claude` is not installed"));
}

#[test]
fn a_type_in_an_env_schema_may_leave_its_options_empty() {
    let dir = project(&[(".env", "A=abc\n")]);
    for (kind, code) in [
        ("string()", 0),
        ("string(min=1,)", 0),
        ("string( min=1 , max=9 )", 0),
        ("string(min)", 1),
        ("string(size=3)", 1),
    ] {
        write(dir.path(), ".env.schema", &format!("# @type={kind}\nA=\n"));
        let output = rasp(dir.path(), &["env", "check"]);
        assert_eq!(
            output.status.code(),
            Some(code),
            "{kind}: {}",
            text(&output)
        );
        let said = text(&output).contains("use min= or max=");
        assert_eq!(said, code == 1, "{kind}: {}", text(&output));
    }
}

#[test]
fn a_workspace_may_be_named_by_its_folder_in_any_form() {
    let dir = project(&[
        (
            "package.json",
            "{\"name\": \"a\", \"workspaces\": [\"p/*\"]}\n",
        ),
        ("p/one/package.json", "{\"name\": \"@a/one\"}\n"),
        ("p/one/left.js", "console.log(2);\n"),
        ("p/two/package.json", "{\"name\": \"@a/two\"}\n"),
        ("p/two/left.js", "console.log(2);\n"),
    ]);
    for name in ["@a/one", "p/one", "p/one/", "./p/one", "./p/one/"] {
        let shown = text(&rasp(dir.path(), &["deadcode", "-W", name]));
        assert!(shown.contains("p/one/left.js"), "{name}: {shown}");
        assert!(!shown.contains("p/two/left.js"), "{name}: {shown}");
    }
    for root in [".", "./"] {
        let shown = accepted(&rasp(dir.path(), &["deadcode", "-W", root]));
        assert!(shown.contains("left.js"), "{root}: {shown}");
    }
    refused(
        dir.path(),
        &["deadcode", "-W", "nope"],
        "found a, @a/one, @a/two",
    );
}

#[test]
fn a_project_of_a_repository_without_a_manifest_may_be_named_by_its_folder() {
    let dir = project(&[
        ("web/package.json", "{\"name\": \"shop\"}\n"),
        ("web/left.js", "console.log(2);\n"),
        ("api/package.json", "{\"name\": \"server\"}\n"),
        ("api/left.js", "console.log(2);\n"),
    ]);
    for name in ["shop", "web", "web/", "./web"] {
        let shown = text(&rasp(dir.path(), &["deadcode", "-W", name]));
        assert!(shown.contains("web/left.js"), "{name}: {shown}");
        assert!(!shown.contains("api/left.js"), "{name}: {shown}");
    }
    refused(dir.path(), &["deadcode", "-W", "nope"], "nope");
}

#[test]
fn a_list_of_languages_may_end_with_a_comma() {
    let dir = project(&[("a.py", "x = 1\n"), ("a.js", "x = 1;\n")]);
    for types in ["Python,", "Python, ", ",Python"] {
        let output = rasp(dir.path(), &["loc", "--types", types]);
        assert_eq!(output.status.code(), Some(0), "{types}: {}", text(&output));
        let shown = text(&output);
        assert!(shown.contains("Python") && !shown.contains("JavaScript"));
    }
}

#[test]
fn an_unknown_language_is_named_and_left_out_as_in_tokei() {
    let dir = project(&[("a.py", "x = 1\n"), ("a.js", "x = 1;\n")]);
    for (types, counted) in [("Python,zz", 1), ("zz,PYTHON", 1), ("zz", 0)] {
        let output = rasp(dir.path(), &["loc", "--output", "json", "--types", types]);
        let said = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{types}: {said}");
        assert_eq!(said.matches("unknown language `zz` in --types").count(), 1);
        let shown: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(shown["Total"]["code"], counted, "{types}: {shown}");
        assert!(shown["JavaScript"].is_null(), "{types}: {shown}");
    }
}

#[test]
fn an_ignore_file_is_looked_up_from_the_folder_you_are_in() {
    let dir = project(&[
        (".fmtignore", "sub/left/\n"),
        ("sub/.fmtignore-here", "left/\n"),
        ("sub/left/a.js", "const a   = 1\n"),
        ("sub/b.js", "const b   = 1\n"),
    ]);
    let sub = dir.path().join("sub");
    for file in [
        ".fmtignore-here",
        "./.fmtignore-here",
        "../.fmtignore",
        ".fmtignore",
    ] {
        let output = command(dir.path(), &["fmt", "--check", "--ignore-path", file])
            .current_dir(&sub)
            .output()
            .unwrap();
        let shown = text(&output);
        assert_eq!(output.status.code(), Some(1), "{file}: {shown}");
        assert!(shown.contains("sub/b.js"), "{file}: {shown}");
        assert!(!shown.contains("a.js"), "{file}: {shown}");
    }
}

#[test]
fn a_refused_format_run_writes_nothing() {
    let untidy = "x   =  1\n";
    let dir = project(&[("a.py", untidy), ("b.py", untidy)]);
    for args in [
        &["fmt", "--ignore-path", "zz"][..],
        &["fmt", "--range", "1-1"],
        &["fmt", "--range", "1-1", "a.py", "b.py"],
    ] {
        let output = rasp(dir.path(), args);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {}", text(&output));
        for file in ["a.py", "b.py"] {
            let left = std::fs::read_to_string(dir.path().join(file)).unwrap();
            assert_eq!(left, untidy, "{args:?}: {file}");
        }
    }
}

#[test]
fn a_refused_value_is_named_with_its_key_and_what_is_allowed() {
    for (config, said) in [
        (
            "[files]\nexclude = [\"\"]\n",
            "matches every file) in [files.exclude]",
        ),
        (
            "[i18n]\nexclude = [\"\"]\n",
            "matches every file) in [i18n.exclude]",
        ),
        (
            "[[overrides]]\nfiles = []\n",
            "at least one glob, such as `src/**`) in [overrides.files]",
        ),
        (
            "[[custom]]\nid = \"a\"\npattern = \"\"\nmessage = \"m\"\n",
            "at least one character) in [custom.pattern]",
        ),
        (
            "[audit.web]\nruns = 0\n",
            "expected a whole number of 1 or more in [audit.web.runs]",
        ),
        (
            "[audit.web]\nruns = \"three\"\n",
            "expected a whole number of 1 or more in [audit.web.runs]",
        ),
        (
            "[i18n.translate]\nbatch-size = 0\n",
            "expected a whole number of 1 or more in [i18n.translate.batch-size]",
        ),
    ] {
        let dir = project(&[("rasp.toml", config), ("a.txt", "a\n")]);
        refused(dir.path(), &["check"], said);
    }
}

#[cfg(unix)]
#[test]
fn a_file_name_in_a_warning_sends_nothing_to_the_terminal() {
    let python = project(&[("p\u{1b}cred.py", "def f(:\n")]);
    let php = project(&[("m\u{1b}cred.php", "<?php if (\n")]);
    for (dir, args) in [
        (&python, &["deadcode", "."][..]),
        (&php, &["fmt", "--check"]),
    ] {
        let shown = text(&rasp(dir.path(), args));
        assert!(shown.contains("cred"), "{args:?}: {shown}");
        assert!(!shown.contains('\u{1b}'), "{args:?}: {shown:?}");
    }
}

#[test]
fn a_text_of_the_config_in_a_warning_sends_nothing_to_the_terminal() {
    let example = project(&[
        ("rasp.toml", "[env]\nexample = \"\\u001bcred.example\"\n"),
        (".env", "A=1\n"),
    ]);
    let locale = project(&[
        ("rasp.toml", "[i18n]\nlocales = [\"en\", \"\\u001bcred\"]\n"),
        ("locales/en.json", "{\"a\": \"b\"}\n"),
    ]);
    let name = if cfg!(windows) {
        "pcred.py"
    } else {
        "p\u{1b}cred.py"
    };
    let python = project(&[(name, "def f(:\n")]);
    for (dir, args) in [
        (&example, &["env", "check"][..]),
        (&locale, &["i18n", "check"]),
        (&python, &["deadcode", "."]),
    ] {
        let shown = text(&rasp(dir.path(), args));
        assert!(shown.contains("cred"), "{args:?}: {shown}");
        assert!(!shown.contains('\u{1b}'), "{args:?}: {shown:?}");
    }
    let dir = project(&[
        ("rasp.toml", "[env]\nfiles = [\".env.\\u001bcred\"]\n"),
        ("package.json", "{\"main\": \"index.js\"}"),
        ("index.js", "console.log(1);\n"),
        ("knip.json", "{\"\\u001bcred\": true}"),
    ]);
    for args in [["env", "check"], ["deadcode", "."]] {
        let output = rasp(dir.path(), &args);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output));
        assert!(text(&output).contains("cred"), "{}", text(&output));
        assert!(!text(&output).contains('\u{1b}'), "{:?}", text(&output));
    }
}
