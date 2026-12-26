#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Output};

fn limited(root: &Path, limit: u32, args: &str) -> Command {
    let mut command = Command::new("sh");
    _ = command
        .args(["-c", &format!("ulimit -n {limit}; exec \"$0\" {args}")])
        .arg(env!("CARGO_BIN_EXE_rasp"))
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env("RAYON_NUM_THREADS", "32")
        .env_remove("GITHUB_ACTIONS");
    command
}

fn said(output: &Output) -> String {
    [&*output.stdout, &*output.stderr]
        .map(String::from_utf8_lossy)
        .concat()
}

fn lines(output: &Output) -> Vec<String> {
    let text = String::from_utf8_lossy(&output.stdout);
    let mut lines: Vec<_> = text.lines().map(str::to_owned).collect();
    lines.sort();
    lines
}

#[test]
fn no_command_loses_a_file_when_few_files_may_be_open() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for number in 0..300 {
        let folder = dir.path().join(format!("d{number}/e"));
        std::fs::create_dir_all(&folder).unwrap();
        for (name, text) in [
            ("e/.gitignore", "*.log\n"),
            ("e/a.log", "text\n"),
            ("e/a.txt", "text\n"),
            ("pyproject.toml", "[tool.ruff]\nline-length = 90\n"),
            ("a.py", "import os\n"),
            (".oxlintrc.json", "{\"rules\":{\"no-var\":\"error\"}}\n"),
            ("b.js", "var text = 1;\nconsole.log(text);\n"),
        ] {
            std::fs::write(folder.with_file_name(name), text).unwrap();
        }
    }
    for args in [
        "grep -j32 -c text",
        "files -j32",
        "loc --format json",
        "check --quiet",
        "lint --quiet",
        "spell --quiet",
    ] {
        let expected = limited(dir.path(), 256, args).output().unwrap();
        for _ in 0..4 {
            let output = limited(dir.path(), 9, args).output().unwrap();
            let text = said(&output);
            assert!(!text.contains("open files"), "{args}: {text}");
            assert_eq!(output.status, expected.status, "{args}: {text}");
            assert_eq!(lines(&output), lines(&expected), "{args}: {text}");
        }
    }
}

#[test]
fn no_config_is_lost_when_few_files_may_be_open() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(
        dir.path().join("rasp.toml"),
        "[rules]\nclang-tidy = \"off\"\nshellcheck = \"off\"\ndart = \"off\"\n",
    )
    .unwrap();
    for number in 0..60 {
        let folder = dir.path().join(format!("d{number}"));
        std::fs::create_dir_all(&folder).unwrap();
        for (name, text) in [
            (".gitignore", "ignored.py\n"),
            ("ignored.py", "import os\n"),
            (".clang-format", "IndentWidth: 8\n"),
            ("a.c", "int main() {\n        return 0;\n}\n"),
            (".swiftlint.yml", "disabled_rules:\n  - force_cast\n"),
            ("a.swift", "let number = text as! String\n"),
            (".rubocop.yml", "AllCops:\n  DisabledByDefault: true\n"),
            ("a.rb", "a = 1\n"),
            ("pubspec.yaml", "name: a\nenvironment:\n  sdk: ^3.5.0\n"),
            ("analysis_options.yaml", "formatter:\n  page_width: 40\n"),
            ("a.dart", "void main() {\n  print('a');\n}\n"),
            (
                ".tflint.hcl",
                "rule \"terraform_unused_declarations\" {\n  enabled = false\n}\n",
            ),
            ("main.tf", "variable \"a\" {\n  type = string\n}\n"),
            (
                ".editorconfig",
                "[*.js]\nindent_style = space\nindent_size = 4\n",
            ),
            ("a.js", "if (a) {\n    b();\n}\n"),
            ("typos.toml", "[default.extend-words]\nteh = \"teh\"\n"),
            ("a.txt", "teh\n"),
            ("package.json", "{ \"name\": \"a\", \"main\": \"a.js\" }\n"),
        ] {
            std::fs::write(folder.join(name), text).unwrap();
        }
    }
    for args in [
        "lint --quiet",
        "fmt --check --quiet",
        "spell --quiet d1",
        "deadcode --quiet",
    ] {
        let expected = limited(dir.path(), 256, args).output().unwrap();
        for _ in 0..4 {
            let output = limited(dir.path(), 9, args).output().unwrap();
            let text = said(&output);
            assert!(!text.contains("cannot read"), "{args}: {text}");
            assert!(!text.contains("open files"), "{args}: {text}");
            assert_eq!(output.status, expected.status, "{args}: {text}");
            assert_eq!(lines(&output), lines(&expected), "{args}: {text}");
        }
    }
}

#[test]
fn every_program_starts_when_few_files_may_be_open() {
    let dir = tempfile::tempdir().unwrap();
    for number in 0..60 {
        std::fs::write(dir.path().join(format!("{number}.sh")), "echo 1\n").unwrap();
    }
    let tools = tempfile::tempdir().unwrap();
    let shfmt = tools.path().join("shfmt");
    std::fs::write(&shfmt, "#!/bin/sh\nexec cat\n").unwrap();
    std::fs::set_permissions(&shfmt, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = limited(dir.path(), 16, "fmt --check")
        .env("RASP_SHFMT", &shfmt)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", said(&output));
}

#[cfg(debug_assertions)]
#[test]
fn saves_that_take_long_leave_files_for_the_readers() {
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let dir = tempfile::tempdir().unwrap();
    for number in 0..61 {
        let path = dir.path().join(format!("{number}.json"));
        std::fs::write(path, "{\"a\":1}\n").unwrap();
    }
    let pauses = tempfile::tempdir().unwrap();
    for point in ["checked", "swapped"] {
        std::fs::write(pauses.path().join(point), "").unwrap();
    }
    let mut run = limited(dir.path(), 16, "fmt 3<. 4<. 5<. 6<. 7<.")
        .env("RASP_PAUSE_SAVES", pauses.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let [first, second] = ["checked.reached", "swapped.reached"].map(|at| pauses.path().join(at));
    let started = Instant::now();
    while !first.exists() {
        assert!(started.elapsed() < Duration::from_mins(1), "no pause");
        assert!(run.try_wait().unwrap().is_none(), "nothing was saved");
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(1500));
    let took_the_rest = second.exists();
    for point in [&first, &second] {
        while std::fs::remove_file(point).is_err() && run.try_wait().unwrap().is_none() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let output = run.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", said(&output));
    assert!(!took_the_rest, "{}", said(&output));
}
