#[path = "smoke/languages.rs"]
mod languages;
#[path = "cli/sandbox.rs"]
#[expect(
    dead_code,
    reason = "the smoke test needs only a part of the shared sandbox"
)]
mod sandbox;
#[path = "support/skip.rs"]
mod skip;

use std::collections::BTreeSet;
use std::io::Write as _;
use std::process::Stdio;

use languages::{LANGUAGES, Language, Level};
use quick_xml::events::Event;
use sandbox::{Run, Sandbox, run};
use serde_json::Value;

macro_rules! commands {
    ($($name:ident: $command:literal,)*) => {
        const COVERED: &[&str] = &[$($command),*];

        mod command {
            $(#[test]
            fn $name() {
                super::$name();
            })*
        }
    };
}

commands! {
    check: "check",
    rules: "rules",
    explain: "explain",
    fmt: "fmt",
    lint: "lint",
    spell: "spell",
    schema: "schema",
    schema_validate: "schema validate",
    schema_audit_urls: "schema audit-urls",
    env_check: "env check",
    mcp: "mcp",
    hook: "hook",
    init: "init",
    grep: "grep",
    files: "files",
    loc: "loc",
    licenses: "licenses",
    hooks_install: "hooks install",
    hooks_uninstall: "hooks uninstall",
    hooks_run: "hooks run",
    hooks_list: "hooks list",
    hooks_migrate: "hooks migrate",
    config_migrate: "config migrate",
    workspaces: "workspaces",
    i18n_check: "i18n check",
    i18n_extract: "i18n extract",
    i18n_split: "i18n split",
    i18n_merge: "i18n merge",
    i18n_translate: "i18n translate",
    audit_web: "audit web",
    audit_merge: "audit merge",
    new_package: "new package",
    run_pipeline: "run",
    plan: "plan",
    tasks: "tasks",
    deadcode: "deadcode",
    doctor: "doctor",
    doctor_update: "doctor update",
    doctor_packs_list: "doctor packs list",
    doctor_packs_show: "doctor packs show",
    doctor_packs_verify: "doctor packs verify",
    cache_stats: "cache stats",
    cache_clean: "cache clean",
}

macro_rules! languages {
    ($($name:ident,)*) => {
        const TESTED: &[&str] = &[$(stringify!($name)),*];

        mod language {
            $(#[test]
            fn $name() {
                super::language(stringify!($name));
            })*
        }
    };
}

languages! {
    python, javascript, typescript, react, next, rust, go, ruby, java, kotlin, dart, swift, c,
    shell, sql, dockerfile, yaml, toml, json, markdown, css, html, graphql, vue, svelte, php, terraform,
    protobuf, actions,
}

fn subcommands(help: &str) -> Vec<String> {
    help.lines()
        .skip_while(|line| *line != "Commands:")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .filter(|line| line.starts_with("  ") && !line.starts_with("   "))
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(str::to_owned)
        .collect()
}

#[test]
fn every_command_has_help_and_a_scenario() {
    let empty = Sandbox::new(&[]);
    let mut open = vec![Vec::<String>::new()];
    let mut callable = BTreeSet::new();
    let mut nodes = 0;
    while let Some(path) = open.pop() {
        nodes += 1;
        let name = path.join(" ");
        let long = empty
            .rasp(&[path.as_slice(), &["--help".to_owned()]].concat())
            .exits(0);
        assert!(long.stdout.to_lowercase().contains("usage:"), "{long}");
        drop(
            empty
                .rasp(&[path.as_slice(), &["-h".to_owned()]].concat())
                .exits(0),
        );
        let unknown = [path.as_slice(), &["--no-such-flag".to_owned()]].concat();
        let refused = empty.rasp(&unknown);
        assert_eq!(refused.code, Some(2), "{refused}");
        assert!(!refused.stderr.is_empty(), "{refused}");
        let below = subcommands(&long.stdout);
        let needs_one = long
            .stdout
            .lines()
            .any(|line| line.starts_with("Usage: ") && line.ends_with(" <COMMAND>"));
        if !path.is_empty() && !needs_one {
            _ = callable.insert(name);
        }
        for command in below {
            open.push([path.as_slice(), &[command]].concat());
        }
    }
    assert!(nodes > 45, "the help was not read to the end: {nodes}");
    assert_eq!(
        callable,
        COVERED.iter().map(|name| (*name).to_owned()).collect(),
        "every command of `rasp --help` needs a scenario here, and nothing else"
    );
    assert!(empty.files().is_empty(), "--help wrote into the project");
}

#[test]
fn every_sample_has_a_test() {
    let named: Vec<&str> = LANGUAGES.iter().map(|language| language.name).collect();
    assert_eq!(named, TESTED);
}

