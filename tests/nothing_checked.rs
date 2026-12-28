use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;

const WORKERS: usize = 8;
const LINE: &str = "no file was checked";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Run {
    Fmt,
    FmtCheck,
    Lint,
    Check,
    Spell,
}

impl Run {
    const ALL: [Self; 5] = [
        Self::Fmt,
        Self::FmtCheck,
        Self::Lint,
        Self::Check,
        Self::Spell,
    ];

    const fn args(self) -> &'static [&'static str] {
        match self {
            Self::Fmt => &["fmt"],
            Self::FmtCheck => &["fmt", "--check"],
            Self::Lint => &["lint"],
            Self::Check => &["check"],
            Self::Spell => &["spell"],
        }
    }

    const fn json(self) -> Option<&'static [&'static str]> {
        match self {
            Self::Fmt => None,
            Self::FmtCheck => Some(&["fmt", "--check", "--output-format", "json"]),
            Self::Lint => Some(&["lint", "--format", "json"]),
            Self::Check => Some(&["check", "--format", "json"]),
            Self::Spell => Some(&["spell", "--format", "json"]),
        }
    }

    const fn formats(self) -> bool {
        matches!(self, Self::Fmt | Self::FmtCheck)
    }

    const fn reads_text(self) -> bool {
        matches!(self, Self::Check | Self::Spell)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Gitignore,
    DotIgnore,
    GitExclude,
    Raspignore,
    Prettierignore,
    RaspToml,
}

impl Way {
    const ALL: [Self; 6] = [
        Self::Gitignore,
        Self::DotIgnore,
        Self::GitExclude,
        Self::Raspignore,
        Self::Prettierignore,
        Self::RaspToml,
    ];

    const fn file(self) -> &'static str {
        match self {
            Self::Gitignore => ".gitignore",
            Self::DotIgnore => ".ignore",
            Self::GitExclude => ".git/info/exclude",
            Self::Raspignore => ".raspignore",
            Self::Prettierignore => ".prettierignore",
            Self::RaspToml => "rasp.toml",
        }
    }

    const fn text(self) -> &'static str {
        match self {
            Self::RaspToml => "[files]\nexclude = [\"**/*\"]\n",
            _ => "*\n",
        }
    }

    fn phrase(self) -> String {
        match self {
            Self::RaspToml => "`files.exclude` in rasp.toml".to_owned(),
            _ => self.file().to_owned(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Project,
    Folder,
    File,
}

impl Target {
    const ALL: [Self; 3] = [Self::Project, Self::Folder, Self::File];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Language {
    TypeScript,
    Python,
}

impl Language {
    const ALL: [Self; 2] = [Self::TypeScript, Self::Python];

    const fn file(self) -> &'static str {
        match self {
            Self::TypeScript => "src/a.ts",
            Self::Python => "src/a.py",
        }
    }

    const fn text(self) -> &'static str {
        match self {
            Self::TypeScript => "const  a = 1\n",
            Self::Python => "import os\nx  = 1\n",
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Cell {
    run: Run,
    way: Way,
    target: Target,
    language: Language,
}

impl Cell {
    fn all() -> Vec<Self> {
        let mut cells = Vec::new();
        for run in Run::ALL {
            for way in Way::ALL {
                for target in Target::ALL {
                    for language in Language::ALL {
                        cells.push(Self {
                            run,
                            way,
                            target,
                            language,
                        });
                    }
                }
            }
        }
        cells
    }

    fn is_left_out(self) -> bool {
        let is_python = self.language == Language::Python;
        let is_named = self.target == Target::File;
        match self.way {
            Way::Gitignore | Way::DotIgnore | Way::GitExclude => !is_named,
            Way::Raspignore => !is_named && (is_python || self.run != Run::Lint),
            Way::Prettierignore => self.run.formats() && !is_python,
            Way::RaspToml if is_named => {
                self.run.reads_text() || (self.run.formats() && !is_python)
            }
            Way::RaspToml => is_python || self.run != Run::Lint,
        }
    }

    fn project(self) -> tempfile::TempDir {
        let dir = project(&[(self.language.file(), self.language.text())]);
        write(dir.path(), self.way.file(), self.way.text());
        dir
    }

    fn answer(self, args: &[&str]) -> Answer {
        let dir = self.project();
        let mut args = args.to_vec();
        match self.target {
            Target::Project => {}
            Target::Folder => args.push("src"),
            Target::File => args.push(self.language.file()),
        }
        rasp(dir.path(), &args)
    }

    fn faults(self) -> Vec<String> {
        let mut faults = self.faults_in_text();
        if let Some(args) = self.run.json() {
            faults.extend(self.faults_in_json(args));
        }
        let cell = format!("{self:?}");
        faults
            .into_iter()
            .map(|fault| format!("{cell}: {fault}"))
            .collect()
    }

    fn faults_in_text(self) -> Vec<String> {
        let answer = self.answer(self.run.args());
        let lines: Vec<&str> = answer
            .out
            .lines()
            .filter(|line| line.contains(LINE))
            .collect();
        if !self.is_left_out() {
            return if lines.is_empty() {
                Vec::new()
            } else {
                vec![format!("it was read, but rasp said {lines:?}")]
            };
        }
        let wanted = format!("{LINE}: left out by {}", self.way.phrase());
        let is_said = matches!(*lines, [line] if line.ends_with(&wanted));
        let mut faults = Vec::new();
        if !is_said {
            faults.push(format!("no line `{wanted}`: {answer:?}"));
        }
        if answer.code != Some(0) {
            faults.push(format!("exit code: {answer:?}"));
        }
        faults
    }

    fn faults_in_json(self, args: &[&str]) -> Vec<String> {
        let answer = self.answer(args);
        let Ok(report) = serde_json::from_str::<Value>(&answer.out) else {
            return vec![format!("no JSON: {answer:?}")];
        };
        let nothing = &report["noFileChecked"];
        if !self.is_left_out() {
            let was_read = if self.run.formats() {
                report["diagnostics"][0]["code"] == "unformatted"
            } else {
                report["filesChecked"]
                    .as_u64()
                    .is_some_and(|files| files > 0)
            };
            return if was_read && nothing.is_null() {
                Vec::new()
            } else {
                vec![format!("it was not read: {answer:?}")]
            };
        }
        let message = format!("{LINE}: left out by {}", self.way.phrase());
        let mut faults = Vec::new();
        if nothing["leftOutBy"] != serde_json::json!([self.way.file()])
            || nothing["message"] != message.as_str()
        {
            faults.push(format!("the JSON does not name the file: {answer:?}"));
        }
        if answer.code != Some(0) {
            faults.push(format!("exit code: {answer:?}"));
        }
        faults
    }
}

#[derive(Debug)]
struct Answer {
    out: String,
    err: String,
    code: Option<i32>,
}

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".git/HEAD", "ref: refs/heads/main\n");
    for (name, text) in files {
        write(dir.path(), name, text);
    }
    dir
}

fn rasp(dir: &Path, args: &[&str]) -> Answer {
    let cache = tempfile::tempdir().unwrap();
    let output: Output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", cache.path())
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RUFF_OUTPUT_FORMAT")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    Answer {
        out: text(&output.stdout),
        err: text(&output.stderr),
        code: output.status.code(),
    }
}

#[test]
fn every_command_names_the_file_that_left_everything_out() {
    let cells = Cell::all();
    let next = AtomicUsize::new(0);
    let faults = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..WORKERS {
            drop(scope.spawn(|| {
                while let Some(cell) = cells.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let found = cell.faults();
                    faults.lock().unwrap().extend(found);
                }
            }));
        }
    });
    let mut faults = faults.into_inner().unwrap();
    faults.sort();
    assert!(faults.is_empty(), "\n{}", faults.join("\n"));
}

