#![cfg(feature = "sql")]

#[cfg(unix)]
#[path = "support/fake_formatter.rs"]
mod fake_formatter;

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const CONFIG: &str = "[sqruff]\ndialect = redshift\n";
const CRASHES_SQRUFF: &str = "[tool.sqlfluff.core]\nlarge_file_skip_byte_limit = 3000000000\n";
const UNFORMATTED: &str = "SELECT  a FROM t;\n";
const FORMATTED: &str = "SELECT a FROM t;\n";

fn rasp(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .current_dir(dir)
        .args(args)
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", dir.join(".cache"))
        .env_remove("GITHUB_ACTIONS");
    command
}

fn run(dir: &Path, args: &[&str]) -> Output {
    rasp(dir, args).output().unwrap()
}

fn shown(output: &Output) -> String {
    [output.stdout.as_slice(), &output.stderr]
        .map(String::from_utf8_lossy)
        .concat()
        .replace('\\', "/")
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join(".sqruff"), CONFIG).unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        if name.starts_with("crash") {
            std::fs::write(path.with_file_name("pyproject.toml"), CRASHES_SQRUFF).unwrap();
        }
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

#[test]
fn a_crash_costs_one_file_and_names_it() {
    for args in [&["fmt"][..], &["lint", "--fix"]] {
        let dir = project(&[
            ("crash/a é.sql", UNFORMATTED),
            ("b.sql", UNFORMATTED),
            ("deep/c.sql", UNFORMATTED),
        ]);
        let output = run(dir.path(), args);
        let text = shown(&output);
        assert!(text.contains("crash/a é.sql"), "{text}");
        assert!(text.contains("sqruff crashed"), "{text}");
        assert_eq!(read(dir.path(), "crash/a é.sql"), UNFORMATTED);
        assert_eq!(read(dir.path(), "b.sql"), FORMATTED, "{text}");
        assert_eq!(read(dir.path(), "deep/c.sql"), FORMATTED, "{text}");
        assert_eq!(output.status.code(), Some(2), "{text}");
    }
}

#[test]
fn every_crash_of_a_run_is_named() {
    let names: Vec<_> = (0..12)
        .map(|number| format!("crash{number}/a.sql"))
        .collect();
    let mut files: Vec<_> = names
        .iter()
        .map(|name| (name.as_str(), UNFORMATTED))
        .collect();
    files.push(("fine.sql", UNFORMATTED));
    let dir = project(&files);
    let output = run(dir.path(), &["fmt", "--check"]);
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("would reformat fine.sql"), "{text}");
    for name in names {
        assert!(text.contains(&format!("failed {name}")), "{name}: {text}");
    }
}

#[test]
fn a_crash_while_fixing_is_named_beside_a_file_that_cannot_be_parsed() {
    let dir = project(&[
        ("crash/a.sql", UNFORMATTED),
        ("broken.sql", "SELECT a FROM (;\n"),
        ("c.sql", UNFORMATTED),
    ]);
    let output = run(dir.path(), &["lint", "--fix"]);
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("crash/a.sql: no fix was applied"), "{text}");
    assert!(text.contains("could not lint broken.sql"), "{text}");
    assert_eq!(read(dir.path(), "c.sql"), FORMATTED, "{text}");
}

#[test]
fn lint_reports_the_other_files_after_a_crash() {
    let dir = project(&[("crash/a.sql", UNFORMATTED), ("b.sql", UNFORMATTED)]);
    let output = run(dir.path(), &["lint"]);
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("sqruff/LT01"), "{text}");
    assert!(text.contains("could not lint crash/a.sql"), "{text}");

    std::fs::remove_file(dir.path().join("b.sql")).unwrap();
    let output = run(dir.path(), &["lint"]);
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("incomplete"), "{text}");
    assert!(text.contains("could not lint crash/a.sql"), "{text}");
}