fn with_toolchain(repo: &Sandbox, args: &[&str]) -> Run {
    let mut command = repo.command(args);
    let own = |name: &str| std::env::home_dir().map(|home| home.join(name));
    for (variable, folder) in [("RUSTUP_HOME", ".rustup"), ("CARGO_HOME", ".cargo")] {
        if std::env::var_os(variable).is_none()
            && let Some(folder) = own(folder)
        {
            _ = command.env(variable, folder);
        }
    }
    for (variable, reference) in [
        ("RASP_RUBOCOP", "RASP_PARITY_RUBOCOP"),
        ("RASP_SWIFT_FORMAT", "RASP_PARITY_SWIFT_FORMAT"),
        ("RASP_JAVA", "RASP_PARITY_JAVA"),
        ("RASP_DART", "RASP_PARITY_DART"),
    ] {
        if let Some(path) = std::env::var_os(reference).filter(|path| !path.is_empty()) {
            _ = command.env(variable, path);
        }
    }
    run(&mut command)
}

fn missing_tool(language: &Language, runs: &[&Run]) -> bool {
    let missing = runs
        .iter()
        .flat_map(|run| run.stderr.lines().chain(run.stdout.lines()))
        .find(|line| {
            (line.contains(" is not installed, so ") && line.contains(" were not "))
                || (cfg!(windows)
                    && line.contains("install Swift from https://www.swift.org/install"))
        });
    let Some(line) = missing else {
        return false;
    };
    for run in runs {
        assert!(!run.stdout.contains("no problems"), "{run}");
    }
    if cfg!(windows) && language.name == "swift" {
        drop(writeln!(
            std::io::stderr(),
            "SKIPPED the Swift comparison on Windows: {line}"
        ));
    } else {
        skip::skip(line);
    }
    true
}

fn holds(run: &Run, path: &str) -> bool {
    format!("{}{}", run.stdout, run.stderr)
        .replace('\\', "/")
        .contains(path)
}

