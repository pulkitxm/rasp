use std::path::Path;
use std::process::Command;

struct Project {
    dir: tempfile::TempDir,
}

struct Report {
    findings: usize,
    code: Option<i32>,
    rules: Vec<String>,
    failed: Vec<String>,
    skipped: Vec<String>,
    stderr: String,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let project = Self { dir };
        for (rel, text) in files {
            let path = project.root().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let status = Command::new("git")
            .args(["init", "-q"])
            .current_dir(project.root())
            .status()
            .unwrap();
        assert!(status.success());
        project
    }

    fn of(files: &[(&str, String)]) -> Self {
        let files: Vec<(&str, &str)> = files.iter().map(|(rel, text)| (*rel, &**text)).collect();
        Self::new(&files)
    }

    fn root(&self) -> std::path::PathBuf {
        self.dir.path().join("a project")
    }

    fn lint(&self, env: &[(&str, &Path)]) -> Report {
        self.lint_paths(&["."], env)
    }

    fn lint_paths(&self, args: &[&str], env: &[(&str, &Path)]) -> Report {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(["lint", "--output-format", "json"])
            .args(args)
            .current_dir(self.root())
            .env("NO_COLOR", "1")
            .env("RASP_CACHE_DIR", self.dir.path().join("cache"))
            .env_remove("GITHUB_ACTIONS")
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("RUSTC_WRAPPER")
            .env_remove("RUSTUP_AUTO_INSTALL");
        for (key, value) in env {
            _ = command.env(key, value);
        }
        let output = command.output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{error}: {stderr}"));
        let list = |name: &str| report[name].as_array().unwrap().iter();
        let text = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
        let mut rules: Vec<String> = list("diagnostics")
            .map(|d| format!("{}:{} {}", text(&d["path"]), d["line"], text(&d["rule"])))
            .collect();
        let findings = rules.len();
        rules.sort();
        rules.dedup();
        Report {
            findings,
            code: output.status.code(),
            rules,
            failed: list("failed")
                .map(|failure| text(&failure["message"]))
                .collect(),
            skipped: list("skipped")
                .map(|file| format!("{}: {}", text(&file["path"]), text(&file["reason"])))
                .collect(),
            stderr,
        }
    }
}

impl Report {
    fn unchecked(&self) -> Vec<&str> {
        let mut crates: Vec<&str> = self
            .failed
            .iter()
            .filter_map(|told| told.strip_prefix("clippy could not lint "))
            .filter_map(|told| told.split_once("Cargo.toml: "))
            .map(|(folder, _)| folder.trim_end_matches('/'))
            .collect();
        crates.sort_unstable();
        crates
    }
}

const EQUAL: &str = "pub fn f(v: i32) -> bool {\n    v == v\n}\n";
const GONE: &str = "pub fn g() {\n    gone()\n}\n";
const NOT_REACHED: &str = "not reached, because clippy stopped at an error before";
const BROKEN: &str = "pub fn f() -> u8 {\n    \"\"\n}\n";

fn package(name: &str, rest: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n{rest}")
}

fn repair_and_lint(project: &Project, broken: &str, paths: &[&str]) -> Vec<String> {
    std::fs::write(project.root().join(broken), "pub fn f() {}\n").unwrap();
    project.lint_paths(paths, &[]).rules
}

fn says_the_package_was_not_linted(project: &Project, paths: &[&str], manifest: &str) -> bool {
    let report = project.lint_paths(paths, &[]);
    let wanted = format!("clippy could not lint {manifest}: ");
    report.failed.iter().any(|line| line.starts_with(&wanted))
}

#[test]
fn crates_behind_one_that_does_not_build_are_named_next_to_the_findings() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\", \"c\"]\nexclude = [\"native\"]\n",
        ),
        ("native/Cargo.toml", &package("native", "")),
        (
            "native/build.rs",
            "fn main() {\n    std::process::exit(3)\n}\n",
        ),
        ("native/src/lib.rs", ""),
        ("a/Cargo.toml", &package("a", "")),
        ("a/src/lib.rs", EQUAL),
        (
            "b/Cargo.toml",
            &package("b", "[dependencies]\nnative = { path = \"../native\" }\n"),
        ),
        ("b/src/lib.rs", EQUAL),
        (
            "c/Cargo.toml",
            &package("c", "[dependencies]\nb = { path = \"../b\" }\n"),
        ),
        ("c/src/lib.rs", EQUAL),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.rules, ["a/src/lib.rs:2 clippy/eq_op"]);
    assert_eq!(
        report.unchecked(),
        ["b", "c", "native"],
        "{:?}",
        report.failed
    );
    for failure in &report.failed {
        assert!(
            failure.contains("build command for `native v0.1.0"),
            "{failure}"
        );
    }
}

#[test]
fn a_crate_with_only_findings_leaves_nothing_unchecked() {
    let gated = "[[bin]]\nname = \"tool\"\npath = \"src/tool.rs\"\nrequired-features = [\"x\"]\n\n[features]\nx = []\n";
    let mut files = vec![
        ("Cargo.toml", package("app", gated)),
        ("src/lib.rs", EQUAL.to_owned()),
        ("src/tool.rs", "fn main() {}\n".to_owned()),
    ];
    let lint = |files: &[(&str, String)]| {
        let files: Vec<(&str, &str)> = files.iter().map(|(rel, text)| (*rel, &**text)).collect();
        Project::new(&files).lint(&[])
    };
    let report = lint(&files);
    assert_eq!(report.rules, ["src/lib.rs:2 clippy/eq_op"]);
    assert_eq!(report.findings, 1, "a finding is reported twice");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    files.push(("tests/t.rs", format!("#[test]\nfn t() {{}}\n\n{EQUAL}")));
    files[1].1 = EQUAL.replace("v == v", "gone");
    let report = lint(&files);
    assert_eq!(report.rules, ["src/lib.rs:2 rustc/E0425"]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_crate_whose_error_is_not_among_the_findings_is_named() {
    let unseen = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        ("src/lib.rs", "mod x;\nmod y;\n"),
        ("src/x.rs", GONE),
        ("src/y.rs", EQUAL),
    ]);
    let report = unseen.lint_paths(&["src/y.rs"], &[]);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert_eq!(report.unchecked(), [""], "{:?}", report.failed);
    assert_eq!(report.code, Some(2));
    let generated = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        (
            "build.rs",
            "fn main() {\n    let dir = std::env::var(\"OUT_DIR\").unwrap();\n    std::fs::write(dir + \"/g.rs\", \"pub fn g() { gone() }\").unwrap();\n}\n",
        ),
        (
            "src/lib.rs",
            "include!(concat!(env!(\"OUT_DIR\"), \"/g.rs\"));\n",
        ),
    ]);
    let spanless = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        ("src/main.rs", "#![no_std]\n#![no_main]\n"),
    ]);
    for project in [generated, spanless] {
        let report = project.lint(&[]);
        assert_eq!(report.unchecked(), [""], "{:?}", report.failed);
        assert_eq!(report.code, Some(2));
    }
}

#[test]
fn a_crate_with_only_a_gated_program_is_named_when_its_build_fails() {
    let tool = "[dependencies]\nnative = { path = \"../native\" }\n\n[features]\ndefault = [\"cli\"]\ncli = []\n\n[[bin]]\nname = \"tool\"\npath = \"src/main.rs\"\nrequired-features = [\"cli\"]\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"tool\", \"native\"]\n",
        ),
        ("tool/Cargo.toml", &package("tool", tool)),
        ("tool/src/main.rs", "fn main() {}\n"),
        ("native/Cargo.toml", &package("native", "")),
        (
            "native/build.rs",
            "fn main() {\n    std::process::exit(3)\n}\n",
        ),
        ("native/src/lib.rs", ""),
    ]);
    let report = project.lint(&[]);
    assert_eq!(
        report.unchecked(),
        ["native", "tool"],
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(2));
}

#[test]
fn a_crate_whose_source_is_outside_its_folder_is_named() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\", \"native\"]\n",
        ),
        (
            "a/Cargo.toml",
            &package(
                "a",
                "[lib]\npath = \"../shared/a.rs\"\n\n[dependencies]\nnative = { path = \"../native\" }\n",
            ),
        ),
        ("shared/a.rs", ""),
        ("b/Cargo.toml", &package("b", "")),
        (
            "b/src/lib.rs",
            "#[path = \"../../inc/common.rs\"]\npub mod common;\n",
        ),
        ("inc/common.rs", EQUAL),
        ("native/Cargo.toml", &package("native", "")),
        (
            "native/build.rs",
            "fn main() {\n    std::process::exit(3)\n}\n",
        ),
        ("native/src/lib.rs", ""),
    ]);
    let report = project.lint_paths(&["b", "shared"], &[]);
    assert_eq!(report.unchecked(), ["a"], "{:?}", report.failed);
    let report = project.lint_paths(&["b", "inc"], &[]);
    assert!(
        report
            .rules
            .iter()
            .any(|found| found.starts_with("inc/common.rs:")),
        "{:?}",
        report.rules
    );
}

#[test]
fn a_file_is_checked_when_only_a_test_beside_its_crate_does_not_compile() {
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        ("src/lib.rs", ""),
        (
            "tests/t.rs",
            "#[test]\nfn t() {\n    let _: u8 = \"\";\n}\n",
        ),
    ]);
    let report = project.lint_paths(&["src/lib.rs"], &[]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.code, Some(0));
}

#[test]
fn a_shared_file_keeps_the_error_that_one_of_its_crates_asks_for() {
    let shared = "#[path = \"../../shared/s.rs\"]\npub mod s;\n";
    let strict = format!("#![deny(clippy::len_zero)]\npub use a as first;\n{shared}");
    let last = format!("pub use a as first;\n{shared}");
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\", \"c\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "")),
        ("a/src/lib.rs", shared),
        (
            "b/Cargo.toml",
            &package("b", "[dependencies]\na = { path = \"../a\" }\n"),
        ),
        ("b/src/lib.rs", &strict),
        (
            "c/Cargo.toml",
            &package("c", "[dependencies]\na = { path = \"../a\" }\n"),
        ),
        ("c/src/lib.rs", &last),
        (
            "shared/s.rs",
            "#[must_use]\npub fn f(v: &[u8]) -> bool {\n    v.len() == 0\n}\n",
        ),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.rules, ["shared/s.rs:3 clippy/len_zero"]);
    assert_eq!(report.code, Some(1));
}

#[cfg(unix)]
#[test]
fn a_file_that_two_crates_share_through_a_link_is_reported_once() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "")),
        ("a/src/lib.rs", "pub mod s;\n"),
        ("a/src/s.rs", EQUAL),
        ("b/Cargo.toml", &package("b", "")),
        ("b/src/lib.rs", "pub mod s;\n"),
    ]);
    std::os::unix::fs::symlink("../../a/src/s.rs", project.root().join("b/src/s.rs")).unwrap();
    let alone = Project::new(&[("Cargo.toml", &package("a", "")), ("src/lib.rs", EQUAL)]);
    assert_eq!(project.lint(&[]).findings, alone.lint(&[]).findings);
}

#[cfg(unix)]
#[test]
fn a_member_behind_a_link_is_checked() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"link\"]\n",
        ),
        ("real/Cargo.toml", &package("real", "")),
        ("real/src/lib.rs", EQUAL),
    ]);
    std::os::unix::fs::symlink("real", project.root().join("link")).unwrap();
    let report = project.lint(&[]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(
        report
            .rules
            .iter()
            .any(|found| found.starts_with("real/src/lib.rs:")),
        "{:?}",
        report.rules
    );
}

#[test]
fn a_crate_nobody_asked_about_does_not_stop_the_others() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "")),
        ("a/src/lib.rs", EQUAL),
        ("b/Cargo.toml", &package("b", "")),
        ("b/src/lib.rs", GONE),
    ]);
    let report = project.lint_paths(&["a"], &[]);
    assert_eq!(report.rules, ["a/src/lib.rs:2 clippy/eq_op"]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
}

const ONE: &str = "pub fn one() -> u8 {\n    1\n}\n";
const WIDE: &str = "pub fn one() -> u16 {\n    1\n}\n";

fn a_crate_and_its_users() -> Project {
    let user = |name: &str, section: &str, uses: &str| {
        let uses = format!("{section}\n{uses} = {{ path = \"../{uses}\" }}\n");
        package(name, &uses)
    };
    let members = "members = [\"a\", \"b\", \"c\", \"d\", \"e\"]";
    Project::of(&[
        (
            "Cargo.toml",
            format!("[workspace]\nresolver = \"2\"\n{members}\n"),
        ),
        ("a/Cargo.toml", package("a", "")),
        ("a/src/lib.rs", ONE.to_owned()),
        ("b/Cargo.toml", user("b", "[dependencies]", "a")),
        ("b/src/lib.rs", "pub use a::one;\n".to_owned()),
        ("c/Cargo.toml", user("c", "[dependencies]", "b")),
        (
            "c/src/lib.rs",
            "pub fn c() -> u8 {\n    b::one()\n}\n".to_owned(),
        ),
        ("d/Cargo.toml", user("d", "[dev-dependencies]", "a")),
        ("d/src/lib.rs", ONE.to_owned()),
        (
            "d/tests/t.rs",
            "#[test]\nfn t() {\n    let _: u8 = a::one();\n}\n".to_owned(),
        ),
        ("e/Cargo.toml", package("e", "")),
        ("e/src/lib.rs", ONE.to_owned()),
    ])
}

fn git(project: &Project, args: &[&str]) {
    let output = Command::new("git")
        .args(["-c", "user.name=a", "-c", "user.email=a@example.com"])
        .args(args)
        .current_dir(project.root())
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
}

