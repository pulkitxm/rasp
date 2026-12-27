use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

struct Project {
    root: PathBuf,
    cache: tempfile::TempDir,
    _dir: tempfile::TempDir,
}

struct Ran {
    code: Option<i32>,
    out: String,
    err: String,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for (name, text) in files {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self {
            root,
            cache: tempfile::tempdir().unwrap(),
            _dir: dir,
        }
    }

    fn rasp(&self, args: &[&str]) -> Ran {
        self.rasp_in(".", args)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(&self.root)
            .env("RASP_CACHE_DIR", self.cache.path())
            .env_remove("GITHUB_ACTIONS")
            .env_remove("GITHUB_STEP_SUMMARY")
            .env_remove("RUFF_OUTPUT_FORMAT");
        command
    }

    fn rasp_in(&self, folder: &str, args: &[&str]) -> Ran {
        ran(self.command(args).current_dir(self.root.join(folder)))
    }

    fn json(&self, args: &[&str]) -> Value {
        let ran = self.rasp(args);
        serde_json::from_str(&ran.out)
            .unwrap_or_else(|error| panic!("{args:?}: {error}: {}{}", ran.out, ran.err))
    }
}

fn ran(command: &mut Command) -> Ran {
    let output = command.output().unwrap();
    Ran {
        code: output.status.code(),
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
    }
}

type File = (&'static str, &'static str);

const GOOD: File = ("good.py", "x = 1\n");
const UGLY: File = ("ugly.py", "x=1\n");
const BROKEN: File = ("broken.py", "def f(:\n");
const NATIVE: File = ("good.yaml", "a: 1\n");
const WRONG_CONFIG: File = ("ruff.toml", "line-length = \"x\"\n");

#[test]
fn every_format_of_fmt_tells_the_truth_about_python() {
    let cases: [(&str, &[File], i32); 7] = [
        ("good", &[GOOD], 0),
        ("ugly", &[GOOD, UGLY], 1),
        ("broken", &[BROKEN], 2),
        ("broken beside a good file", &[BROKEN, GOOD, UGLY], 2),
        ("broken beside another language", &[BROKEN, NATIVE], 2),
        ("a wrong config", &[WRONG_CONFIG, GOOD], 2),
        (
            "a wrong config beside another language",
            &[WRONG_CONFIG, GOOD, NATIVE],
            2,
        ),
    ];
    let formats = [
        "github",
        "gitlab",
        "sarif",
        "junit",
        "rdjson",
        "json",
        "json-lines",
        "concise",
        "full",
    ];
    for (name, files, code) in cases {
        let project = Project::new(files);
        for format in formats {
            let ran = project.rasp(&["fmt", "--check", "--preview", "--output-format", format]);
            let context = format!("{name}, {format}: {}\n{}", ran.out, ran.err);
            assert_eq!(ran.code, Some(code), "{context}");
            assert!(!context.contains("panicked"), "{context}");
            let is_clean = match format {
                "github" => ran.out.contains("no problems"),
                "gitlab" => serde_json::from_str::<Vec<Value>>(&ran.out)
                    .unwrap()
                    .is_empty(),
                "sarif" => {
                    let report: Value = serde_json::from_str(&ran.out).unwrap();
                    let run = &report["runs"][0];
                    run["results"].as_array().unwrap().is_empty()
                        && run["invocations"][0]["executionSuccessful"] == true
                }
                "junit" => ran.out.contains("failures=\"0\" errors=\"0\""),
                "rdjson" | "json" => {
                    let report: Value = serde_json::from_str(&ran.out).unwrap();
                    report["diagnostics"].as_array().unwrap().is_empty()
                }
                _ => {
                    ran.out.trim().is_empty() && code < 2
                        || ran.out.contains('✓')
                        || ran.out.contains("already formatted") && code == 0
                }
            };
            assert_eq!(is_clean, code == 0, "{context}");
        }
    }
}

