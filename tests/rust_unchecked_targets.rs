use std::path::{Path, PathBuf};
use std::process::Command;

struct Linted {
    code: Option<i32>,
    complete: bool,
    found: Vec<(String, String, u64)>,
    stderr: String,
}

impl Linted {
    fn has(&self, rule: &str, path: &str) -> bool {
        self.found
            .iter()
            .any(|(at, found, _)| at == path && found == rule)
    }

    fn shown(&self) -> String {
        format!(
            "exit {:?}, complete {}, {:?}\n{}",
            self.code, self.complete, self.found, self.stderr
        )
    }
}

fn clippy_is_installed() -> bool {
    let found = Command::new("cargo")
        .args(["clippy", "--version"])
        .output()
        .is_ok_and(|output| output.status.success());
    assert!(
        found || std::env::var_os("CI").is_none(),
        "cargo clippy must be installed in CI"
    );
    found
}

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .status()
            .unwrap()
            .success()
    );
    for (rel, text) in files {
        write(&root, rel, text);
    }
    write(&root, ".gitignore", "target\n");
    (dir, root)
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["lint", "--output-format", "json"])
        .args(args)
        .current_dir(root)
        .env("CARGO_BUILD_JOBS", "2")
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("GITHUB_ACTIONS");
    command
}

fn lint(root: &Path, args: &[&str]) -> Linted {
    run(command(root, args))
}

fn run(mut command: Command) -> Linted {
    let output = command.output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}: {stderr}"));
    Linted {
        code: output.status.code(),
        complete: value["summary"]["complete"].as_bool().unwrap(),
        found: value["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                (
                    item["path"].as_str().unwrap().to_owned(),
                    item["rule"].as_str().unwrap().to_owned(),
                    item["line"].as_u64().unwrap(),
                )
            })
            .collect(),
        stderr,
    }
}

const APP: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

const DENIED: &str = "#![deny(clippy::needless_return)]\npub fn one() -> i32 {\n    return 1;\n}\n";

const RETURNS: &str = "pub fn one() -> i32 {\n    return 1;\n}\n";

const MISTYPED_MAIN: &str =
    "fn main() {\n    let count: i32 = \"one\";\n    println!(\"{count}\");\n}\n";

const NO_BUILD: &str = "fn main() {\n    panic!(\"no\");\n}\n";

#[test]
fn a_denied_lint_does_not_keep_the_other_targets_from_being_checked() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        ("src/lib.rs", DENIED),
        ("src/main.rs", MISTYPED_MAIN),
        (
            "tests/api.rs",
            "#[test]\nfn one() {\n    let all = vec![app::one()];\n    assert!(all.len() == 0);\n}\n",
        ),
    ]);
    for _ in 0..2 {
        let all = lint(&root, &["."]);
        assert!(
            all.has("clippy/needless_return", "src/lib.rs"),
            "{}",
            all.shown()
        );
        assert!(all.has("rustc/E0308", "src/main.rs"), "{}", all.shown());
        assert!(
            all.has("clippy/len_zero", "tests/api.rs"),
            "{}",
            all.shown()
        );
        assert_eq!((all.code, all.complete), (Some(1), true), "{}", all.shown());
    }
    write(
        &root,
        "rasp.toml",
        "[rules]\n\"clippy/needless_return\" = \"off\"\n",
    );
    let quiet = lint(&root, &["."]);
    assert!(quiet.has("rustc/E0308", "src/main.rs"), "{}", quiet.shown());
    assert_eq!(quiet.code, Some(1), "{}", quiet.shown());
}

#[test]
fn a_denied_lint_does_not_hide_the_crates_that_depend_on_it() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"app\", \"base\"]\nresolver = \"3\"\n",
        ),
        (
            "app/Cargo.toml",
            &format!("{APP}\n[dependencies]\nbase = {{ path = \"../base\" }}\n"),
        ),
        (
            "app/src/lib.rs",
            "pub fn two() -> i32 {\n    return base::one();\n}\n",
        ),
        ("base/Cargo.toml", &APP.replace("app", "base")),
        ("base/src/lib.rs", DENIED),
    ]);
    let all = lint(&root, &["."]);
    assert!(
        all.has("clippy/needless_return", "app/src/lib.rs"),
        "{}",
        all.shown()
    );
    assert!(
        all.has("clippy/needless_return", "base/src/lib.rs"),
        "{}",
        all.shown()
    );
    assert_eq!((all.code, all.complete), (Some(1), true), "{}", all.shown());
    let clippy = Command::new("cargo")
        .args(["clippy", "--workspace", "--all-targets"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(
        !clippy.status.success(),
        "cargo clippy still stops at the denied lint after rasp went past it"
    );
}

#[test]
fn a_target_with_features_that_are_on_is_checked_or_reported() {
    if !clippy_is_installed() {
        return;
    }
    let manifest = |build: &str| {
        format!(
            "{APP}{build}\n[features]\ndefault = [\"cli\"]\ncli = [\"dep:base\"]\nextra = []\noff = []\n\n[dependencies]\nbase = {{ path = \"base\", optional = true }}\n\n[[bin]]\nname = \"tool\"\npath = \"tool/main.rs\"\nrequired-features = [\"cli\"]\n\n[[bin]]\nname = \"unused\"\npath = \"unused/main.rs\"\nrequired-features = [\"off\"]\n"
        )
    };
    let (_dir, root) = project(&[
        ("Cargo.toml", &manifest("")),
        ("src/lib.rs", DENIED),
        ("tool/main.rs", MISTYPED_MAIN),
        ("unused/main.rs", "fn main() {}\n"),
        ("base/Cargo.toml", &APP.replace("app", "base")),
        ("base/src/lib.rs", ""),
    ]);
    let tool = lint(&root, &["tool/main.rs"]);
    assert!(tool.has("rustc/E0308", "tool/main.rs"), "{}", tool.shown());
    assert_eq!(tool.code, Some(1), "{}", tool.shown());
    let unused = lint(&root, &["unused/main.rs"]);
    assert_eq!(unused.code, Some(0), "{}", unused.shown());

    write(
        &root,
        "src/lib.rs",
        "pub fn one() -> i32 {\n    \"one\"\n}\n",
    );
    let tool = lint(&root, &["tool/main.rs"]);
    assert_eq!(
        (tool.code, tool.complete),
        (Some(2), false),
        "{}",
        tool.shown()
    );
    assert!(
        tool.stderr
            .contains("clippy could not lint Cargo.toml: src/lib.rs:2: mismatched types"),
        "{}",
        tool.shown()
    );
    let unused = lint(&root, &["unused/main.rs"]);
    assert_eq!(unused.code, Some(0), "{}", unused.shown());
    assert!(!root.join("Cargo.lock").exists());
}

#[test]
fn a_type_error_in_one_target_does_not_blame_the_files_of_another() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        ("src/lib.rs", "pub mod a;\npub mod tested;\n"),
        ("src/a.rs", RETURNS),
        (
            "src/tested.rs",
            "pub fn one() {}\n\n#[cfg(test)]\nmod tests {}\n",
        ),
        ("src/main.rs", MISTYPED_MAIN),
        ("tests/common/mod.rs", RETURNS),
        (
            "tests/fine.rs",
            "mod common;\n#[test]\nfn one() {\n    assert_eq!(common::one(), 1);\n}\n",
        ),
        (
            "tests/broken.rs",
            "mod common;\n#[test]\nfn one() {\n    assert_eq!(common::one(), \"1\");\n}\n",
        ),
    ]);
    for checked in ["src/a.rs", "tests/common/mod.rs"] {
        let one = lint(&root, &[checked]);
        assert!(
            one.has("clippy/needless_return", checked),
            "{}",
            one.shown()
        );
        assert_eq!((one.code, one.complete), (Some(0), true), "{}", one.shown());
    }
    let tested = lint(&root, &["src/tested.rs"]);
    assert_eq!(tested.code, Some(0), "{}", tested.shown());
    write(
        &root,
        "src/lib.rs",
        "pub mod a;\npub mod tested;\n#[cfg(test)]\nfn one() -> i32 {\n    \"one\"\n}\n",
    );
    let plain = lint(&root, &["src/a.rs"]);
    assert_eq!(plain.code, Some(0), "{}", plain.shown());
    let tested = lint(&root, &["src/tested.rs"]);
    assert_eq!(
        (tested.code, tested.complete),
        (Some(2), false),
        "its tests were not checked: {}",
        tested.shown()
    );
    let main = lint(&root, &["src/main.rs"]);
    assert!(main.has("rustc/E0308", "src/main.rs"), "{}", main.shown());
}