#[test]
fn a_change_that_breaks_the_crates_that_use_it_is_reported_in_them() {
    let project = a_crate_and_its_users();
    git(&project, &["add", "."]);
    git(&project, &["commit", "-qm", "all"]);
    let clean = project.lint_paths(&["a"], &[]);
    assert_eq!(clean.code, Some(0), "{:?} {}", clean.rules, clean.stderr);
    std::fs::write(project.root().join("a/src/lib.rs"), WIDE).unwrap();
    git(&project, &["add", "."]);
    for args in [["a"], ["a/src/lib.rs"], ["--changed"], ["--staged"], ["."]] {
        let report = project.lint_paths(&args, &[]);
        assert_eq!(
            report.rules,
            ["c/src/lib.rs:2 rustc/E0308", "d/tests/t.rs:3 rustc/E0308",],
            "{args:?}"
        );
        assert_eq!(report.findings, 2, "{args:?}");
        assert!(report.failed.is_empty(), "{args:?}: {:?}", report.failed);
        assert!(
            !report.stderr.contains("also stopped at"),
            "{}",
            report.stderr
        );
        assert_eq!(report.code, Some(1), "{args:?}");
    }
    let other = project.lint_paths(&["e"], &[]);
    assert!(other.rules.is_empty(), "{:?}", other.rules);
    assert_eq!(other.code, Some(0), "{:?}", other.failed);
    assert!(
        other
            .stderr
            .contains("clippy also stopped at c/src/lib.rs:2:5"),
        "{}",
        other.stderr
    );
    std::fs::write(project.root().join("a/src/lib.rs"), ONE).unwrap();
    let repaired = project.lint_paths(&["a"], &[]);
    assert_eq!(repaired.code, Some(0), "{:?}", repaired.rules);
}

#[test]
fn a_broken_user_of_a_crate_is_no_finding_where_it_is_excluded_or_only_denied() {
    for (name, text) in [
        ("rasp.toml", "[files]\nexclude = [\"c/**\", \"d/**\"]\n"),
        (".raspignore", "c/\nd/\n"),
    ] {
        let project = a_crate_and_its_users();
        std::fs::write(project.root().join("a/src/lib.rs"), WIDE).unwrap();
        std::fs::write(project.root().join(name), text).unwrap();
        let report = project.lint_paths(&["a"], &[]);
        assert!(report.rules.is_empty(), "{name}: {:?}", report.rules);
        assert!(report.failed.is_empty(), "{name}: {:?}", report.failed);
        assert_eq!(report.code, Some(0), "{name}");
        assert!(
            report
                .stderr
                .contains("clippy also stopped at c/src/lib.rs:2:5"),
            "{name}: {}",
            report.stderr
        );
    }
    let project = a_crate_and_its_users();
    std::fs::write(
        project.root().join("c/src/lib.rs"),
        "#![deny(warnings)]\npub fn c() -> u8 {\n    return b::one();\n}\n",
    )
    .unwrap();
    let report = project.lint_paths(&["a"], &[]);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert_eq!(report.code, Some(0), "{:?}", report.failed);
    assert!(
        report
            .stderr
            .contains("clippy also stopped at c/src/lib.rs:3:5")
    );
}

#[test]
fn a_user_of_a_crate_that_breaks_in_generated_code_is_named() {
    let project = a_crate_and_its_users();
    let write = |name: &str, text: &str| {
        std::fs::write(project.root().join(name), text).unwrap();
    };
    write("a/src/lib.rs", WIDE);
    write(
        "c/build.rs",
        "fn main() {\n    let out = std::env::var(\"OUT_DIR\").unwrap();\n    std::fs::write(out + \"/made.rs\", \"pub fn c() -> u8 { b::one() }\").unwrap();\n}\n",
    );
    write(
        "c/src/lib.rs",
        "include!(concat!(env!(\"OUT_DIR\"), \"/made.rs\"));\n",
    );
    let report = project.lint_paths(&["a"], &[]);
    assert_eq!(report.unchecked(), ["c"], "{:?}", report.failed);
    assert_eq!(report.rules, ["d/tests/t.rs:3 rustc/E0308"]);
    assert_eq!(report.code, Some(2));
}

#[test]
fn only_a_target_that_names_the_changed_crate_counts_as_its_user() {
    let broken = |name: &str| {
        format!("#[test]\nfn t() {{\n    let _: u8 = {name};\n}}\nconst A: u8 = \"\";\n")
    };
    let rest = "[lib]\nname = \"core_b\"\n[dependencies]\nfar-a = { path = \"../a\" }\n";
    let project = Project::of(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n".to_owned(),
        ),
        ("a/Cargo.toml", package("far-a", "")),
        ("a/src/lib.rs", WIDE.to_owned()),
        ("b/Cargo.toml", package("b", rest)),
        ("b/src/lib.rs", "pub use far_a::one;\n".to_owned()),
        ("b/tests/direct.rs", broken("far_a::one()")),
        ("b/tests/other.rs", broken("2")),
        ("b/tests/through.rs", broken("core_b::one()")),
    ]);
    let report = project.lint_paths(&["a"], &[]);
    assert_eq!(
        report.rules,
        [
            "b/tests/direct.rs:3 rustc/E0308",
            "b/tests/direct.rs:5 rustc/E0308",
            "b/tests/through.rs:3 rustc/E0308",
            "b/tests/through.rs:5 rustc/E0308",
        ]
    );
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.code, Some(1));
    for name in ["direct", "through"] {
        let path = format!("b/tests/{name}.rs");
        std::fs::write(project.root().join(path), "").unwrap();
    }
    let report = project.lint_paths(&["a"], &[]);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert_eq!(report.code, Some(0), "{:?}", report.failed);
    assert!(
        report
            .stderr
            .contains("clippy also stopped at b/tests/other.rs:5:15"),
        "{}",
        report.stderr
    );
}

#[test]
fn an_error_that_the_changed_crate_cannot_have_caused_keeps_the_note() {
    let uses = "[dependencies]\na = { path = \"../a\" }\n";
    let project = Project::of(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"c\"]\n".to_owned(),
        ),
        (
            "a/src/lib.rs",
            "pub struct Tea {\n    pub cups: u8,\n}\n".to_owned(),
        ),
        ("a/Cargo.toml", package("a", "")),
        ("c/Cargo.toml", package("c", uses)),
        (
            "c/src/lib.rs",
            "mod other;\nmod served;\npub use a::Tea;\n".to_owned(),
        ),
        ("c/src/other.rs", "pub const A: u8 = \"\";\n".to_owned()),
        (
            "c/src/served.rs",
            "pub fn cups(tea: &crate::Tea) -> u8 {\n    tea.cups\n}\n".to_owned(),
        ),
    ]);
    git(&project, &["add", "."]);
    git(&project, &["commit", "-qm", "all"]);
    let change = |text: &str| {
        std::fs::write(project.root().join("a/src/lib.rs"), text).unwrap();
        git(&project, &["add", "a"]);
    };
    change("pub struct Tea {\n    pub cups: u8,\n    pub is_hot: bool,\n}\n");
    for args in [["a"], ["--staged"]] {
        let report = project.lint_paths(&args, &[]);
        assert!(report.rules.is_empty(), "{args:?}: {:?}", report.rules);
        assert_eq!(report.code, Some(0), "{args:?}: {:?}", report.failed);
        assert!(
            report
                .stderr
                .contains("clippy also stopped at c/src/other.rs:1:19"),
            "{args:?}: {}",
            report.stderr
        );
    }
    change(
        "pub struct Tea {\n    cups: u8,\n}\nimpl Tea {\n    pub fn cups(&self) -> u8 {\n        self.cups\n    }\n}\n",
    );
    std::fs::write(project.root().join("c/src/other.rs"), "").unwrap();
    let served = |rule: &str| {
        for args in [["a"], ["--staged"]] {
            let report = project.lint_paths(&args, &[]);
            let wanted = format!("c/src/served.rs:2 rustc/{rule}");
            assert_eq!(report.rules, [wanted], "{args:?}");
            assert_eq!(report.code, Some(1), "{args:?}: {:?}", report.failed);
        }
    };
    served("E0616");
    change("pub struct Tea {\n    pub cups: u16,\n}\n");
    served("E0308");
}

#[test]
fn a_crate_that_breaks_another_through_its_build_script_or_a_glob_is_blamed() {
    let writes = "fn main() {\n    let dir = std::env::var(\"OUT_DIR\").unwrap();\n    let text = format!(\"pub type Cups = {};\", a::KIND);\n    std::fs::write(format!(\"{dir}/made.rs\"), text).unwrap();\n}\n";
    let cup = "pub type Cups = u8;\npub const KIND: &str = \"u8\";\n";
    for (kind, build, lib) in [
        (
            "build-dependencies",
            writes,
            "mod served;\ninclude!(concat!(env!(\"OUT_DIR\"), \"/made.rs\"));\n",
        ),
        (
            "dependencies",
            "fn main() {}\n",
            "mod served;\npub use a::*;\n",
        ),
    ] {
        let uses = format!("[{kind}]\na = {{ path = \"../a\" }}\n");
        let project = Project::of(&[
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"c\"]\n".to_owned(),
            ),
            ("a/Cargo.toml", package("a", "")),
            ("a/src/lib.rs", cup.to_owned()),
            ("c/Cargo.toml", package("c", &uses)),
            ("c/build.rs", build.to_owned()),
            ("c/src/lib.rs", lib.to_owned()),
            (
                "c/src/served.rs",
                "pub fn cups(cups: crate::Cups) -> u8 {\n    cups\n}\n".to_owned(),
            ),
        ]);
        git(&project, &["add", "."]);
        git(&project, &["commit", "-qm", "all"]);
        let changed = cup.replace("u8", "u16");
        std::fs::write(project.root().join("a/src/lib.rs"), changed).unwrap();
        git(&project, &["add", "a"]);
        let report = project.lint_paths(&["--staged"], &[]);
        assert_eq!(report.rules, ["c/src/served.rs:2 rustc/E0308"], "{kind}");
        assert_eq!(report.code, Some(1), "{kind}: {:?}", report.failed);
    }
}

#[test]
fn an_error_that_only_the_toolchain_causes_is_not_blamed_on_a_changed_crate() {
    let uses = "[dependencies]\na = { path = \"../a\" }\n";
    let project = Project::of(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"c\"]\n".to_owned(),
        ),
        ("a/Cargo.toml", package("a", "")),
        ("a/src/lib.rs", "pub const A: u8 = 1;\n".to_owned()),
        ("c/Cargo.toml", package("c", uses)),
        (
            "c/src/lib.rs",
            "#![feature(tea_and_cups)]\npub use a::A;\n".to_owned(),
        ),
    ]);
    let report = project.lint_paths(&["a"], &[]);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert_eq!(report.code, Some(0), "{:?}", report.failed);
    assert!(report.stderr.contains("c/src/lib.rs"), "{}", report.stderr);
}

#[test]
fn a_rust_file_that_another_crate_reads_is_not_called_unchecked() {
    let returns = "pub fn f() -> u8 {\n    return 1;\n}\n".to_owned();
    let lib = "#[path = \"../../common/util.rs\"]\npub mod util;\n#[path = \"../../b/shared.rs\"]\npub mod shared;\n";
    let project = Project::of(&[
        ("a/Cargo.toml", package("a", "")),
        ("a/src/lib.rs", lib.to_owned()),
        ("b/Cargo.toml", package("b", "")),
        ("b/src/lib.rs", String::new()),
        ("b/shared.rs", returns.clone()),
        ("common/util.rs", returns),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.findings, 2, "{:?}", report.rules);
    assert_eq!(report.stderr, "");
    assert_eq!(report.code, Some(0));
}

#[test]
fn a_rust_file_that_no_target_reads_is_told_beside_a_crate_that_does_not_build() {
    let workspace = "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n";
    let project = Project::of(&[
        ("Cargo.toml", workspace.to_owned()),
        ("a/Cargo.toml", package("a", "")),
        (
            "a/src/lib.rs",
            "#[cfg(target_os = \"none\")]\nmod none;\n".to_owned(),
        ),
        ("a/src/none.rs", String::new()),
        ("b/Cargo.toml", package("b", "")),
        (
            "b/build.rs",
            "fn main() {\n    std::process::exit(3);\n}\n".to_owned(),
        ),
        ("b/src/lib.rs", String::new()),
    ]);
    for (paths, code) in [(&["."][..], 2), (&["a/src/none.rs"], 0)] {
        let report = project.lint_paths(paths, &[]);
        let wanted = "a/src/none.rs: not compiled by any target of its package here";
        assert!(
            report.skipped.iter().any(|file| file == wanted),
            "{:?}",
            report.skipped
        );
        assert_eq!(report.code, Some(code));
    }
}

#[test]
fn an_error_that_two_crates_share_is_reported_for_both() {
    let project = Project::new(&[
        (
            ".cargo/config.toml",
            "[build]\ntarget = \"riscv64gc-unknown-hermit\"\n",
        ),
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "")),
        ("a/src/lib.rs", "pub fn f() {}\n"),
        ("b/Cargo.toml", &package("b", "")),
        ("b/src/lib.rs", "pub fn f() {}\n"),
    ]);
    for path in ["a", "b"] {
        let report = project.lint_paths(&[path], &[]);
        assert_eq!(report.rules, [format!("{path}/src/lib.rs:1 rustc/E0463")]);
        assert_eq!(report.code, Some(1));
    }
}

#[test]
fn a_relative_build_folder_is_found_from_a_member() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "")),
        (
            "a/src/lib.rs",
            &format!(
                "macro_rules! m {{\n    ($n:ident) => {{\n        mod $n;\n    }};\n}}\nm!(hidden);\n\n{EQUAL}"
            ),
        ),
        ("a/src/hidden.rs", ""),
    ]);
    std::fs::create_dir_all(project.root().join("target")).unwrap();
    for (variable, folder) in [
        ("CARGO_TARGET_DIR", "one"),
        ("CARGO_BUILD_TARGET_DIR", "two"),
        ("CARGO_BUILD_BUILD_DIR", "three"),
    ] {
        let report = project.lint(&[(variable, Path::new(folder))]);
        assert_eq!(report.findings, 1, "{variable}: {:?}", report.rules);
        let is_named = report.stderr.contains("hidden.rs");
        assert!(!is_named, "{variable}: {}", report.stderr);
    }
}

#[test]
fn a_rust_fix_stays_only_where_clippy_can_confirm_it() {
    let tested = "use std::collections::HashMap;\n\n#[must_use]\npub fn f() -> u8 {\n    return 1;\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn t() {\n        assert!(HashMap::<u8, u8>::new().is_empty());\n    }\n}\n";
    let alone = "#[must_use]\npub fn f() -> u8 {\n    return 1;\n}\n";
    for (build, code) in [
        ("fn main() {\n    panic!(\"no\")\n}\n", ""),
        ("fn main() {}\n", "pub fn f() -> u8 {\n    \"no\"\n}\n"),
    ] {
        let project = Project::new(&[
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"3\"\nmembers = [\"alone\", \"bad\", \"tested\"]\n",
            ),
            ("alone/Cargo.toml", &package("alone", "")),
            ("alone/src/lib.rs", alone),
            ("bad/Cargo.toml", &package("bad", "")),
            ("bad/build.rs", build),
            ("bad/src/lib.rs", code),
            (
                "tested/Cargo.toml",
                &package(
                    "tested",
                    "[dev-dependencies]\nbad = { path = \"../bad\" }\n",
                ),
            ),
            ("tested/src/lib.rs", tested),
        ]);
        let report = project.lint_paths(&["--fix", "."], &[]);
        let read = |rel| std::fs::read_to_string(project.root().join(rel)).unwrap();
        assert_eq!(read("tested/src/lib.rs"), tested, "{}", report.stderr);
        assert_eq!(
            read("alone/src/lib.rs"),
            alone.replace("return 1;", "1"),
            "{}",
            report.stderr
        );
    }
}