#[test]
fn a_file_that_cannot_be_formatted_makes_the_sarif_run_unsuccessful() {
    let project = Project::new(&[("bad.js", "const a = 1;\nconst  = ;\n"), NATIVE]);
    let report = project.json(&["fmt", "--check", "--output-format", "sarif"]);
    let run = &report["runs"][0];
    assert_eq!(run["invocations"][0]["executionSuccessful"], false);
    let region = &run["results"][0]["locations"][0]["physicalLocation"]["region"];
    assert_eq!(region["startLine"], 2, "{run}");
    let ran = project.rasp(&["fmt", "--check", "--output-format", "github"]);
    assert!(ran.out.contains("Checked 1 file"), "{}", ran.out);
    assert!(!ran.out.contains("--fix"), "{}", ran.out);
}

#[test]
fn the_summary_is_not_green_when_no_python_file_could_be_read_by_ruff() {
    for files in [&[BROKEN, NATIVE][..], &[WRONG_CONFIG, GOOD, NATIVE]] {
        let project = Project::new(files);
        for args in [&["fmt", "--check"][..], &["fmt"]] {
            let ran = project.rasp(args);
            assert_eq!(ran.code, Some(2), "{}{}", ran.out, ran.err);
            assert!(!ran.out.contains('✓'), "{}{}", ran.out, ran.err);
            assert!(
                ran.out.contains("1 file could not be formatted"),
                "{}{}",
                ran.out,
                ran.err
            );
        }
    }
}

const WARNS: &str = "#!/bin/sh\necho $a\n";

#[test]
fn no_folder_is_called_left_out_when_its_files_were_read() {
    let project = Project::new(&[
        ("ok.sh", "#!/bin/sh\necho hello\n"),
        ("dist/b.sh", WARNS),
        ("dist/b.py", "import os\n"),
        ("dist/b.js", "var a = a;\n"),
        ("node_modules/x/c.sh", WARNS),
        ("node_modules/x/c.js", "var a = a;\n"),
        ("vendor/a.sh", WARNS),
        ("vendor/a.py", "import os\n"),
        ("vendor/a.js", "var a = a;\n"),
    ]);
    for (command, flag) in [("lint", "--output-format"), ("check", "--format")] {
        let report = project.json(&[command, flag, "json"]);
        let folders: Vec<&str> = report["leftOut"]
            .as_array()
            .unwrap()
            .iter()
            .map(|folder| folder.as_str().unwrap())
            .collect();
        assert!(folders.contains(&"vendor"), "{command}: {folders:?}");
        for found in report["diagnostics"].as_array().unwrap() {
            let path = found["path"].as_str().unwrap();
            assert!(
                !folders.iter().any(|folder| path.starts_with(folder)),
                "{command} reads {path} and leaves out {folders:?}"
            );
        }
    }
}

#[test]
fn a_left_out_folder_can_be_named_and_is_told_by_every_format() {
    let project = Project::new(&[
        ("rasp.toml", "[files]\nexclude = [\"vendor/**\"]\n"),
        ("a.json", "{ \"a\": 1 }\n"),
        ("vendor/a.json", "{ \"a\": 1 }\n"),
        ("env/pyvenv.cfg", "home = /usr\n"),
        ("env/bin/python", ""),
        ("env/a.json", "{ \"a\": 1 }\n"),
    ]);
    let line = "Left out 1 folder by default: env; name a folder to include it";
    for format in ["pretty", "compact", "github", "gitlab", "junit"] {
        let ran = project.rasp(&["check", "--format", format]);
        assert!(
            format!("{}{}", ran.out, ran.err).contains(line),
            "{format}: {}{}",
            ran.out,
            ran.err
        );
    }
    let report = project.json(&["check", "--format", "json"]);
    assert_eq!(report["leftOut"], serde_json::json!(["env"]));
    let report = project.json(&["check", "--format", "sarif"]);
    let told = &report["runs"][0]["properties"]["leftOut"];
    assert_eq!(*told, serde_json::json!(["env"]));
    for args in [
        &["check", "env"][..],
        &["fmt", "--check", "env"],
        &["spell", "env"],
    ] {
        let ran = project.rasp(args);
        assert!(!ran.out.contains("Left out"), "{args:?}: {}", ran.out);
        assert!(!ran.out.contains(" 0 files in"), "{args:?}: {}", ran.out);
    }
}