fn found(report: &Value) -> Vec<(String, String)> {
    report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            (
                found["path"].as_str().unwrap().replace('\\', "/"),
                found["rule"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn language(name: &str) {
    let language = LANGUAGES
        .iter()
        .find(|language| language.name == name)
        .unwrap();
    a_messy_file_is_formatted_once(language);
    a_planted_problem_is_found_and_fixed(language);
    a_broken_file_is_never_clean(language);
}

fn a_messy_file_is_formatted_once(language: &Language) {
    let (messy, before) = language.messy;
    let (clean, _) = language.clean;
    let repo = Sandbox::new(&[language.support, &[language.messy, language.clean]].concat());
    let start = repo.files();
    let checked = with_toolchain(&repo, &["fmt", "--check", "."]);
    assert_eq!(repo.files(), start, "fmt --check wrote: {checked}");
    let named = with_toolchain(&repo, &["fmt", "--check", messy]);
    if missing_tool(language, &[&checked, &named]) {
        assert_eq!(named.code, Some(2), "{named}");
        return;
    }
    if !language.formatted {
        assert_eq!(checked.code, Some(0), "{checked}");
        return;
    }
    assert_eq!(checked.code, Some(1), "{checked}");
    assert_eq!(named.code, Some(1), "{named}");
    assert!(holds(&checked, messy), "{checked}");
    assert!(!holds(&checked, clean), "{checked}");

    let wrote = with_toolchain(&repo, &["fmt", "."]).exits(0);
    assert_ne!(repo.read(messy), before, "{wrote}");
    let after = repo.files();
    let changed: Vec<&String> = after
        .iter()
        .filter(|(path, bytes)| start.get(*path) != Some(*bytes))
        .map(|(path, _)| path)
        .collect();
    assert_eq!(changed, [messy], "{wrote}");
    let again = with_toolchain(&repo, &["fmt", "."]).exits(0);
    assert_eq!(
        repo.files(),
        after,
        "the second fmt changed a file: {again}"
    );
    drop(with_toolchain(&repo, &["fmt", "--check", "."]).exits(0));
}

fn a_planted_problem_is_found_and_fixed(language: &Language) {
    let (messy, before) = language.messy;
    let (clean, _) = language.clean;
    let repo = Sandbox::repo(&[language.support, &[language.messy, language.clean]].concat());
    let json = ["lint", "--output-format", "json", "."];
    let linted = with_toolchain(&repo, &json);
    if missing_tool(language, &[&linted]) {
        assert_eq!(linted.json()["summary"]["complete"], false, "{linted}");
        let named = with_toolchain(&repo, &["lint", messy]);
        assert_eq!(named.code, Some(2), "{named}");
        return;
    }
    let report = linted.json();
    assert_eq!(report["summary"]["complete"], true, "{linted}");
    let all = found(&report);
    assert!(all.iter().all(|(path, _)| path != clean), "{linted}");
    let Some((rule, level)) = language.planted else {
        assert_eq!(linted.code, Some(0), "{linted}");
        assert!(all.is_empty(), "{linted}");
        return;
    };
    let planted = (messy.to_owned(), rule.to_owned());
    assert!(all.contains(&planted), "no {rule} in {linted}");
    let code = i32::from(level == Level::Error || report["summary"]["errors"] != 0);
    assert_eq!(linted.code, Some(code), "{linted}");
    let strict = with_toolchain(&repo, &["lint", "--deny-warnings", messy]);
    assert_eq!(strict.code, Some(1), "{strict}");
    let alone = Sandbox::repo(&[language.support, &[language.clean]].concat());
    let passed = with_toolchain(&alone, &["lint", "--deny-warnings", clean]);
    assert_eq!(passed.code, Some(0), "{passed}");

    let fixed = with_toolchain(&repo, &["lint", "--fix", "--output-format", "json", "."]);
    let report = fixed.json();
    assert_eq!(report["summary"]["complete"], true, "{fixed}");
    let written = usize::from(repo.read(messy) != before);
    assert_eq!(
        report["summary"]["filesFixed"], written,
        "the report of --fix and the files disagree: {fixed}"
    );
    let left = found(&with_toolchain(&repo, &json).json());
    assert_eq!(left, found(&report), "--fix hid a finding: {fixed}");
    if language.fixed {
        assert_eq!(written, 1, "{fixed}");
        assert!(!left.contains(&planted), "{rule} is still there: {fixed}");
    }
}

fn a_broken_file_is_never_clean(language: &Language) {
    let Some(broken) = &language.broken else {
        return;
    };
    for command in broken.caught_by {
        let repo = Sandbox::repo(&[language.support, broken.files].concat());
        let start = repo.files();
        let mut args: Vec<&str> = command.split(' ').collect();
        args.push(".");
        let run = with_toolchain(&repo, &args);
        if missing_tool(language, &[&run]) {
            _ = args.pop();
            args.push(broken.named);
            let named = with_toolchain(&repo, &args);
            assert_eq!(named.code, Some(2), "{named}");
            continue;
        }
        let refused = if command.starts_with("fmt") {
            run.code == Some(2)
        } else {
            matches!(run.code, Some(1 | 2))
        };
        assert!(refused, "a broken {} file passed: {run}", language.name);
        assert!(holds(&run, broken.named), "{run}");
        assert_eq!(repo.files(), start, "{run}");
    }
    if broken.told_by_fmt {
        let repo = Sandbox::repo(&[language.support, broken.files].concat());
        let run = with_toolchain(&repo, &["fmt", "--check", "."]);
        assert!(run.stderr.contains("does not parse"), "{run}");
        assert!(holds(&run, broken.named), "{run}");
    }
}

fn parsed(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|error| panic!("{error} in {text}"))
}

fn shop() -> Sandbox {
    Sandbox::repo(&[
        (
            "package.json",
            "{\n  \"name\": \"shop\",\n  \"private\": true\n}\n",
        ),
        ("src/cart.js", "export const size = 1;\n"),
        ("docs/guide.md", "# Guide\n\nOpen the shop.\n"),
    ])
}

fn check() {
    let repo = shop();
    drop(repo.rasp(&["check", "."]).exits(0).out("no problems"));
    drop(repo.rasp::<&str>(&[]).exits(0));
    repo.write("notes.txt", "one  \ntwo\n");
    repo.write("bad.json", "{ \"size\": \n");
    let run = repo.rasp(&["check", "--format", "json"]).exits(1);
    let all = found(&run.json());
    let planted = ("notes.txt".to_owned(), "trailing-whitespace".to_owned());
    assert!(all.contains(&planted), "{run}");
    assert!(
        all.contains(&("bad.json".to_owned(), "json-syntax".to_owned())),
        "{run}"
    );
    for format in ["sarif", "gitlab"] {
        drop(repo.rasp(&["check", "--format", format]).exits(1).json());
    }
    drop(repo.rasp(&["check", "--changed"]).exits(1).out("notes.txt"));
    drop(repo.rasp(&["check", "--staged"]).exits(0));
    drop(repo.rasp(&["check", "--fix", "notes.txt"]).exits(0));
    assert_eq!(repo.read("notes.txt"), "one\ntwo\n");
    drop(repo.rasp(&["check", "no-such-file.txt"]).exits(2));
}

fn rules() {
    let run = shop().rasp(&["rules", "--json"]).exits(0);
    let rules = run.json();
    let rules = rules.as_array().unwrap();
    assert!(!rules.is_empty(), "{run}");
    assert!(rules.iter().all(|rule| rule["id"].is_string()), "{run}");
}

fn explain() {
    let repo = shop();
    let run = repo.rasp(&["rules", "--json"]).exits(0);
    for rule in run.json().as_array().unwrap() {
        let id = rule["id"].as_str().unwrap();
        drop(repo.rasp(&["explain", id]).exits(0).out(id));
    }
    drop(
        repo.rasp(&["explain", "no-such-rule"])
            .exits(2)
            .err("no-such-rule"),
    );
}

fn fmt() {
    let repo = shop();
    drop(repo.rasp(&["fmt", "--check"]).exits(0));
    let run = {
        let mut command = repo.command(&["fmt", "--stdin-filepath", "a.json"]);
        let source = repo.path("package.json");
        _ = command.stdin(std::fs::File::open(source).unwrap());
        run(&mut command).exits(0)
    };
    assert_eq!(run.stdout, repo.read("package.json"), "{run}");
    repo.write("src/two words.js", "let  a=1");
    repo.write("src/windows.css", "a{color:red}\r\n");
    drop(repo.rasp(&["fmt", "src"]).exits(0));
    let once = repo.files();
    drop(repo.rasp(&["fmt"]).exits(0));
    assert_eq!(repo.files(), once);
    assert_eq!(repo.read("src/two words.js"), "let a = 1;\n");
    drop(repo.rasp(&["fmt", "no-such-file.js"]).exits(2));
}

fn lint() {
    let repo = shop();
    drop(repo.rasp(&["lint", "src"]).exits(0));
    repo.write("src/trap.js", "debugger;\n");
    repo.write("src/trap.py", "import os\n");
    let run = repo
        .rasp(&["lint", "--output-format", "sarif", "src"])
        .exits(1);
    let sarif = run.json();
    let rules: Vec<&str> = sarif["runs"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|run| run["results"].as_array().unwrap())
        .filter_map(|result| result["ruleId"].as_str())
        .collect();
    assert!(
        rules.iter().any(|rule| rule.contains("no-debugger")),
        "{run}"
    );
    assert!(rules.iter().any(|rule| rule.contains("F401")), "{run}");
    drop(
        repo.rasp(&["lint", "no-such-file.js"])
            .exits(1)
            .out("No files found"),
    );
    drop(
        repo.rasp(&["lint", "no-such-file.py"])
            .exits(2)
            .err("no such path"),
    );
}

#[test]
fn every_report_format_can_be_read_and_names_the_problem() {
    let repo = shop();
    repo.write("src/trap.py", "import os\n");
    repo.write("bad.json", "{ \"size\": \n");
    let wanted = [
        ("lint", "--output-format", "trap.py", "F401", "concise"),
        ("check", "--format", "bad.json", "json-syntax", "compact"),
    ];
    for (command, flag, file, rule, short) in wanted {
        for format in ["json", "sarif", "gitlab", "junit", "github", short] {
            let run = repo.rasp(&[command, flag, format]).exits(1);
            assert!(holds(&run, file), "{run}");
            assert!(holds(&run, rule), "{run}");
            match format {
                "json" | "sarif" | "gitlab" => drop(run.json()),
                "junit" => {
                    let mut reader = quick_xml::Reader::from_str(&run.stdout);
                    let mut failures = 0;
                    loop {
                        match reader.read_event().unwrap() {
                            Event::Start(tag) if tag.name().as_ref() == "failure" => failures += 1,
                            Event::Eof => break,
                            _ => {}
                        }
                    }
                    assert!(failures > 0, "{run}");
                }
                "github" => assert!(run.stdout.contains("::error "), "{run}"),
                _ => assert!(run.stdout.contains(":1:"), "{run}"),
            }
        }
    }
}

fn spell() {
    let repo = shop();
    drop(repo.rasp(&["spell"]).exits(0).out("no problems"));
    let typo = ["rec", "ieve"].concat();
    let mail = " mail and the people of this shop read it on the same day.\n";
    repo.write("docs/note.md", format!("We {typo}{mail}"));
    let run = repo.rasp(&["spell", "--format", "json"]).exits(1);
    let planted = ("docs/note.md".to_owned(), "typos".to_owned());
    assert_eq!(found(&run.json()), [planted], "{run}");
    drop(repo.rasp(&["spell", "--fix"]).exits(0));
    assert_eq!(repo.read("docs/note.md"), format!("We receive{mail}"));
}

fn schema() {
    let run = shop().rasp(&["schema"]).exits(0);
    assert!(run.json()["properties"]["rules"].is_object(), "{run}");
}

fn schema_validate() {
    let repo = shop();
    let schema =
        "{ \"type\": \"object\", \"properties\": { \"size\": { \"type\": \"number\" } } }\n";
    repo.write("cart.schema.json", schema);
    repo.write(
        "cart.json",
        "{ \"$schema\": \"./cart.schema.json\", \"size\": 1 }\n",
    );
    let args = ["schema", "validate", "--offline", "--format", "json"];
    drop(repo.rasp(&args).exits(0).json());
    repo.write(
        "cart.json",
        "{ \"$schema\": \"./cart.schema.json\", \"size\": \"big\" }\n",
    );
    let run = repo.rasp(&args).exits(1);
    assert!(
        found(&run.json())
            .iter()
            .any(|(path, _)| path == "cart.json"),
        "{run}"
    );
}

fn schema_audit_urls() {
    let run = shop().rasp(&["schema", "audit-urls"]).exits(0);
    assert!(run.json().is_object(), "{run}");
}

fn env_check() {
    let repo = Sandbox::new(&[
        ("rasp.toml", "[env.vars]\nPORT = { type = \"int\" }\n"),
        (".env", "PORT=80\n"),
        (".env.example", "PORT=\n"),
    ]);
    drop(repo.rasp(&["env", "check"]).exits(0));
    repo.write(".env", "PORT=much\n");
    let run = repo.rasp(&["env", "check", "--format", "json"]).exits(1);
    assert!(!found(&run.json()).is_empty(), "{run}");
    assert!(!run.stdout.contains("much"), "a value was printed: {run}");
}

fn piped(repo: &Sandbox, args: &[&str], input: &str) -> Run {
    let file = repo.home.join("input");
    std::fs::write(&file, input).unwrap();
    let mut command = repo.command(args);
    _ = command.stdin(Stdio::from(std::fs::File::open(file).unwrap()));
    run(&mut command)
}

fn mcp() {
    let repo = shop();
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"smoke","version":"1"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        "\n",
    );
    let run = piped(&repo, &["mcp"], input).exits(0);
    let replies: Vec<Value> = run
        .stdout
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}: {run}")))
        .collect();
    let tools = replies.iter().find(|reply| reply["id"] == 2).unwrap();
    assert!(
        !tools["result"]["tools"].as_array().unwrap().is_empty(),
        "{run}"
    );
}