#[test]
fn a_denied_rust_lint_that_keeps_the_tests_from_being_built_is_fixed() {
    let code = "#![deny(clippy::all)]\n\n#[must_use]\npub fn f() -> u8 {\n    return 1;\n}\n";
    let bad = package("bad", "[dependencies]\nno-such-crate-here = \"1\"\n");
    for others in [
        &[][..],
        &[("bad/Cargo.toml", &*bad), ("bad/src/lib.rs", "")],
    ] {
        let one = package("one", "");
        let mut files = vec![
            ("one/Cargo.toml", &*one),
            ("one/src/lib.rs", code),
            (
                "one/tests/t.rs",
                "#[test]\nfn t() {\n    assert_eq!(one::f(), 1);\n}\n",
            ),
        ];
        files.extend(others);
        let project = Project::new(&files);
        let report = project.lint_paths(&["--fix", "."], &[]);
        let fixed = std::fs::read_to_string(project.root().join("one/src/lib.rs")).unwrap();
        assert_eq!(fixed, code.replace("return 1;", "1"), "{}", report.stderr);
        assert_eq!(report.skipped.is_empty(), others.is_empty());
    }
}

#[test]
fn a_rust_fix_is_taken_back_when_an_unchecked_crate_compiles_the_file_too() {
    let code = "use std::collections::HashMap;\n\n#[cfg(feature = \"x\")]\n#[must_use]\npub fn f() -> HashMap<u8, u8> {\n    HashMap::new()\n}\n";
    let user = "[lib]\npath = \"../a/src/lib.rs\"\n\n[features]\ndefault = [\"x\"]\nx = []\n\n[dependencies]\nbad = { path = \"../bad\" }\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"a\", \"b\", \"bad\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "[features]\nx = []\n")),
        ("a/src/lib.rs", code),
        ("b/Cargo.toml", &package("b", user)),
        ("bad/Cargo.toml", &package("bad", "")),
        ("bad/build.rs", "fn main() {\n    panic!(\"no\")\n}\n"),
        ("bad/src/lib.rs", ""),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    let kept = std::fs::read_to_string(project.root().join("a/src/lib.rs")).unwrap();
    assert_eq!(kept, code, "{}", report.stderr);
}

#[test]
fn a_rust_fix_is_taken_back_when_an_unchecked_crate_around_it_compiles_the_file_too() {
    let code = "use std::collections::HashMap;\n\n#[cfg(feature = \"x\")]\n#[must_use]\npub fn f() -> HashMap<u8, u8> {\n    HashMap::new()\n}\n";
    let around = "[lib]\npath = \"a/src/lib.rs\"\n\n[features]\ndefault = [\"x\"]\nx = []\n\n[dependencies]\nbad = { path = \"bad\" }\n\n[workspace]\nresolver = \"3\"\nmembers = [\"a\", \"bad\"]\n";
    let project = Project::new(&[
        ("Cargo.toml", &package("b", around)),
        ("a/Cargo.toml", &package("a", "[features]\nx = []\n")),
        ("a/src/lib.rs", code),
        ("bad/Cargo.toml", &package("bad", "")),
        ("bad/build.rs", "fn main() {\n    panic!(\"no\")\n}\n"),
        ("bad/src/lib.rs", ""),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    let kept = std::fs::read_to_string(project.root().join("a/src/lib.rs")).unwrap();
    assert_eq!(kept, code, "{}", report.stderr);
}

#[test]
fn denied_rust_lints_that_take_several_passes_are_fixed() {
    let code = "#![deny(clippy::all)]\n\n#[must_use]\npub fn f(x: bool) -> bool {\n    return x == true;\n}\n";
    let stuck = "\n#[must_use]\npub fn g(a: u8, b: u8, c: u8, d: u8, e: u8, f: u8, g: u8, h: u8) -> u8 {\n    a ^ b ^ c ^ d ^ e ^ f ^ g ^ h\n}\n";
    for (rest, exit) in [("", 0), (stuck, 1)] {
        let before = format!("{code}{rest}");
        let project = Project::new(&[
            ("Cargo.toml", &package("one", "")),
            ("src/lib.rs", &before),
            (
                "tests/t.rs",
                "#[test]\nfn t() {\n    assert!(one::f(true));\n}\n",
            ),
        ]);
        let report = project.lint_paths(&["--fix", "."], &[]);
        let left = std::fs::read_to_string(project.root().join("src/lib.rs")).unwrap();
        let wanted = before.replace("return x == true;", "x");
        assert_eq!(left, wanted, "{}", report.stderr);
        assert_eq!(report.code, Some(exit), "{}", report.stderr);
    }
}

#[test]
fn a_test_module_with_a_denied_lint_is_not_called_unchecked() {
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        (
            "src/lib.rs",
            "#[cfg(test)]\nmod checks;\n#[cfg(test)]\nmod more;\n#[cfg(target_os = \"none\")]\nmod none;\n",
        ),
        (
            "src/checks.rs",
            &format!("{EQUAL}#[test]\nfn t() {{\n    assert!(f(1));\n}}\n"),
        ),
        ("src/more.rs", ""),
        ("src/none.rs", ""),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.rules, ["src/checks.rs:2 clippy/eq_op"]);
    assert_eq!(
        report.skipped,
        ["src/none.rs: not compiled by any target of its package here"]
    );
}

#[test]
fn a_program_that_never_started_is_told_beside_an_error_that_did_not_stop_it() {
    let checks = "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n        let _: u8 = \"\";\n    }\n}\n";
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        ("src/lib.rs", &format!("{EQUAL}{checks}")),
        ("src/main.rs", "fn main() {}\n"),
    ]);
    let report = project.lint(&[]);
    assert_eq!(
        report.rules,
        ["src/lib.rs:2 clippy/eq_op", "src/lib.rs:8 rustc/E0308"]
    );
    assert_eq!(report.skipped, [format!("src/main.rs: {NOT_REACHED}")]);
}

#[test]
fn a_rust_fix_is_taken_back_when_only_another_crate_was_checked_with_the_file() {
    let code = "#[must_use]\npub fn z(v: &crate::V) -> bool {\n    v.len() == 0\n}\n";
    let owner = "macro_rules! mods {\n    ($($m:ident)*) => { $(pub mod $m;)* }\n}\nmods! { x }\npub struct V;\nimpl V {\n    pub fn len(&self) -> usize {\n        0\n    }\n}\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\", \"c\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "")),
        (
            "a/src/lib.rs",
            "#[path = \"../../b/src/x.rs\"]\npub mod x;\npub type V = Vec<u8>;\n",
        ),
        (
            "b/Cargo.toml",
            &package("b", "[dependencies]\nc = { path = \"../c\" }\n"),
        ),
        ("b/src/lib.rs", owner),
        ("b/src/x.rs", code),
        ("c/Cargo.toml", &package("c", "")),
        ("c/src/lib.rs", GONE),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    let kept = std::fs::read_to_string(project.root().join("b/src/x.rs")).unwrap();
    assert_eq!(kept, code, "{}", report.stderr);
}

#[test]
fn a_program_that_never_started_is_told_whatever_the_test_build_says() {
    let twice = "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n        assert_eq!(gone(1), gone(2));\n    }\n}\n";
    let once = "#[cfg(test)]\nmod tests {\n    fn t() {\n        let _: u8 = \"\";\n    }\n}\n";
    for (settings, checks) in [("", twice), ("[lib]\ntest = false\n", once)] {
        let project = Project::new(&[
            ("Cargo.toml", &package("app", settings)),
            ("src/lib.rs", &format!("{EQUAL}{checks}")),
            ("src/main.rs", "fn main() {}\n"),
        ]);
        let report = project.lint(&[]);
        assert_eq!(
            report.skipped,
            [format!("src/main.rs: {NOT_REACHED}")],
            "{settings}{checks}"
        );
    }
}

#[test]
fn an_error_only_outside_the_test_build_explains_why_a_program_never_started() {
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        (
            "src/lib.rs",
            "#[cfg(not(test))]\npub fn broken() -> u8 {\n    \"\"\n}\n",
        ),
        ("src/main.rs", "fn main() {}\n"),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.rules, ["src/lib.rs:3 rustc/E0308"]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
}

#[test]
fn an_error_of_another_build_of_the_library_does_not_hide_an_unchecked_program() {
    let library = "#[cfg(not(test))]\n#[must_use]\npub fn f(a: u32) -> bool {\n    a == a\n}\n#[cfg(feature = \"x\")]\npub fn broken() -> u8 {\n    \"\"\n}\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "[features]\nx = []\n")),
        ("a/src/lib.rs", library),
        ("a/src/main.rs", "fn main() {}\n"),
        (
            "b/Cargo.toml",
            &package(
                "b",
                "[build-dependencies]\na = { path = \"../a\", features = [\"x\"] }\n",
            ),
        ),
        ("b/build.rs", "fn main() {}\n"),
        ("b/src/lib.rs", ""),
    ]);
    let report = project.lint_paths(&["a"], &[]);
    assert_eq!(report.skipped, [format!("a/src/main.rs: {NOT_REACHED}")]);
}

#[test]
fn an_error_with_other_help_in_the_test_build_explains_why_a_program_never_started() {
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        (
            "src/lib.rs",
            "#[cfg(test)]\nfn opened() {}\npub fn go() {\n    openet()\n}\n",
        ),
        ("src/main.rs", "fn main() {}\n"),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.rules, ["src/lib.rs:4 rustc/E0425"]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
}

#[test]
fn a_test_module_that_waited_for_another_crate_is_told() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"d\"]\n",
        ),
        (
            "a/Cargo.toml",
            &package("a", "[dev-dependencies]\nd = { path = \"../d\" }\n"),
        ),
        (
            "a/src/lib.rs",
            "pub fn bad() -> u8 {\n    \"\"\n}\n#[cfg(test)]\nmod tests;\n",
        ),
        ("a/src/tests.rs", EQUAL),
        ("d/Cargo.toml", &package("d", "")),
        ("d/src/lib.rs", GONE),
    ]);
    let report = project.lint_paths(&["a"], &[]);
    assert_eq!(report.rules, ["a/src/lib.rs:2 rustc/E0308"]);
    assert_eq!(
        report.skipped,
        ["a/src/tests.rs: in a package that does not compile"]
    );
}

#[cfg(unix)]
#[test]
fn a_test_build_that_was_killed_does_not_hide_an_unchecked_program() {
    use std::os::unix::fs::PermissionsExt;
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        (
            "src/lib.rs",
            &format!(
                "{EQUAL}#[cfg(test)]\nmod tests {{\n    fn t() {{\n        let _: u8 = \"\";\n    }}\n}}\n"
            ),
        ),
        ("src/main.rs", "fn main() {}\n"),
        (
            "wrap.sh",
            "#!/bin/sh\n\"$@\"\ncode=$?\ncase \" $* \" in *\" --test \"*) [ $code = 0 ] || kill -9 $$ ;; esac\nexit $code\n",
        ),
    ]);
    let wrapper = project.root().join("wrap.sh");
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let report = project.lint_paths(&["src"], &[("RUSTC_WRAPPER", &wrapper)]);
    assert!(
        report
            .failed
            .iter()
            .any(|line| line.starts_with("clippy could not lint Cargo.toml: ")),
        "{:?}",
        report.failed
    );
}

#[test]
fn an_error_that_the_test_build_prints_twice_does_not_hide_an_unchecked_program() {
    let checks = "#[cfg(test)]\nmod tests {\n    macro_rules! inner {\n        () => {\n            let _: u8 = \"\";\n        };\n    }\n    macro_rules! many {\n        ($($n:ident)*) => { $( #[test] fn $n() { inner!(); } )* }\n    }\n    many! { a b }\n}\n";
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        ("src/lib.rs", &format!("{EQUAL}{checks}")),
        ("src/main.rs", "fn main() {}\n"),
    ]);
    let report = project.lint_paths(&["."], &[]);
    assert_eq!(report.skipped, [format!("src/main.rs: {NOT_REACHED}")]);
}

#[test]
fn a_rust_fix_is_taken_back_when_only_the_build_script_was_checked_with_the_file() {
    let code = "#[must_use]\npub fn z(v: &crate::V) -> bool {\n    v.len() == 0\n}\n";
    let owner = "macro_rules! mods {\n    ($($m:ident)*) => { $(pub mod $m;)* }\n}\nmods! { x }\npub struct V;\nimpl V {\n    pub fn len(&self) -> usize {\n        0\n    }\n}\n";
    let script = "#[path = \"src/x.rs\"]\nmod x;\ntype V = Vec<u8>;\n\nfn main() {\n    assert!(x::z(&V::new()));\n}\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"b\", \"c\"]\n",
        ),
        (
            "b/Cargo.toml",
            &package("b", "[dependencies]\nc = { path = \"../c\" }\n"),
        ),
        ("b/build.rs", script),
        ("b/src/lib.rs", owner),
        ("b/src/x.rs", code),
        ("c/Cargo.toml", &package("c", "")),
        ("c/src/lib.rs", GONE),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    let kept = std::fs::read_to_string(project.root().join("b/src/x.rs")).unwrap();
    assert_eq!(kept, code, "{}", report.stderr);
}