#[test]
fn a_named_file_without_a_linter_is_in_every_report() {
    let project = Project::new(&[GOOD, ("n.txt", "hello\n"), ("a.js", "export {};\n")]);
    for beside in ["good.py", "a.js"] {
        let report = project.json(&["lint", beside, "n.txt", "--output-format", "json"]);
        assert_eq!(report["skipped"][0]["path"], "n.txt", "{beside}: {report}");
        let ran = project.rasp(&["lint", beside, "n.txt", "--output-format", "sarif"]);
        assert!(ran.out.contains("skipped n.txt"), "{beside}: {}", ran.out);
    }
}

#[test]
fn an_empty_exclude_pattern_leaves_out_nothing() {
    for pattern in ["/", "./", "."] {
        let config = format!("[files]\nexclude = [\"{pattern}\"]\n");
        let project = Project::new(&[("rasp.toml", &config), ("a.json", "{\"a\":1}\n")]);
        let ran = project.rasp(&["fmt", "--check"]);
        assert_eq!(ran.code, Some(1), "{pattern}: {}{}", ran.out, ran.err);
    }
}

#[test]
fn lint_counts_only_the_python_files_that_ruff_read() {
    let broken = "def f(:\n";
    let project = Project::new(&[
        ("rasp.toml", "[files]\nexclude = [\"data/**\"]\n"),
        ("a.py", "x = 1\n"),
        ("data/a.py", broken),
        ("data/b.py", broken),
        ("src/dist/c.py", broken),
        ("src/a.js", "export {};\n"),
    ]);
    let report = project.json(&["lint", "--output-format", "json"]);
    assert_eq!(report["filesChecked"], 2, "{report}");
    let ran = project.rasp(&["lint", "data"]);
    assert!(!ran.out.contains("no problems"), "{}{}", ran.out, ran.err);
    let report = project.json(&["lint", "a.py", "--output-format", "json"]);
    assert_eq!(report["filesChecked"], 1, "{report}");
}

#[test]
fn fmt_of_python_alone_names_the_folders_it_left_out() {
    let project = Project::new(&[GOOD, ("vendor/a.py", "x=1\n"), ("coverage/a.py", "x = 1\n")]);
    let ran = project.rasp(&["fmt", "--check"]);
    let line = "Left out 1 folder by default: vendor; name a folder to include it";
    assert!(ran.out.contains(line), "{}{}", ran.out, ran.err);
    assert!(ran.out.contains("2 files already formatted"), "{}", ran.out);
}