#[test]
fn a_file_beside_the_crate_is_reported_under_its_own_path() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        ("one/Cargo.toml", &APP.replace("app", "one")),
        (
            "one/src/lib.rs",
            "#[path = \"../../shared.rs\"]\npub mod shared;\n#[path = \"../beside one.rs\"]\npub mod beside;\n",
        ),
        (
            "one/src/main.rs",
            "#[path = \"../../shared.rs\"]\nmod shared;\nfn main() {\n    println!(\"{}\", shared::one());\n}\n",
        ),
        ("one/beside one.rs", RETURNS),
        ("shared.rs", RETURNS),
    ]);
    let all = lint(&root, &["."]);
    let returns: Vec<&str> = all
        .found
        .iter()
        .filter(|(_, rule, _)| rule == "clippy/needless_return")
        .map(|(path, _, _)| path.as_str())
        .collect();
    assert_eq!(
        returns,
        ["one/beside one.rs", "shared.rs"],
        "{}",
        all.shown()
    );
    let fixed = lint(&root, &["--fix", "."]);
    assert_eq!(fixed.found, [], "{}", fixed.shown());
    for rel in ["one/beside one.rs", "shared.rs"] {
        let text = std::fs::read_to_string(root.join(rel)).unwrap();
        assert_eq!(text, RETURNS.replace("return 1;", "1"), "{rel}");
    }
}

#[test]
fn a_template_leaves_the_lint_incomplete_and_does_not_fail_it() {
    if !clippy_is_installed() {
        return;
    }
    let placeholder = APP.replace("app", "{{project-name}}");
    let (_dir, root) = project(&[
        ("placeholder/Cargo.toml", &placeholder),
        ("placeholder/src/main.rs", "fn main() {}\n"),
        ("real/Cargo.toml", &APP.replace("app", "real")),
        ("real/src/lib.rs", RETURNS),
    ]);
    let all = lint(&root, &["."]);
    assert_eq!(all.code, Some(0), "{}", all.shown());
    assert!(!all.complete, "{}", all.shown());
    assert!(
        all.stderr
            .contains("clippy could not lint placeholder/Cargo.toml"),
        "{}",
        all.shown()
    );
    assert!(
        all.has("clippy/needless_return", "real/src/lib.rs"),
        "{}",
        all.shown()
    );
    let named = lint(&root, &["placeholder/src/main.rs"]);
    assert_eq!(named.code, Some(2), "{}", named.shown());
}

#[test]
fn an_error_that_stops_clippy_leaves_the_lint_incomplete_at_any_level() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        ("src/lib.rs", MISTYPED_MAIN),
        ("src/main.rs", MISTYPED_MAIN),
    ]);
    for level in ["off", "warn"] {
        write(
            &root,
            "rasp.toml",
            &format!("[rules]\n\"rustc/E0308\" = \"{level}\"\n"),
        );
        let all = lint(&root, &["."]);
        assert_eq!(all.found.is_empty(), level == "off", "{}", all.shown());
        assert!(!all.complete, "{}", all.shown());
        assert!(all.stderr.contains("src/lib.rs"), "{}", all.shown());
    }
    write(
        &root,
        "rasp.toml",
        "[rules]\n\"cargo/lockfile\" = \"off\"\n",
    );
    write(
        &root,
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"other\"\nversion = \"0.1.0\"\n",
    );
    let stale = lint(&root, &["."]);
    assert!(!stale.complete, "{}", stale.shown());
}