#[test]
fn the_tests_of_a_library_that_only_a_benchmark_run_builds_are_not_called_clean() {
    let library = "pub fn one() -> u8 {\n    1\n}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n        let _: u8 = \"\";\n    }\n}\n";
    for (bench, is_built) in [("", true), ("bench = false\n", false)] {
        let settings =
            format!("[lib]\ntest = false\n{bench}[dev-dependencies]\nd = {{ path = \"../d\" }}\n");
        let project = Project::new(&[
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"d\"]\n",
            ),
            ("a/Cargo.toml", &package("a", &settings)),
            ("a/src/lib.rs", library),
            ("d/Cargo.toml", &package("d", "")),
            ("d/src/lib.rs", BROKEN),
        ]);
        assert_eq!(
            says_the_package_was_not_linted(&project, &["a"], "a/Cargo.toml"),
            is_built
        );
        let found = repair_and_lint(&project, "d/src/lib.rs", &["a"]);
        assert_eq!(!found.is_empty(), is_built, "{found:?}");
    }
}

#[test]
fn a_library_that_never_built_with_other_features_is_not_called_clean() {
    let project = |asks: &str| {
        Project::new(&[
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"l\", \"broken\"]\n",
            ),
            (
                "a/Cargo.toml",
                &package(
                    "a",
                    &format!("[build-dependencies]\nl = {{ path = \"../l\"{asks} }}\n"),
                ),
            ),
            ("a/build.rs", "fn main() {\n    l::one();\n}\n"),
            ("a/src/lib.rs", ""),
            (
                "l/Cargo.toml",
                &package(
                    "l",
                    "[features]\nx = [\"dep:broken\"]\n[dependencies]\nbroken = { path = \"../broken\", optional = true }\n",
                ),
            ),
            (
                "l/src/lib.rs",
                "use std::collections::HashMap;\n\n#[cfg(feature = \"x\")]\npub fn m() -> HashMap<u8, u8> {\n    HashMap::new()\n}\npub fn one() {}\n",
            ),
            ("broken/Cargo.toml", &package("broken", "")),
            ("broken/src/lib.rs", BROKEN),
        ])
    };
    let asked = project(", features = [\"x\"]");
    assert!(says_the_package_was_not_linted(
        &asked,
        &["l"],
        "l/Cargo.toml"
    ));
    let library = asked.root().join("l/src/lib.rs");
    let before = std::fs::read_to_string(&library).unwrap();
    drop(asked.lint_paths(&["--fix", "."], &[]));
    assert_eq!(std::fs::read_to_string(&library).unwrap(), before);
    assert!(!says_the_package_was_not_linted(
        &project(""),
        &["l"],
        "l/Cargo.toml"
    ));
}

#[test]
fn a_program_that_needs_a_feature_of_a_build_dependency_is_expected_with_the_first_resolver() {
    for (resolver, is_built) in [("1", true), ("2", false)] {
        let project = Project::new(&[
            (
                "Cargo.toml",
                &format!("[workspace]\nresolver = \"{resolver}\"\nmembers = [\"a\", \"l\"]\n"),
            ),
            (
                "a/Cargo.toml",
                &package(
                    "a",
                    "[build-dependencies]\nl = { path = \"../l\", features = [\"x\"] }\n",
                ),
            ),
            ("a/build.rs", "fn main() {}\n"),
            ("a/src/lib.rs", ""),
            (
                "l/Cargo.toml",
                &package(
                    "l",
                    "[features]\nx = []\n[[bin]]\nname = \"tool\"\npath = \"tool/main.rs\"\nrequired-features = [\"x\"]\n",
                ),
            ),
            ("l/src/lib.rs", EQUAL),
            ("l/tool/main.rs", "fn main() {}\n"),
        ]);
        let report = project.lint_paths(&["l"], &[]);
        let waits = format!("l/tool/main.rs: {NOT_REACHED}");
        assert_eq!(report.skipped.contains(&waits), is_built);
        assert_eq!(report.rules, ["l/src/lib.rs:2 clippy/eq_op"]);
    }
}

#[test]
fn a_file_that_only_an_unchecked_crate_reads_is_named() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"user\", \"fine\", \"bad\"]\n",
        ),
        (
            "user/Cargo.toml",
            &package("user", "[dependencies]\nbad = { path = \"../bad\" }\n"),
        ),
        (
            "user/src/lib.rs",
            "#[path = \"../../fine/shared/s.rs\"]\npub mod s;\n",
        ),
        ("fine/Cargo.toml", &package("fine", "")),
        ("fine/src/lib.rs", ""),
        ("fine/shared/s.rs", EQUAL),
        ("bad/Cargo.toml", &package("bad", "")),
        ("bad/src/lib.rs", BROKEN),
    ]);
    let report = project.lint_paths(&["fine"], &[]);
    assert_eq!(report.skipped, [format!("fine/shared/s.rs: {NOT_REACHED}")]);
    assert_eq!(report.unchecked(), ["user"], "{:?}", report.failed);
    assert_eq!(report.code, Some(2));
}

#[test]
fn a_test_module_whose_test_build_never_started_is_named() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n",
        ),
        (
            "a/Cargo.toml",
            &package("a", "[dev-dependencies]\nb = { path = \"../b\" }\n"),
        ),
        (
            "a/src/lib.rs",
            &format!("#![deny(clippy::eq_op)]\n{EQUAL}#[cfg(test)]\nmod checks;\n"),
        ),
        (
            "a/src/checks.rs",
            "#[test]\nfn t() {\n    let _: u8 = \"\";\n}\n",
        ),
        (
            "b/Cargo.toml",
            &package("b", "[dependencies]\na = { path = \"../a\" }\n"),
        ),
        ("b/src/lib.rs", ""),
    ]);
    let report = project.lint_paths(&["a/src/checks.rs"], &[]);
    assert_eq!(report.skipped, [format!("a/src/checks.rs: {NOT_REACHED}")]);
    assert_eq!(report.unchecked(), ["a"], "{:?}", report.failed);
    assert_eq!(report.code, Some(2));
}

#[test]
fn an_error_without_a_place_is_told_although_the_test_build_is_fine() {
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        ("src/main.rs", "#![no_std]\n#![no_main]\n"),
    ]);
    let report = project.lint(&[]);
    let [failure] = report.failed.as_slice() else {
        panic!("{:?}", report.failed);
    };
    assert!(failure.contains("panic_handler"), "{failure}");
    assert_eq!(report.code, Some(2));
}

#[test]
fn a_feature_that_no_build_here_asks_for_is_not_waited_for() {
    let asks = "l = { path = \"../l\", features = [\"x\"] }\n";
    for (table, script, unchecked, waiting_files) in [
        ("build-dependencies", "", 0, 0),
        ("target.'cfg(target_os = \"none\")'.dependencies", "", 0, 0),
        ("build-dependencies", "fn main() {}\n", 1, 2),
    ] {
        let mut files = vec![
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"l\", \"broken\"]\n".to_owned(),
            ),
            ("a/Cargo.toml", package("a", &format!("[{table}]\n{asks}"))),
            ("a/src/lib.rs", String::new()),
            (
                "l/Cargo.toml",
                package(
                    "l",
                    "[features]\nx = [\"dep:broken\"]\n[dependencies]\nbroken = { path = \"../broken\", optional = true }\n",
                ),
            ),
            (
                "l/src/lib.rs",
                "#[cfg(feature = \"x\")]\npub mod x;\n".to_owned(),
            ),
            ("l/src/x.rs", String::new()),
            ("broken/Cargo.toml", package("broken", "")),
            ("broken/src/lib.rs", BROKEN.to_owned()),
        ];
        if !script.is_empty() {
            files.push(("a/build.rs", script.to_owned()));
        }
        let report = Project::of(&files).lint_paths(&["l"], &[]);
        let waiting = report
            .skipped
            .iter()
            .filter(|file| file.contains("clippy stopped at an error before"))
            .count();
        assert_eq!(waiting, waiting_files, "{table}: {:?}", report.skipped);
        assert_eq!(report.unchecked().len(), unchecked, "{:?}", report.failed);
    }
}

#[test]
fn crates_that_need_a_download_are_named_and_the_other_workspaces_are_linted() {
    let home = tempfile::tempdir().unwrap();
    let project = Project::new(&[
        (
            "one/Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"dir/b\"]\n",
        ),
        (
            "one/a/Cargo.toml",
            &package("a", "[dependencies]\nno-such-crate-here = \"1\"\n"),
        ),
        ("one/a/src/lib.rs", EQUAL),
        ("one/dir/b/Cargo.toml", &package("other", "")),
        ("one/dir/b/src/lib.rs", EQUAL),
        ("two/Cargo.toml", &package("two", "")),
        ("two/src/lib.rs", EQUAL),
    ]);
    let report = project.lint(&[("CARGO_HOME", home.path())]);
    assert_eq!(report.rules, ["two/src/lib.rs:2 clippy/eq_op"]);
    assert_eq!(
        report.skipped,
        [
            "one/a/src/lib.rs: waiting for `cargo fetch`",
            "one/dir/b/src/lib.rs: waiting for `cargo fetch`",
        ]
    );
    assert!(
        report
            .stderr
            .contains("run `cargo fetch` first or pass --online"),
        "{}",
        report.stderr
    );
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_crate_that_its_workspace_does_not_know_is_named() {
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "[workspace]\n")),
        ("src/lib.rs", ""),
        ("fixtures/x/Cargo.toml", &package("x", "")),
        ("fixtures/x/src/lib.rs", EQUAL),
        ("broken/Cargo.toml", "[package\n"),
        ("broken/src/lib.rs", EQUAL),
    ]);
    let report = project.lint(&[]);
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert_eq!(report.unchecked(), ["broken"], "{:?}", report.failed);
    assert_eq!(
        report.skipped,
        ["fixtures/x/src/lib.rs: in a package that its workspace does not list"]
    );
    assert_eq!(report.code, Some(2));
}

#[test]
fn a_file_is_checked_when_only_another_file_of_its_crate_has_a_finding() {
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "exclude = [\"fix\"]\n")),
        ("src/lib.rs", "pub mod a;\npub mod c;\n"),
        ("src/a.rs", "pub fn a() {}\n"),
        ("src/c.rs", EQUAL),
        ("fix/Cargo.toml", &package("fix", "[workspace]\n")),
        ("fix/src/lib.rs", ""),
        ("src/lost.rs", ""),
        ("tests/it.rs", ""),
    ]);
    let report = project.lint_paths(&["src/lost.rs"], &[]);
    assert_eq!(
        report.skipped,
        ["src/lost.rs: not compiled by any target of its package here"]
    );
    let report = project.lint_paths(
        &["src/a.rs", "fix"],
        &[
            ("CARGO_TERM_VERBOSE", Path::new("true")),
            ("CARGO_BUILD_BUILD_DIR", Path::new("elsewhere")),
        ],
    );
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let report = project.lint_paths(&["src/a.rs", "fix"], &[]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.code, Some(0), "{}", report.stderr);
}

#[test]
fn a_build_script_beside_a_crate_does_not_hide_that_nothing_was_compiled() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            &package("app", "[dependencies]\nnot-there-xyz = \"1\"\n"),
        ),
        ("build.rs", "fn main() {}\n"),
        (
            "src/lib.rs",
            "#[path = \"../common/util.rs\"]\npub mod util;\n",
        ),
        ("common/util.rs", EQUAL),
        ("gen.rs", ""),
    ]);
    for path in ["common/util.rs", "build.rs", "gen.rs", "src/lib.rs"] {
        let report = project.lint_paths(&[path], &[]);
        assert_eq!(
            report.skipped,
            [format!("{path}: waiting for `cargo fetch`")]
        );
    }
}

#[test]
fn a_file_that_no_finished_target_read_is_never_called_clean() {
    let dependency = "[dependencies]\nbad = { path = \"../bad\" }\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"user\", \"fine\", \"bad\", \"early\"]\n",
        ),
        ("user/Cargo.toml", &package("user", dependency)),
        (
            "user/src/lib.rs",
            "#[path = \"../../fine/shared/s.rs\"]\npub mod s;\n",
        ),
        ("fine/Cargo.toml", &package("fine", "")),
        ("fine/src/lib.rs", ""),
        ("fine/shared/s.rs", ""),
        ("bad/Cargo.toml", &package("bad", "")),
        ("bad/src/lib.rs", "pub fn f() -> u8 {\n    \"\"\n}\n"),
        (
            "early/Cargo.toml",
            &package("early", "[lints.rust]\nunused_imports = \"deny\"\n"),
        ),
        (
            "early/src/lib.rs",
            "pub mod a;\npub mod b;\nuse std::fmt;\n",
        ),
        ("early/src/a.rs", "pub fn f() -> u8 {\n    \"\"\n}\n"),
        ("early/src/b.rs", ""),
    ]);
    for path in ["fine/shared/s.rs", "early/src/b.rs"] {
        let report = project.lint_paths(&[path], &[]);
        assert_eq!(report.skipped.len(), 1, "{path}: {:?}", report.failed);
        assert!(report.skipped[0].starts_with(path), "{:?}", report.skipped);
    }
    let report = project.lint_paths(&["fine/src/lib.rs"], &[]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.code, Some(0));
}

#[test]
fn tests_that_never_started_behind_a_finding_are_told() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\", \"c\"]\n",
        ),
        (
            "a/Cargo.toml",
            &package(
                "a",
                "[features]\nx = []\n\n[[example]]\nname = \"e\"\nrequired-features = [\"x\"]\n\n[dev-dependencies]\nb = { path = \"../b\" }\n",
            ),
        ),
        (
            "a/src/lib.rs",
            "#![deny(clippy::len_zero)]\npub mod old;\n#[cfg(test)]\nmod checks;\n",
        ),
        (
            "a/src/old.rs",
            "#[must_use]\npub fn f(v: &[u8]) -> bool {\n    v.len() == 0\n}\n",
        ),
        (
            "a/src/checks.rs",
            "#[test]\nfn t() {\n    let _: u8 = \"\";\n}\n",
        ),
        ("a/examples/e.rs", "fn main() {}\n"),
        (
            "b/Cargo.toml",
            &package(
                "b",
                "[dependencies]\na = { path = \"../a\", features = [\"x\"] }\n",
            ),
        ),
        ("b/src/lib.rs", ""),
        ("c/Cargo.toml", &package("c", "")),
        ("c/src/lib.rs", ""),
    ]);
    for path in ["a/src/checks.rs", "a/examples/e.rs"] {
        let report = project.lint_paths(&[path], &[]);
        assert_eq!(report.skipped.len(), 1, "{path}: {:?}", report.failed);
    }
    let report = project.lint_paths(&["c/src/lib.rs"], &[]);
    assert_eq!(report.code, Some(0), "{:?}", report.failed);
}

