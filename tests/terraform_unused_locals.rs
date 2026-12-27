use std::path::Path;
use std::process::Command;

const VERSIONS: &str = "terraform {\n  required_version = \">= 1.2\"\n}\n";

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let named = tempfile::Builder::new().prefix("modules").tempdir();
    let project = named.unwrap();
    for (name, text) in files {
        let path = project.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    project
}

#[cfg(unix)]
fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(["-c", "user.name=demo", "-c", "user.email=demo@example.com"])
        .args(["-c", "protocol.file.allow=always"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "git {args:?}: {stderr}");
}

#[cfg(unix)]
fn commit(root: &Path) {
    git(root, &["add", "-A"]);
    git(
        root,
        &[
            "commit",
            "-q",
            "--no-verify",
            "--allow-empty",
            "-m",
            "state",
        ],
    );
}

#[cfg(unix)]
fn committed(files: &[(&str, &str)]) -> tempfile::TempDir {
    let project = project(files);
    git(project.path(), &["init", "-q", "-b", "main"]);
    commit(project.path());
    project
}

fn lint(root: &Path, args: &[&str]) -> Vec<String> {
    let tools = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .args(args)
        .env("RASP_CACHE_DIR", tools.path().join("cache"))
        .env("RASP_OFFLINE", "1")
        .env("PATH", tools.path())
        .env_remove("RASP_TFLINT")
        .current_dir(root)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{stderr}"));
    let mut found: Vec<String> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            format!(
                "{}:{} {}",
                found["path"].as_str().unwrap(),
                found["line"],
                found["rule"].as_str().unwrap()
            )
        })
        .collect();
    found.sort();
    found
}

#[test]
fn unused_locals_are_removed_and_nothing_else_changes() {
    let main = "terraform {\n  required_version = \">= 1.2\"\n}\n\n# the values\nlocals {\r\n  a   =   local.b\n\n  # about c\n  c = 1\n  d = \"\u{e9}\" # about d\n  used=[ 1 ]\n}\noutput \"x\" {\n  value = local.used\n}\n";
    let more = "locals {\n  b = local.e\n  e = <<EOT\nlocal\nEOT\n}\n";
    let project = project(&[("main.tf", main), ("more.tf", more)]);
    let read = |name: &str| std::fs::read_to_string(project.path().join(name)).unwrap();
    let found = lint(project.path(), &["--fix", "."]);
    assert_eq!(read("main.tf"), main.replace("  a   =   local.b\n", ""));
    assert_eq!(read("more.tf"), "locals {\n}\n");
    let left = [
        "main.tf:10 tflint/terraform_unused_declarations",
        "main.tf:9 tflint/terraform_unused_declarations",
    ];
    assert_eq!(found, left);
    let after = (read("main.tf"), read("more.tf"));
    let found = lint(project.path(), &["--fix", "."]);
    assert_eq!(found, left);
    assert_eq!((read("main.tf"), read("more.tf")), after);
}

#[test]
fn a_rule_that_is_off_fixes_nothing() {
    let main = format!("{VERSIONS}locals {{\n  a = 1\n}}\n");
    for settings in [
        "[rules]\n\"tflint/terraform_unused_declarations\" = \"off\"\n",
        "[rules]\ntflint = \"off\"\n",
        "[[overrides]]\nfiles = [\"*.tf\"]\nrules = { tflint = \"off\" }\n",
    ] {
        let project = project(&[("main.tf", &main), ("rasp.toml", settings)]);
        let found = lint(project.path(), &["--fix", "."]);
        assert!(found.is_empty(), "{found:?}");
        let text = std::fs::read_to_string(project.path().join("main.tf")).unwrap();
        assert_eq!(text, main, "{settings}");
    }
}