#[test]
fn a_blocked_target_is_named_beside_the_errors_of_another() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"app\", \"stuck\"]\nresolver = \"3\"\n",
        ),
        (
            "app/Cargo.toml",
            &format!("{APP}\n[dev-dependencies]\nstuck = {{ path = \"../stuck\" }}\n"),
        ),
        ("app/src/lib.rs", DENIED),
        ("app/src/main.rs", MISTYPED_MAIN),
        ("app/tests/api.rs", ""),
        ("stuck/Cargo.toml", &APP.replace("app", "stuck")),
        ("stuck/build.rs", NO_BUILD),
        ("stuck/src/lib.rs", ""),
    ]);
    let all = lint(&root, &["app"]);
    assert!(all.has("rustc/E0308", "app/src/main.rs"), "{}", all.shown());
    assert!(!all.complete, "{}", all.shown());
    assert!(
        all.stderr
            .contains("clippy could not lint app/Cargo.toml: failed to run custom build"),
        "{}",
        all.shown()
    );
    let api = lint(&root, &["app/tests/api.rs"]);
    assert_eq!(api.code, Some(2), "{}", api.shown());
}

#[test]
fn colored_cargo_output_changes_nothing() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        ("build.rs", NO_BUILD),
        ("src/lib.rs", RETURNS),
    ]);
    let mut colored = command(&root, &["src/lib.rs"]);
    _ = colored.env("CARGO_TERM_COLOR", "always");
    let colored = run(colored);
    assert_eq!(colored.code, Some(2), "{}", colored.shown());
    assert!(
        colored
            .stderr
            .contains("clippy could not lint Cargo.toml: failed to run custom build"),
        "{}",
        colored.shown()
    );
    assert!(!colored.stderr.contains('\u{1b}'), "{}", colored.shown());
}

#[cfg(unix)]
#[test]
fn a_fix_in_a_target_the_next_run_never_reached_is_taken_back() {
    use std::os::unix::fs::PermissionsExt as _;

    if !clippy_is_installed() {
        return;
    }
    let main =
        "fn main() {\n    println!(\"{}\", one());\n}\n\nfn one() -> i32 {\n    return 1;\n}\n";
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            &format!(
                "{APP}\n[features]\ndefault = [\"cli\"]\ncli = []\n\n[[bin]]\nname = \"tool\"\npath = \"tool/main.rs\"\nrequired-features = [\"cli\"]\n"
            ),
        ),
        ("src/lib.rs", "pub fn one() {}\n"),
        ("tool/main.rs", main),
    ]);
    let tools = tempfile::tempdir().unwrap();
    let cargo = tools.path().join("cargo");
    std::fs::write(
        &cargo,
        "#!/bin/sh\nif [ \"$1\" = clippy ] && ! grep -q return tool/main.rs; then\ncargo clippy --lib --offline --message-format=json\ncargo clippy --lib --offline --message-format=json --profile test\nexit 1\nfi\nexec cargo \"$@\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut dies = command(&root, &["--fix", "."]);
    _ = dies.env("RASP_CARGO", &cargo);
    let dies = run(dies);
    let read = || std::fs::read_to_string(root.join("tool/main.rs")).unwrap();
    assert_eq!(read(), main, "{}", dies.shown());
    let fixed = lint(&root, &["--fix", "."]);
    assert_eq!(read(), main.replace("return 1;", "1"), "{}", fixed.shown());
}

#[test]
fn a_whole_chain_of_crates_with_denied_lints_is_checked_and_fixed_in_one_run() {
    if !clippy_is_installed() {
        return;
    }
    let member = |name: &str, more: &str| {
        format!(
            "{}\n[lints]\nworkspace = true\n{more}",
            APP.replace("app", name)
        )
    };
    let windows = "\u{feff}pm::make!{}\r\n// h\u{e9}llo \u{1f600}\r\npub fn none(all: &[i32]) -> bool {\r\n    /* \u{1f600} */ return all.len() == 0;\r\n}\r\npub fn last() -> i32 { made() }";
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"a b\", \"pm\", \"app\"]\nresolver = \"3\"\n\n[workspace.lints.clippy]\nneedless_return = \"deny\"\nlen_zero = \"forbid\"\n",
        ),
        (
            "pm/Cargo.toml",
            &member("pm", "\n[lib]\nproc-macro = true\n"),
        ),
        (
            "pm/src/lib.rs",
            "use proc_macro::TokenStream;\n#[proc_macro]\npub fn make(_: TokenStream) -> TokenStream {\n    return \"pub fn made() -> i32 { return 1; }\".parse().unwrap();\n}\n",
        ),
        (
            "a b/Cargo.toml",
            &member("ab", "\n[dependencies]\npm = { path = \"../pm\" }\n"),
        ),
        ("a b/src/lib.rs", windows),
        (
            "app/Cargo.toml",
            &member("app", "\n[dependencies]\nab = { path = \"../a b\" }\n"),
        ),
        (
            "app/src/main.rs",
            "mod deep;\nfn main() {\n    println!(\"{}{}\", ab::none(&[]), deep::one());\n}\n",
        ),
        ("app/src/deep/mod.rs", "mod inner;\npub use inner::one;\n"),
        ("app/src/deep/inner.rs", RETURNS),
    ]);
    let all = lint(&root, &["."]);
    let found: Vec<(&str, &str)> = all
        .found
        .iter()
        .map(|(path, rule, _)| (path.as_str(), rule.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            ("a b/src/lib.rs", "clippy/needless_return"),
            ("a b/src/lib.rs", "clippy/len_zero"),
            ("app/src/deep/inner.rs", "clippy/needless_return"),
            ("pm/src/lib.rs", "clippy/needless_return"),
        ],
        "{}",
        all.shown()
    );
    assert!(all.complete, "{}", all.shown());
    let fixed = lint(&root, &["--fix", "."]);
    assert_eq!(
        (&fixed.found[..], fixed.code),
        (&[][..], Some(0)),
        "{}",
        fixed.shown()
    );
    assert_eq!(
        std::fs::read_to_string(root.join("a b/src/lib.rs")).unwrap(),
        windows.replace("return all.len() == 0;", "all.is_empty()")
    );
    let again = lint(&root, &["--fix", "."]);
    assert_eq!(again.code, Some(0), "{}", again.shown());
}

#[test]
fn a_finding_inside_a_macro_of_the_standard_library_is_reported_where_it_is_used() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        (
            "src/lib.rs",
            "pub fn one(all: bool) {\n    let _number = if all {\n        1\n    } else {\n        let number: i32 = panic!(\"no\");\n        number\n    };\n}\n",
        ),
    ]);
    let all = lint(&root, &["."]);
    assert!(
        all.found.contains(&(
            "src/lib.rs".to_owned(),
            "clippy/diverging_sub_expression".to_owned(),
            5
        )),
        "{}",
        all.shown()
    );
}