fn hook() {
    let repo = shop();
    let payload = |path: &str| {
        serde_json::json!({
            "hook_event_name": "PostToolUse",
            "tool_name": "Write",
            "tool_input": { "file_path": repo.path(path) },
            "cwd": repo.root,
        })
        .to_string()
    };
    let args = ["hook", "claude", "post-tool"];
    drop(piped(&repo, &args, &payload("package.json")).exits(0));
    repo.write("bad.json", "{ \"size\": \n");
    drop(
        piped(&repo, &args, &payload("bad.json"))
            .exits(2)
            .err("json-syntax"),
    );
}

fn init() {
    let repo = shop();
    let start = repo.files();
    drop(repo.rasp(&["init", "--agents", "claude"]).exits(0));
    let settings = repo.read(".claude/settings.json");
    drop(parsed(&settings));
    drop(
        repo.rasp(&["init", "--agents", "claude", "--undo"])
            .exits(0),
    );
    assert_eq!(repo.files(), start);
    drop(repo.rasp(&["init", "--ci", "github"]).exits(0));
    assert!(repo.read(".github/workflows/rasp.yml").contains("rasp"));
}

fn grep() {
    let repo = shop();
    drop(
        repo.rasp(&["grep", "size"])
            .exits(0)
            .out("export const size"),
    );
    drop(repo.rasp(&["grep", "no-such-text"]).exits(1));
    let run = repo.rasp(&["grep", "--json", "size"]).exits(0);
    for line in run.stdout.lines() {
        drop(parsed(line));
    }
    drop(repo.rasp(&["grep", "("]).exits(2));
}