#[test]
fn a_file_with_a_shown_finding_is_not_called_unchecked() {
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        ("src/lib.rs", "pub mod m;\n"),
        ("src/m.rs", EQUAL),
        ("tests/it.rs", ""),
    ]);
    for path in ["src/m.rs", "src/lib.rs"] {
        let report = project.lint_paths(&[path], &[]);
        assert!(report.failed.is_empty(), "{path}: {:?}", report.failed);
    }
    let report = project.lint(&[]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.rules, ["src/m.rs:2 clippy/eq_op"]);
    assert_eq!(report.skipped, [format!("tests/it.rs: {NOT_REACHED}")]);
    assert_eq!(report.code, Some(1), "{}", report.stderr);
}

fn half_built() -> Vec<(&'static str, String)> {
    let empty = String::new;
    vec![
        ("script.rs", "fn main() {}\n".to_owned()),
        ("app/Cargo.toml", package("app", "")),
        ("app/build.rs", "fn main() {}\n".to_owned()),
        (
            "app/src/lib.rs",
            "mod a_mod;\n#[cfg(target_os = \"none\")]\nmod none;\ninclude!(\"in cluded.rs\");\n"
                .to_owned(),
        ),
        ("app/src/a_mod.rs", empty()),
        ("app/src/none.rs", empty()),
        ("app/src/in cluded.rs", empty()),
        ("app/src/bin/tool.rs", "fn main() {}\n".to_owned()),
        ("app/tests/ui/a.rs", empty()),
        ("app/tests/ui/b.rs", empty()),
    ]
}

const UNREAD: [&str; 4] = [
    "app/src/none.rs: not compiled by any target of its package here",
    "app/tests/ui/a.rs: not compiled by any target of its package here",
    "app/tests/ui/b.rs: not compiled by any target of its package here",
    "script.rs: outside a cargo package, so not linted",
];

#[test]
fn rust_files_that_no_target_reads_are_told() {
    let mut files = half_built();
    for finding in [false, true] {
        if finding {
            files[7].1.push_str(EQUAL);
        }
        let project = Project::of(&files);
        for _ in 0..2 {
            let report = project.lint(&[]);
            assert!(report.failed.is_empty(), "{:?}", report.failed);
            assert_eq!(report.findings, usize::from(finding), "{:?}", report.rules);
            assert_eq!(report.skipped, UNREAD);
            assert_eq!(report.code, Some(i32::from(finding)), "{}", report.stderr);
        }
    }
    let whole = [
        ("Cargo.toml", package("app", "")),
        ("src/lib.rs", "mod a;\n#[cfg(test)]\nmod b;\n".to_owned()),
        ("src/a.rs", String::new()),
        ("src/b.rs", String::new()),
    ];
    let report = Project::of(&whole).lint(&[]);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    assert_eq!(report.code, Some(0));
}

#[test]
fn a_file_of_a_crate_that_was_only_a_dependency_is_told() {
    let needs = "[dependencies]\nb = { path = \"../b\", features = [\"extra\"] }\n";
    let project = Project::of(&[
        ("a/Cargo.toml", package("a", needs)),
        ("a/src/lib.rs", "pub use b::g;\n".to_owned()),
        ("b/Cargo.toml", package("b", "[features]\nextra = []\n")),
        (
            "b/src/lib.rs",
            "#[cfg(feature = \"extra\")]\npub mod x;\npub fn g() {}\n".to_owned(),
        ),
        ("b/src/x.rs", String::new()),
    ]);
    let report = project.lint(&[]);
    assert_eq!(
        report.skipped,
        ["b/src/x.rs: not compiled by any target of its package here"]
    );
}

#[test]
fn a_rust_file_beside_a_workspace_without_members_is_outside_every_crate() {
    let project = Project::new(&[
        ("Cargo.toml", "[workspace]\nmembers = []\n"),
        ("script.rs", "fn main() {}\n"),
    ]);
    let report = project.lint(&[]);
    assert_eq!(
        report.skipped,
        ["script.rs: outside a cargo package, so not linted"]
    );
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.code, Some(0));
}

#[test]
fn the_cause_that_cargo_gives_below_its_error_is_told() {
    let nightly = format!(
        "cargo-features = [\"no-such-feature\"]\n{}",
        package("a", "")
    );
    let project = Project::of(&[("a/Cargo.toml", nightly), ("a/src/lib.rs", String::new())]);
    let report = project.lint(&[]);
    let [failure] = report.failed.as_slice() else {
        panic!("{:?}", report.failed);
    };
    assert!(failure.contains("failed to parse manifest at"), "{failure}");
    assert!(
        failure.contains("`: unknown Cargo.toml feature `no-such-feature`"),
        "{failure}"
    );
    assert_eq!(report.code, Some(2));
}

#[cfg(unix)]
#[test]
fn a_rust_fix_that_cannot_be_written_is_told_beside_a_crate_that_does_not_build() {
    use std::os::unix::fs::PermissionsExt as _;

    let clamped = "pub fn f(v: &str) -> String {\n    return v.to_owned();\n}\n";
    let project = Project::new(&[
        (
            "a/Cargo.toml",
            &package("a", "[dependencies]\nno-such-crate-here = \"1\"\n"),
        ),
        ("a/src/lib.rs", ""),
        ("b/Cargo.toml", &package("b", "")),
        ("b/src/lib.rs", clamped),
        ("b/src/other.rs", ""),
    ]);
    let src = project.root().join("b/src");
    let allow = |mode| {
        for path in [src.join("lib.rs"), src.clone()] {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        }
    };
    allow(0o555);
    let is_root = std::fs::write(src.join("other.rs.new"), "").is_ok();
    let report = project.lint_paths(&["--fix", "."], &[]);
    allow(0o755);
    if is_root {
        return;
    }
    assert!(
        report
            .failed
            .iter()
            .any(|failure| failure.contains("cannot write") && failure.contains("lib.rs")),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(2), "{}", report.stderr);
    assert_eq!(
        std::fs::read_to_string(src.join("lib.rs")).unwrap(),
        clamped
    );
}

const TWO: &str = "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n";

#[test]
fn a_rust_fix_keeps_what_another_workspace_compiles_with_a_feature() {
    let seeds = "use std::collections::HashMap;\n#[cfg(feature = \"fuzzing\")]\npub fn seeds() -> HashMap<u8, u8> {\n    HashMap::new()\n}\n";
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "[features]\nfuzzing = []\n")),
        ("src/lib.rs", seeds),
        (
            "fuzz/Cargo.toml",
            &package(
                "fuzz",
                "[workspace]\n[dependencies]\napp = { path = \"..\", features = [\"fuzzing\"] }\n",
            ),
        ),
        (
            "fuzz/src/main.rs",
            "fn main() {\n    drop(app::seeds());\n}\n",
        ),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    assert_eq!(report.code, Some(0), "{:?}", report.failed);
    let left = std::fs::read_to_string(project.root().join("src/lib.rs")).unwrap();
    assert_eq!(left, seeds);
}

#[test]
fn a_rust_file_that_is_left_to_two_workspaces_is_named() {
    let source = "pub fn f() -> i32 {\n    return 1;\n}\n";
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        ("src/lib.rs", source),
        (
            "fuzz/Cargo.toml",
            &package(
                "fuzz",
                "[workspace]\n[dependencies]\napp = { path = \"..\" }\n",
            ),
        ),
        ("fuzz/src/main.rs", "fn main() {\n    app::f();\n}\n"),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    let left = std::fs::read_to_string(project.root().join("src/lib.rs")).unwrap();
    assert_eq!(left, source);
    let told = "src/lib.rs was not fixed, because more than one Cargo workspace compiles it";
    assert!(report.stderr.contains(told), "{}", report.stderr);
}

#[test]
fn a_rust_fix_that_adds_an_error_to_a_broken_crate_is_taken_back() {
    let shared = "use std::fmt::Write;\npub fn shared() -> u8 {\n    1\n}\n";
    let read = "include!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../a/src/shared.rs\"));\n";
    let uses = format!(
        "{read}fn main() {{\n    let mut s = String::new();\n    _ = write!(s, \"{{}}\", shared());\n    let _: u8 = \"\";\n}}\n"
    );
    for workspace in [TWO, ""] {
        let project = Project::new(&[
            ("a/Cargo.toml", &package("a", "")),
            (
                "a/src/main.rs",
                "include!(r\"shared.rs\");\nfn main() {\n    println!(\"{}\", shared());\n}\n",
            ),
            ("a/src/shared.rs", shared),
            ("b/Cargo.toml", &package("b", "")),
            ("b/src/main.rs", &uses),
        ]);
        if !workspace.is_empty() {
            std::fs::write(project.root().join("Cargo.toml"), workspace).unwrap();
        }
        let report = project.lint_paths(&["--fix", "."], &[]);
        assert_eq!(report.code, Some(1), "{:?}", report.failed);
        let left = std::fs::read_to_string(project.root().join("a/src/shared.rs")).unwrap();
        assert_eq!(left, shared, "{workspace}");
    }
}

#[cfg(unix)]
#[test]
fn a_rust_fix_is_taken_back_when_the_test_build_ended_without_an_error_message() {
    use std::os::unix::fs::PermissionsExt as _;

    let code = "use std::collections::HashMap;\npub fn f() {}\n#[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn t() {\n        assert!(HashMap::<u8, u8>::new().is_empty());\n    }\n}\n";
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        ("src/lib.rs", code),
        (
            "wrap.sh",
            "#!/bin/sh\ncase \" $* \" in *\" --test \"*) echo 'error: internal compiler error: boom' >&2; exit 1 ;; esac\nexec \"$@\"\n",
        ),
    ]);
    let wrapper = project.root().join("wrap.sh");
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let report = project.lint_paths(&["--fix", "."], &[("RUSTC_WRAPPER", &wrapper)]);
    assert_eq!(report.unchecked(), [""], "{:?}", report.failed);
    let left = std::fs::read_to_string(project.root().join("src/lib.rs")).unwrap();
    assert_eq!(left, code);
}

#[test]
fn a_crate_behind_another_version_of_itself_is_not_called_unused() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"util\"]\nexclude = [\"old\"]\n",
        ),
        (
            "util/Cargo.toml",
            &package(
                "util",
                "[lib]\ntest = false\nbench = false\n[dependencies]\nold = { package = \"util\", path = \"../old\" }\n",
            ),
        ),
        ("util/src/lib.rs", ""),
        (
            "old/Cargo.toml",
            "[package]\nname = \"util\"\nversion = \"0.2.0\"\nedition = \"2021\"\n",
        ),
        ("old/src/lib.rs", BROKEN),
    ]);
    let report = project.lint_paths(&["util"], &[]);
    assert_eq!(report.unchecked(), ["util"], "{:?}", report.failed);
    assert_eq!(report.skipped, [format!("util/src/lib.rs: {NOT_REACHED}")]);
    assert_eq!(report.code, Some(2));
}

#[test]
fn what_cargo_never_builds_does_not_fail_beside_a_broken_crate() {
    let gated = "[dependencies]\nl = { path = \"../l\", optional = true }\n[features]\ndefault = [\"std\"]\nstd = [\"l?/std\"]\n";
    let named = "[dependencies]\nl = { path = \"../old\", features = [\"std\"] }\n";
    let bench = "[[bench]]\nname = \"x\"\nbench = false\n";
    for (rest, skipped) in [
        (gated, vec![]),
        (named, vec![]),
        (
            bench,
            vec!["a/benches/x.rs: not compiled by any target of its package here"],
        ),
    ] {
        let mut files = vec![
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"l\", \"z\"]\nexclude = [\"old\"]\n"
                    .to_owned(),
            ),
            ("a/Cargo.toml", package("a", rest)),
            ("a/src/lib.rs", String::new()),
            ("l/Cargo.toml", package("l", "[features]\nstd = []\n")),
            (
                "l/src/lib.rs",
                "#[cfg(feature = \"std\")]\npub fn std() {}\n".to_owned(),
            ),
            (
                "old/Cargo.toml",
                package("l", "[features]\nstd = []\n").replace("0.1.0", "0.2.0"),
            ),
            ("old/src/lib.rs", String::new()),
            ("z/Cargo.toml", package("z", "")),
            ("z/src/lib.rs", BROKEN.to_owned()),
        ];
        if rest == bench {
            files.push(("a/benches/x.rs", "fn main() {}\n".to_owned()));
        }
        let report = Project::of(&files).lint_paths(&["a", "l"], &[]);
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert_eq!(report.skipped, skipped, "{rest}");
        assert_eq!(report.code, Some(0), "{rest}");
    }
}

#[test]
fn a_denied_lint_in_generated_code_names_its_crate() {
    let build = "fn main() {\n    let out = std::env::var(\"OUT_DIR\").unwrap();\n    std::fs::write(out + \"/made.rs\", \"pub fn f() -> u8 { return 1; }\").unwrap();\n}\n";
    let code = |level: &str| {
        format!(
            "{level}pub mod own;\npub mod made {{\n    include!(concat!(env!(\"OUT_DIR\"), \"/made.rs\"));\n}}\n"
        )
    };
    let project = Project::of(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n".to_owned(),
        ),
        ("a/Cargo.toml", package("a", "")),
        ("a/build.rs", build.to_owned()),
        ("a/src/lib.rs", code("#![deny(clippy::needless_return)]\n")),
        ("a/src/own.rs", ONE.to_owned()),
        ("b/Cargo.toml", package("b", "")),
        ("b/src/lib.rs", ONE.to_owned()),
    ]);
    for args in [["."], ["a"]] {
        let report = project.lint_paths(&args, &[]);
        assert_eq!(report.unchecked(), ["a"], "{args:?}: {:?}", report.failed);
        assert!(
            report.failed[0].contains("made.rs:1:"),
            "{:?}",
            report.failed
        );
        assert_eq!(report.code, Some(2), "{args:?}");
    }
    let other = project.lint_paths(&["b"], &[]);
    assert!(other.failed.is_empty(), "{:?}", other.failed);
    assert_eq!(other.code, Some(0));
    std::fs::write(project.root().join("a/src/lib.rs"), code("")).unwrap();
    let report = project.lint(&[]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.code, Some(0));
}

