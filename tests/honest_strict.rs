use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;

struct Project {
    dir: tempfile::TempDir,
    cache: tempfile::TempDir,
}

struct Ran {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Ran {
    fn both(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
}

impl Project {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        let project = Self {
            dir,
            cache: tempfile::tempdir().unwrap(),
        };
        for (name, bytes) in files {
            project.write(name, bytes);
        }
        project
    }

    fn root(&self) -> PathBuf {
        self.dir.path().to_path_buf()
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        let path = self.dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(self.root())
            .env("RASP_CACHE_DIR", self.cache.path())
            .env_remove("GITHUB_ACTIONS")
            .env_remove("GITHUB_STEP_SUMMARY")
            .env_remove("RASP_STRICT");
        command
    }

    fn rasp(&self, args: &[&str]) -> Ran {
        Self::ran(&mut self.command(args))
    }

    fn ran(command: &mut Command) -> Ran {
        let output = command.output().unwrap();
        Ran {
            code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).replace('\r', ""),
            stderr: String::from_utf8_lossy(&output.stderr).replace('\r', ""),
        }
    }
}

const UNREADABLE_TEXT: &[u8] = b"const a = '\0';\n";

#[test]
fn a_file_that_fails_a_format_check_comes_with_the_way_to_leave_it_out() {
    let project = Project::new(&[]);
    let advice = "to leave a file out on purpose, add it to `exclude` under [files] in rasp.toml";
    let check = ["fmt", "--check"];
    for text in [&b"const a = '\xe9';\n"[..], b"const = 1;\n"] {
        project.write("a.js", text);
        let ran = project.rasp(&check);
        assert_eq!(ran.code, Some(2), "{}", ran.both());
        assert_eq!(ran.stderr.matches(advice).count(), 1, "{}", ran.both());
    }
    project.write("rasp.toml", b"[files]\nexclude = [\"a.js\"]\n");
    let ran = project.rasp(&check);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
    assert!(!ran.stderr.contains(advice), "{}", ran.both());
    project.write(".rubocop.yml", b"require: rubocop-unknown-gem\n");
    project.write("a.rb", b"# frozen_string_literal: true\n");
    let ran = Project::ran(project.command(&check).env("PATH", ""));
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    assert!(!ran.stderr.contains(advice), "{}", ran.both());
}

#[test]
fn a_skipped_file_gets_no_green_tick_and_fails_a_format_check_or_a_strict_run() {
    let project = Project::new(&[("null.ts", UNREADABLE_TEXT), ("ok.ts", b"const a = 1;\n")]);
    for (command, code) in [(&["fmt", "--check"][..], 2), (&["fmt"], 0), (&["check"], 0)] {
        let lenient = project.rasp(command);
        assert_eq!(lenient.code, Some(code), "{command:?} {}", lenient.both());
        assert!(!lenient.stdout.contains('\u{2713}'), "{}", lenient.both());
        assert!(lenient.stdout.contains('\u{2298}'), "{}", lenient.both());
        assert!(lenient.stdout.contains("skipped"), "{}", lenient.both());
        assert!(
            !lenient.stderr.contains("strict mode"),
            "{}",
            lenient.both()
        );
        let flag = [command, &["--strict"]].concat();
        let flagged = project.rasp(&flag);
        assert_eq!(flagged.code, Some(2), "{flag:?} {}", flagged.both());
        assert!(
            flagged
                .stderr
                .contains("strict mode: 1 file was not checked"),
            "{}",
            flagged.both()
        );
        let env = Project::ran(project.command(command).env("RASP_STRICT", "1"));
        assert_eq!(env.code, Some(2), "{command:?} {}", env.both());
        let off = Project::ran(project.command(command).env("RASP_STRICT", "0"));
        assert_eq!(off.code, Some(code), "{command:?} {}", off.both());
    }
}

fn piped(project: &Project, args: &[&str], input: &[u8]) -> Ran {
    let mut command = project.command(args);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let output = child.wait_with_output().unwrap();
    Ran {
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).replace('\r', ""),
        stderr: String::from_utf8_lossy(&output.stderr).replace('\r', ""),
    }
}