#[test]
fn a_folder_without_any_file_is_said_to_hold_nothing_to_check() {
    for run in Run::ALL {
        let dir = project(&[("src/a.ts", "const a = 1;\n")]);
        std::fs::create_dir_all(dir.path().join("empty")).unwrap();
        let answer = rasp(dir.path(), &[run.args(), &["empty"]].concat());
        let said: Vec<&str> = answer
            .out
            .lines()
            .filter(|line| line.contains(LINE))
            .collect();
        assert_eq!(said, [format!("! {LINE}")], "{run:?}: {answer:?}");
        assert_eq!(answer.code, Some(0), "{run:?}: {answer:?}");
    }
}

#[test]
fn every_file_that_left_something_out_is_named_and_a_pattern_without_effect_is_not() {
    let files = [
        ("a/one.ts", "const  a = 1\n"),
        ("b/two.ts", "const  a = 1\n"),
        ("b/.gitignore", "*.ts\n"),
        (".raspignore", "a/\n!b/\n"),
        (".ignore", "nothing-here/\n"),
    ];
    let dir = project(&files);
    let answer = rasp(dir.path(), &["fmt", "--check"]);
    let wanted = "no file was checked: left out by .raspignore and b/.gitignore\n";
    assert!(answer.out.contains(wanted), "{answer:?}");
}

#[test]
fn a_prettierignore_that_brings_some_names_back_is_named() {
    let files = [
        ("types/react/index.ts", "const  a = 1\n"),
        ("types/react/test/a.tsx", "const  a = 1\n"),
        (".prettierignore", "*\n!*.d.ts\n!/scripts/**\n"),
    ];
    let dir = project(&files);
    for target in [&["types/react"][..], &[]] {
        let answer = rasp(dir.path(), &[&["fmt", "--check"], target].concat());
        let wanted = "! no file was checked: left out by .prettierignore\n";
        assert_eq!(answer.out, wanted, "{answer:?}");
        assert_eq!(answer.code, Some(0), "{answer:?}");
    }
}