#[test]
fn a_long_chain_of_unused_locals_is_removed_at_once() {
    let lines: Vec<String> = (0..150)
        .map(|at| format!("  a{at} = local.a{}\n", at + 1))
        .collect();
    let lines = lines.concat();
    let main = format!("{VERSIONS}locals {{\n{lines}  a150 = 1\n}}\n");
    let project = project(&[("main.tf", &main)]);
    let found = lint(project.path(), &["--fix", "."]);
    assert!(found.is_empty(), "{found:?}");
    let text = std::fs::read_to_string(project.path().join("main.tf")).unwrap();
    assert_eq!(text, format!("{VERSIONS}locals {{\n}}\n"));
}

#[test]
fn a_local_that_another_file_may_use_stays() {
    let common = format!("{VERSIONS}locals {{\n  used = 1\n}}\n");
    let big = format!("value = local.other\n{}", "#\n".repeat(1 << 21));
    let uses = [
        (
            "env/main.tf",
            "module \"m\" {\n  source = \"x/y/z\"\n  used = local.used\n}\n",
        ),
        (
            "env/main.tf",
            "locals {\n  a = {\n    used = local.used\n  }\n}\noutput \"x\" {\n  value = local.a\n}\n",
        ),
        ("env/broken.tf", "locals {\n  used = local.used\n"),
        (
            ".common/main.tf",
            "output \"x\" {\n  value = local.used\n}\n",
        ),
        ("env/main.tf.tpl", "x = local.used\n"),
        ("env/main.tftpl", "x = local.used\n"),
        ("env/main.tftpl", "x = local /* a */ . # b\n used\n"),
        (
            "env/main.tf.json",
            r#"{"output": {"x": {"value": "${\u006cocal.used}"}}}"#,
        ),
        (
            "tests/a.tftest.json",
            r#"{"run": {"x": {"a": "${local\n.used}"}}}"#,
        ),
        (
            "tests/a.tftest.json",
            r#"{"run": {"x": {"a": "${local.\tused}"}}}"#,
        ),
        ("tests/a.tftest.hcl", &big),
        (
            "a.tofutest.json",
            r#"{"run": {"x": {"a": "${local.used}"}}}"#,
        ),
        ("release.sh", "V=$(echo local.used | terraform console)\n"),
        (
            "Makefile",
            "v:\n\techo local.used | terraform -chdir=. console\n",
        ),
        (
            ".github/workflows/a.yml",
            "run: echo local.used | tofu console\n",
        ),
    ];
    for (path, text) in uses {
        let project = project(&[("main.tf", &common), (path, text)]);
        drop(lint(project.path(), &["--fix", "."]));
        let left = std::fs::read_to_string(project.path().join("main.tf")).unwrap();
        assert_eq!(left, common, "{path}: {}", text.get(..99).unwrap_or(text));
    }
    let program = "\x7fELF\0\0terraform console ${local.used}\0";
    let built = project(&[("main.tf", &common), ("target/tool", program)]);
    drop(lint(built.path(), &["--fix", "."]));
    let left = std::fs::read_to_string(built.path().join("main.tf")).unwrap();
    assert!(!left.contains("used"), "{left}");
    let own = "locals {\n  used = 2\n}\noutput \"x\" {\n  value = local.used\n}\n";
    let project = project(&[("main.tf", &common), ("env/main.tf", own)]);
    drop(lint(project.path(), &["--fix", "."]));
    let left = std::fs::read_to_string(project.path().join("main.tf")).unwrap();
    assert_eq!(left, common.replace("  used = 1\n", ""));
}

#[cfg(target_os = "linux")]
#[test]
fn a_local_stays_when_a_folder_cannot_be_searched() {
    use std::os::unix::ffi::OsStrExt as _;
    use std::os::unix::fs::PermissionsExt as _;
    let common = format!("{VERSIONS}locals {{\n  used = 1\n}}\n");
    let user = "output \"x\" {\n  value = local.used\n}\n";
    let project = project(&[("main.tf", &common)]);
    let folder = project
        .path()
        .join(std::ffi::OsStr::from_bytes(b"folder\xe9"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("main.tf"), user).unwrap();
    let read = || std::fs::read_to_string(project.path().join("main.tf")).unwrap();
    drop(lint(project.path(), &["--fix", "."]));
    assert_eq!(read(), common);
    std::fs::remove_dir_all(&folder).unwrap();
    let folder = project.path().join("closed");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("main.tf"), user).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o000)).unwrap();
    drop(lint(project.path(), &["--fix", "."]));
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(read(), common);
}