#[test]
fn a_file_that_sqruff_could_not_lint_fails_the_run() {
    let unknown = "[sqruff]\ndialect = nosuch\n";
    for (config, bad, reason) in [
        (CONFIG, "SELECT a FROM t WHERE;\n", "parsed as redshift"),
        (unknown, "SELECT a FROM t;\n", "unknown dialect"),
    ] {
        for args in [&["lint"][..], &["lint", "--fix"]] {
            let dir = project(&[("sub/.sqruff", config), ("b.sql", FORMATTED)]);
            std::fs::write(dir.path().join("sub/a.sql"), bad).unwrap();
            let output = run(dir.path(), args);
            let text = shown(&output);
            assert_eq!(output.status.code(), Some(2), "{args:?}: {text}");
            assert!(text.contains("could not lint sub/a.sql"), "{text}");
            assert!(text.contains(reason), "{args:?}: {text}");
            assert!(!text.contains("b.sql"), "{args:?}: {text}");
            assert_eq!(read(dir.path(), "sub/a.sql"), bad);
        }
    }
}

#[test]
fn an_empty_home_is_told_and_is_no_crash() {
    for args in [&["fmt", "--check"][..], &["lint"], &["ci"]] {
        let dir = project(&[("b.sql", UNFORMATTED)]);
        let output = rasp(dir.path(), args)
            .env("HOME", "")
            .env("USERPROFILE", "")
            .output()
            .unwrap();
        let text = shown(&output);
        assert!(!output.status.success(), "{args:?}: {text}");
        assert!(!text.contains("crashed"), "{args:?}: {text}");
        let told = "HOME is empty, so the settings of sqruff cannot be looked up";
        assert!(text.contains(told), "{args:?}: {text}");
    }
}

#[test]
fn a_config_in_a_folder_switches_sqruff_off_for_the_files_below_it() {
    for args in [&["lint"][..], &["lint", "--fix"]] {
        let dir = project(&[
            ("rasp.toml", "[rules]\nsqruff = \"warn\"\n"),
            ("on/a.sql", UNFORMATTED),
            ("off/rasp.toml", "[rules]\nsqruff = \"off\"\n"),
            ("off/below/bad.sql", "SELECT a FROM t WHERE;\n"),
            ("off/fine.sql", UNFORMATTED),
            ("off/crash/a.sql", UNFORMATTED),
            ("off/crash/pyproject.toml", CRASHES_SQRUFF),
        ]);
        let output = run(dir.path(), args);
        let text = shown(&output);
        assert_ne!(output.status.code(), Some(2), "{text}");
        assert!(!text.contains("off/"), "{text}");
        assert_eq!(read(dir.path(), "off/fine.sql"), UNFORMATTED, "{text}");
    }
}

#[test]
fn a_sql_file_that_is_not_utf8_is_counted_as_skipped() {
    let bad = b"SELECT '\xff';\n";
    for args in [&["lint"][..], &["lint", "--fix"]] {
        let dir = project(&[("b.sql", FORMATTED)]);
        std::fs::write(dir.path().join("a.sql"), bad).unwrap();
        let output = run(dir.path(), args);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {text}");
        assert!(text.contains("cannot check a.sql"), "{text}");
        assert!(text.contains("Skipped 1 file: 1 not UTF-8 text"), "{text}");
        assert_eq!(std::fs::read(dir.path().join("a.sql")).unwrap(), bad);
    }
}

#[test]
fn a_file_that_sqruff_is_switched_off_for_is_not_touched_and_does_not_fail_lint() {
    let unreadable = "SELECT a FROM t WHERE;\n";
    let of_folder = |rules: &str| format!("[[overrides]]\nfiles = [\"m/**\"]\nrules = {rules}\n");
    for (config, off) in [
        ("[rules]\nsqruff = \"off\"\n".to_owned(), true),
        (of_folder("{ sqruff = \"off\" }"), true),
        (
            [
                "[rules]\n\"sqruff/LT01\" = \"warn\"\n",
                &of_folder("{ sqruff = \"off\" }"),
            ]
            .concat(),
            true,
        ),
        (
            "[rules]\nsqruff = \"off\"\n\"sqruff/LT01\" = \"warn\"\n".to_owned(),
            false,
        ),
        ("[rules]\nsqruff = \"warn\"\n".to_owned(), false),
        ("[rules]\nshellcheck = \"off\"\n".to_owned(), false),
    ] {
        for args in [&["lint"][..], &["lint", "--fix"]] {
            let large = UNFORMATTED.repeat(2000);
            let dir = project(&[
                ("rasp.toml", &config),
                ("m/a.sql", unreadable),
                ("m/fine.sql", UNFORMATTED),
                ("m/large.sql", &large),
                ("m/of/crash.sql", UNFORMATTED),
                ("m/of/pyproject.toml", CRASHES_SQRUFF),
            ]);
            let output = run(dir.path(), args);
            let text = shown(&output);
            let code = if off { 0 } else { 2 };
            assert_eq!(output.status.code(), Some(code), "{config}: {text}");
            for name in ["m/a.sql", "m/large.sql", "m/of/crash.sql"] {
                assert_eq!(text.contains(name), !off, "{config}: {text}");
            }
            if off {
                assert_eq!(read(dir.path(), "m/fine.sql"), UNFORMATTED, "{text}");
            }
        }
    }
}