#[test]
fn the_ignore_file_of_a_flag_is_named() {
    let dir = project(&[("src/a.ts", "const  a = 1\n"), ("own.txt", "src\n")]);
    let args = ["fmt", "--check", "--ignore-path", "own.txt", "src"];
    let answer = rasp(dir.path(), &args);
    let wanted = "no file was checked: left out by own.txt";
    assert!(answer.out.contains(wanted), "{answer:?}");
}

#[test]
fn a_config_and_an_ignore_file_above_the_folder_are_named() {
    for run in Run::ALL {
        let files = [
            ("pkg/src/a.py", "import os\nx  = 1\n"),
            ("pkg/rasp.toml", "[check]\nstrict = false\n"),
            ("rasp.toml", "[files]\nexclude = [\"pkg/src\"]\n"),
        ];
        let dir = project(&files);
        let answer = rasp(dir.path(), &[run.args(), &["pkg/src"]].concat());
        let wanted = "left out by `files.exclude` in rasp.toml";
        assert!(answer.out.contains(wanted), "{run:?}: {answer:?}");
        assert_eq!(answer.code, Some(0), "{run:?}: {answer:?}");
    }
}

#[test]
fn a_file_that_a_linter_leaves_out_does_not_count_as_linted() {
    for (name, text, cause) in [
        (".eslintignore", "*\n", ".eslintignore"),
        (
            ".oxlintrc.json",
            "{\"ignorePatterns\":[\"**\"]}\n",
            "the settings of oxlint",
        ),
    ] {
        let dir = project(&[("src/a.ts", "const  a = 1\n"), (name, text)]);
        let answer = rasp(dir.path(), &["lint", "src"]);
        let wanted = format!("{LINE}: left out by {cause}");
        assert!(answer.out.contains(&wanted), "{name}: {answer:?}");
        assert!(answer.out.contains("Linted 0 files"), "{name}: {answer:?}");
        assert_eq!(answer.code, Some(0), "{name}: {answer:?}");
    }
}

#[test]
fn python_files_that_ruff_leaves_out_are_said_to_be_left_out_by_its_settings() {
    for run in [Run::Fmt, Run::FmtCheck, Run::Lint] {
        let files = [
            ("src/a.py", "import os\nx  = 1\n"),
            ("ruff.toml", "extend-exclude = [\"*.py\"]\n"),
        ];
        let dir = project(&files);
        let answer = rasp(dir.path(), &[run.args(), &["src"]].concat());
        let wanted = format!("{LINE}: left out by the settings of ruff");
        assert!(answer.out.contains(&wanted), "{run:?}: {answer:?}");
        assert_eq!(answer.code, Some(0), "{run:?}: {answer:?}");
    }
}

#[test]
fn output_that_a_program_reads_stays_clean_and_the_line_goes_to_stderr() {
    let dir = project(&[("src/a.ts", "const  a = 1\n"), (".gitignore", "*\n")]);
    for args in [
        &["fmt", "-l", "src"][..],
        &["fmt", "--diff", "src"],
        &["check", "--format", "gitlab", "src"],
        &["check", "--format", "junit", "src"],
        &["lint", "--format", "gitlab", "src"],
        &["spell", "--format", "compact", "src"],
    ] {
        let answer = rasp(dir.path(), args);
        let wanted = "warning: no file was checked: left out by .gitignore";
        assert!(answer.err.contains(wanted), "{args:?}: {answer:?}");
        assert!(!answer.out.contains(LINE), "{args:?}: {answer:?}");
        assert_eq!(answer.code, Some(0), "{args:?}: {answer:?}");
    }
    let quiet = rasp(dir.path(), &["fmt", "-q", "src"]);
    assert_eq!(quiet.out, "", "{quiet:?}");
    let sarif = rasp(dir.path(), &["check", "--format", "sarif", "src"]);
    let report: Value = serde_json::from_str(&sarif.out).unwrap();
    let nothing = &report["runs"][0]["properties"]["noFileChecked"];
    assert_eq!(nothing["leftOutBy"][0], ".gitignore", "{sarif:?}");
}

#[test]
fn a_raspignore_holds_for_python_below_a_folder_that_is_named() {
    let files = [
        (".raspignore", "gen_*.py\nskipped/\n"),
        ("src/gen_a.py", "import os\n"),
        ("src/kept.py", "import os\n"),
        ("src/skipped/b.py", "import os\n"),
        ("skipped/c.py", "import os\n"),
    ];
    let dir = project(&files);
    let linted = |target: &str| {
        let answer = rasp(dir.path(), &["lint", "--format", "json", target]);
        let report: Value = serde_json::from_str(&answer.out).unwrap();
        let found = report["diagnostics"].as_array().unwrap().iter();
        found
            .map(|one| one["path"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(linted("src"), ["src/kept.py"]);
    assert_eq!(linted("skipped"), ["skipped/c.py"]);
    assert_eq!(linted("src/gen_a.py"), ["src/gen_a.py"]);
}
