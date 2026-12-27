#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn script(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn rasp(root: &Path, args: &[&str], env: &[(&str, PathBuf)]) -> (Output, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root.join("project"))
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", root.join("cache"))
        .env("RASP_TOOLS_DIR", root.join("tools"))
        .env_remove("GITHUB_ACTIONS")
        .env_remove("XDG_CACHE_HOME")
        .envs(env.iter().map(|(key, value)| (key, value)))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    let said = said.into_owned();
    (output, said)
}

#[test]
fn a_tool_that_cannot_start_does_not_stop_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("project");
    fs::create_dir_all(project.join(".git")).unwrap();
    for name in ["a.php", "b.php"] {
        fs::write(project.join(name), "<?php\necho 1;\n").unwrap();
    }
    fs::write(project.join("a.js"), "debugger;\nconst  a=1\n").unwrap();
    script(&root.join("mago"), "#!/nonexistent/loader\n");
    let env = [("RASP_MAGO", root.join("mago"))];

    let reason = "it cannot start here, because it was built for another system or the program in its first line is missing";
    let (output, said) = rasp(root, &["lint"], &env);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains("no-debugger"), "{said}");
    assert!(said.contains("incomplete: mago could not run"), "{said}");
    assert_eq!(said.matches(reason).count(), 1, "{said}");

    let (output, said) = rasp(root, &["lint", "--fix"], &env);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert_eq!(said.matches(reason).count(), 1, "{said}");

    for name in ["a.rb", "b.rb"] {
        fs::write(project.join(name), "a  =  1\n").unwrap();
    }
    fs::write(
        project.join(".rubocop.yml"),
        "require: rubocop-unknown-gem\n",
    )
    .unwrap();
    script(&root.join("formatter"), "#!/nonexistent/loader\n");
    let env = [("RASP_RUBOCOP", root.join("formatter"))];
    let (output, said) = rasp(root, &["fmt"], &env);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains(reason), "{said}");
    let formatted = fs::read_to_string(project.join("a.js")).unwrap();
    assert_eq!(formatted, "debugger;\nconst a = 1;\n", "{said}");
}

#[test]
fn every_tool_gets_a_cache_folder_it_can_write() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("project");
    fs::create_dir_all(project.join(".git")).unwrap();
    fs::write(project.join("a.sh"), "#!/bin/sh\necho 1\n").unwrap();
    fs::write(root.join("home"), "not a folder").unwrap();
    script(
        &root.join("shellcheck"),
        "#!/bin/sh\nmkdir -p \"${XDG_CACHE_HOME:-$HOME/.cache}/tool\" || exit 9\necho '{\"comments\":[]}'\n",
    );
    let env = [
        ("RASP_SHELLCHECK", root.join("shellcheck")),
        ("HOME", root.join("home")),
    ];
    let (output, said) = rasp(root, &["lint"], &env);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(root.join("cache/tool-caches/tool").is_dir(), "{said}");
}

#[test]
fn init_without_a_network_gives_a_short_list_of_what_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = root.join("project");
    fs::create_dir_all(project.join(".git")).unwrap();
    fs::write(project.join("a.sh"), "#!/bin/sh\necho 1\n").unwrap();
    fs::write(project.join("a.php"), "<?php\necho 1;\n").unwrap();
    fs::write(project.join("a.md"), "a\n").unwrap();
    let env = [
        ("HTTPS_PROXY", PathBuf::from("http://127.0.0.1:9")),
        ("https_proxy", PathBuf::from("http://127.0.0.1:9")),
    ];
    let (output, said) = rasp(root, &["init"], &env);
    assert_eq!(output.status.code(), Some(2), "{said}");
    for tool in ["markdown: lychee ", "shell: shellcheck ", "php: mago "] {
        assert_eq!(said.matches(tool).count(), 1, "{said}");
    }
    assert!(said.contains(" from github.com"), "{said}");
    assert!(!said.contains("https://"), "{said}");
    assert!(
        said.contains("3 tools are missing, so rasp cannot check every file here; run `rasp init` again when the reasons above are solved, or set a variable such as RASP_LYCHEE to your own copy"),
        "{said}"
    );
}