#[test]
fn strict_fmt_fails_for_standard_input_that_it_did_not_format() {
    let project = Project::new(&[]);
    for (name, input, code) in [
        ("a.js", UNREADABLE_TEXT, 0),
        ("q.sql", &b"selecx 1 frm (\n"[..], 2),
    ] {
        let lenient = piped(&project, &["fmt", "--stdin-filepath", name], input);
        assert_eq!(lenient.code, Some(code), "{name} {}", lenient.both());
        let strict = piped(
            &project,
            &["fmt", "--strict", "--stdin-filepath", name],
            input,
        );
        assert_eq!(strict.code, Some(2), "{name} {}", strict.both());
        assert_eq!(strict.stdout, lenient.stdout, "{name}");
        assert!(
            strict.stderr.contains("strict mode"),
            "{name} {}",
            strict.both()
        );
    }
    let formatted = piped(
        &project,
        &["fmt", "--strict", "--stdin-filepath", "a.js"],
        b"const a  =  1\n",
    );
    assert_eq!(formatted.code, Some(0), "{}", formatted.both());
    assert_eq!(formatted.stdout, "const a = 1;\n");
}

#[test]
fn strict_fmt_fails_for_piped_sql_over_the_limit_of_sqruff() {
    let project = Project::new(&[(
        ".sqruff",
        b"[sqruff]\ndialect = ansi\nlarge_file_skip_byte_limit = 10\n",
    )]);
    let input = b"select   a  from   b;\n";
    let lenient = piped(&project, &["fmt", "--stdin-filepath", "q.sql"], input);
    assert_eq!(lenient.code, Some(0), "{}", lenient.both());
    let strict = piped(
        &project,
        &["fmt", "--strict", "--stdin-filepath", "q.sql"],
        input,
    );
    assert_eq!(strict.code, Some(2), "{}", strict.both());
    assert_eq!(strict.stdout, lenient.stdout);
    assert!(
        strict
            .stderr
            .contains("q.sql: 22 bytes is over the large_file_skip_byte_limit of 10"),
        "{}",
        strict.both()
    );
    project.write(".sqruffignore", b"q.sql\n");
    let ignored = piped(
        &project,
        &["fmt", "--strict", "--stdin-filepath", "q.sql"],
        input,
    );
    assert_eq!(ignored.code, Some(0), "{}", ignored.both());
}

#[test]
fn a_strict_run_names_the_files_that_failed_it() {
    let project = Project::new(&[("null.ts", UNREADABLE_TEXT), ("ok.ts", b"const a = 1;\n")]);
    for command in [&["fmt", "--check"][..], &["check"]] {
        let strict = project.rasp(&[command, &["--strict"]].concat());
        assert_eq!(strict.code, Some(2), "{command:?} {}", strict.both());
        assert!(
            strict.stderr.contains("\n  null.ts: "),
            "{command:?} {}",
            strict.both()
        );
    }
}