#[test]
fn a_diff_writes_nothing() {
    let main = format!("{VERSIONS}locals {{\n  used = 1\n}}\n");
    let project = project(&[("main.tf", &main)]);
    for args in [["--fix", "--diff", "."], ["--fix", "--no-fix", "."]] {
        drop(lint(project.path(), &args));
        let left = std::fs::read_to_string(project.path().join("main.tf")).unwrap();
        assert_eq!(left, main, "{args:?}");
    }
}

#[test]
fn a_local_that_only_a_removed_one_used_goes_too() {
    let project = project(&[
        (
            "a/main.tf",
            &format!("{VERSIONS}locals {{\n  one = local.two\n}}\n"),
        ),
        (
            "b/main.tf",
            &format!("{VERSIONS}locals {{\n  two = 1\n}}\n"),
        ),
    ]);
    drop(lint(project.path(), &["--fix", "."]));
    for file in ["a/main.tf", "b/main.tf"] {
        let left = std::fs::read_to_string(project.path().join(file)).unwrap();
        assert!(!left.contains("one =") && !left.contains("two ="), "{left}");
    }
}

#[cfg(unix)]
#[test]
fn a_local_stays_when_a_linked_folder_leads_out() {
    let common = format!("{VERSIONS}locals {{\n  used = 1\n}}\n");
    let project = project(&[
        ("here/main.tf", &common),
        ("out/more.tf", "output \"x\" {\n  value = local.used\n}\n"),
    ]);
    let here = project.path().join("here");
    std::os::unix::fs::symlink("../out", here.join("env")).unwrap();
    drop(lint(&here, &["--fix", "."]));
    assert_eq!(
        std::fs::read_to_string(here.join("main.tf")).unwrap(),
        common
    );
}

#[test]
fn removed_locals_are_counted() {
    let common = format!("{VERSIONS}locals {{\n  one = local.two\n  two = 1\n}}\n");
    let project = project(&[("main.tf", &common), ("ok.py", "x = 1\n")]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "--output-format", "json", "."])
        .env("RASP_OFFLINE", "1")
        .env("RASP_NO_CACHE", "1")
        .current_dir(project.path())
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stdout);
    assert!(shown.contains("\"fixesApplied\": 2"), "{shown}");
}

#[test]
fn nothing_outside_of_the_project_is_cut() {
    let common = format!("{VERSIONS}locals {{\n  used = 1\n}}\n");
    let project = project(&[("here/rasp.toml", ""), ("there/main.tf", &common)]);
    let found = lint(&project.path().join("here"), &["--fix", "../there"]);
    let unused = "../there/main.tf:10 tflint/terraform_unused_declarations";
    assert_eq!(found.len(), 1, "{unused}: {found:?}");
    let left = std::fs::read_to_string(project.path().join("there/main.tf")).unwrap();
    assert_eq!(left, common);
}

#[cfg(unix)]
#[test]
fn a_local_that_a_folder_outside_of_the_project_uses_stays() {
    let common = format!("{VERSIONS}locals {{\n  region = \"x\"\n  zone = \"y\"\n}}\n");
    let project = committed(&[
        ("base/common.tf", &common),
        ("base/rasp.toml", ""),
        ("env/main.tf", "output \"r\" {\n  value = local.region\n}\n"),
    ]);
    let fix = || drop(lint(&project.path().join("base"), &["--fix", "."]));
    let read = || std::fs::read_to_string(project.path().join("base/common.tf")).unwrap();
    std::os::unix::fs::symlink("../base/common.tf", project.path().join("env/common.tf")).unwrap();
    fix();
    assert_eq!(read(), common);
    std::fs::remove_file(project.path().join("env/common.tf")).unwrap();
    fix();
    assert_eq!(read(), common.replace("  zone = \"y\"\n", ""));
}