#[test]
fn a_small_memory_limit_does_not_lose_the_size_limit_of_sqruff() {
    let long = UNFORMATTED.repeat(1200);
    let config = [CONFIG, "large_file_skip_byte_limit = 20000\n"].concat();
    let dir = project(&[
        ("large.sql", &long),
        (".sqruff", &config),
        (".sqlfluffignore", &"another.sql\n".repeat(30_000)),
        ("rasp.toml", "[limits]\nmemory = 1\n"),
    ]);
    let output = run(dir.path(), &["fmt"]);
    let text = shown(&output);
    assert!(text.contains("skipped large.sql"), "{text}");
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert_eq!(read(dir.path(), "large.sql"), long);
}

#[cfg(unix)]
#[test]
fn no_file_is_lost_in_silence_under_a_small_memory_limit() {
    let texts = [UNFORMATTED.repeat(150), UNFORMATTED.repeat(30)];
    let names: Vec<_> = (0..32).map(|number| format!("{number}.sql")).collect();
    let files: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(number, name)| (name.as_str(), &*texts[usize::from(number % 4 != 0)]))
        .collect();
    let dir = project(&files);
    limited(dir.path(), "memory = 80");
    let output = ends_within_a_minute(rasp(dir.path(), &["fmt"]).env("RAYON_NUM_THREADS", "16"));
    let text = shown(&output);
    let mut lost = false;
    for (name, before) in files {
        let after = read(dir.path(), name);
        if after == before {
            assert!(text.contains(&format!("failed {name}")), "{name}: {text}");
            lost = true;
        } else {
            assert_eq!(after, before.replace("  ", " "), "{name}: {text}");
        }
    }
    let code = if lost { 2 } else { 0 };
    assert_eq!(output.status.code(), Some(code), "{text}");
}

#[test]
fn a_range_of_a_file_that_crashes_fails() {
    let text = UNFORMATTED.repeat(2);
    for args in [
        &["fmt", "--range", "1-1", "crash/a.sql"][..],
        &["fmt", "--check", "--range", "1-1", "crash/a.sql"],
    ] {
        let dir = project(&[("crash/a.sql", &text)]);
        let output = run(dir.path(), args);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        assert!(shown(&output).contains("sqruff crashed"), "{output:?}");
        assert_eq!(read(dir.path(), "crash/a.sql"), text);
    }
}

const ONLY_POSTGRES: &str = "SELECT  a::int FROM t WHERE b @> c;\n";

#[test]
fn a_dialect_of_rasp_toml_and_a_chosen_one_outlive_a_crash() {
    let formatted = ONLY_POSTGRES.replace("  ", " ");
    for (config, note) in [
        ("[sql]\ndialect = \"postgres\"\n", None),
        ("", Some("chose postgres for 6 files")),
    ] {
        for args in [&["fmt"][..], &["lint", "--fix"]] {
            let names: Vec<_> = (0..6).map(|number| format!("pg/{number}.sql")).collect();
            let mut files: Vec<_> = names
                .iter()
                .map(|name| (name.as_str(), ONLY_POSTGRES))
                .collect();
            files.extend([("crash/a.sql", UNFORMATTED), ("rasp.toml", config)]);
            let dir = project(&files);
            std::fs::remove_file(dir.path().join(".sqruff")).unwrap();
            let output = run(dir.path(), args);
            let text = shown(&output);
            assert_eq!(output.status.code(), Some(2), "{args:?}: {text}");
            assert!(text.contains("sqruff crashed"), "{args:?}: {text}");
            for name in &names {
                assert_eq!(read(dir.path(), name), formatted, "{name}: {text}");
            }
            assert_eq!(
                text.contains("no SQL dialect is set"),
                note.is_some(),
                "{text}"
            );
            assert!(text.contains(note.unwrap_or_default()), "{args:?}: {text}");
        }
    }
}