fn files() {
    let run = shop().rasp(&["files", "-e", "md"]).exits(0);
    assert_eq!(
        run.stdout.trim().replace('\\', "/"),
        "docs/guide.md",
        "{run}"
    );
}

fn loc() {
    let repo = shop();
    let run = repo.rasp(&["loc", "--output", "json"]).exits(0);
    assert_eq!(run.json()["JavaScript"]["code"], 1, "{run}");
}

fn licenses() {
    let run = Sandbox::new(&[]).rasp(&["licenses"]).exits(0);
    assert!(run.stdout.contains("Apache License"), "{run}");
}

const HOOK: &str = "[hooks.pre-commit]\ncommands = [{ name = \"say\", run = \"echo ready\" }]\n";

fn hooked() -> Sandbox {
    let repo = shop();
    repo.write("rasp.toml", HOOK);
    repo
}

fn hooks_install() {
    let repo = hooked();
    drop(repo.rasp(&["hooks", "install"]).exits(0));
    assert!(repo.path(".git/hooks/pre-commit").is_file());
    drop(shop_without_git().rasp(&["hooks", "install"]).exits(2));
}

fn shop_without_git() -> Sandbox {
    Sandbox::new(&[("rasp.toml", HOOK)])
}

fn hooks_uninstall() {
    let repo = hooked();
    drop(repo.rasp(&["hooks", "install"]).exits(0));
    drop(repo.rasp(&["hooks", "uninstall"]).exits(0));
    assert!(!repo.path(".git/hooks/pre-commit").exists());
}