#[test]
fn an_endless_constant_stops_as_it_does_in_clippy() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        (
            "src/lib.rs",
            "pub const SLOW: u64 = {\n    let mut x: u64 = 0;\n    while x < 1_000_000_000_000 {\n        x += 1;\n    }\n    x\n};\n",
        ),
        (
            "src/main.rs",
            "fn main() {\n    println!(\"{}\", app::SLOW);\n}\n",
        ),
    ]);
    let started = std::time::Instant::now();
    let all = lint(&root, &["."]);
    assert!(
        all.has("rustc/long_running_const_eval", "src/lib.rs"),
        "{}",
        all.shown()
    );
    assert!(started.elapsed().as_secs() < 100);
}

#[test]
fn a_macro_that_asks_cargo_about_the_project_works_past_a_denied_lint() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"app\", \"asks\", \"denied\"]\nresolver = \"3\"\n",
        ),
        ("denied/Cargo.toml", &APP.replace("app", "denied")),
        ("denied/src/lib.rs", DENIED),
        (
            "asks/Cargo.toml",
            &format!("{}\n[lib]\nproc-macro = true\n", APP.replace("app", "asks")),
        ),
        (
            "asks/src/lib.rs",
            "use proc_macro::TokenStream;\n#[proc_macro]\npub fn ask(_: TokenStream) -> TokenStream {\n    let output = std::process::Command::new(std::env::var_os(\"CARGO\").unwrap())\n        .args([\"metadata\", \"--offline\", \"--format-version\", \"1\", \"--filter-platform\", \"x86_64-unknown-linux-gnu\"])\n        .output()\n        .unwrap();\n    assert!(output.status.success());\n    TokenStream::new()\n}\n",
        ),
        (
            "app/Cargo.toml",
            &format!(
                "{APP}\n[dependencies]\nasks = {{ path = \"../asks\" }}\ndenied = {{ path = \"../denied\" }}\n"
            ),
        ),
        ("app/src/lib.rs", &format!("asks::ask!();\n{RETURNS}")),
    ]);
    let all = lint(&root, &["."]);
    assert!(
        !all.found.iter().any(|(_, rule, _)| rule == "rustc/rustc"),
        "{}",
        all.shown()
    );
    assert!(
        all.has("clippy/needless_return", "app/src/lib.rs"),
        "{}",
        all.shown()
    );
    assert!(all.complete, "{}", all.shown());
}

#[cfg(unix)]
#[test]
fn a_crash_of_clippy_after_a_denied_lint_is_no_complete_check() {
    use std::os::unix::fs::PermissionsExt as _;

    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[("Cargo.toml", APP), ("src/lib.rs", DENIED)]);
    let real = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join("clippy-driver"))
        .find(|path| path.is_file())
        .unwrap();
    let tools = tempfile::tempdir().unwrap();
    let driver = tools.path().join("clippy-driver");
    std::fs::write(
        &driver,
        format!(
            "#!/bin/sh\ncase \"$*\" in *src/lib.rs*) \"{0}\" \"$@\"; kill -SEGV $$ ;; esac\nexec \"{0}\" \"$@\"\n",
            real.display()
        ),
    )
    .unwrap();
    let cargo = tools.path().join("cargo");
    std::fs::write(
        &cargo,
        format!(
            "#!/bin/sh\nif [ \"$1\" = clippy ]; then\nshift\nRUSTC_WORKSPACE_WRAPPER={} exec cargo check \"$@\"\nfi\nexec cargo \"$@\"\n",
            driver.display()
        ),
    )
    .unwrap();
    for tool in [&driver, &cargo] {
        std::fs::set_permissions(tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut crashes = command(&root, &["."]);
    _ = crashes
        .env("RASP_CARGO", &cargo)
        .env_remove("RUSTC_WRAPPER")
        .env_remove("RUSTC_WORKSPACE_WRAPPER");
    let crashes = run(crashes);
    assert!(
        crashes.has("clippy/needless_return", "src/lib.rs"),
        "{}",
        crashes.shown()
    );
    assert!(!crashes.complete, "{}", crashes.shown());
}

#[cfg(unix)]
#[test]
fn files_compiled_through_a_symlink_are_checked() {
    use std::os::unix::fs::symlink;

    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        ("src/lib.rs", "pub mod sub;\n"),
        ("real/mod.rs", "pub mod deep;\n"),
        ("real/deep.rs", RETURNS),
    ]);
    symlink("../real", root.join("src/sub")).unwrap();
    let module = lint(&root, &["."]);
    assert!(
        module.has("clippy/needless_return", "real/deep.rs"),
        "{}",
        module.shown()
    );
    assert_eq!(module.code, Some(0), "{}", module.shown());
    assert!(!module.stderr.contains("real/"), "{}", module.shown());

    write(&root, "src/bin/broken.rs", MISTYPED_MAIN);
    let broken = lint(&root, &["real"]);
    assert_eq!(broken.code, Some(0), "{}", broken.shown());
    assert!(broken.complete, "{}", broken.shown());

    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        ("code/lib.rs", "pub mod one;\n"),
        ("code/one.rs", RETURNS),
    ]);
    symlink("code", root.join("src")).unwrap();
    let sources = lint(&root, &["."]);
    assert_eq!(sources.code, Some(0), "{}", sources.shown());
    assert!(!sources.stderr.contains("code/"), "{}", sources.shown());
}

#[test]
fn a_member_outside_the_workspace_folder_is_checked_whole() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "main/Cargo.toml",
            "[workspace]\nmembers = [\"../other\"]\nresolver = \"3\"\n",
        ),
        (
            "other/Cargo.toml",
            &APP.replace("[package]\n", "[package]\nworkspace = \"../main\"\n"),
        ),
        ("other/src/lib.rs", "pub mod one;\n"),
        ("other/src/one.rs", RETURNS),
        ("other/src/bin/broken.rs", MISTYPED_MAIN),
    ]);
    let one = lint(&root, &["other/src/one.rs"]);
    assert!(
        one.has("clippy/needless_return", "other/src/one.rs"),
        "{}",
        one.shown()
    );
    assert_eq!(one.code, Some(0), "{}", one.shown());
    assert!(one.complete, "{}", one.shown());
}