#[test]
fn a_denied_lint_in_a_source_that_git_ignores_names_its_crate() {
    let made = "#[deny(unused_variables)]\npub fn f() -> u8 {\n    let a = 1;\n    2\n}\n";
    let project = Project::of(&[
        ("Cargo.toml", package("app", "")),
        ("src/lib.rs", "pub mod made;\n".to_owned()),
        ("src/made.rs", made.to_owned()),
        (".gitignore", "target\nmade.rs\n".to_owned()),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.unchecked(), [""], "{:?}", report.failed);
    assert!(
        report.failed[0].contains("src/made.rs:3:"),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(2));
    std::fs::write(project.root().join(".gitignore"), "target\n").unwrap();
    let report = project.lint(&[]);
    assert_eq!(report.rules, ["src/made.rs:3 rustc/unused_variables"]);
    assert_eq!(report.code, Some(1));
}

#[test]
fn a_warning_that_the_settings_of_cargo_deny_is_an_error() {
    let project = |settings: &str| {
        Project::of(&[
            ("Cargo.toml", package("app", "")),
            (".cargo/config.toml", settings.to_owned()),
            ("src/lib.rs", "fn unused() {}\n".to_owned()),
        ])
    };
    let deny: (&str, &Path) = ("CARGO_BUILD_WARNINGS", Path::new("deny"));
    let warn: (&str, &Path) = ("CARGO_BUILD_WARNINGS", Path::new("warn"));
    for (settings, env, code) in [
        ("[build]\nwarnings = \"deny\"\n", None, 1),
        ("[build]\nwarnings = \"deny\"\n", Some(warn), 0),
        ("[build]\nwarnings = \"warn\"\n", None, 0),
        ("", Some(deny), 1),
        ("", None, 0),
    ] {
        let project = project(settings);
        let report = project.lint(env.as_slice());
        assert_eq!(report.rules, ["src/lib.rs:1 rustc/dead_code"], "{settings}");
        assert_eq!(report.code, Some(code), "{settings}: {}", report.stderr);
    }
}

#[cfg(unix)]
#[test]
fn a_second_target_that_is_not_installed_is_named_too() {
    let host = Command::new("rustc").arg("-vV").output().unwrap().stdout;
    let host = String::from_utf8(host).unwrap();
    let host = host.lines().find_map(|line| line.strip_prefix("host: "));
    let settings = format!(
        "[build]\ntarget = [\"{}\", \"x86_64-unknown-redox\"]\n",
        host.unwrap()
    );
    let project = Project::of(&[
        ("Cargo.toml", package("app", "")),
        (".cargo/config.toml", settings),
        ("src/lib.rs", EQUAL.to_owned()),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.code, Some(2), "{}", report.stderr);
    assert!(
        report
            .stderr
            .contains("run `rustup target add x86_64-unknown-redox`"),
        "{}",
        report.stderr
    );
}

#[test]
fn an_error_in_code_that_git_ignores_is_told() {
    let build = "fn main() {\n    let to = std::env::var(\"OUT_DIR\").unwrap();\n    std::fs::write(to + \"/gen.rs\", \"#[cfg(test)]\\nmod t { fn x() -> u8 { \\\"\\\" } }\\n\").unwrap();\n}\n";
    let generated = "include!(concat!(env!(\"OUT_DIR\"), \"/gen.rs\"));\n";
    let tests = "#[cfg(test)]\nmod t {\n    fn x() -> u8 {\n        \"\"\n    }\n}\n";
    for (files, named) in [
        (
            [
                ("build.rs", build),
                ("src/lib.rs", generated),
                ("target/keep", ""),
            ],
            "gen.rs:2:24 has an error that stops it: mismatched types",
        ),
        (
            [
                ("src/lib.rs", "mod gen_code;\n"),
                ("src/gen_code.rs", tests),
                ("target/keep", ""),
            ],
            "src/gen_code.rs:4:9 has an error that stops it: mismatched types",
        ),
    ] {
        let project = Project::new(&files);
        std::fs::write(project.root().join("Cargo.toml"), package("app", "")).unwrap();
        std::fs::write(project.root().join(".gitignore"), "target\ngen_code.rs\n").unwrap();
        let report = project.lint(&[]);
        assert_eq!(report.unchecked(), [""], "{:?}", report.failed);
        assert!(report.failed[0].contains(named), "{:?}", report.failed);
        assert_eq!(report.code, Some(2));
    }
}

#[test]
fn a_test_module_below_a_condition_of_several_lines_is_not_called_checked() {
    let tests = "#[cfg(all(\r\n    not(feature = \"x\"),\r\n    test\r\n))]\r\nmod tests {\r\n    fn t() -> u8 {\r\n        \"\"\r\n    }\r\n}";
    let project = Project::new(&[
        ("Cargo.toml", TWO),
        (
            "a/Cargo.toml",
            &package("a", "[dev-dependencies]\nb = { path = \"../b\" }\n"),
        ),
        ("a/src/lib.rs", tests),
        ("b/Cargo.toml", &package("b", "")),
        ("b/src/lib.rs", BROKEN),
    ]);
    let report = project.lint_paths(&["a"], &[]);
    assert_eq!(report.unchecked(), ["a"], "{:?}", report.failed);
    assert_eq!(report.skipped.len(), 1, "{:?}", report.skipped);
    assert_eq!(report.code, Some(2));
}

#[test]
fn only_a_crate_that_is_built_first_is_named_as_the_cause() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"off\", \"other\", \"used\"]\n",
        ),
        (
            "a/Cargo.toml",
            &package(
                "a",
                "[dependencies]\noff = { path = \"../off\", optional = true }\nused = { path = \"../used\" }\n[target.'cfg(any())'.dependencies]\nother = { path = \"../other\" }\n",
            ),
        ),
        ("a/src/lib.rs", ""),
        ("off/Cargo.toml", &package("off", "")),
        ("off/src/lib.rs", BROKEN),
        ("other/Cargo.toml", &package("other", "")),
        ("other/src/lib.rs", BROKEN),
        ("used/Cargo.toml", &package("used", "")),
        ("used/src/lib.rs", BROKEN),
    ]);
    let report = project.lint_paths(&["a"], &[]);
    assert_eq!(report.unchecked(), ["a"], "{:?}", report.failed);
    let told = "used/src/lib.rs:2:5 has an error that stops it";
    assert!(report.failed[0].contains(told), "{:?}", report.failed);
}

#[test]
fn an_error_next_to_the_missing_test_harness_is_told() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            &package("app", "[profile.dev]\npanic = \"abort\"\n"),
        ),
        (
            "src/main.rs",
            "#![no_std]\n#![no_main]\n#[panic_handler]\nfn p(_: &core::panic::PanicInfo) -> ! {\n    loop {}\n}\n#[cfg(test)]\nmod t;\n",
        ),
        ("src/t.rs", "use nope::x;\n"),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.rules, ["src/t.rs:1 rustc/E0432"]);
    assert_eq!(report.code, Some(1), "{:?}", report.failed);
}

const DENIED: &str =
    "#![deny(clippy::ptr_arg)]\npub fn g(x: &Vec<u8>) -> usize {\n    x.len()\n}\n";
const RETURNS: &str = "pub fn u() -> u8 {\n    return 1;\n}\n";

#[test]
fn every_declaration_of_a_dependency_chooses_its_features() {
    let same = "[features]\ndefault = [\"b?/x\"]\n[dependencies]\nb = { path = \"../b\", optional = true }\n[dev-dependencies]\nb = { path = \"../b\" }\n";
    let several = "[features]\ndefault = [\"on\"]\non = [\"dep:b\"]\n[target.'cfg(all())'.dependencies]\nb = { path = \"../b\", optional = true }\n[target.'cfg(not(any()))'.dependencies]\nb = { path = \"../b\", optional = true, features = [\"x\"] }\n";
    let off = "[dependencies]\nb = { path = \"../b\", optional = true }\n";
    for (rest, code) in [(same, 2), (several, 2), (off, 0)] {
        let project = Project::new(&[
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\", \"bad\", \"c\"]\n",
            ),
            (
                "a/Cargo.toml",
                &package(
                    "a",
                    &format!(
                        "{rest}[[bin]]\nname = \"tool\"\npath = \"tool.rs\"\nrequired-features = [\"b/x\"]\n[build-dependencies]\nbad = {{ path = \"../bad\" }}\n"
                    ),
                ),
            ),
            ("a/build.rs", "fn main() {}\n"),
            ("a/src/lib.rs", ""),
            ("a/tool.rs", "fn main() {}\n"),
            ("b/Cargo.toml", &package("b", "[features]\nx = []\n")),
            ("b/src/lib.rs", ""),
            ("bad/Cargo.toml", &package("bad", "")),
            ("bad/src/lib.rs", DENIED),
            (
                "c/Cargo.toml",
                &package(
                    "c",
                    "[dependencies]\nb = { path = \"../b\", features = [\"x\"] }\n",
                ),
            ),
            ("c/src/lib.rs", ""),
        ]);
        let report = project.lint_paths(&["a/tool.rs"], &[]);
        assert_eq!(report.code, Some(code), "{rest} {:?}", report.skipped);
        assert_eq!(report.skipped.len(), 1, "{:?}", report.skipped);
        let is_missed = report.skipped[0].contains(NOT_REACHED);
        assert_eq!(is_missed, code == 2, "{:?}", report.skipped);
    }
}

#[test]
fn a_published_crate_with_the_name_of_a_member_is_another_crate() {
    let published = "[package]\nname = \"log\"\nversion = \"0.4.0\"\nedition = \"2021\"\n[features]\nstd = []\n";
    let published_too = "[features]\nstd = []\n[dev-dependencies]\npublished = { package = \"log\", version = \"0.4\", features = [\"std\"] }\n";
    let member = package("log", published_too).replace("0.1.0", "0.5.0");
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"bad\", \"log\"]\nexclude = [\"registry\"]\n",
        ),
        (
            ".cargo/config.toml",
            "[source.crates-io]\nreplace-with = \"here\"\n[source.here]\ndirectory = \"registry\"\n",
        ),
        ("registry/log/Cargo.toml", published),
        ("registry/log/src/lib.rs", ""),
        ("registry/log/.cargo-checksum.json", "{\"files\":{}}"),
        ("log/Cargo.toml", &member),
        (
            "log/src/lib.rs",
            &format!("{RETURNS}#[cfg(feature = \"std\")]\npub fn s() {{}}\n"),
        ),
        ("bad/Cargo.toml", &package("bad", "")),
        ("bad/src/lib.rs", DENIED),
    ]);
    let report = project.lint_paths(&["--fix", "log", "bad"], &[]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.rules, ["bad/src/lib.rs:2 clippy/ptr_arg"]);
    let left = std::fs::read_to_string(project.root().join("log/src/lib.rs")).unwrap();
    assert!(left.contains("    1\n"), "{left}");
    let patched = "[workspace]\nresolver = \"2\"\nmembers = [\"bad\", \"log\", \"user\"]\nexclude = [\"registry\"]\n[patch.crates-io]\nlog = { path = \"log\" }\n";
    let write = |rel: &str, text: &str| {
        let path = project.root().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("Cargo.toml", patched);
    write(
        "log/Cargo.toml",
        &package("log", "[features]\nstd = []\n").replace("0.1.0", "0.5.0"),
    );
    let user = "[dependencies]\nbad = { path = \"../bad\" }\nlog = { version = \"0.5\", features = [\"std\"] }\n[build-dependencies]\nlog = \"0.5\"\n";
    write("user/Cargo.toml", &package("user", user));
    write("user/build.rs", "fn main() {}\n");
    write("user/src/lib.rs", "");
    write(
        "log/src/lib.rs",
        "#[cfg(feature = \"std\")]\npub fn s() -> u8 {\n    \"\"\n}\n",
    );
    let report = project.lint_paths(&["log"], &[]);
    assert_eq!(report.code, Some(1), "{:?}", report.failed);
}

#[test]
fn conditions_of_dependencies_follow_the_settings_of_cargo() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\", \"bad\"]\n",
        ),
        (
            ".cargo/config.toml",
            "[target.'cfg(not(any()))']\nrustflags = [\"--cfg\", \"loom\"]\n",
        ),
        (
            "a/Cargo.toml",
            &package(
                "a",
                "[target.'cfg(not(loom))'.dependencies]\nb = { path = \"../b\", features = [\"std\"] }\n",
            ),
        ),
        ("a/src/lib.rs", ""),
        ("b/Cargo.toml", &package("b", "[features]\nstd = []\n")),
        ("b/src/lib.rs", "#[cfg(feature = \"std\")]\npub fn s() {}\n"),
        ("bad/Cargo.toml", &package("bad", "")),
        ("bad/src/lib.rs", DENIED),
    ]);
    let report = project.lint_paths(&["b"], &[]);
    assert_eq!(report.code, Some(0), "{:?}", report.failed);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    let flags = Path::new("--cfg other");
    let report = project.lint_paths(&["b"], &[("RUSTFLAGS", flags)]);
    assert_eq!(report.code, Some(0), "{:?}", report.failed);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
}