#[test]
fn fmt_in_a_folder_reads_that_folder_in_every_language() {
    let project = Project::new(&[
        ("a.py", "x=1\n"),
        ("a.json", "{\"a\":1}\n"),
        ("app/b.py", "x = 1\n"),
        ("app/b.json", "{ \"a\": 1 }\n"),
    ]);
    let ran = project.rasp_in("app", &["fmt", "--check"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert!(ran.out.contains("Scanned 2 files"), "{}", ran.out);
    let ran = project.rasp(&["fmt", "--check"]);
    assert!(ran.out.contains("2 files need formatting"), "{}", ran.out);
    assert!(ran.out.contains("Scanned 4 files"), "{}", ran.out);
}

#[test]
fn an_anchored_star_stays_in_its_folder() {
    let project = Project::new(&[
        ("rasp.toml", "[files]\nexclude = [\"/*.js\", \"/*.py\"]\n"),
        ("a.js", "a=1\n"),
        ("b.py", "x=1\n"),
        ("lib/a.js", "a=1\n"),
        ("lib/deep/b.py", "x=1\n"),
    ]);
    let ran = project.rasp(&["fmt", "--check"]);
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
    assert!(
        ran.out.contains("2 files need formatting"),
        "{}{}",
        ran.out,
        ran.err
    );
}

#[test]
fn a_folder_of_which_only_a_part_was_read_is_named_with_that_part() {
    let project = Project::new(&[
        ("a.py", "x = 1\n"),
        ("coverage/a.py", "x = 1\n"),
        ("coverage/a.json", "{\"a\":1}\n"),
        ("dist/b.py", "import os\n"),
        ("dist/b.sh", "#!/bin/sh\necho b\n"),
        ("node_modules/x/b.py", "import os\n"),
    ]);
    let ran = project.rasp(&["fmt", "--check"]);
    assert!(
        ran.out.contains(
            "Left out 3 folders by default: coverage (all but its Python files), dist, node_modules;"
        ),
        "{}{}",
        ran.out,
        ran.err
    );
    if !cfg!(feature = "python") {
        return;
    }
    let report = project.json(&["lint", "--output-format", "json"]);
    assert_eq!(report["leftOut"], serde_json::json!([]), "{report}");
    assert_eq!(
        report["partlyLeftOut"],
        serde_json::json!([
            { "path": "dist", "unread": "Python" },
            { "path": "node_modules", "unread": "Python" }
        ])
    );
    let ran = project.rasp(&["lint"]);
    assert!(
        ran.out
            .contains("dist (only its Python files), node_modules (only its Python files);"),
        "{}{}",
        ran.out,
        ran.err
    );
    let ran = project.rasp(&["lint", "dist"]);
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
    assert!(!ran.out.contains("Left out"), "{}{}", ran.out, ran.err);
}

#[test]
fn a_named_python_file_that_ruff_passes_over_is_counted() {
    for (config, exclude, reason) in [
        ("exclude = [\"data\"]\n", "", "by the settings of ruff"),
        ("", "[files]\nexclude = [\"data\"]\n", "by `files.exclude`"),
    ] {
        let project = Project::new(&[
            ("ruff.toml", &format!("force-exclude = true\n{config}")),
            ("rasp.toml", exclude),
            ("data/y.py", "x=1\n"),
            ("a.py", "x = 1\n"),
            ("b.js", "export const b = 1;\n"),
        ]);
        let named = ["lint", "data/y.py", "a.py", "b.js"];
        let said = project.rasp(&named).out;
        assert!(said.contains("Linted 2 files"), "{said}");
        let report = project.json(&[&named[..], &["--format", "json"]].concat());
        assert_eq!(report["filesChecked"], 2, "{report}");
        for args in [
            &["fmt", "--check", "data/y.py"][..],
            &["fmt", "--check", "data/y.py", "a.py"],
            &["lint", "data/y.py"],
            &["lint", "data/y.py", "a.py"],
        ] {
            let ran = project.rasp(args);
            let said = format!("{}{}", ran.out, ran.err);
            assert_eq!(ran.code, Some(0), "{args:?}: {said}");
            assert!(said.contains(reason), "{args:?}: {said}");
        }
    }
}

#[test]
fn a_cache_does_not_hide_the_folder_that_holds_it() {
    let project = Project::new(&[
        ("a.json", "{ \"a\": 1 }\n"),
        ("build/a.json", "{\"a\":1}\n"),
    ]);
    let run = || {
        ran(project
            .command(&["fmt", "--check"])
            .env("RASP_CACHE_DIR", project.root.join("build/cache")))
        .out
    };
    for _ in 0..2 {
        let said = run();
        assert!(said.contains("by default: build;"), "{said}");
    }
    std::fs::remove_file(project.root.join("build/a.json")).unwrap();
    let said = run();
    assert!(!said.contains("Left out"), "{said}");
}

#[test]
fn named_files_without_a_linter_share_one_line() {
    let project = Project::new(&[
        ("a.json", "{}\n"),
        ("b.css", ""),
        ("c.txt", ""),
        ("d.txt", ""),
    ]);
    let ran = project.rasp(&["lint", "a.json", "b.css", "c.txt", "d.txt"]);
    assert_eq!(
        ran.err
            .lines()
            .filter(|line| line.starts_with("warning"))
            .collect::<Vec<_>>(),
        [
            "warning: 4 files have no linter in rasp, so they were not linted: a.json, b.css, c.txt and 1 more"
        ]
    );
}

#[cfg(unix)]
#[test]
fn a_java_that_hangs_is_not_called_missing() {
    use std::os::unix::fs::PermissionsExt as _;

    let project = Project::new(&[
        ("rasp.toml", "[limits]\ntimeout = 1\n"),
        ("A.java", "class A {}\n"),
        (
            "checkstyle.xml",
            "<module name=\"Checker\"><module name=\"TreeWalker\"><module name=\"org.example.OwnCheck\"/></module></module>\n",
        ),
        ("bin/java", "#!/bin/sh\nexec /bin/sleep 30\n"),
    ]);
    let java = project.root.join("bin/java");
    std::fs::set_permissions(&java, std::fs::Permissions::from_mode(0o755)).unwrap();
    let ran = ran(project
        .command(&["lint"])
        .env("RASP_JAVA", &java)
        .env("RASP_CHECKSTYLE", &java)
        .env("PATH", "/nowhere")
        .env_remove("JAVA_HOME"));
    let said = format!("{}{}", ran.err, ran.out);
    assert_eq!(ran.code, Some(2), "{said}");
    assert!(said.contains("timed out"), "{said}");
    assert!(!said.contains("not installed"), "{said}");
}

#[test]
fn a_broken_block_is_found_whatever_it_says() {
    let project = Project::new(&[
        (
            "a.vue",
            "<script>\n// see <script setup> docs\nconst a = ;\n</script>\n",
        ),
        (
            "b.vue",
            "<script>\n/* author: foo@flowers.com */\nconst a = ;\n</script>\n",
        ),
        ("c.astro", "\u{feff}---\nconst a = ;\n---\n\n<p>a</p>\n"),
        ("d.astro", "---\nconst a = ;---\n<p>a</p>\n"),
        (
            "e.astro",
            "---\nconst y = <A>c;\nlet a = ;\n---\n\n<p>a</p>\n",
        ),
        (
            "f.svelte",
            "<script lang=\"ts\" generics=\"T extends Record<string, U>, U\">\n  const a = ;\n</script>\n",
        ),
        (
            "good.vue",
            "<style\n\tscoped\n\tlang=\"postcss\"\n>\na {\n  width: calc($(w) + 1px);\n}\n</style>\n",
        ),
    ]);
    let ran = project.rasp(&["fmt", "--check"]);
    let said = format!("{}{}", ran.out, ran.err);
    assert_eq!(ran.code, Some(2), "{said}");
    for (name, place) in [
        ("a.vue", "3:11"),
        ("b.vue", "2:1"),
        ("c.astro", "2:11"),
        ("d.astro", "2:11"),
        ("e.astro", "3:9"),
    ] {
        let line = said
            .lines()
            .find(|line| line.contains(&format!("failed {name}")))
            .unwrap_or_else(|| panic!("{name}: {said}"));
        assert!(line.contains(place), "{line}");
    }
    assert!(!said.contains("failed good.vue"), "{said}");
    assert!(
        said.contains("f.svelte holds code that does not parse"),
        "{said}"
    );
}

#[test]
fn lint_names_the_folder_that_the_config_leaves_out() {
    if !cfg!(feature = "python") {
        return;
    }
    let project = Project::new(&[
        ("rasp.toml", "[files]\nexclude = [\"gen\"]\n"),
        ("gen/a.py", "import os\n"),
        ("src/b.py", "x = 1\n"),
        ("vendor/x/a.js", "a=1\n"),
    ]);
    let ran = project.rasp(&["lint", "gen", "src"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert!(
        ran.out
            .contains("Skipped 1 folder: 1 with Python files left out by `files.exclude`"),
        "{}{}",
        ran.out,
        ran.err
    );
    assert!(ran.out.contains("Linted 1 file"), "{}", ran.out);
    let ran = project.rasp_in("gen", &["lint"]);
    assert!(
        ran.out.contains("1 with Python files left out"),
        "{}{}",
        ran.out,
        ran.err
    );
    let ran = project.rasp_in("vendor", &["fmt", "--check", "x"]);
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
}

#[test]
fn fmt_is_never_silent_about_a_project_that_it_left_out() {
    let project = Project::new(&[("vendor/x/a.js", "a=1\n")]);
    let ran = project.rasp(&["fmt", "--check"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert!(
        ran.out.contains("Left out 1 folder by default: vendor;"),
        "{}{}",
        ran.out,
        ran.err
    );
}

#[test]
fn a_pattern_for_a_folder_keeps_the_files_beside_it() {
    let project = Project::new(&[
        ("rasp.toml", "[files]\nexclude = [\"test*/\", \"*/\"]\n"),
        ("tests.json", "{\"a\":1}\n"),
        ("tests/a.json", "{\"a\":1}\n"),
    ]);
    for args in [&["fmt", "--check"][..], &["fmt", "--check", "."]] {
        let ran = project.rasp(args);
        let said = format!("{}{}", ran.out, ran.err);
        assert_eq!(ran.code, Some(1), "{args:?}: {said}");
        assert!(said.contains("1 file needs formatting"), "{args:?}: {said}");
        assert!(!said.contains("folder left out"), "{args:?}: {said}");
    }
}

#[test]
fn quiet_flags_and_formats_without_a_summary_count_every_python_file() {
    if !cfg!(feature = "python") {
        return;
    }
    let project = Project::new(&[
        ("a.py", "x=1\n"),
        ("b.py", "x = 1\n"),
        ("c.json", "{ \"a\": 1 }\n"),
    ]);
    for quiet in ["--silent", "--quiet", "-s", "-qn", "-ns"] {
        let ran = project.rasp(&["fmt", "--check", quiet, "--output-format", "github"]);
        assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
        assert!(!ran.out.contains("no problems"), "{}{}", ran.out, ran.err);
        assert!(ran.out.contains("file=a.py"), "{}{}", ran.out, ran.err);
        let items = project.json(&["fmt", "--check", quiet, "--output-format", "json"]);
        let found = items["diagnostics"].as_array().unwrap();
        assert_eq!(found.len(), 1, "{items}");
    }
    std::fs::write(project.root.join("d.py"), "x = (\n").unwrap();
    for format in ["pylint", "azure", "concise", "full"] {
        let ran = project.rasp(&["fmt", "--check", "--output-format", format]);
        assert_eq!(ran.code, Some(2), "{}{}", ran.out, ran.err);
        assert!(
            ran.out
                .contains("1 file needs formatting, 1 file could not be formatted"),
            "{format}: {}{}",
            ran.out,
            ran.err
        );
    }
}

#[test]
fn the_format_that_the_environment_names_counts_every_file() {
    if !cfg!(feature = "python") {
        return;
    }
    let project = Project::new(&[("a.py", "x=1\n"), ("c.json", "{ \"a\": 1 }\n")]);
    let ran = ran(project
        .command(&["fmt", "--check"])
        .env("RUFF_OUTPUT_FORMAT", "github"));
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
    assert!(ran.out.contains("file=a.py"), "{}{}", ran.out, ran.err);
}

#[test]
fn one_file_that_was_read_does_not_speak_for_its_folder() {
    if !cfg!(feature = "python") {
        return;
    }
    let project = Project::new(&[
        ("a.py", "x = 1\n"),
        ("dist/a.py", "x = 1\n"),
        ("dist/b.py", "import os\nx=1\n"),
        ("out/a.py", "x = 1\n"),
        ("out/a.json", "{\"a\":1}\n"),
        ("out/node_modules/z/b.py", "x=1\n"),
        ("out/.ruff_cache/CACHEDIR.TAG", "a\n"),
    ]);
    let left = |args: &[&str]| {
        let ran = project.rasp(args);
        let said = format!("{}{}", ran.out, ran.err);
        let line = said.lines().find(|line| line.starts_with("Left out"));
        line.unwrap_or_else(|| panic!("{args:?}: {said}"))
            .to_owned()
    };
    for args in [
        &["fmt", "--check"][..],
        &["fmt", "--check", ".", "dist/a.py"],
        &["fmt", "--check", ".", "out/../dist/a.py"],
    ] {
        let line = left(args);
        assert!(line.contains("dist, out (all but"), "{args:?}: {line}");
        assert!(line.contains("out/node_modules"), "{args:?}: {line}");
        assert!(!line.contains(".ruff_cache"), "{args:?}: {line}");
    }
    for args in [&["lint"][..], &["lint", ".", "dist/a.py"]] {
        let line = left(args);
        assert!(
            line.contains("dist (only its Python files)"),
            "{args:?}: {line}"
        );
    }
}

#[test]
fn code_that_is_only_in_hidden_folders_is_linted() {
    let project = Project::new(&[
        ("docs/a.txt", "a\n"),
        ("b.sh", "#!/bin/sh\necho hi\n"),
        (".vitepress/config.ts", "const a = ;\n"),
    ]);
    let ran = project.rasp(&["lint"]);
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
    assert!(
        ran.out.contains(".vitepress/config.ts"),
        "{}{}",
        ran.out,
        ran.err
    );
    if !cfg!(feature = "python") {
        return;
    }
    let project = Project::new(&[
        ("index.js", "export const a = 1;\n"),
        (".github/scripts/a.py", "import os\nx = (\n"),
        (".venv/lib/b.py", "import os\n"),
    ]);
    let ran = project.rasp(&["lint"]);
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
    assert!(ran.out.contains(".github/scripts/a.py"), "{}", ran.out);
    assert!(!ran.out.contains("b.py"), "{}", ran.out);
    for named in [".venv/lib/b.py", ".venv"] {
        let ran = project.rasp(&["lint", named, "index.js"]);
        assert_eq!(ran.code, Some(1), "{named}: {}{}", ran.out, ran.err);
        assert!(ran.out.contains("ruff/F401"), "{named}: {}", ran.out);
    }
    let project = Project::new(&[
        (".tox/p/index.js", "export const a = 1;\n"),
        (".tox/p/a.py", "import os\n"),
    ]);
    std::fs::create_dir_all(project.root.join(".tox/p/.git")).unwrap();
    let ran = project.rasp_in(".tox/p", &["lint"]);
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
}

#[test]
fn a_named_folder_and_a_named_file_are_not_left_out() {
    let project = Project::new(&[
        ("a.py", "x = 1\n"),
        ("dist/only.py", "x = 1\n"),
        ("vendor/x.sh", "#!/bin/sh\necho hi\n"),
        ("vendor/x.json", "{ \"a\": 1 }\n"),
    ]);
    for args in [
        &["lint", "dist/only.py"][..],
        &["fmt", "--check", "dist/only.py"],
        &["lint", "vendor", "a.py"],
        &["fmt", "--check", ".", "vendor", "dist"],
        &["check", ".", "vendor", "dist"],
    ] {
        let ran = project.rasp(args);
        assert_eq!(ran.code, Some(0), "{args:?}: {}{}", ran.out, ran.err);
        let said = format!("{}{}", ran.out, ran.err);
        assert!(!said.contains("Left out"), "{args:?}: {said}");
    }
    let ran = project.rasp(&["lint", ".", "vendor"]);
    assert!(!ran.out.contains("vendor"), "{}", ran.out);
}

#[test]
fn short_flags_mean_the_same_together_and_apart() {
    let project = Project::new(&[("a.py", "x=1\n"), ("b.json", "{\"a\":1}\n")]);
    for together in ["-lq", "-ql", "-ln", "-ls", "-lv"] {
        let ran = project.rasp(&["fmt", together]);
        assert_ne!(ran.code, Some(0), "{together}: {}{}", ran.out, ran.err);
        for (name, text) in [("a.py", "x=1\n"), ("b.json", "{\"a\":1}\n")] {
            let after = std::fs::read_to_string(project.root.join(name)).unwrap();
            assert_eq!(after, text, "{together}");
        }
    }
    for (together, apart) in [("-qn", ["-q", "-n"]), ("-sn", ["-s", "-n"])] {
        let one = project.rasp(&["fmt", "--check", together]);
        let two = project.rasp(&["fmt", "--check", apart[0], apart[1]]);
        assert_eq!((one.code, one.out), (two.code, two.out), "{together}");
    }
    if cfg!(feature = "python") {
        let ran = ran(project
            .command(&["fmt", "--check", "-q"])
            .env("RUFF_OUTPUT_FORMAT", "json"));
        assert!(ran.out.contains("a.py"), "{}", ran.out);
        assert!(ran.out.contains("b.json"), "{}", ran.out);
    }
}

#[test]
fn installed_packages_are_left_out_of_lint_and_named() {
    let code = "debugger\n";
    let own = [("a.py", "x = 1\n"), ("site-packages/c/c.js", code)];
    let with_scripts = [own.as_slice(), &[("b.js", "export const b = 1;\n")]].concat();
    for files in [own.as_slice(), &with_scripts] {
        let project = Project::new(files);
        let ran = project.rasp(&["lint"]);
        assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
        assert!(ran.out.contains("site-packages"), "{}{}", ran.out, ran.err);
        assert!(!ran.out.contains("no-debugger"), "{}", ran.out);
        let ran = project.rasp(&["lint", "--output-format", "json"]);
        let json: Value = serde_json::from_str(&ran.out).unwrap();
        assert_eq!(json["leftOut"][0], "site-packages", "{json}");
        let ran = project.rasp(&["lint", "site-packages/c"]);
        assert!(ran.out.contains("no-debugger"), "{}{}", ran.out, ran.err);
    }
}

#[test]
fn short_flags_of_lint_mean_the_same_together_and_apart() {
    let project = Project::new(&[("a.py", "import os\n"), ("b.js", "const a = ;\n")]);
    for (together, apart) in [("-nq", ["-n", "-q"]), ("-en", ["-e", "-n"])] {
        let one = project.rasp(&["lint", together]);
        let two = project.rasp(&["lint", apart[0], apart[1]]);
        assert!(one.out.contains("2 errors"), "{together}: {}", one.out);
        let found = |ran: &Ran| ran.out.split("Linted").next().map(str::to_owned);
        assert_eq!(
            (one.code, found(&one)),
            (two.code, found(&two)),
            "{together}"
        );
    }
}

#[cfg(feature = "python")]
#[test]
fn a_silent_lint_does_not_say_that_all_is_well() {
    let project = Project::new(&[("a.py", "import os\n"), ("b.js", "export const b = 1;\n")]);
    let ran = project.rasp(&["lint", "-s"]);
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
    assert_eq!(ran.out, "", "{}", ran.err);
    let ran = project.rasp(&["lint", "-s", "--output-format", "json"]);
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
    assert!(ran.out.contains("F401"), "{}", ran.out);
}

#[test]
fn a_path_after_two_dashes_is_only_a_path() {
    let project = Project::new(&[("a.py", "x = 1\n"), ("b.json", "{ \"a\": 1 }\n")]);
    for path in ["a.py", ".", "b.json"] {
        let ran = project.rasp(&["fmt", "--check", "--", path]);
        assert_eq!(ran.code, Some(0), "{path}: {}{}", ran.out, ran.err);
    }
}

#[cfg(feature = "python")]
#[test]
fn a_named_folder_does_not_speak_for_the_folder_around_it() {
    let project = Project::new(&[
        ("a.py", "x = 1\n"),
        ("dist/b.py", "def f(:\n"),
        ("dist/k.json", "{ \"a\": 1 }\n"),
        ("dist/vendor/c.py", "x = 1\n"),
        ("vendor/d.py", "def f(:\n"),
        ("vendor/dist/e.py", "x = 1\n"),
    ]);
    for (args, said) in [
        (
            &["lint", ".", "dist/vendor"][..],
            "dist (only its Python files)",
        ),
        (
            &["fmt", "--check", ".", "dist/vendor"],
            "dist (some of its files)",
        ),
        (&["lint", ".", "vendor/dist"], "vendor (some of its files)"),
    ] {
        let ran = project.rasp(args);
        assert_eq!(ran.code, Some(0), "{args:?}: {}{}", ran.out, ran.err);
        assert!(ran.out.contains(said), "{args:?}: {}{}", ran.out, ran.err);
    }
}

#[cfg(feature = "python")]
#[test]
fn a_folder_that_ruff_was_told_to_read_is_not_called_left_out() {
    let project = Project::new(&[
        (
            "ruff.toml",
            "exclude = []\nextend-exclude = [\"dist/sub\"]\n",
        ),
        ("a.py", "x = 1\n"),
        ("dist/b.py", "import os\n"),
        ("dist/sub/e.py", "x = 1\n"),
        ("dist/k.js", "export const a = 1;\n"),
    ]);
    let ran = project.rasp(&["lint"]);
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
    assert!(!ran.out.contains("Left out"), "{}{}", ran.out, ran.err);
}