#[test]
fn files_that_no_target_includes_are_named() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            &format!(
                "{APP}\n[features]\nextra = []\n\n[[bin]]\nname = \"tool\"\npath = \"tool/main.rs\"\nrequired-features = [\"extra\"]\n\n[[test]]\nname = \"slow\"\npath = \"tests/slow.rs\"\ntest = false\n"
            ),
        ),
        (
            "src/lib.rs",
            "#[cfg(feature = \"extra\")]\npub mod extra;\npub mod one;\n",
        ),
        ("src/one.rs", RETURNS),
        ("src/extra.rs", RETURNS),
        ("src/forgotten.rs", RETURNS),
        ("tests/slow.rs", ""),
        ("tool/main.rs", "fn main() {}\n"),
    ]);
    let all = lint(&root, &["."]);
    assert!(
        all.stderr.contains(
            "warning: clippy did not check 4 Rust files, such as src/extra.rs: no target includes them"
        ),
        "{}",
        all.shown()
    );
    assert_eq!((all.code, all.complete), (Some(0), true), "{}", all.shown());
    let one = lint(&root, &["src/forgotten.rs"]);
    assert!(
        one.stderr
            .contains("warning: clippy did not check src/forgotten.rs: no target includes it"),
        "{}",
        one.shown()
    );
    assert_eq!(lint(&root, &["src/one.rs"]).stderr, "");
}

#[test]
fn a_finding_in_included_documentation_is_shown_with_its_crate() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        (
            "src/lib.rs",
            "#![doc = include_str!(\"../README.md\")]\npub mod one;\n",
        ),
        ("src/one.rs", ""),
        ("README.md", "# App\n\n- one\nlazy\n  - two\n text\n"),
    ]);
    let all = lint(&root, &["."]);
    assert!(
        all.found
            .iter()
            .any(|(path, rule, _)| path == "README.md" && rule.starts_with("clippy/")),
        "{}",
        all.shown()
    );
    assert_eq!(lint(&root, &["src/one.rs"]).found.len(), 0);
}

const IMPORT_OF_TESTS: &str = "use std::collections::HashMap;\n\npub fn one() -> i32 {\n    return 1;\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn map() {\n        let map: HashMap<i32, i32> = HashMap::new();\n        assert_eq!(map.len(), 0);\n        assert_eq!(one(), 1);\n    }\n}\n";

#[cfg(unix)]
fn cargo_that_runs(after_clippy: &str) -> (tempfile::TempDir, PathBuf) {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let cargo = dir.path().join("cargo");
    std::fs::write(
        &cargo,
        format!(
            "#!/bin/sh\ncargo \"$@\"\ncode=$?\ncase \"$1\" in clippy|check)\nruns=\"{0}/runs\"\necho >> \"$runs\"\nrun=$(wc -l < \"$runs\" | tr -d ' ')\n{after_clippy}\n;; esac\nexit $code\n",
            dir.path().display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
    (dir, cargo)
}

#[cfg(unix)]
#[test]
fn a_fix_never_lands_in_text_that_was_saved_while_clippy_ran() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[("Cargo.toml", APP), ("src/lib.rs", RETURNS)]);
    let comment = "// This comment was typed while clippy was still running.";
    let (_tools, cargo) = cargo_that_runs(&format!(
        "if [ \"$run\" = 1 ]; then {{ echo '{comment}'; cat src/lib.rs; }} > saved && mv saved src/lib.rs; fi"
    ));
    let mut fix = command(&root, &["--fix", "."]);
    _ = fix.env("RASP_CARGO", &cargo);
    let fixed = run(fix);
    let text = std::fs::read_to_string(root.join("src/lib.rs")).unwrap();
    assert_eq!(text, format!("{comment}\n{RETURNS}"), "{}", fixed.shown());
}

#[cfg(unix)]
#[test]
fn a_lockfile_that_goes_away_does_not_count_as_a_check() {
    if !clippy_is_installed() {
        return;
    }
    let sources = [
        ("Cargo.toml", APP),
        ("src/lib.rs", DENIED),
        (
            "src/main.rs",
            &format!("{IMPORT_OF_TESTS}\nfn main() {{\n    println!(\"{{}}\", one());\n}}\n"),
        ),
    ];
    let (_dir, root) = project(&sources);
    let made = Command::new("cargo")
        .args(["generate-lockfile", "--offline"])
        .current_dir(&root)
        .status()
        .unwrap();
    assert!(made.success());
    let lock = std::fs::read(root.join("Cargo.lock")).unwrap();
    for run_without in ["1", "2", "3", "4"] {
        for args in [&["."][..], &["--fix", "."]] {
            write(&root, "Cargo.lock", std::str::from_utf8(&lock).unwrap());
            for (rel, text) in &sources {
                write(&root, rel, text);
            }
            let (_tools, cargo) = cargo_that_runs(&format!(
                "if [ \"$run\" = {run_without} ]; then rm -f Cargo.lock; fi"
            ));
            let mut linted = command(&root, args);
            _ = linted.env("RASP_CARGO", &cargo);
            let linted = run(linted);
            assert!(
                !linted
                    .found
                    .iter()
                    .any(|(_, rule, _)| rule == "cargo/lockfile"),
                "{run_without}: {}",
                linted.shown()
            );
            if args.len() == 1 {
                assert!(
                    linted.has("clippy/needless_return", "src/lib.rs"),
                    "{run_without}: {}",
                    linted.shown()
                );
            }
            let text = std::fs::read_to_string(root.join("src/main.rs")).unwrap();
            assert!(text.contains("use std::collections::HashMap;\n"), "{text}");
        }
    }
}

#[test]
fn two_fixes_at_once_leave_code_that_compiles() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        ("src/lib.rs", &format!("pub mod m;\n{IMPORT_OF_TESTS}")),
        ("src/m.rs", DENIED),
        (
            "src/main.rs",
            "fn main() {\n    println!(\"{}\", app::one());\n}\n",
        ),
    ]);
    for wait in [0, 250, 500] {
        write(
            &root,
            "src/lib.rs",
            &format!("pub mod m;\n{IMPORT_OF_TESTS}"),
        );
        std::thread::scope(|scope| {
            let first = scope.spawn(|| lint(&root, &["--fix", "."]));
            std::thread::sleep(std::time::Duration::from_millis(wait));
            let second = lint(&root, &["--fix", "."]);
            let first = first.join().unwrap();
            for run in [first, second] {
                assert!(run.complete, "{wait}: {}", run.shown());
                assert!(
                    !run.found
                        .iter()
                        .any(|(_, rule, _)| rule.starts_with("rustc/E")),
                    "{wait}: {}",
                    run.shown()
                );
            }
        });
        let text = std::fs::read_to_string(root.join("src/lib.rs")).unwrap();
        assert!(text.contains("use std::collections::HashMap;\n"), "{text}");
    }
}