#[test]
fn a_known_error_whose_text_names_a_moved_line_keeps_the_rust_fixes() {
    let handler = "use std::fmt::Write;\n#[macro_export]\nmacro_rules! handler {\n    ($e:expr) => {\n        $crate::keep(|| $e)\n    };\n}\npub fn keep<F: Fn() -> u8>(f: F) -> F {\n    f\n}\n";
    let project = Project::new(&[
        ("Cargo.toml", TWO),
        (
            "a/Cargo.toml",
            &package("a", "[dependencies]\nb = { path = \"../b\" }\n"),
        ),
        (
            "a/src/lib.rs",
            "fn show<T: std::fmt::Display>(_: T) {}\npub fn go() {\n    show(b::handler!(1));\n}\n",
        ),
        ("b/Cargo.toml", &package("b", "")),
        ("b/src/lib.rs", handler),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    assert_eq!(report.rules, ["a/src/lib.rs:3 rustc/E0277"]);
    let left = std::fs::read_to_string(project.root().join("b/src/lib.rs")).unwrap();
    assert!(left.starts_with("#[macro_export]"), "{left}");
}

#[test]
fn an_error_in_a_file_that_rasp_leaves_out_is_told() {
    for (code, file, ignored) in [
        ("mod left;\n", "a/src/left.rs", "left.rs\n"),
        (
            "#[path = \"../vendor/g.rs\"]\nmod g;\n",
            "a/vendor/g.rs",
            "",
        ),
    ] {
        let project = Project::new(&[
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"2\"\nmembers = [\"a\"]\n",
            ),
            (".ignore", ignored),
            ("a/Cargo.toml", &package("a", "")),
            ("a/src/lib.rs", code),
            (file, "#[cfg(test)]\nfn x() -> u8 {\n    \"\"\n}\n"),
        ]);
        let report = project.lint(&[]);
        assert_eq!(report.unchecked(), ["a"], "{:?}", report.failed);
        assert!(report.failed[0].contains(file), "{:?}", report.failed);
        assert_eq!(report.code, Some(2));
    }
}

#[test]
fn a_program_outside_its_package_reads_files_from_the_folder_of_the_package() {
    let shared = format!(
        "use std::fmt::Write;\n{}",
        RETURNS.replace("return 1;", "1")
    );
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\", \"bad\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "")),
        (
            "a/src/main.rs",
            "include!(\"../../shared.rs\");\nfn main() {\n    println!(\"{}\", u());\n}\n",
        ),
        ("shared.rs", &shared),
        (
            "b/Cargo.toml",
            &package(
                "b",
                "[dependencies]\nbad = { path = \"../bad\" }\n[[bin]]\nname = \"x\"\npath = \"../tools/x.rs\"\n",
            ),
        ),
        (
            "tools/x.rs",
            "include!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../shared.rs\"));\nfn main() {\n    let mut s = String::new();\n    write!(s, \"{}\", u()).unwrap();\n}\n",
        ),
        ("bad/Cargo.toml", &package("bad", "")),
        ("bad/src/lib.rs", DENIED),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    assert_eq!(report.skipped, [format!("tools/x.rs: {NOT_REACHED}")]);
    let left = std::fs::read_to_string(project.root().join("shared.rs")).unwrap();
    assert_eq!(left, shared);
}

#[test]
fn an_error_that_no_finding_shows_names_its_crate() {
    let bare = package("b", "[lib]\ncrate-type = [\"cdylib\"]\n");
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\", \"c\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "")),
        ("a/src/lib.rs", GONE),
        ("b/Cargo.toml", &bare),
        ("b/src/lib.rs", "#![no_std]\n"),
        (
            "c/Cargo.toml",
            &package("c", "[dependencies]\na = { path = \"../a\" }\n"),
        ),
        ("c/src/lib.rs", ""),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.unchecked(), ["b"], "{:?}", report.failed);
    let behind = format!("c/src/lib.rs: {NOT_REACHED}");
    assert!(report.skipped.contains(&behind), "{:?}", report.skipped);
    let alone = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        (
            "src/lib.rs",
            "#[cfg(not(test))]\ninclude!(\"x.inc\");\npub fn a() {}\n",
        ),
        ("src/x.inc", GONE),
    ]);
    let report = alone.lint(&[]);
    assert!(
        report.failed[0].starts_with("clippy could not lint Cargo.toml: src/x.inc:"),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(2));
}

#[cfg(unix)]
#[test]
fn rustup_installs_no_toolchain_unless_asked() {
    use std::os::unix::fs::PermissionsExt as _;

    let recorder = |name: &str| {
        format!(
            "#!/bin/sh\necho \"{name} ${{RUSTUP_AUTO_INSTALL-unset}}\" >> \"$SEEN\"\nexec \"$REAL_{name}\" \"$@\"\n"
        )
    };
    let gated = "[features]\nextra = []\n\n[target.'cfg(unix)'.dependencies]\nb = { path = \"b\" }\n\n[[bin]]\nname = \"gated\"\npath = \"src/gated.rs\"\nrequired-features = [\"extra\"]\n\n[workspace]\nmembers = [\"b\"]\n";
    let project = Project::of(&[
        ("Cargo.toml", package("a", gated)),
        ("src/lib.rs", String::new()),
        ("src/gated.rs", "fn main() {}\n".to_owned()),
        ("b/Cargo.toml", package("b", "")),
        ("b/src/lib.rs", String::new()),
        ("cargo.sh", recorder("CARGO")),
        ("rustc.sh", recorder("RUSTC")),
    ]);
    let root = project.root();
    let (cargo, rustc) = (root.join("cargo.sh"), root.join("rustc.sh"));
    for script in [&cargo, &rustc] {
        std::fs::set_permissions(script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let seen = root.join("seen.txt");
    let real_cargo = Path::new(env!("CARGO"));
    let real_rustc = real_cargo.with_file_name("rustc");
    let env: [(&str, &Path); 5] = [
        ("RASP_CARGO", &cargo),
        ("RUSTC", &rustc),
        ("REAL_CARGO", real_cargo),
        ("REAL_RUSTC", &real_rustc),
        ("SEEN", &seen),
    ];
    for (args, wanted) in [
        (&["src", "b"][..], "0"),
        (&["--fix", "src", "b"], "0"),
        (&["--online", "src", "b"], "unset"),
    ] {
        let report = project.lint_paths(args, &env);
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        let calls = std::fs::read_to_string(&seen).unwrap();
        for program in ["CARGO", "RUSTC"] {
            assert!(calls.contains(program), "{args:?}: {calls}");
        }
        assert!(
            calls.lines().all(|call| call.ends_with(wanted)),
            "{args:?}: {calls}"
        );
        std::fs::remove_file(&seen).unwrap();
    }
}

#[test]
fn a_rust_file_whose_fixes_are_taken_back_is_named() {
    let used = "use std::fmt::Write;\npub fn shared() -> u8 {\n    1\n}\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "")),
        (
            "a/src/main.rs",
            "include!(\"shared.rs\");\nfn main() {\n    println!(\"{}\", shared());\n}\n",
        ),
        ("a/src/shared.rs", used),
        ("b/Cargo.toml", &package("b", "")),
        (
            "b/src/main.rs",
            "include!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../a/src/shared.rs\"));\nfn main() {\n    let mut s = String::new();\n    _ = write!(s, \"{}\", shared());\n}\n",
        ),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    let read = |rel: &str| std::fs::read_to_string(project.root().join(rel)).unwrap();
    assert_eq!(read("a/src/shared.rs"), used);
    let told = "a/src/shared.rs was not fixed, because the project no longer compiled with the fixes of clippy";
    assert!(report.stderr.contains(told), "{}", report.stderr);
}

#[test]
fn a_broken_example_does_not_keep_the_library_from_being_fixed() {
    let example = format!("fn main() {{\n    let _: u8 = \"\";\n}}\n{RETURNS}");
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        ("src/lib.rs", "pub mod one;\n"),
        ("src/one.rs", RETURNS),
        ("examples/b.rs", &example),
    ]);
    let read = |rel: &str| std::fs::read_to_string(project.root().join(rel)).unwrap();
    let report = project.lint_paths(&["--fix", "."], &[]);
    let fixed = RETURNS.replace("return 1;", "1");
    assert_eq!(read("src/one.rs"), fixed, "{}", report.stderr);
    assert_eq!(read("examples/b.rs"), example);
    std::fs::write(project.root().join("src/one.rs"), RETURNS).unwrap();
    std::fs::write(
        project.root().join("src/main.rs"),
        "mod one;\nfn main() {\n    let _: u8 = \"\";\n}\n",
    )
    .unwrap();
    let report = project.lint_paths(&["--fix", "."], &[]);
    assert_eq!(read("src/one.rs"), RETURNS, "{}", report.stderr);
}

#[test]
fn a_denied_lint_with_an_error_number_does_not_stop_the_fixes_of_its_crate() {
    let unsafe_code = "/// # Safety\n/// `p` must be valid.\npub unsafe fn read(p: *const u8) -> u8 {\n    let first = *p;\n    first + *p\n}\n";
    for (attribute, rest) in [
        ("#![deny(unsafe_op_in_unsafe_fn)]\n", ""),
        ("", "\n[lints.rust]\nunsafe_op_in_unsafe_fn = \"deny\"\n"),
    ] {
        let project = Project::new(&[
            ("Cargo.toml", &package("app", rest)),
            (
                "src/lib.rs",
                &format!("{attribute}pub mod one;\n{unsafe_code}"),
            ),
            ("src/one.rs", RETURNS),
        ]);
        let report = project.lint_paths(&["."], &[]);
        assert_eq!(report.code, Some(1), "{}", report.stderr);
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert_eq!(report.findings, 3, "{:?}", report.rules);
        let report = project.lint_paths(&["--fix", "."], &[]);
        assert_eq!(report.code, Some(0), "{}", report.stderr);
        assert_eq!(report.findings, 0, "{:?}", report.rules);
        let read = |rel: &str| std::fs::read_to_string(project.root().join(rel)).unwrap();
        let lib = read("src/lib.rs");
        assert!(lib.contains("u8 { unsafe {\n"), "{lib}");
        let one = read("src/one.rs");
        assert_eq!(one, RETURNS.replace("return 1;", "1"), "{}", report.stderr);
    }
}

#[test]
fn a_finding_in_included_documentation_is_shown_with_its_crate() {
    let project = Project::new(&[
        ("Cargo.toml", &package("app", "")),
        (
            "src/lib.rs",
            "#![doc = include_str!(\"../README.md\")]\npub mod one;\n",
        ),
        ("src/one.rs", ""),
        ("README.md", "# App\n\n- one\nlazy\n  - two\n text\n"),
        (".gitignore", "generated.md\n"),
    ]);
    let found = |paths: &[&str]| {
        let report = project.lint_paths(paths, &[]);
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        report.rules
    };
    let shown = [
        "README.md:4 clippy/doc_lazy_continuation",
        "README.md:6 clippy/doc_lazy_continuation",
    ];
    assert_eq!(found(&["."]), shown);
    assert_eq!(found(&["src/lib.rs"]), shown);
    assert_eq!(found(&["src/one.rs"]), [""; 0]);
    let readme = project.root().join("README.md");
    std::fs::rename(readme, project.root().join("generated.md")).unwrap();
    std::fs::write(
        project.root().join("src/lib.rs"),
        "#![doc = include_str!(\"../generated.md\")]\npub mod one;\n",
    )
    .unwrap();
    assert_eq!(found(&["."]), [""; 0]);
}

#[test]
fn a_rust_target_that_is_not_installed_is_named_with_the_way_to_install_it() {
    let settings = "[build]\ntarget = \"x86_64-unknown-redox\"\n";
    for source in [EQUAL.to_owned(), format!("#![no_std]\n{EQUAL}")] {
        let project = Project::of(&[
            ("Cargo.toml", package("app", "")),
            (".cargo/config.toml", settings.to_owned()),
            ("src/lib.rs", source),
        ]);
        let report = project.lint(&[]);
        assert_eq!(report.rules, Vec::<String>::new());
        assert_eq!(report.code, Some(2), "{}", report.stderr);
        assert_eq!(
            report.skipped,
            ["src/lib.rs: not linted without the Rust target"]
        );
        assert!(
            report
                .stderr
                .contains("run `rustup target add x86_64-unknown-redox`"),
            "{}",
            report.stderr
        );
    }
}

#[test]
fn a_lint_level_for_an_unknown_lint_is_told() {
    let lints =
        |level: &str| format!("[lints.rust]\nunknown_lints = \"{level}\"\nnosuch = \"warn\"\n");
    for (level, code) in [("warn", 0), ("deny", 1)] {
        let project = Project::of(&[
            ("Cargo.toml", package("app", &lints(level))),
            ("src/lib.rs", "pub fn f() {}\n".to_owned()),
        ]);
        let report = project.lint(&[]);
        assert_eq!(report.rules, ["Cargo.toml:1 rustc/E0602"], "{level}");
        assert_eq!(report.code, Some(code), "{level}: {}", report.stderr);
        assert_eq!(report.skipped, Vec::<String>::new(), "{level}");
    }
}

#[test]
fn a_lint_of_cargo_for_a_manifest_is_told() {
    for (level, code) in [("warn", 0), ("deny", 1)] {
        let rest = format!(
            "[dependencies]\nb = {{ path = \"../b\" }}\n\n[lints.cargo]\nunused_dependencies = \"{level}\"\n"
        );
        let project = Project::of(&[
            (
                "Cargo.toml",
                "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n".to_owned(),
            ),
            ("a/Cargo.toml", package("a", &rest)),
            ("a/src/lib.rs", "pub fn f() {}\n".to_owned()),
            ("b/Cargo.toml", package("b", "")),
            ("b/src/lib.rs", "pub fn f() {}\n".to_owned()),
        ]);
        let report = project.lint(&[]);
        assert_eq!(
            report.rules,
            ["a/Cargo.toml:6 cargo/unused_dependencies"],
            "{level}"
        );
        assert_eq!(report.code, Some(code), "{level}: {}", report.stderr);
        assert_eq!(report.skipped, Vec::<String>::new(), "{level}");
        let report = project.lint_paths(&["b"], &[]);
        assert_eq!(report.rules, Vec::<String>::new(), "{level}");
        assert_eq!(report.code, Some(0), "{level}: {}", report.stderr);
    }
}

#[test]
fn a_dependency_that_cannot_be_chosen_is_told_with_its_cause() {
    let wants = |rest: &str| {
        let rest = format!("[dependencies]\nb = {{ path = \"../b\", {rest} }}\n");
        let project = Project::of(&[
            ("a/Cargo.toml", package("a", &rest)),
            ("a/src/lib.rs", "pub fn f() {}\n".to_owned()),
            ("b/Cargo.toml", package("b", "")),
            ("b/src/lib.rs", "pub fn f() {}\n".to_owned()),
        ]);
        project.lint_paths(&["a"], &[]).stderr
    };
    let said = wants("features = [\"fast\"]");
    assert!(
        said.contains("`b` with feature `fast` but `b` does not have"),
        "{said}"
    );
    let said = wants("version = \"7\"");
    assert!(
        said.contains("candidate versions found which didn't match: 0.1.0"),
        "{said}"
    );
}

#[test]
fn a_file_that_generated_code_only_embeds_is_not_called_checked() {
    let build = "fn main() {\n    let root = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap();\n    let out = std::env::var(\"OUT_DIR\").unwrap();\n    let file = std::path::Path::new(&root).join(\"exercises/one.rs\");\n    let name = file.to_str().unwrap().escape_default().to_string();\n    let text = [\"include_bytes ! (\\\"\", &name, \"\\\")\"].concat();\n    std::fs::write(std::path::Path::new(&out).join(\"made.rs\"), text).unwrap();\n}\n";
    let project = Project::of(&[
        ("Cargo.toml", package("app", "")),
        ("build.rs", build.to_owned()),
        (
            "src/lib.rs",
            "pub static ONE: &[u8] = include!(concat!(env!(\"OUT_DIR\"), \"/made.rs\"));\n"
                .to_owned(),
        ),
        ("exercises/one.rs", GONE.to_owned()),
    ]);
    let report = project.lint(&[]);
    assert_eq!(report.rules, Vec::<String>::new());
    assert_eq!(
        report.skipped,
        ["exercises/one.rs: only read as text by an include_str! or include_bytes!"]
    );
}