fn hooks_run() {
    let repo = hooked();
    drop(
        repo.rasp(&["hooks", "run", "pre-commit"])
            .exits(0)
            .out("ready"),
    );
    repo.write("rasp.toml", HOOK.replace("echo ready", "exit 3"));
    drop(repo.rasp(&["hooks", "run", "pre-commit"]).exits(1));
}

fn hooks_list() {
    let run = hooked().rasp(&["hooks", "list", "--json"]).exits(0);
    let hook = &run.json()["hooks"][0];
    assert_eq!(hook["hook"], "pre-commit", "{run}");
    assert_eq!(hook["installed"], false, "{run}");
}

fn hooks_migrate() {
    let repo = shop();
    repo.write(".husky/pre-commit", "rasp fmt\n");
    drop(
        repo.rasp(&["hooks", "migrate", "--dry-run"])
            .exits(0)
            .out("rasp fmt"),
    );
    assert!(!repo.path("rasp.toml").exists());
    drop(repo.rasp(&["hooks", "migrate"]).exits(0));
    assert!(
        repo.read("rasp.toml")
            .contains("[[hooks.pre-commit.commands]]")
    );
}

fn config_migrate() {
    let repo = shop();
    repo.write(
        ".eslintrc.json",
        "{ \"rules\": { \"no-debugger\": \"error\" } }\n",
    );
    drop(repo.rasp(&["config", "migrate", "--dry-run"]).exits(0));
    assert!(!repo.path(".oxlintrc.json").exists());
    drop(repo.rasp(&["config", "migrate"]).exits(0));
    repo.write("src/trap.js", "debugger;\n");
    drop(repo.rasp(&["lint", "src"]).exits(1).out("no-debugger"));
}

fn monorepo() -> Sandbox {
    Sandbox::repo(&[
        (
            "package.json",
            "{ \"name\": \"root\", \"private\": true, \"workspaces\": [\"packages/*\"] }\n",
        ),
        (
            "packages/ui/package.json",
            "{ \"name\": \"ui\", \"version\": \"1.0.0\", \"main\": \"index.js\" }\n",
        ),
        ("packages/ui/index.js", "export const color = \"red\";\n"),
        (
            "packages/web/package.json",
            "{ \"name\": \"web\", \"version\": \"1.0.0\", \"dependencies\": { \"ui\": \"1.0.0\" } }\n",
        ),
        ("packages/web/index.js", "export const page = 1;\n"),
        (
            "packages/api/package.json",
            "{ \"name\": \"api\", \"version\": \"1.0.0\" }\n",
        ),
        ("packages/api/index.js", "export const port = 80;\n"),
    ])
}