#[test]
fn a_type_error_in_the_tests_of_a_library_does_not_hide_its_dependents() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        (
            "src/lib.rs",
            &format!(
                "{DENIED}\n#[cfg(test)]\nmod tests {{\n    #[test]\n    fn t() {{\n        let x: i32 = \"a\";\n    }}\n}}\n"
            ),
        ),
        (
            "src/main.rs",
            &format!("{RETURNS}\nfn main() {{\n    one();\n}}\n"),
        ),
        ("tests/it.rs", RETURNS),
    ]);
    let all = lint(&root, &["."]);
    assert!(all.has("rustc/E0308", "src/lib.rs"), "{}", all.shown());
    for file in ["src/main.rs", "tests/it.rs"] {
        assert!(all.has("clippy/needless_return", file), "{}", all.shown());
    }
}

#[test]
fn the_test_build_of_a_library_without_tests_counts_as_a_check() {
    if !clippy_is_installed() {
        return;
    }
    let files = [
        ("src/lib.rs", "#[cfg(test)]\nmod t;\n#[cfg(test)]\nmod u;\n"),
        ("src/t.rs", MISTYPED_MAIN),
        ("src/u.rs", DENIED),
    ];
    let (_dir, root) = project(&files);
    write(
        &root,
        "Cargo.toml",
        &format!("{APP}\n[lib]\ntest = false\n"),
    );
    let one = lint(&root, &["src/u.rs"]);
    assert_eq!(
        (one.code, one.complete),
        (Some(2), false),
        "{}",
        one.shown()
    );
    write(
        &root,
        "Cargo.toml",
        &format!("{APP}\n[lib]\ntest = false\nbench = false\n"),
    );
    let none = lint(&root, &["src/u.rs"]);
    assert_eq!(
        (none.code, none.complete),
        (Some(0), true),
        "{}",
        none.shown()
    );
    assert!(
        none.stderr.contains("clippy did not check src/u.rs"),
        "{}",
        none.shown()
    );
}

#[test]
fn a_module_of_a_target_with_a_denied_lint_is_not_blamed_for_another_target() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        (
            "src/main.rs",
            "mod clean;\nmod m;\nfn main() {\n    clean::f();\n    m::one();\n}\n",
        ),
        ("src/m.rs", DENIED),
        ("src/clean.rs", "pub fn f() {}\n"),
        ("examples/b.rs", MISTYPED_MAIN),
    ]);
    let clean = lint(&root, &["src/clean.rs"]);
    assert_eq!(
        (clean.code, clean.complete),
        (Some(0), true),
        "{}",
        clean.shown()
    );
    let denied = lint(&root, &["src/m.rs"]);
    assert_eq!(
        (denied.code, denied.complete),
        (Some(1), true),
        "{}",
        denied.shown()
    );
}

#[test]
fn a_target_that_needs_a_feature_of_a_dependency_is_not_blamed_for_its_error() {
    if !clippy_is_installed() {
        return;
    }
    let needs = |feature: &str| {
        format!(
            "{}\n[dependencies]\nother = {{ package = \"b\", path = \"../b\" }}\n\n[[bin]]\nname = \"n\"\npath = \"src/n.rs\"\nrequired-features = [\"other/{feature}\"]\n",
            APP.replace("app", "a")
        )
    };
    let b = format!(
        "{}\n[features]\ndefault = [\"on\"]\non = []\nq = []\n",
        APP.replace("app", "b")
    );
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"a\", \"b\"]\nresolver = \"3\"\n",
        ),
        ("a/Cargo.toml", &needs("q")),
        ("a/src/lib.rs", ""),
        ("a/src/n.rs", "fn main() {}\n"),
        ("b/Cargo.toml", &b),
        ("b/src/lib.rs", ""),
        ("b/src/main.rs", MISTYPED_MAIN),
    ]);
    let off = lint(&root, &["."]);
    assert!(off.has("rustc/E0308", "b/src/main.rs"), "{}", off.shown());
    assert!(
        !off.stderr.contains("could not lint a/Cargo.toml"),
        "{}",
        off.shown()
    );
    write(&root, "a/Cargo.toml", &needs("on"));
    write(
        &root,
        "a/src/n.rs",
        &format!("{RETURNS}\nfn main() {{\n    one();\n}}\n"),
    );
    let on = lint(&root, &["."]);
    assert!(
        on.has("clippy/needless_return", "a/src/n.rs"),
        "{}",
        on.shown()
    );
}

#[test]
fn a_broken_example_does_not_keep_the_library_from_being_fixed() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        ("src/lib.rs", "pub mod one;\n"),
        ("src/one.rs", RETURNS),
        ("examples/b.rs", &format!("{MISTYPED_MAIN}\n{RETURNS}")),
    ]);
    let fixed = lint(&root, &["--fix", "."]);
    let read = |rel| std::fs::read_to_string(root.join(rel)).unwrap();
    assert_eq!(
        read("src/one.rs"),
        RETURNS.replace("return 1;", "1"),
        "{}",
        fixed.shown()
    );
    assert_eq!(read("examples/b.rs"), format!("{MISTYPED_MAIN}\n{RETURNS}"));
    write(&root, "src/main.rs", &format!("mod one;\n{MISTYPED_MAIN}"));
    write(&root, "src/one.rs", RETURNS);
    let shared = lint(&root, &["--fix", "."]);
    assert_eq!(read("src/one.rs"), RETURNS, "{}", shared.shown());
}