#[test]
fn a_rust_fix_stays_when_only_a_crate_below_does_not_compile_with_its_own() {
    let shared = "use std::fmt::Write;\n";
    let first = "mod one {\n    include!(\"shared.rs\");\n}\nmod two {\n    include!(\"shared.rs\");\n    pub fn f(s: &mut String) {\n        _ = write!(s, \"a\");\n    }\n}\npub use two::f;\n";
    let last = "pub fn g(s: &mut String) -> i32 {\n    a::f(s);\n    return 1;\n}\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n",
        ),
        ("a/Cargo.toml", &package("a", "")),
        ("a/src/lib.rs", first),
        ("a/src/shared.rs", shared),
        (
            "b/Cargo.toml",
            &package("b", "[dependencies]\na = { path = \"../a\" }\n"),
        ),
        ("b/src/lib.rs", last),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    let read = |rel: &str| std::fs::read_to_string(project.root().join(rel)).unwrap();
    assert_eq!(read("a/src/shared.rs"), shared, "{}", report.stderr);
    assert_eq!(
        read("b/src/lib.rs"),
        last.replace("return 1;", "1"),
        "{}",
        report.stderr
    );
}

#[test]
fn a_rust_fix_keeps_what_only_conditional_code_uses() {
    let source = "use std::collections::{BTreeMap, HashMap, HashSet};\n#[cfg(feature = \"x\")]\npub fn a(_: HashMap<u8, u8>) {}\npub fn b(_: BTreeMap<u8, u8>) -> i32 {\n    let mut one = 1;\n    #[cfg(feature = \"x\")]\n    {\n        one = 2;\n    }\n    let mut two = 2;\n    one + two\n}\n";
    let project = Project::of(&[
        ("Cargo.toml", package("app", "[features]\nx = []\n")),
        ("src/lib.rs", source.to_owned()),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    assert_eq!(
        report.rules,
        [
            "src/lib.rs:1 rustc/unused_imports",
            "src/lib.rs:5 rustc/unused_mut"
        ],
        "{}",
        report.stderr
    );
    let left = std::fs::read_to_string(project.root().join("src/lib.rs")).unwrap();
    let wanted = source.replace("mut two", "two");
    assert_eq!(left, wanted);
}

#[test]
fn a_rust_fix_keeps_an_import_that_conditional_code_uses_after_a_bracket_in_a_string() {
    let source = "use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};\n#[cfg(feature = \"x\")]\npub fn a() -> usize {\n    let close = ['}', '\\''];\n    println!(\"}}\"); // }\n    HashMap::<char, char>::new().len() + close.len()\n}\npub fn b(_: BTreeMap<u8, u8>) {}\nmacro_rules! cfg_if {\n    ($($all:tt)*) => {};\n}\ncfg_if! {\n    if #[cfg(unix)] {\n        pub fn c() {}\n    } else {\n        pub fn c(_: HashSet<u8>) {}\n    }\n}\n";
    let project = Project::of(&[
        ("Cargo.toml", package("app", "[features]\nx = []\n")),
        ("src/lib.rs", source.to_owned()),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    let left = std::fs::read_to_string(project.root().join("src/lib.rs")).unwrap();
    assert_eq!(left, source, "{}", report.stderr);
    let without = "use std::collections::{BTreeMap, VecDeque};\npub fn b(_: BTreeMap<u8, u8>) {}\n";
    std::fs::write(project.root().join("src/lib.rs"), without).unwrap();
    let report = project.lint_paths(&["--fix", "."], &[]);
    let left = std::fs::read_to_string(project.root().join("src/lib.rs")).unwrap();
    let wanted = "use std::collections::BTreeMap;\npub fn b(_: BTreeMap<u8, u8>) {}\n";
    assert_eq!(left, wanted, "{}", report.stderr);
}

#[test]
fn a_rust_fix_keeps_the_imports_of_a_file_with_a_conditional_module_in_another() {
    let source = "use std::collections::HashMap;\n#[cfg(feature = \"x\")]\npub mod far;\n";
    let project = Project::of(&[
        ("Cargo.toml", package("app", "[features]\nx = []\n")),
        ("src/lib.rs", source.to_owned()),
        (
            "src/far.rs",
            "pub fn a(_: super::HashMap<u8, u8>) {}\n".to_owned(),
        ),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    let left = std::fs::read_to_string(project.root().join("src/lib.rs")).unwrap();
    assert_eq!(left, source, "{}", report.stderr);
    assert_eq!(report.rules, ["src/lib.rs:1 rustc/unused_imports"]);
}

#[test]
fn a_rust_fix_keeps_a_trait_whose_methods_only_conditional_code_calls() {
    let source = "use std::collections::HashMap;\nuse std::fmt::Write;\nuse std::io::Read as _;\n#[cfg(feature = \"x\")]\npub fn a(s: &mut String, mut f: std::fs::File) {\n    s.write_str(\"a\").unwrap();\n    f.read_to_string(s).unwrap();\n}\n";
    let project = Project::of(&[
        ("Cargo.toml", package("app", "[features]\nx = []\n")),
        ("src/lib.rs", source.to_owned()),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    let left = std::fs::read_to_string(project.root().join("src/lib.rs")).unwrap();
    let wanted = source.replace("use std::collections::HashMap;\n", "");
    assert_eq!(left, wanted, "{}", report.stderr);
    assert_eq!(
        report.rules,
        [
            "src/lib.rs:1 rustc/unused_imports",
            "src/lib.rs:2 rustc/unused_imports"
        ]
    );
}

#[test]
fn a_rust_fix_keeps_an_import_that_a_file_for_another_system_reaches() {
    let source = "mod os;\npub(crate) use std::collections::HashMap;\nuse std::collections::HashSet;\npub use os::k;\n";
    let project = Project::of(&[
        ("Cargo.toml", package("app", "[features]\nx = []\n")),
        ("src/lib.rs", source.to_owned()),
        (
            "src/os/mod.rs",
            "#[cfg(feature = \"x\")]\npub mod far;\npub fn k() {}\n".to_owned(),
        ),
        (
            "src/os/far.rs",
            "pub fn a(_: crate::HashMap<u8, u8>) {}\n".to_owned(),
        ),
    ]);
    let report = project.lint_paths(&["--fix", "."], &[]);
    let left = std::fs::read_to_string(project.root().join("src/lib.rs")).unwrap();
    let wanted = source.replace("use std::collections::HashSet;\n", "");
    assert_eq!(left, wanted, "{}", report.stderr);
    assert_eq!(report.rules, ["src/lib.rs:2 rustc/unused_imports"]);
}

const RETURNS_ONE: &str = "pub fn one() -> u8 {\n    return 1;\n}\n";
const RETURNED_ONE: &str = "pub fn one() -> u8 {\n    1\n}\n";

fn good_and_stuck() -> Project {
    Project::new(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"good\", \"stuck\"]\nresolver = \"2\"\n",
        ),
        ("good/Cargo.toml", &package("good", "")),
        ("good/src/lib.rs", RETURNS_ONE),
        ("stuck/Cargo.toml", &package("stuck", "")),
        (
            "stuck/build.rs",
            "fn main() {\n    std::process::exit(1);\n}\n",
        ),
        ("stuck/src/lib.rs", "pub fn two() {}\n"),
    ])
}

#[test]
fn a_crate_that_never_built_does_not_take_back_the_fixes_of_another() {
    for path in ["good", "."] {
        let project = good_and_stuck();
        let report = project.lint_paths(&["--fix", path], &[]);
        let text = std::fs::read_to_string(project.root().join("good/src/lib.rs")).unwrap();
        assert_eq!(text, RETURNED_ONE, "{path}: {}", report.stderr);
        let told = report.failed.iter().any(|told| told.contains("stuck"));
        assert_eq!(told, path == ".", "{path}: {:?}", report.failed);
        let code = if told { 2 } else { 0 };
        assert_eq!(report.code, Some(code), "{path}: {}", report.stderr);
    }
}

#[cfg(unix)]
#[test]
fn a_fix_is_taken_back_when_clippy_stops_checking_its_crate() {
    use std::os::unix::fs::PermissionsExt as _;

    let project = good_and_stuck();
    let tools = tempfile::tempdir().unwrap();
    let cargo = tools.path().join("cargo.sh");
    let runs = tools.path().join("runs");
    let script = format!(
        "#!/bin/sh\ncase \" $* \" in *\" clippy \"*) ;; *) exec cargo \"$@\" ;; esac\necho >> '{0}'\n[ \"$(wc -l < '{0}')\" -eq 2 ] && exit 101\nexec cargo \"$@\"\n",
        runs.display()
    );
    std::fs::write(&cargo, script).unwrap();
    std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
    let report = project.lint_paths(&["--fix", "."], &[("RASP_CARGO", &cargo)]);
    let text = std::fs::read_to_string(project.root().join("good/src/lib.rs")).unwrap();
    assert_eq!(text, RETURNS_ONE, "{}", report.stderr);
    assert!(
        report
            .rules
            .iter()
            .any(|rule| rule.ends_with("needless_return")),
        "{:?}",
        report.rules
    );
    assert_ne!(report.code, Some(0), "{}", report.stderr);
}

fn sums_of(project: &Project) -> Vec<String> {
    let report = project.lint_paths(&["."], &[]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    report.rules
}

#[test]
fn clippy_settings_that_come_after_the_first_run_are_read() {
    let sum = "pub fn sum(a: u8, b: u8, c: u8) -> u8 {\n    a + b + c\n}\n";
    let project = Project::of(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n".to_owned(),
        ),
        ("a/Cargo.toml", package("a", "")),
        ("a/build.rs", "fn main() {}\n".to_owned()),
        ("a/src/lib.rs", sum.to_owned()),
        ("b/Cargo.toml", package("b", "")),
        ("b/src/lib.rs", sum.to_owned()),
    ]);
    let write = |name: &str, most: u8| {
        let text = format!("too-many-arguments-threshold = {most}\n");
        std::fs::write(project.root().join(name), text).unwrap();
    };
    let remove = |name: &str| std::fs::remove_file(project.root().join(name)).unwrap();
    let in_a = "a/src/lib.rs:1 clippy/too_many_arguments";
    let in_b = "b/src/lib.rs:1 clippy/too_many_arguments";
    assert_eq!(sums_of(&project), [""; 0]);
    write("clippy.toml", 2);
    assert_eq!(sums_of(&project), [in_a, in_b]);
    assert_eq!(sums_of(&project), [in_a, in_b]);
    write("a/.clippy.toml", 5);
    assert_eq!(sums_of(&project), [in_b]);
    write("clippy.toml", 4);
    assert_eq!(sums_of(&project), [""; 0]);
    remove("a/.clippy.toml");
    write("clippy.toml", 2);
    assert_eq!(sums_of(&project), [in_a, in_b]);
    remove("clippy.toml");
    assert_eq!(sums_of(&project), [""; 0]);
    std::fs::write(project.root().join(".clippy.toml"), "no-such-setting = 1\n").unwrap();
    let broken = project.lint_paths(&["."], &[]);
    assert_eq!(broken.rules, [".clippy.toml:1 rustc/rustc"]);
    assert_eq!(broken.code, Some(2), "{:?}", broken.failed);
}

#[cfg(unix)]
#[test]
fn a_rust_file_that_was_replaced_by_one_with_an_older_time_is_read_again() {
    const USER: &str = "pub use a::own::one as first;\n";
    let members = "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n";
    let user = package("b", "[dependencies]\na = { path = \"../a\" }\n");
    let project = Project::of(&[
        ("Cargo.toml", members.to_owned()),
        ("a/Cargo.toml", package("a", "")),
        ("a/src/lib.rs", "pub mod own;\n".to_owned()),
        ("a/src/own.rs", ONE.to_owned()),
        ("b/Cargo.toml", user),
        ("b/src/lib.rs", USER.to_owned()),
    ]);
    let hour = std::time::Duration::from_secs(3600);
    let write = |name: &str, text: &str| {
        let path = project.root().join(name);
        std::fs::write(&path, text).unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(std::time::SystemTime::now() - hour)
            .unwrap();
    };
    assert_eq!(project.lint(&[]).code, Some(0));
    for _ in 0..2 {
        write("a/src/own.rs", BROKEN);
        let report = project.lint(&[]);
        assert_eq!(report.rules, ["a/src/own.rs:2 rustc/E0308"]);
        assert_eq!(report.code, Some(1), "{:?}", report.failed);
        write("a/src/own.rs", ONE);
        let report = project.lint(&[]);
        assert!(report.rules.is_empty(), "{:?}", report.rules);
        assert_eq!(report.code, Some(0), "{:?}", report.failed);
        write("b/src/lib.rs", &format!("{EQUAL}{USER}"));
        let report = project.lint(&[]);
        assert_eq!(report.rules, ["b/src/lib.rs:2 clippy/eq_op"]);
        write("b/src/lib.rs", USER);
        assert_eq!(project.lint(&[]).code, Some(0));
    }
}

#[cfg(unix)]
#[test]
fn clippy_runs_once_when_its_settings_are_known() {
    use std::os::unix::fs::PermissionsExt as _;

    let project = Project::of(&[
        ("Cargo.toml", package("a", "")),
        ("build.rs", "fn main() {}\n".to_owned()),
        (
            "clippy.toml",
            "too-many-arguments-threshold = 2\n".to_owned(),
        ),
        ("src/lib.rs", "pub fn f() {}\n".to_owned()),
        ("src/main.rs", "fn main() {}\n".to_owned()),
        ("tests/t.rs", "#[test]\nfn t() {}\n".to_owned()),
    ]);
    let log = project.dir.path().join("log");
    let cargo = project.dir.path().join("cargo");
    let text = format!(
        "#!/bin/sh\necho \"$1\" >> '{}'\nexec cargo \"$@\"\n",
        log.display()
    );
    std::fs::write(&cargo, text).unwrap();
    std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
    for _ in 0..2 {
        let report = project.lint(&[("RASP_CARGO", &cargo)]);
        assert_eq!(report.code, Some(0), "{:?} {}", report.rules, report.stderr);
    }
    let log = std::fs::read_to_string(log).unwrap();
    assert_eq!(log.matches("clippy").count(), 2, "{log}");
}
