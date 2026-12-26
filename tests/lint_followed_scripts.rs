use std::path::Path;
use std::process::Command;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("a project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    (dir, root)
}

fn lint(root: &Path, cache: Option<&Path>, options: &str) -> Vec<(String, String)> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root)
        .env("SHELLCHECK_OPTS", options)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RASP_NO_CACHE");
    _ = match cache {
        Some(dir) => command.env("RASP_CACHE_DIR", dir),
        None => command.env("RASP_NO_CACHE", "1"),
    };
    let output = command.output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
        panic!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    assert_eq!(
        report["failed"].as_array().map(Vec::len),
        Some(0),
        "{report}"
    );
    let found = report["diagnostics"].as_array().unwrap().iter();
    found
        .map(|item| {
            (
                item["path"].as_str().unwrap().to_owned(),
                item["message"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn a_script_reads_another_however_many_scripts_stand_between_them() {
    let (_dir, root) = project();
    for at in 0..300 {
        write(
            &root,
            &format!("m/{at:03}.sh"),
            "#!/bin/sh\necho \"$HOME\"\n",
        );
    }
    write(
        &root,
        "a/lib.sh",
        "#!/bin/sh\n. ./a/more.sh\nexport name=x\n",
    );
    write(&root, "a/more.sh", "#!/bin/sh\nexport other=y\n");
    let reader = "#!/bin/sh\n. ./a/lib.sh\necho \"$name $other $gone\"\necho $1\n";
    write(&root, "z/reader.sh", reader);
    let silent = reader.replace("\n.", "\n# shellcheck disable=SC1091\n.");
    write(&root, "z/silent.sh", &silent);
    for order in [false, true] {
        if order {
            std::fs::rename(root.join("a"), root.join("zz")).unwrap();
            for name in ["z/reader.sh", "z/silent.sh", "zz/lib.sh"] {
                let text = std::fs::read_to_string(root.join(name)).unwrap();
                write(&root, name, &text.replace("./a/", "./zz/"));
            }
        }
        let mut found = lint(&root, None, "");
        found.sort();
        let paths: Vec<&str> = found.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(
            paths,
            ["z/reader.sh", "z/reader.sh", "z/silent.sh", "z/silent.sh"],
            "{found:?}"
        );
        for (_, message) in &found {
            let is_real = message.contains("gone is referenced") || message.contains("globbing");
            assert!(is_real, "{found:?}");
        }
    }
}

#[test]
fn a_script_reads_the_one_beside_it_among_hundreds_with_its_name() {
    let (_dir, root) = project();
    write(&root, "aa.sh", "#!/bin/sh\necho a\n");
    for at in 100..800 {
        write(&root, &format!("p{at}/lib.sh"), "#!/bin/sh\nexport v=1\n");
        write(
            &root,
            &format!("p{at}/run.sh"),
            "#!/bin/sh\n# shellcheck source-path=SCRIPTDIR\n. ./lib.sh\necho \"$v\"\n",
        );
    }
    assert_eq!(lint(&root, None, ""), []);
}

#[test]
fn a_changed_script_that_a_step_reads_is_seen() {
    let (dir, root) = project();
    let cache = dir.path().join("cache");
    write(
        &root,
        ".github/workflows/ci.yml",
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: |\n          . ./ci/env.sh\n          echo $port\n",
    );
    write(&root, "ci/env.sh", "#!/bin/sh\n. ./ci/port.sh\n");
    write(&root, "ci/port.sh", "#!/bin/sh\nexport port=80\n");
    let steps = || {
        let found = lint(&root, Some(&cache), "");
        let mut found = found.into_iter();
        found.any(|(path, message)| path.contains("ci.yml") && message.contains("SC2086"))
    };
    assert!(!steps());
    assert!(!steps());
    write(
        &root,
        "ci/port.sh",
        "#!/bin/sh\nport=$(cat x)\nexport port\n",
    );
    assert!(steps());
}

#[test]
fn a_changed_file_that_the_options_make_shellcheck_follow_is_seen() {
    let (dir, root) = project();
    let cache = dir.path().join("cache");
    write(&root, "a.sh", "#!/bin/sh\n. ./env.inc\necho \"$name\"\n");
    write(&root, "env.inc", "name=x\n");
    assert_eq!(lint(&root, Some(&cache), "-x"), []);
    assert_eq!(lint(&root, Some(&cache), "-x"), []);
    write(&root, "env.inc", "other=x\n");
    let found = lint(&root, Some(&cache), "-x");
    assert!(
        found.iter().any(|(_, message)| message.contains("name")),
        "{found:?}"
    );
}

#[test]
fn a_changed_editorconfig_or_list_of_files_is_seen() {
    let (dir, root) = project();
    let cache = dir.path().join("cache");
    let quoted = |options: &str| {
        let found = lint(&root, Some(&cache), options);
        found
            .iter()
            .any(|(_, message)| message.contains("globbing"))
    };
    write(&root, "a.sh", "#!/bin/sh\necho $1\n");
    write(&root, ".editorconfig", "[*]\nshellcheck.disable=SC2086\n");
    assert!(!quoted(""));
    assert!(!quoted(""));
    write(&root, ".editorconfig", "[*]\n");
    assert!(quoted(""));

    let named = |options: &str| {
        let found = lint(&root, Some(&cache), options);
        found.iter().any(|(_, message)| message.contains("name"))
    };
    write(&root, "a.sh", "#!/bin/sh\n. ./env.inc\necho \"$name\"\n");
    write(
        &root,
        ".editorconfig",
        "[*]\nshellcheck.external-sources=true\n",
    );
    for options in ["", "--files-from=list"] {
        write(&root, "list", "env.inc\n");
        write(&root, "env.inc", "#!/bin/sh\nexport name=x\n");
        assert!(!named(options), "{options}");
        write(&root, "env.inc", "#!/bin/sh\nexport other=x\n");
        assert!(named(options), "{options}");
        write(&root, ".editorconfig", "");
    }
}

#[cfg(unix)]
#[test]
fn a_link_that_points_to_another_script_is_seen() {
    let (dir, root) = project();
    let cache = dir.path().join("cache");
    write(&root, "run.sh", "#!/bin/sh\n. ./env.sh\necho \"$v\"\n");
    write(&root, "lib/a.sh", "#!/bin/sh\nexport v=1\n");
    write(&root, "lib/b.sh", "#!/bin/sh\nexport w=1\n");
    std::os::unix::fs::symlink("lib/a.sh", root.join("env.sh")).unwrap();
    assert_eq!(lint(&root, Some(&cache), ""), []);
    assert_eq!(lint(&root, Some(&cache), ""), []);
    std::fs::remove_file(root.join("env.sh")).unwrap();
    std::os::unix::fs::symlink("lib/b.sh", root.join("env.sh")).unwrap();
    assert_ne!(lint(&root, Some(&cache), ""), []);
    std::fs::remove_file(root.join("env.sh")).unwrap();
    assert_ne!(lint(&root, Some(&cache), ""), []);
    std::os::unix::fs::symlink("lib/a.sh", root.join("env.sh")).unwrap();
    assert_eq!(lint(&root, Some(&cache), ""), []);
    write(&root, "lib/a.inc", "#!/bin/sh\nexport v=1\n");
    std::fs::remove_file(root.join("env.sh")).unwrap();
    std::os::unix::fs::symlink("lib/a.inc", root.join("env.sh")).unwrap();
    assert_ne!(lint(&root, Some(&cache), ""), []);
}

#[cfg(unix)]
#[test]
fn a_link_in_a_source_path_or_through_a_folder_is_seen() {
    let (dir, root) = project();
    let cache = dir.path().join("cache");
    write(&root, "src/a.sh", "#!/bin/sh\nexport v=1\n");
    write(&root, "src/b.sh", "#!/bin/sh\nexport w=1\n");
    write(&root, ".shellcheckrc", "source-path=lib\n");
    write(&root, "lib/README", "");
    write(&root, "bin/run.sh", "#!/bin/sh\n. env.sh\necho \"$v\"\n");
    let link = |to: &str, at: &str| {
        drop(std::fs::remove_file(root.join(at)));
        std::os::unix::fs::symlink(to, root.join(at)).unwrap();
    };
    link("../src/a.sh", "lib/env.sh");
    assert_eq!(lint(&root, Some(&cache), ""), []);
    link("../src/b.sh", "lib/env.sh");
    assert_ne!(lint(&root, Some(&cache), ""), []);

    write(&root, "bin/run.sh", "#!/bin/sh\n. ./up/a.sh\necho \"$v\"\n");
    link("gone", "up");
    assert_ne!(lint(&root, Some(&cache), ""), []);
    link("src", "up");
    assert_eq!(lint(&root, Some(&cache), ""), []);
}

#[cfg(unix)]
#[test]
fn a_step_that_names_a_pipe_or_a_device_does_not_stop_the_run() {
    let (dir, root) = project();
    let cache = dir.path().join("cache");
    write(&root, "ci/env.sh", "#!/bin/sh\nexport port=80\n");
    write(
        &root,
        ".github/workflows/ci.yml",
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: |\n          . ./ci/env.sh && head -c 8 </dev/zero\n          source /dev/stdin <./pipe\n",
    );
    let made = Command::new("mkfifo").arg(root.join("pipe")).status();
    assert!(made.unwrap().success());
    drop(lint(&root, Some(&cache), ""));
}

#[test]
fn a_file_that_a_local_action_runs_is_seen_when_it_comes_and_goes() {
    let (dir, root) = project();
    let cache = dir.path().join("cache");
    write(
        &root,
        ".github/workflows/ci.yml",
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: ./act\n",
    );
    write(
        &root,
        "act/action.yml",
        "name: act\ndescription: d\nruns:\n  using: node20\n  main: index.js\n",
    );
    let missing = || {
        let found = lint(&root, Some(&cache), "");
        found
            .iter()
            .any(|(_, message)| message.contains("index.js"))
    };
    assert!(missing());
    write(&root, "act/index.js", "");
    assert!(!missing());
    std::fs::remove_file(root.join("act/index.js")).unwrap();
    assert!(missing());
}