#[test]
fn every_command_reads_strict_from_its_own_table() {
    let mut big = b"<<<<<<< a\n".to_vec();
    big.resize(2 * 1024 * 1024, b' ');
    for (table, command) in [
        ("fmt", &["fmt"][..]),
        ("check", &["check"]),
        ("lint", &["lint"]),
    ] {
        let project = Project::new(&[("null.ts", UNREADABLE_TEXT)]);
        if command == ["check"] {
            project.write("big.js", &big);
        }
        if command == ["lint"] {
            project.write("loose.rs", b"fn a() {}\n");
        }
        let run = || project.rasp(command);
        let rules = "[rules]\nmax-file-size = \"off\"\n";
        project.write("rasp.toml", rules.as_bytes());
        let lenient = run();
        assert_ne!(lenient.code, Some(2), "{command:?} {}", lenient.both());
        project.write(
            "rasp.toml",
            format!("{rules}[{table}]\nstrict = true\n").as_bytes(),
        );
        let strict = run();
        assert_eq!(strict.code, Some(2), "{command:?} {}", strict.both());
        assert!(strict.stderr.contains("strict mode: "), "{}", strict.both());
    }
    let project = Project::new(&[("a.txt", b"fine\n")]);
    project.write("rasp.toml", b"[spell]\nstrict = true\n");
    let ran = project.rasp(&["spell"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
    project.write("a.ts", b"const a = 1;\0\n");
    for _ in 0..2 {
        let ran = project.rasp(&["spell"]);
        assert_eq!(ran.code, Some(2), "{}", ran.both());
        assert!(
            ran.stderr.contains("a.ts: contains a NUL byte"),
            "{}",
            ran.both()
        );
    }
    project.write("rasp.toml", b"");
    let ran = project.rasp(&["spell"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
}

#[test]
fn files_left_out_on_purpose_do_not_fail_a_strict_run() {
    let project = Project::new(&[
        ("ok.ts", b"const a = 1;\n"),
        ("package-lock.json", b"{}\n"),
        ("a.min.js", b"var a=1\n"),
        ("logo.png", b"\x89PNG\r\n\x1a\n\0\0"),
    ]);
    for args in [
        &["fmt", "--check", "--strict"][..],
        &["check", "--strict"],
        &["spell", "--strict"],
        &["lint", "--strict"],
    ] {
        let ran = project.rasp(args);
        assert_eq!(ran.code, Some(0), "{args:?} {}", ran.both());
    }
}

#[test]
fn a_script_over_the_size_limit_is_counted_by_lint() {
    let mut big = b"const a = 1;\n".to_vec();
    big.resize(11 * 1024 * 1024, b' ');
    let project = Project::new(&[("big.js", &big), ("ok.js", b"export const a = 1;\n")]);
    let ran = project.rasp(&["lint", "--output-format", "json"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
    let report: Value = serde_json::from_str(&ran.stdout).unwrap();
    assert_eq!(report["skipped"][0]["path"], "big.js", "{report}");
    assert_eq!(report["filesChecked"], 1, "{report}");
    let ran = project.rasp(&["lint"]);
    assert!(!ran.stdout.contains('\u{2713}'), "{}", ran.both());
    let ran = project.rasp(&["lint", "--strict"]);
    assert_eq!(ran.code, Some(2), "{}", ran.both());
}

#[test]
fn files_that_typos_leaves_out_by_its_config_do_not_fail_a_strict_spell() {
    let project = Project::new(&[
        ("pyproject.toml", b"[project]\nname = \"a\"\n"),
        ("Cargo.toml", b"[package]\nname = \"a\"\n"),
        ("_typos.toml", b"[files]\nextend-exclude = [\"data.txt\"]\n"),
        ("data.txt", b"words\n"),
        ("ok.txt", b"fine\n"),
    ]);
    let ran = project.rasp(&["spell", "--strict"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
}

#[test]
fn source_that_is_not_text_is_not_left_out_as_binary() {
    let utf16: Vec<u8> = "\u{feff}const a = 1;\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    for (bytes, reason) in [
        (utf16.as_slice(), None),
        (&b"const a = '\0';\n"[..], Some("contains a NUL byte")),
    ] {
        let project = Project::new(&[("a.ts", bytes)]);
        let ran = project.rasp(&["check", "--format", "json"]);
        let report: Value = serde_json::from_str(&ran.stdout).unwrap();
        let skipped = report["skipped"][0]["reason"].as_str();
        assert_eq!(skipped, reason, "{report}");
        assert_eq!(report["filesChecked"], usize::from(reason.is_none()));
        let ran = project.rasp(&["check", "--strict"]);
        let code = if reason.is_some() { 2 } else { 0 };
        assert_eq!(ran.code, Some(code), "{}", ran.both());
    }
}

#[test]
fn github_actions_gets_one_warning_for_each_reason() {
    let project = Project::new(&[
        ("a.ts", UNREADABLE_TEXT),
        ("b.ts", UNREADABLE_TEXT),
        ("ok.ts", b"const a = 1;\n"),
    ]);
    let ran = Project::ran(
        project
            .command(&["fmt", "--check"])
            .env("GITHUB_ACTIONS", "true"),
    );
    assert_eq!(ran.code, Some(2), "{}", ran.both());
    let warnings: Vec<&str> = ran
        .stderr
        .lines()
        .filter(|line| line.starts_with("::warning title=rasp::"))
        .collect();
    assert_eq!(warnings.len(), 1, "{}", ran.stderr);
    assert!(
        warnings[0].contains("2 files were not checked"),
        "{}",
        ran.stderr
    );
}

#[test]
fn files_listed_in_sqruffignore_are_counted_as_skipped_on_purpose() {
    let project = Project::new(&[
        ("broken.sql", b"select from where ((;\n"),
        ("good.sql", b"SELECT a FROM b;\n"),
        (".sqruffignore", b"broken.sql\n"),
    ]);
    let ran = project.rasp(&["fmt", "--check", "--strict", "--output-format", "json"]);
    assert_eq!(ran.code, Some(0), "{}", ran.both());
    let report: Value = serde_json::from_str(&ran.stdout).unwrap();
    assert_eq!(report["skipped"][0]["path"], "broken.sql", "{report}");
    assert_eq!(
        report["skipped"][0]["reason"], "is listed in .sqruffignore",
        "{report}"
    );
    let ran = project.rasp(&["fmt"]);
    assert!(ran.stdout.contains("1 file skipped"), "{}", ran.both());
}

#[test]
fn a_broken_ignore_pattern_is_not_counted_as_a_skipped_file() {
    let project = Project::new(&[("ok.ts", b"const a = 1;\n"), (".gitignore", b"a[\n")]);
    for args in [&["fmt", "--check", "--strict"][..], &["check", "--strict"]] {
        let ran = project.rasp(args);
        assert_eq!(ran.code, Some(0), "{args:?} {}", ran.both());
        assert!(!ran.stdout.contains("skipped"), "{}", ran.both());
    }
}

#[test]
fn a_pipeline_that_passed_without_strict_runs_again_with_it() {
    let project = Project::new(&[
        ("null.ts", UNREADABLE_TEXT),
        (
            "rasp.toml",
            b"[tasks.look]\nrun = \"rasp fmt\"\ninputs = [\"*.ts\"]\n",
        ),
    ]);
    let folder = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let folder = folder.parent().unwrap().to_path_buf();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path =
        std::env::join_paths(std::iter::once(folder).chain(std::env::split_paths(&path))).unwrap();
    let run = |strict: &str| {
        Project::ran(
            project
                .command(&["run", "look"])
                .env("PATH", &path)
                .env("RASP_STRICT", strict),
        )
    };
    let lenient = run("");
    assert_eq!(lenient.code, Some(0), "{}", lenient.both());
    assert!(!lenient.stdout.contains('\u{2713}'), "{}", lenient.both());
    let strict = run("1");
    assert_eq!(strict.code, Some(1), "{}", strict.both());
}

#[cfg(unix)]
#[test]
fn a_named_path_that_is_not_a_regular_file_is_reported() {
    let project = Project::new(&[("ok.ts", b"const a = 1;\n")]);
    let made = Command::new("mkfifo")
        .arg(project.root().join("pipe.py"))
        .status()
        .unwrap();
    assert!(made.success());
    for command in [
        &["fmt", "--check"][..],
        &["fmt"],
        &["lint"],
        &["check"],
        &["spell"],
    ] {
        let args = [command, &["pipe.py", "ok.ts"]].concat();
        let ran = project.rasp(&args);
        assert_eq!(ran.code, Some(2), "{args:?} {}", ran.both());
        assert!(ran.both().contains("pipe.py"), "{args:?} {}", ran.both());
        assert!(
            ran.both().contains("not a regular file"),
            "{args:?} {}",
            ran.both()
        );
    }
}