#[test]
fn a_fix_that_adds_an_error_to_a_file_with_errors_is_taken_back() {
    if !clippy_is_installed() {
        return;
    }
    let broken = format!("{IMPORT_OF_TESTS}\n#[cfg(all(test, feature = \"no\"))]\nmod more {{}}\n");
    let (_dir, root) = project(&[
        ("Cargo.toml", &format!("{APP}\n[features]\nno = []\n")),
        ("src/lib.rs", "pub mod one;\n"),
        ("src/one.rs", &broken),
        (
            "tests/it.rs",
            "#[path = \"../src/one.rs\"]\nmod one;\nfn f(_: Missing) {}\n",
        ),
    ]);
    let fixed = lint(&root, &["--fix", "."]);
    let text = std::fs::read_to_string(root.join("src/one.rs")).unwrap();
    assert!(
        text.contains("use std::collections::HashMap;\n"),
        "{}",
        fixed.shown()
    );
}

#[cfg(unix)]
#[test]
fn a_compiler_wrapper_does_not_stop_the_check_past_a_denied_lint() {
    use std::os::unix::fs::PermissionsExt as _;

    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        (
            "src/lib.rs",
            &format!("pub mod foo;\n{}", DENIED.replace("#![", "#[")),
        ),
        ("src/foo.rs", ""),
        (
            "src/main.rs",
            &format!("{RETURNS}\nfn main() {{\n    one();\n}}\n"),
        ),
    ]);
    let tools = tempfile::tempdir().unwrap();
    let picky = tools.path().join("picky");
    std::fs::write(
        &picky,
        "#!/bin/sh\ncase \"$1\" in *rustc|*clippy-driver) exec \"$@\" ;; esac\necho \"unknown compiler $1\" >&2\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&picky, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut wrapped = command(&root, &["."]);
    _ = wrapped.env("RUSTC_WRAPPER", &picky);
    let wrapped = run(wrapped);
    assert!(
        wrapped.has("clippy/needless_return", "src/main.rs"),
        "{}",
        wrapped.shown()
    );
    assert!(wrapped.complete, "{}", wrapped.shown());
    assert!(
        !wrapped.stderr.contains("did not check"),
        "{}",
        wrapped.shown()
    );
}

#[cfg(unix)]
#[test]
fn a_file_that_a_denied_lint_hides_is_named_when_clippy_cannot_be_asked_again() {
    use std::os::unix::fs::PermissionsExt as _;

    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        ("src/lib.rs", DENIED),
        ("src/orphan.rs", "pub fn nobody() {}\n"),
    ]);
    let tools = tempfile::tempdir().unwrap();
    let cargo = tools.path().join("cargo");
    std::fs::write(
        &cargo,
        "#!/bin/sh\nif [ \"$1\" = check ]; then exit 1; fi\nexec cargo \"$@\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut lint = command(&root, &["src/orphan.rs"]);
    _ = lint.env("RASP_CARGO", &cargo);
    let shown = run(lint).shown();
    assert!(
        shown.contains("clippy may not have checked src/orphan.rs"),
        "{shown}"
    );
}

#[test]
fn a_fix_that_breaks_a_file_does_not_keep_the_others_from_it() {
    if !clippy_is_installed() {
        return;
    }
    let functions: Vec<String> = (0..9)
        .map(|index| format!("pub fn f{index}() -> i32 {{\n    return {index};\n}}\n\n"))
        .collect();
    let text = IMPORT_OF_TESTS.replace(
        "#[cfg(test)]",
        &format!("{}#[cfg(test)]", functions.concat()),
    );
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        ("src/lib.rs", &text),
        (
            "src/main.rs",
            "fn main() {\n    println!(\"{}\", one());\n}\n\nfn one() -> i32 {\n    return 1;\n}\n",
        ),
    ]);
    let fixed = lint(&root, &["--fix", "."]);
    let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
    let mut expected = text.replace("return 1;", "1");
    for index in 0..9 {
        expected = expected.replace(&format!("return {index};"), &index.to_string());
    }
    assert_eq!(read("src/lib.rs"), expected, "{}", fixed.shown());
    assert!(!read("src/main.rs").contains("return"));
    assert!(
        fixed
            .stderr
            .contains("a fix of clippy was left out of src/lib.rs"),
        "{}",
        fixed.shown()
    );
    let again = lint(&root, &["--fix", "."]);
    assert_eq!(read("src/lib.rs"), expected, "{}", again.shown());
}

#[test]
fn a_fix_that_breaks_another_file_is_the_only_one_left_out() {
    if !clippy_is_installed() {
        return;
    }
    let names = ["a", "b", "c", "d", "e"];
    let modules = names.map(|name| format!("pub mod {name};\n")).concat();
    let library = format!(
        "use std::collections::HashMap;\n\n{modules}#[cfg(test)]\nmod tests;\n\npub fn two() -> i32 {{\n    return 2;\n}}\n"
    );
    let paths = names.map(|name| format!("src/{name}.rs"));
    let mut files = vec![
        ("Cargo.toml", APP),
        ("src/lib.rs", library.as_str()),
        (
            "src/tests.rs",
            "use super::*;\n\n#[test]\nfn map() {\n    let map: HashMap<i32, i32> = HashMap::new();\n    assert_eq!(map.len(), 0);\n    assert_eq!(two(), 2);\n}\n",
        ),
    ];
    files.extend(paths.iter().map(|path| (path.as_str(), RETURNS)));
    let (_dir, root) = project(&files);
    let fixed = lint(&root, &["--fix", "."]);
    let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
    for path in &paths {
        assert!(!read(path).contains("return"), "{path}: {}", fixed.shown());
    }
    assert_eq!(read("src/lib.rs"), library.replace("return 2;", "2"));
    assert_eq!(
        fixed.stderr.matches("left out of").count(),
        1,
        "{}",
        fixed.shown()
    );
}

#[test]
fn a_file_with_an_error_from_elsewhere_keeps_its_own_fixes() {
    if !clippy_is_installed() {
        return;
    }
    let library = "use std::collections::HashMap;\n\n#[cfg(test)]\nmod tests;\n";
    let tests = "use super::*;\n\nfn two() -> i32 {\n    return 2;\n}\n\nfn three() -> i32 {\n    return 3;\n}\n\n#[test]\nfn map() {\n    let map: HashMap<i32, i32> = HashMap::new();\n    assert_eq!(map.len(), 0);\n    assert_eq!(two() + 1, three());\n}\n";
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        ("src/lib.rs", library),
        ("src/tests.rs", tests),
    ]);
    let fixed = lint(&root, &["--fix", "."]);
    let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
    assert_eq!(read("src/lib.rs"), library, "{}", fixed.shown());
    let expected = tests.replace("return 2;", "2").replace("return 3;", "3");
    assert_eq!(read("src/tests.rs"), expected, "{}", fixed.shown());
    assert!(fixed.stderr.contains("left out of src/lib.rs"));
    assert!(!fixed.stderr.contains("left out of src/tests.rs"));
}