fn workspaces() {
    let run = monorepo().rasp(&["workspaces", "--json"]).exits(0);
    let report = run.json();
    let names: BTreeSet<&str> = report["packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|package| package["name"].as_str())
        .collect();
    assert!(
        names.is_superset(&BTreeSet::from(["api", "ui", "web"])),
        "{run}"
    );
    drop(shop().rasp(&["workspaces"]).exits(2).err("no workspace"));
}

#[test]
fn a_monorepo_checks_the_changed_package_and_what_depends_on_it() {
    let repo = monorepo();
    for package in ["ui", "web", "api"] {
        let file = format!("packages/{package}/index.js");
        repo.write(&file, format!("{}debugger;\n", repo.read(&file)));
    }
    repo.commit("three traps");
    repo.write("packages/ui/color.js", "export const dark = true;\n");
    let lint = repo.rasp(&["lint", "--affected", "--output-format", "json"]);
    let named: BTreeSet<String> = found(&lint.json())
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    let expected = ["packages/ui/index.js", "packages/web/index.js"];
    assert_eq!(named, expected.map(str::to_owned).into(), "{lint}");
}

fn locales() -> Sandbox {
    let repo = shop();
    repo.write(
        "locales/en.json",
        "{ \"home\": { \"title\": \"Shop\" }, \"nav\": { \"back\": \"Back\" } }\n",
    );
    repo.write(
        "locales/de.json",
        "{ \"home\": { \"title\": \"Laden\" } }\n",
    );
    repo.write(
        "src/Hello.jsx",
        "export const Hello = () => <p>Hello shop</p>;\n",
    );
    repo
}

fn i18n_check() {
    let repo = locales();
    let args = ["i18n", "check", "--no-usage", "--format", "json"];
    let run = repo.rasp(&args).exits(1);
    let missing = ("locales/de.json".to_owned(), "i18n/missing-key".to_owned());
    assert_eq!(found(&run.json()), [missing], "{run}");
    let whole = "{ \"home\": { \"title\": \"Laden\" }, \"nav\": { \"back\": \"Weiter\" } }\n";
    repo.write("locales/de.json", whole);
    drop(repo.rasp(&args).exits(0).json());
    drop(repo.rasp(&["i18n", "check", "--locale", "fr"]).exits(2));
}

fn i18n_extract() {
    let repo = locales();
    drop(repo.rasp(&["i18n", "extract", "--check"]).exits(1));
    let run = repo.rasp(&["i18n", "extract", "--json"]).exits(0);
    assert_eq!(run.json()["findings"][0]["text"], "Hello shop", "{run}");
    drop(repo.rasp(&["i18n", "extract", "--write"]).exits(0));
    assert!(repo.read("src/Hello.jsx").contains("{t(\""));
    assert!(repo.read("locales/en.json").contains("Hello shop"));
    drop(repo.rasp(&["i18n", "extract", "--check"]).exits(0));
}

fn i18n_split() {
    let repo = locales();
    drop(
        repo.rasp(&["i18n", "split", "locales/en.json", "--dry-run"])
            .exits(0),
    );
    assert!(!repo.path("locales/en").exists());
    drop(repo.rasp(&["i18n", "split", "locales/en.json"]).exits(0));
    let nav = parsed(&repo.read("locales/en/nav.json"));
    assert_eq!(nav["back"], "Back");
}

fn i18n_merge() {
    let repo = locales();
    drop(repo.rasp(&["i18n", "split", "locales/en.json"]).exits(0));
    let args = ["i18n", "merge", "locales/en", "--out", "whole.json"];
    drop(repo.rasp(&args).exits(0));
    let value = |path: &str| parsed(&repo.read(path));
    assert_eq!(value("whole.json"), value("locales/en.json"));
}

fn i18n_translate() {
    let repo = locales();
    let run = repo.rasp(&["i18n", "translate", "--print-prompt"]).exits(0);
    assert!(run.stdout.contains("nav.back"), "{run}");
    repo.write("reply.json", "{ \"de\": { \"nav.back\": \"Weiter\" } }\n");
    drop(
        repo.rasp(&["i18n", "translate", "--apply", "reply.json"])
            .exits(0),
    );
    let german = parsed(&repo.read("locales/de.json"));
    assert_eq!(german["nav"]["back"], "Weiter");
}

const PAGE: &str = "<!doctype html>\n<html lang=\"en\">\n  <head>\n    <title>Shop</title>\n    <meta name=\"viewport\" content=\"width=device-width\" />\n    <meta name=\"description\" content=\"A shop\" />\n  </head>\n  <body>\n    <img src=\"a.png\" />\n  </body>\n</html>\n";

fn audit(repo: &Sandbox, extra: &[&str]) -> Run {
    repo.rasp(&[&["audit", "web", "out", "--static-only"], extra].concat())
}

fn audit_web() {
    let repo = shop();
    repo.write("out/index.html", PAGE);
    let run = audit(&repo, &["--format", "json"]).exits(1);
    assert!(run.stdout.contains("image-alt"), "{run}");
    assert_eq!(run.json()["passed"], false, "{run}");
    let better = PAGE.replace("<img ", "<img alt=\"A cart\" width=\"1\" height=\"1\" ");
    repo.write("out/index.html", better);
    let run = audit(&repo, &["--format", "json"]).exits(0);
    assert_eq!(run.json()["passed"], true, "{run}");
}

fn audit_merge() {
    let repo = shop();
    repo.write("out/index.html", PAGE);
    repo.write("out/about/index.html", PAGE);
    for (shard, folder) in [("1/2", "one"), ("2/2", "two")] {
        let run = audit(&repo, &["--shard", shard, "--report-dir", folder]);
        assert!(matches!(run.code, Some(0 | 1)), "{run}");
    }
    let run = repo
        .rasp(&["audit", "merge", "one", "two", "--format", "json"])
        .exits(1);
    assert_eq!(run.json()["passed"], false, "{run}");
    drop(repo.rasp(&["audit", "merge", "one"]).exits(2));
}

fn new_package() {
    let repo = monorepo();
    drop(repo.rasp(&["new", "package", "cart"]).exits(0));
    let manifest = parsed(&repo.read("packages/cart/package.json"));
    assert_eq!(manifest["name"], "cart");
    drop(repo.rasp(&["fmt", "--check", "packages/cart"]).exits(0));
    let run = repo.rasp(&["workspaces"]).exits(0);
    assert!(run.stdout.contains("cart"), "{run}");
    let twice = repo.rasp(&["new", "package", "cart"]);
    assert_eq!(twice.code, Some(2), "{twice}");
}

const TASKS: &str = "[tasks.say]\nrun = \"echo ready\"\n\n[tasks.stop]\nrun = \"exit 3\"\n\n[pipelines.both]\ntasks = [\"say\", \"stop\"]\n";

fn with_tasks() -> Sandbox {
    let repo = shop();
    repo.write("rasp.toml", TASKS);
    repo
}

fn run_pipeline() {
    let repo = with_tasks();
    drop(repo.rasp(&["run", "say"]).exits(0));
    drop(repo.rasp(&["run", "both"]).exits(1).out("stop"));
    drop(repo.rasp(&["run", "no-such-task"]).exits(2));
    drop(
        repo.rasp(&["run", "fmt", "--report", "json=out/run.json"])
            .exits(0),
    );
    drop(parsed(&repo.read("out/run.json")));
    repo.write("bad.json", "{ \"size\": \n");
    drop(repo.rasp(&["run"]).exits(1).out("bad.json"));
}

fn plan() {
    let run = with_tasks().rasp(&["plan", "both", "--json"]).exits(0);
    assert_eq!(run.json()["target"], "both", "{run}");
}

fn tasks() {
    drop(
        with_tasks()
            .rasp(&["tasks"])
            .exits(0)
            .out("both")
            .out("say"),
    );
}

fn deadcode() {
    let repo = Sandbox::repo(&[
        (
            "package.json",
            "{ \"name\": \"shop\", \"version\": \"1.0.0\", \"type\": \"module\", \"main\": \"src/index.js\" }\n",
        ),
        (
            "src/index.js",
            "import { size } from \"./cart.js\";\nconsole.log(size);\n",
        ),
        ("src/cart.js", "export const size = 1;\n"),
    ]);
    drop(repo.rasp(&["deadcode"]).exits(0));
    repo.write(
        "src/cart.js",
        "export const size = 1;\nexport const spare = 2;\n",
    );
    let run = repo.rasp(&["deadcode", "--reporter", "json"]).exits(1);
    assert!(run.json().is_object(), "{run}");
    assert!(run.stdout.contains("spare"), "{run}");
    drop(repo.rasp(&["deadcode", "--fix"]).exits(0));
    assert!(!repo.read("src/cart.js").contains("export const spare"));
    drop(repo.rasp(&["deadcode"]).exits(0));
}

fn doctor() {
    let repo = shop();
    let run = repo.rasp(&["doctor", "--format", "json"]).exits(0);
    let before = run.json();
    assert_eq!(before["name"], "shop", "{run}");
    repo.write("src/trap.js", "debugger;\n");
    let run = repo.rasp(&["doctor", "--fail-on", "warn"]).exits(1);
    assert!(holds(&run, "src/trap.js"), "{run}");
}

fn offline(repo: &Sandbox, args: &[&str]) -> Run {
    let mut command = repo.command(args);
    run(command.env("RASP_OFFLINE", "1"))
}

fn doctor_update() {
    let repo = shop();
    let start = repo.files();
    drop(
        offline(&repo, &["doctor", "update"])
            .exits(2)
            .err("RASP_OFFLINE"),
    );
    assert_eq!(repo.files(), start);
}

fn doctor_packs_list() {
    drop(
        shop()
            .rasp(&["doctor", "packs", "list"])
            .exits(0)
            .out("rasp/strict"),
    );
}

fn doctor_packs_show() {
    let repo = shop();
    let args = ["doctor", "packs", "show", "rasp/strict", "--format", "json"];
    assert!(repo.rasp(&args).exits(0).json().is_object());
    drop(
        repo.rasp(&["doctor", "packs", "show", "acme/none"])
            .exits(2),
    );
}

fn doctor_packs_verify() {
    drop(
        shop()
            .rasp(&["doctor", "packs", "verify"])
            .exits(2)
            .err("doctor.lock"),
    );
}

fn cache_stats() {
    let repo = shop();
    drop(repo.rasp(&["check"]).exits(0));
    let run = repo.rasp(&["cache", "stats", "--json"]).exits(0);
    assert!(run.json()["entries"].as_u64().unwrap() > 0, "{run}");
}

fn cache_clean() {
    let repo = shop();
    drop(repo.rasp(&["check"]).exits(0));
    let start = repo.files();
    drop(repo.rasp(&["cache", "clean"]).exits(0));
    let run = repo.rasp(&["cache", "stats", "--json"]).exits(0);
    assert_eq!(run.json()["entries"], 0, "{run}");
    assert_eq!(repo.files(), start);
    drop(repo.rasp(&["check"]).exits(0));
}