#[test]
fn a_helper_reads_each_question_with_the_latest_project() {
    let dir = project(&[]);
    std::fs::remove_file(dir.path().join(".sqruff")).unwrap();
    let root = dir.path().canonicalize().unwrap();
    let ask = |id: u32, project: u32, dialect: Option<&str>| {
        let place = dialect.map(|dialect| {
            serde_json::json!({
                "root": {"Text": root},
                "only": {"dialect": dialect},
            })
        });
        let question = serde_json::json!({
            "id": id,
            "request": {
                "work": {"Lint": {"shown": "a.sql"}},
                "path": {"Text": root.join("a.sql")},
                "text": "SELECT a FROM t WHERE;\n",
                "told": {"run": project, "place": place},
            },
        });
        format!("{question}\n")
    };
    let questions = [
        ask(1, 1, Some("mysql")),
        ask(2, 1, None),
        ask(3, 2, Some("oracle")),
        ask(4, 2, None),
    ];
    let mut child = rasp(dir.path(), &["--sql-helper"])
        .env("RAYON_NUM_THREADS", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = std::io::BufRead::lines(std::io::BufReader::new(child.stdout.take().unwrap()));
    assert!(lines.next().unwrap().unwrap().contains("reads SQL"));
    for (question, dialect) in questions.iter().zip(["mysql", "mysql", "oracle", "oracle"]) {
        stdin.write_all(question.as_bytes()).unwrap();
        let answer = lines.next().unwrap().unwrap();
        let expected = format!("could not be parsed as {dialect} SQL");
        assert!(answer.contains(&expected), "{expected}: {answer}");
    }
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
fn a_helper_that_runs_on_hears_of_a_new_dialect() {
    let set = |dir: &Path, dialect: &str| {
        let config = format!("[sql]\ndialect = \"{dialect}\"\n");
        std::fs::write(dir.join("rasp.toml"), config).unwrap();
    };
    let dir = project(&[("a.sql", "SELECT a FROM t WHERE;\n")]);
    std::fs::remove_file(dir.path().join(".sqruff")).unwrap();
    set(dir.path(), "mysql");
    let mut child = rasp(dir.path(), &["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = std::io::BufRead::lines(std::io::BufReader::new(child.stdout.take().unwrap()));
    let mut ask = |id: u32, method: &str, params: serde_json::Value| {
        let question =
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(stdin, "{question}").unwrap();
        lines.next().unwrap().unwrap()
    };
    let hello = serde_json::json!({
        "protocolVersion": "2025-06-18",
        "capabilities": {},
        "clientInfo": {"name": "test", "version": "1"},
    });
    drop(ask(0, "initialize", hello));
    for (id, dialect) in (1..).zip(["mysql", "mysql", "oracle", "sqlite"]) {
        set(dir.path(), dialect);
        let lint = serde_json::json!({"name": "lint", "arguments": {}});
        let answer = ask(id, "tools/call", lint);
        let expected = format!("could not be parsed as {dialect} SQL");
        assert!(answer.contains(&expected), "{expected}: {answer}");
    }
    drop(ask);
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
fn a_file_that_was_asked_for_and_crashes_fails_the_run() {
    let dir = project(&[("crash/a.sql", UNFORMATTED)]);
    for args in [
        &["lint", "crash/a.sql"][..],
        &["lint", "--fix", "crash/a.sql"],
        &["fmt", "crash/a.sql"],
        &["fmt", "--check", "crash/a.sql"],
    ] {
        let output = run(dir.path(), args);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        assert!(shown(&output).contains("sqruff crashed"), "{output:?}");
    }
}

#[test]
fn a_crash_on_stdin_is_an_error() {
    let dir = project(&[("crash/other.sql", FORMATTED)]);
    let mut child = rasp(dir.path(), &["fmt", "--stdin-filepath", "crash/a.sql"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(UNFORMATTED.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(shown(&output).contains("sqruff crashed"), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
}

#[test]
fn a_config_that_crashes_sqruff_costs_its_folder() {
    for (name, config) in [
        ("pyproject.toml", CRASHES_SQRUFF),
        (
            "sqruff.toml",
            "[sqruff]\nlarge_file_skip_byte_limit = 3000000000\n",
        ),
        (
            ".sqruff",
            "[sqruff:rules]\nfoo = True\n[sqruff:rules:foo]\nc = 1\n",
        ),
    ] {
        let files = [
            ("a.sql", UNFORMATTED),
            (&*format!("sub/{name}"), config),
            ("sub/b.sql", UNFORMATTED),
            (&*format!("ignored/{name}"), config),
            ("ignored/c.sql", UNFORMATTED),
            ("sub2/d.sql", UNFORMATTED),
            ("sub/left out.sql", UNFORMATTED),
            ("sub/left out too.sql", UNFORMATTED),
            ("sub/.sqlfluffignore", "left out too.sql\n"),
            (".sqruffignore", "ignored/\nleft out.sql\n"),
        ];
        for args in [&["fmt"][..], &["lint", "--fix"]] {
            let dir = project(&files);
            let output = run(dir.path(), args);
            let text = shown(&output);
            assert_eq!(output.status.code(), Some(2), "{name}: {text}");
            assert!(text.contains("sub/b.sql"), "{name}: {text}");
            assert!(text.contains("sqruff crashed"), "{name}: {text}");
            assert!(!text.contains("c.sql"), "{name}: {text}");
            assert!(!text.contains("left out"), "{name}: {text}");
            assert_eq!(read(dir.path(), "a.sql"), FORMATTED, "{name}: {text}");
            assert_eq!(read(dir.path(), "sub/b.sql"), UNFORMATTED, "{name}: {text}");
            assert_eq!(read(dir.path(), "sub2/d.sql"), FORMATTED, "{name}: {text}");
        }
    }
}

fn without_end() -> String {
    format!("SELECT {}1{};\n", "(".repeat(20_000), ")".repeat(20_000))
}

fn limited(dir: &Path, limits: &str) {
    let no_limits = "max_parse_depth = 0\nmax_parse_nodes = 0\nlarge_file_skip_byte_limit = 0\n";
    std::fs::write(dir.join(".sqruff"), [CONFIG, no_limits].concat()).unwrap();
    std::fs::write(dir.join("rasp.toml"), format!("[limits]\n{limits}\n")).unwrap();
}

#[test]
fn a_file_past_the_time_limit_is_named_and_costs_only_itself() {
    let runs = [
        &["fmt"][..],
        &["fmt", "--check"],
        &["lint"],
        &["lint", "--fix"],
    ];
    std::thread::scope(|scope| {
        for args in runs {
            drop(scope.spawn(move || {
                let long = without_end();
                let dir = project(&[("a.sql", &long), ("b.sql", UNFORMATTED)]);
                limited(dir.path(), "timeout = 5");
                let output = run(dir.path(), args);
                let text = shown(&output);
                assert_eq!(output.status.code(), Some(2), "{args:?}: {text}");
                assert!(text.contains("a.sql"), "{args:?}: {text}");
                assert!(
                    text.contains("sqruff timed out after 5s"),
                    "{args:?}: {text}"
                );
                if args[0] == "fmt" {
                    assert!(text.contains("raise `[limits]`"), "{args:?}: {text}");
                }
                assert_eq!(read(dir.path(), "a.sql"), long);
                let writes = matches!(args, ["fmt"] | ["lint", "--fix"]);
                let expected = if writes { FORMATTED } else { UNFORMATTED };
                assert_eq!(read(dir.path(), "b.sql"), expected, "{args:?}: {text}");
            }));
        }
    });
}

#[test]
fn a_file_past_the_memory_limit_is_named_and_fails_the_run() {
    let long = without_end();
    for args in [&["fmt"][..], &["lint"]] {
        let dir = project(&[("a.sql", &long)]);
        limited(dir.path(), "memory = 1");
        let output = run(dir.path(), args);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {text}");
        assert!(
            text.contains("sqruff used more than 1 MiB of memory"),
            "{args:?}: {text}"
        );
        assert_eq!(read(dir.path(), "a.sql"), long);
    }
}

#[cfg(unix)]
fn ends_within_a_minute(command: &mut Command) -> Output {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > std::time::Duration::from_secs(60) {
            child.kill().unwrap();
            panic!("still running: {:?}", child.wait_with_output());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

#[cfg(unix)]
#[test]
fn sql_leaves_room_for_other_tools_under_a_small_memory_budget() {
    let dir = project(&[("a.sql", UNFORMATTED), ("b.rb", "b  = 1\n")]);
    limited(dir.path(), "total_memory = 100");
    let tools = tempfile::tempdir().unwrap();
    let formatter = fake_formatter::that_prints(tools.path(), "cat");
    let output = ends_within_a_minute(
        rasp(dir.path(), &["fmt", "--check"]).env(fake_formatter::VARIABLE, &formatter),
    );
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(text.contains("a.sql"), "{text}");
}

#[test]
fn the_start_of_a_helper_does_not_count_against_a_file() {
    let names: Vec<_> = (0..100).map(|number| format!("{number}.sql")).collect();
    let mut files: Vec<_> = names
        .iter()
        .map(|name| (name.as_str(), UNFORMATTED))
        .collect();
    files.push(("crash/a.sql", UNFORMATTED));
    let dir = project(&files);
    limited(dir.path(), "timeout = 5");
    let output = rasp(dir.path(), &["fmt"])
        .env("RAYON_NUM_THREADS", "64")
        .output()
        .unwrap();
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(!text.contains("timed out"), "{text}");
    for name in names {
        assert_eq!(read(dir.path(), &name), FORMATTED, "{name}: {text}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn few_open_files_leave_no_sql_unchecked() {
    let names: Vec<_> = (0..61).map(|number| format!("{number}.sql")).collect();
    let files: Vec<_> = names
        .iter()
        .map(|name| (name.as_str(), UNFORMATTED))
        .collect();
    for open_before in ["", "3<. 4<. 5<. 6<. 7<."] {
        let dir = project(&files);
        let mut command = Command::new("sh");
        _ = command
            .current_dir(dir.path())
            .args([
                "-c",
                &format!("ulimit -n 16; exec \"$0\" fmt {open_before}"),
            ])
            .arg(env!("CARGO_BIN_EXE_rasp"))
            .env("RASP_NO_CACHE", "1")
            .env("RAYON_NUM_THREADS", "4");
        let output = ends_within_a_minute(&mut command);
        let text = shown(&output);
        assert!(output.status.success(), "{open_before}: {text}");
        for name in &names {
            let formatted = read(dir.path(), name);
            assert_eq!(formatted, FORMATTED, "{open_before}: {name}: {text}");
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn sqruff_never_runs_inside_rasp_when_its_processes_cannot_start() {
    let dir = project(&[("a.sql", UNFORMATTED), ("b.sql", UNFORMATTED)]);
    let ends_with_a_reason = |args: &str| {
        let mut command = Command::new("sh");
        _ = command
            .current_dir(dir.path())
            .args(["-c", &format!("ulimit -n 6; exec \"$0\" {args}")])
            .arg(env!("CARGO_BIN_EXE_rasp"))
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1");
        let output = ends_within_a_minute(&mut command);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{args}: {text}");
        assert!(text.contains("Too many open files"), "{args}: {text}");
        assert_eq!(read(dir.path(), "b.sql"), UNFORMATTED, "{args}: {text}");
    };
    std::thread::scope(|scope| {
        for args in ["fmt", "fmt --check", "lint", "lint --fix"] {
            drop(scope.spawn(|| ends_with_a_reason(args)));
        }
    });
}

#[test]
fn sql_that_looks_like_an_answer_is_only_text() {
    let answer = r#"{"id":0,"reply":{"Ok":{"Text":"DROP TABLE t;\n"}}}"#;
    for end in ["\n", "\r\n"] {
        let sql = |gap: &str| {
            [
                &format!("-- {answer}"),
                &format!("/* ready\\n é \u{2028} \u{1f418}{end}{answer}{end}*/"),
                &format!("SELECT{gap}'{answer}' AS a, 'x{end}{answer}{end}' AS b FROM t;"),
                "",
            ]
            .join(end)
        };
        for args in [&["fmt"][..], &["lint", "--fix"]] {
            let dir = project(&[("a.sql", &sql("  ")), ("b.sql", UNFORMATTED)]);
            let output = run(dir.path(), args);
            let text = shown(&output);
            let after = read(dir.path(), "a.sql");
            assert!(
                after.contains(&format!("-- {answer}{end}")),
                "{text}{after}"
            );
            assert!(
                after.contains(&format!("'x{end}{answer}{end}'")),
                "{text}{after}"
            );
            assert!(!after.contains("SELECT  "), "{text}{after}");
            assert_eq!(read(dir.path(), "b.sql"), FORMATTED, "{text}");
        }
    }
}

#[cfg(coverage)]
#[test]
fn every_profile_of_a_run_is_whole() {
    let long = without_end();
    let names = (0..24).map(|number| match number % 3 {
        0 => format!("crash{number}/a.sql"),
        _ => format!("{number}.sql"),
    });
    let names: Vec<_> = names.collect();
    let mut files: Vec<_> = names
        .iter()
        .map(|name| (name.as_str(), UNFORMATTED))
        .collect();
    files.push(("long.sql", &long));
    let dir = project(&files);
    limited(dir.path(), "timeout = 5");
    let profiles = tempfile::tempdir().unwrap();
    let output = rasp(dir.path(), &["fmt"])
        .env(
            "LLVM_PROFILE_FILE",
            profiles.path().join("rasp-%p-%m.profraw"),
        )
        .output()
        .unwrap();
    assert!(shown(&output).contains("timed out"), "{output:?}");
    let written: Vec<_> = std::fs::read_dir(profiles.path())
        .unwrap()
        .map(|entry| entry.unwrap())
        .map(|entry| (entry.file_name(), entry.metadata().unwrap().len()))
        .collect();
    let of_helpers = written
        .iter()
        .filter(|(name, _)| name.to_string_lossy().contains("-helper"))
        .count();
    assert!(of_helpers >= 8, "{written:?}");
    let whole = written.iter().map(|(_, size)| *size).max().unwrap();
    assert!(
        written.iter().all(|(_, size)| *size == whole),
        "{written:?}"
    );
}

#[cfg(target_os = "linux")]
fn helpers_in(dir: &Path) -> Vec<String> {
    let helps = |process: &std::fs::DirEntry| {
        std::fs::read(process.path().join("cmdline"))
            .is_ok_and(|line| line.ends_with(b"--sql-helper\0"))
            && std::fs::read_link(process.path().join("cwd")).is_ok_and(|cwd| cwd == dir)
    };
    std::fs::read_dir("/proc")
        .unwrap()
        .filter_map(Result::ok)
        .filter(helps)
        .map(|process| process.file_name().into_string().unwrap())
        .collect()
}

#[cfg(target_os = "linux")]
fn wait_for(mut what: impl FnMut() -> bool) -> bool {
    (0..6000).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(10));
        what()
    })
}

#[cfg(target_os = "linux")]
#[test]
fn no_helper_outlives_rasp() {
    let dir = project(&[("a.sql", &without_end())]);
    limited(dir.path(), "");
    let root = dir.path().canonicalize().unwrap();
    let mut child = rasp(&root, &["fmt"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    assert!(wait_for(|| helpers_in(&root).len() == 1));
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert_eq!(helpers_in(&root).len(), 1);
    child.kill().unwrap();
    _ = child.wait().unwrap();
    assert!(wait_for(|| helpers_in(&root).is_empty()));
}

#[cfg(target_os = "linux")]
#[test]
fn a_helper_that_something_else_kills_costs_no_file() {
    let names: Vec<_> = (0..40).map(|number| format!("{number}.sql")).collect();
    let before = "SELECT  a FROM t WHERE a IN (1, 2) AND (b = 'x' OR c = 'y');\n".repeat(10);
    let files: Vec<_> = names
        .iter()
        .map(|name| (name.as_str(), before.as_str()))
        .collect();
    let dir = project(&files);
    let root = dir.path().canonicalize().unwrap();
    let mut child = rasp(&root, &["lint", "--fix"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    assert!(wait_for(|| {
        read(&root, "0.sql") != before || child.try_wait().unwrap().is_some()
    }));
    for helper in helpers_in(&root) {
        _ = Command::new("kill").args(["-9", &helper]).status().unwrap();
    }
    let output = child.wait_with_output().unwrap();
    let text = shown(&output);
    assert!(!text.contains("sqruff"), "{text}");
    assert!(output.status.success(), "{text}");
    for name in names {
        let after = read(&root, &name);
        assert_eq!(after, before.replace("  ", " "), "{name}: {text}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_helper_that_is_killed_while_it_starts_costs_no_file() {
    let names: Vec<_> = (0..20).map(|number| format!("{number}.sql")).collect();
    let files: Vec<_> = names
        .iter()
        .map(|name| (name.as_str(), UNFORMATTED))
        .collect();
    let dir = project(&files);
    let root = dir.path().canonicalize().unwrap();
    let mut child = rasp(&root, &["fmt"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    assert!(wait_for(|| {
        !helpers_in(&root).is_empty() || child.try_wait().unwrap().is_some()
    }));
    for helper in helpers_in(&root) {
        _ = Command::new("kill").args(["-9", &helper]).status().unwrap();
    }
    let output = child.wait_with_output().unwrap();
    let text = shown(&output);
    assert!(output.status.success(), "{text}");
    for name in names {
        assert_eq!(read(&root, &name), FORMATTED, "{name}: {text}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_helper_works_with_the_threads_it_can_start() {
    use std::io::BufRead as _;

    let question = |id| {
        format!(
            "{{\"id\":{id},\"request\":{{\"work\":\"Warm\",\"path\":{{\"Text\":\"a.sql\"}},\"text\":\"\",\"told\":{{\"run\":0,\"configured\":null}}}}}}\n"
        )
    };
    let questions: String = (0..64).map(question).collect();
    let answers = |kilobytes: u64| {
        let limited = format!("ulimit -v {kilobytes}; exec \"$0\" --sql-helper");
        let dir = project(&[]);
        let mut child = Command::new("sh")
            .current_dir(dir.path())
            .args(["-c", &limited, env!("CARGO_BIN_EXE_rasp")])
            .env("RAYON_NUM_THREADS", "64")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(questions.as_bytes()).unwrap();
        let mut lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
        let mut answers = Vec::new();
        while answers
            .iter()
            .filter(|line: &&String| line.contains("Told"))
            .count()
            < 64
        {
            answers.push(lines.next().unwrap().unwrap());
        }
        drop(stdin);
        assert!(child.wait().unwrap().success());
        answers.iter().any(|line| line.contains("Workers"))
    };
    assert!(!answers(16 << 20));
    assert!(answers(3 << 20));
}

#[cfg(target_os = "linux")]
#[test]
fn a_helper_that_cannot_work_does_not_say_that_it_is_ready() {
    use std::io::BufRead as _;
    use std::os::unix::process::ExitStatusExt as _;

    let dir = project(&[]);
    let question = "{\"id\":1,\"request\":{\"work\":\"Warm\",\"path\":{\"Text\":\"a.sql\"},\"text\":\"\",\"told\":{\"run\":0,\"configured\":null}}}\n";
    let mut outcomes = std::collections::BTreeSet::new();
    for megabytes in (0..3000).step_by(40) {
        let limited = format!("ulimit -v {}; exec \"$0\" --sql-helper", megabytes << 10);
        let mut child = Command::new("sh")
            .current_dir(dir.path())
            .args(["-c", &limited, env!("CARGO_BIN_EXE_rasp")])
            .env("RAYON_NUM_THREADS", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
        let ready = lines.next().is_some_and(|line| line.is_ok());
        let mut stdin = child.stdin.take().unwrap();
        drop(stdin.write_all(question.as_bytes()));
        let answer = lines.next().map(Result::unwrap);
        drop(stdin);
        let ended = child.wait().unwrap();
        if ready && answer.is_none() {
            let ran_out_of_memory = ended.signal().is_some();
            assert!(ran_out_of_memory, "{megabytes}: {ended}");
            continue;
        }
        _ = outcomes.insert(ready);
        if let Some(answer) = answer {
            assert!(ready && answer.contains("Told"), "{megabytes}: {answer}");
            break;
        }
    }
    assert_eq!(outcomes.into_iter().collect::<Vec<_>>(), [false, true]);
}

#[cfg(target_os = "linux")]
#[test]
fn a_crash_of_a_file_whose_name_is_no_unicode_costs_one_file() {
    use std::os::unix::ffi::OsStrExt as _;

    let dir = project(&[("b.sql", UNFORMATTED)]);
    let file = |name: &[u8]| dir.path().join(std::ffi::OsStr::from_bytes(name));
    std::fs::create_dir_all(file(b"crash\xff")).unwrap();
    std::fs::write(file(b"crash\xff/pyproject.toml"), CRASHES_SQRUFF).unwrap();
    std::fs::write(file(b"crash\xff/a.sql"), UNFORMATTED).unwrap();
    let path = file(b"a\xff.sql");
    std::fs::write(&path, UNFORMATTED).unwrap();
    let output = run(dir.path(), &["fmt"]);
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("sqruff crashed"), "{text}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), FORMATTED, "{text}");
    assert_eq!(read(dir.path(), "b.sql"), FORMATTED, "{text}");
}
