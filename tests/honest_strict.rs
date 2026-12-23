use std::path::PathBuf;
use std::process::Command;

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

const UNREADABLE_TEXT: &[u8] = b"const a = '\xe9';\n";

#[test]
fn a_skipped_file_gets_no_green_tick_and_fails_only_a_strict_run() {
    let project = Project::new(&[("latin.ts", UNREADABLE_TEXT), ("ok.ts", b"const a = 1;\n")]);
    for command in [&["fmt", "--check"][..], &["check"]] {
        let lenient = project.rasp(command);
        assert_eq!(lenient.code, Some(0), "{command:?} {}", lenient.both());
        assert!(!lenient.stdout.contains('\u{2713}'), "{}", lenient.both());
        assert!(lenient.stdout.contains('\u{2298}'), "{}", lenient.both());
        assert!(lenient.stdout.contains("skipped"), "{}", lenient.both());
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
        assert_eq!(off.code, Some(0), "{command:?} {}", off.both());
    }
}

#[test]
fn every_command_reads_strict_from_its_own_table() {
    let mut big = b"<<<<<<< a\n".to_vec();
    big.resize(2 * 1024 * 1024, b' ');
    for (table, command) in [
        ("fmt", &["fmt", "--check"][..]),
        ("check", &["check"]),
        ("lint", &["lint"]),
    ] {
        let project = Project::new(&[("a.rb", b"x = 1\n"), ("latin.ts", UNREADABLE_TEXT)]);
        if command == ["check"] {
            project.write("big.js", &big);
        }
        let run = || {
            Project::ran(
                project
                    .command(command)
                    .env("PATH", "")
                    .env("HOME", project.root())
                    .env_remove("RASP_RUBOCOP"),
            )
        };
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
    assert_eq!(ran.code, Some(0), "{}", ran.both());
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
        ("latin.ts", UNREADABLE_TEXT),
        (
            "rasp.toml",
            b"[tasks.look]\nrun = \"rasp fmt --check\"\ninputs = [\"*.ts\"]\n",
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
