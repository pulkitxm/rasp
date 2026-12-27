use std::path::{Path, PathBuf};
use std::process::Command;

fn rasp(project: &Path, args: &[&str], env: &[(&str, PathBuf)]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(project)
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", project.join("../cache"))
        .env("RASP_NO_DAEMON", "1")
        .env_remove("GITHUB_ACTIONS")
        .envs(env.iter().map(|(key, value)| (key, value)))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    (output.status.code(), said.into_owned())
}

fn project(folder: &Path, name: &str, text: &str) {
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    std::fs::write(folder.join(name), text).unwrap();
}

#[cfg(unix)]
fn tool(folder: &Path, text: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = folder.join("tool");
    std::fs::write(&path, format!("#!/bin/sh\n{text}")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(target_os = "linux")]
fn unreadable_folder(root: &Path) -> PathBuf {
    use std::os::unix::ffi::OsStrExt as _;
    root.join(std::ffi::OsStr::from_bytes(b"folder\xe9 \xff"))
}

#[test]
fn python_is_linted_and_formatted_below_a_folder_with_a_dollar_sign() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("cost $x ${HOME} $$");
    project(&folder, "a.py", "import os\nx=1\n");
    let cache = [("RASP_CACHE_DIR", folder.join("cache"))];
    let (code, said) = rasp(&folder, &["lint"], &cache);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("ruff/F401"), "{said}");
    let (code, said) = rasp(&folder, &["fmt"], &cache);
    assert_eq!(code, Some(0), "{said}");
    let formatted = std::fs::read_to_string(folder.join("a.py")).unwrap();
    assert_eq!(formatted, "import os\n\nx = 1\n");
    let kept = folder.join("cache/ruff");
    assert!(
        kept.is_dir(),
        "{:?}",
        std::fs::read_dir(folder.join("cache"))
    );
}

#[cfg(target_os = "linux")]
#[test]
fn findings_below_a_folder_that_is_not_text_keep_their_short_path() {
    let dir = tempfile::tempdir().unwrap();
    let folder = unreadable_folder(dir.path());
    project(&folder, "a.py", "import os\n");
    let (code, said) = rasp(&folder, &["lint"], &[]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("ruff/F401"), "{said}");
    assert!(said.lines().any(|line| line == "a.py"), "{said}");
}