#[cfg(unix)]
fn fixed_with(root: &Path, before_clippy: &str) -> (Linted, usize) {
    use std::os::unix::fs::PermissionsExt as _;

    let tools = tempfile::tempdir().unwrap();
    let (cargo, runs) = (tools.path().join("cargo"), tools.path().join("runs"));
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = clippy ]; then\necho >> '{0}'\nrun=$(wc -l < '{0}')\n{before_clippy}\nfi\nexec cargo \"$@\"\n",
        runs.display()
    );
    std::fs::write(&cargo, script).unwrap();
    std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut command = command(root, &["--fix", "."]);
    _ = command.env("RASP_CARGO", &cargo);
    let fixed = run(command);
    let runs = std::fs::read_to_string(runs).unwrap().lines().count();
    (fixed, runs)
}

#[cfg(unix)]
const TWO_RETURNS: &str =
    "pub fn x() -> i32 {\n    return 1;\n}\n\npub fn y() -> i32 {\n    return 2;\n}\n";

#[cfg(unix)]
#[test]
fn a_file_saved_while_a_fix_is_tried_loses_the_fix_and_keeps_what_was_saved() {
    if !clippy_is_installed() {
        return;
    }
    let library = format!("pub mod x;\n\n{IMPORT_OF_TESTS}");
    for run in 2..7 {
        let (_dir, root) = project(&[
            ("Cargo.toml", APP),
            ("src/lib.rs", &library),
            ("src/x.rs", TWO_RETURNS),
        ]);
        let file = root.join("src/lib.rs");
        let save = format!(
            "[ $run = {run} ] && echo '// saved' >> '{}'",
            file.display()
        );
        let (fixed, runs) = fixed_with(&root, &save);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(
            text.contains("use std::collections::HashMap"),
            "{run}: {}",
            fixed.shown()
        );
        assert_eq!(
            text.ends_with("}\n// saved\n"),
            runs >= run,
            "{run}: {text}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_cargo_that_dies_blames_no_fix() {
    if !clippy_is_installed() {
        return;
    }
    let (_dir, root) = project(&[
        ("Cargo.toml", APP),
        ("src/lib.rs", "pub mod x;\n"),
        ("src/x.rs", TWO_RETURNS),
    ]);
    let (fixed, runs) = fixed_with(&root, "[ $run -gt 1 ] && exit 1");
    let read = || std::fs::read_to_string(root.join("src/x.rs")).unwrap();
    assert_eq!(read(), TWO_RETURNS);
    let reason = "2 fixes of clippy were not applied to src/x.rs, because cargo stopped before";
    assert!(fixed.stderr.contains(reason), "{}", fixed.shown());
    assert!(runs < 5, "{runs}");
    drop(fixed_with(&root, ""));
    assert!(!read().contains("return"));
}

#[test]
fn a_fix_like_a_refused_one_elsewhere_in_the_file_is_still_applied() {
    if !clippy_is_installed() {
        return;
    }
    let refused = "pub mod a {\n    use std::mem;\n\n    pub fn one() -> i32 {\n        return 1;\n    }\n\n    #[cfg(test)]\n    mod tests {\n        use super::*;\n\n        #[test]\n        fn size() {\n            assert_eq!(mem::size_of::<u8>() as i32, one());\n        }\n    }\n}\n";
    let library = format!(
        "pub mod b {{\n    use std::mem;\n\n    pub fn taken(all: &mut Vec<u8>) -> Vec<u8> {{\n        mem::replace(all, Vec::new())\n    }}\n}}\n\n{refused}"
    );
    let (_dir, root) = project(&[("Cargo.toml", APP), ("src/lib.rs", &library)]);
    let fixed = lint(&root, &["--fix", "."]);
    let read = || std::fs::read_to_string(root.join("src/lib.rs")).unwrap();
    let once = read();
    assert!(once.contains("std::mem::take(all)"), "{}", fixed.shown());
    assert_eq!(once.matches("use std::mem;").count(), 1, "{once}");
    assert!(!once.contains("return"), "{once}");
    let again = lint(&root, &["--fix", "."]);
    assert_eq!(read(), once, "{}", again.shown());
    assert!(
        again
            .stderr
            .contains("a fix of clippy was left out of src/lib.rs")
    );
}

#[cfg(unix)]
#[test]
fn fixes_that_break_in_many_files_are_found_in_few_runs() {
    if !clippy_is_installed() {
        return;
    }
    let returns = ["a", "b", "c", "d", "e", "f", "g"]
        .map(|name| format!("pub fn {name}() -> i32 {{\n    return 1;\n}}\n\n"))
        .concat();
    let breaks = IMPORT_OF_TESTS.replace("#[cfg(test)]", &format!("{returns}#[cfg(test)]"));
    let names: Vec<String> = (0..12).map(|index| format!("m{index}")).collect();
    let modules: Vec<String> = names
        .iter()
        .map(|name| format!("pub mod {name};\n"))
        .collect();
    let library = modules.concat();
    let paths: Vec<String> = names.iter().map(|name| format!("src/{name}.rs")).collect();
    let mut files = vec![("Cargo.toml", APP), ("src/lib.rs", library.as_str())];
    for (index, path) in paths.iter().enumerate() {
        files.push((path, if index < 7 { &breaks } else { &returns }));
    }
    let (_dir, root) = project(&files);
    let (fixed, runs) = fixed_with(&root, "");
    for (index, path) in paths.iter().enumerate() {
        let text = std::fs::read_to_string(root.join(path)).unwrap();
        assert!(!text.contains("return"), "{path}: {}", fixed.shown());
        assert_eq!(text.contains("use std::collections::HashMap"), index < 7);
    }
    let left_out = fixed.stderr.matches("a fix of clippy was left out of");
    assert_eq!(left_out.count(), 7, "{}", fixed.shown());
    assert!(runs < 28, "{runs}");
}