#[cfg(target_os = "linux")]
#[test]
fn java_is_formatted_below_a_folder_that_is_not_text() {
    let dir = tempfile::tempdir().unwrap();
    let folder = unreadable_folder(dir.path());
    project(&folder, "A.java", "class a;\n");
    let program = tool(
        dir.path(),
        "here=$(pwd -P)\n[ \"$(printf %s \"$here\" | LC_ALL=C tr -d '\\200-\\377')\" = \"$here\" ] || exit 1\nfor file in \"$@\"; do\n  case \"$file\" in\n    -*) ;;\n    *) sed -i 's/a;/a ;/' \"$file\" || exit 1 ;;\n  esac\ndone\n",
    );
    project(&folder.join("b"), "B.java", "class a;\n");
    std::fs::remove_dir(folder.join("b/.git")).unwrap();
    let (code, said) = rasp(&folder, &["fmt"], &[("RASP_GOOGLE_JAVA_FORMAT", program)]);
    assert_eq!(code, Some(0), "{said}");
    for name in ["A.java", "b/B.java"] {
        let formatted = std::fs::read_to_string(folder.join(name)).unwrap();
        assert_eq!(formatted, "class a ;\n", "{name}: {said}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn php_is_linted_below_a_folder_that_is_not_text() {
    let dir = tempfile::tempdir().unwrap();
    let folder = unreadable_folder(dir.path());
    project(&folder, "a.php", "<?php\necho 1;\n");
    std::fs::write(folder.join("mago.toml"), "").unwrap();
    let mago = tool(
        dir.path(),
        r#"[ -f a.php ] && [ -f mago.toml ] || exit 3
here="$(pwd -P)/a.php"
printf '{"issues":[{"level":"Error","code":"slip","message":"a slip","notes":[],"help":"","annotations":[{"message":"","kind":"Primary","span":{"file_id":{"name":"a.php","path":"%s","size":14,"file_type":"Host"},"start":{"offset":6,"line":1,"column":0},"end":{"offset":10,"line":1,"column":4}}}],"edits":[]}]}' "$here"
exit 1
"#,
    );
    let (code, said) = rasp(&folder, &["lint"], &[("RASP_MAGO", mago)]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("mago/slip"), "{said}");
    assert!(said.lines().any(|line| line == "a.php"), "{said}");
}

#[cfg(unix)]
#[test]
fn clang_tidy_is_understood_below_a_folder_with_a_line_break() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().canonicalize().unwrap().join("two\nlines");
    project(&folder, "a.c", "int main(void) { return 0; }\n");
    let tidy = tool(
        dir.path(),
        "echo \"$(pwd -P)/a.c:1:5: warning: a slip [bugprone-slip]\"\n",
    );
    let (code, said) = rasp(&folder, &["lint"], &[("RASP_CLANG_TIDY", tidy)]);
    assert!(said.contains("clang-tidy/bugprone-slip"), "{said}");
    assert!(said.lines().any(|line| line == "a.c"), "{said}");
    assert_ne!(code, Some(2), "{said}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_hook_finds_rasp_in_a_folder_that_is_not_text() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let bin = unreadable_folder(dir.path());
    std::fs::create_dir_all(&bin).unwrap();
    let own = bin.join("rasp's");
    let copied = Command::new("cp")
        .arg(env!("CARGO_BIN_EXE_rasp"))
        .arg(&own)
        .status();
    assert!(copied.unwrap().success());
    std::fs::write(
        project.join("rasp.toml"),
        "[hooks.pre-commit]\ncommands = [{ name = \"say\", run = \"echo ran the hook\" }]\n",
    )
    .unwrap();
    let run = |program: &std::ffi::OsStr, args: &[&str]| {
        let output = Command::new(program)
            .args(args)
            .current_dir(&project)
            .env_remove("RASP_BIN")
            .env("PATH", "/usr/bin:/bin")
            .env("RASP_NO_DAEMON", "1")
            .output()
            .unwrap();
        let said =
            String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{args:?}: {said}");
        said.into_owned()
    };
    drop(run("git".as_ref(), &["init", "-q"]));
    drop(run(own.as_os_str(), &["hooks", "install"]));
    let hook = project.join(".git/hooks/pre-commit");
    let said = run(hook.as_os_str(), &[]);
    assert!(said.contains("ran the hook"), "{said}");
}

#[cfg(target_os = "linux")]
#[test]
fn flags_take_a_path_that_is_not_text() {
    use std::io::Write as _;
    use std::process::Stdio;

    let dir = tempfile::tempdir().unwrap();
    let folder = unreadable_folder(dir.path());
    project(&folder, "ignored", "");
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--ignore-path"])
        .arg(folder.join("ignored"))
        .arg("--stdin-filepath")
        .arg(folder.join("a.py"))
        .current_dir(&folder)
        .env("RASP_NO_CACHE", "1")
        .env("RASP_NO_DAEMON", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"x=1\n").unwrap();
    let output = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "x = 1\n", "{said}");
}

const SCRIPT: &str = "debugger;\nconst  a=1\n";

fn is_checked_and_formatted(folder: &Path, name: &str, below: &str) {
    let (code, said) = rasp(folder, &["check", name], &[]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("debug-leftovers"), "{said}");
    let (code, said) = rasp(folder, &["lint", name], &[]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("no-debugger"), "{said}");
    let (code, said) = rasp(folder, &["fmt", name], &[]);
    assert_eq!(code, Some(0), "{said}");
    let formatted = std::fs::read_to_string(folder.join(below)).unwrap();
    assert_eq!(formatted, "debugger;\nconst a = 1;\n", "{said}");
}

#[test]
fn signs_that_shells_read_are_allowed_in_the_name_of_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("it's 100% a & b (c) ^ ! é $x %PATH%");
    project(&folder, "a.js", SCRIPT);
    is_checked_and_formatted(&folder, ".", "a.js");
    std::fs::remove_dir(folder.join(".git")).unwrap();
    std::fs::write(
        folder.join("rasp.toml"),
        "[hooks.pre-commit]\ncommands = [{ name = \"say\", run = \"echo ran the hook\" }]\n",
    )
    .unwrap();
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(&folder)
            .env("RASP_NO_DAEMON", "1")
            .env_remove("RASP_BIN")
            .output()
            .unwrap();
        let said =
            String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{args:?}: {said}");
        said.into_owned()
    };
    drop(git(&["init", "-q"]));
    drop(git(&["config", "user.name", "a"]));
    drop(git(&["config", "user.email", "a@b.c"]));
    let (code, said) = rasp(&folder, &["hooks", "install"], &[]);
    assert_eq!(code, Some(0), "{said}");
    drop(git(&["add", "a.js"]));
    let said = git(&["commit", "-m", "one"]);
    assert!(said.contains("ran the hook"), "{said}");
}

#[test]
fn files_below_a_long_path_are_checked_and_formatted() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("project");
    let long = vec!["d".repeat(90); 4].join("/");
    std::fs::create_dir_all(folder.join(&long)).unwrap();
    let below = format!("{long}/a.js");
    project(&folder, &below, SCRIPT);
    is_checked_and_formatted(&folder, ".", &below);
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn a_path_in_the_wrong_case_names_the_same_file() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("project");
    std::fs::create_dir_all(folder.join("Src")).unwrap();
    project(&folder, "Src/A.js", SCRIPT);
    is_checked_and_formatted(&folder, "src/a.js", "Src/A.js");
    let kept = std::fs::read_dir(folder.join("Src")).unwrap();
    let names: Vec<_> = kept.map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(names, ["A.js"]);
}
