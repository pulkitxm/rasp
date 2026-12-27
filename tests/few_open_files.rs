#![cfg(unix)]

#[path = "support/fake_formatter.rs"]
mod fake_formatter;
#[cfg(target_os = "linux")]
#[path = "support/signals.rs"]
mod signals;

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
        "lint --quiet . d0",
        "fmt --check --quiet . d0",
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
fn deep_folders_are_searched_in_full_when_few_files_may_be_open() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let write = |name: &str, text: &str| {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("schema.json", "{ \"required\": [\"b\"] }\n");
    write("package.json", "{ \"workspaces\": [\"**\"] }\n");
    for number in 0..8 {
        let mut folder = format!("d{number}");
        for level in 0..14 {
            folder = format!("{folder}/e{level}");
        }
        write(
            &format!("{folder}/package.json"),
            &format!("{{ \"name\": \"p{number}\" }}\n"),
        );
        let up = "../".repeat(15);
        write(
            &format!("{folder}/a.json"),
            &format!("{{ \"$schema\": \"{up}schema.json\" }}\n"),
        );
        write(
            &format!("words/{folder}/w{number}.json"),
            &format!("{{ \"k{number}\": \"v\" }}\n"),
        );
        write(&format!("site/{folder}/a.html"), "<img src=\"gone.png\">\n");
    }
    let found = |output: &Output| {
        let mut found = lines(output);
        found.retain(|line| !line.contains(" in "));
        found
    };
    for (args, code, shown) in [
        ("schema validate", 1, "d7/"),
        ("workspaces", 0, "p7"),
        ("i18n merge --keep-prefix --dry-run words", 0, "k7"),
        ("audit web --static-only site", 1, "8 static error"),
    ] {
        let expected = limited(root, 256, args).output().unwrap();
        assert_eq!(expected.status.code(), Some(code), "{}", said(&expected));
        assert!(said(&expected).contains(shown), "{}", said(&expected));
        let output = limited(root, 9, args).output().unwrap();
        assert_eq!(output.status, expected.status, "{args}: {}", said(&output));
        assert_eq!(found(&output), found(&expected), "{args}");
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
fn java_and_kotlin_lose_no_file_or_setting_when_few_files_may_be_open() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let rules = "root = true\n[*.{kt,java}]\nindent_size = 2\n";
    for number in 0..200 {
        let folder = dir.path().join(format!("d{number}"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(".editorconfig"), rules).unwrap();
        std::fs::write(folder.join("Main.kt"), "fun main() {\n  println(1)\n}\n").unwrap();
        std::fs::write(folder.join("A.java"), "class A {int a;}\n").unwrap();
    }
    for args in ["lint", "fmt --check"] {
        let expected = limited(dir.path(), 256, args).output().unwrap();
        for name in ["d7/A.java", "d150/A.java"] {
            assert!(said(&expected).contains(name), "{}", said(&expected));
        }
        for _ in 0..4 {
            let output = limited(dir.path(), 9, args).output().unwrap();
            let text = said(&output);
            assert!(!text.contains("open files"), "{args}: {text}");
            assert_eq!(output.status, expected.status, "{args}: {text}");
            let without_time = |output: &Output| {
                let mut lines = lines(output);
                lines.retain(|line| !line.contains(" files in "));
                lines
            };
            assert_eq!(
                without_time(&output),
                without_time(&expected),
                "{args}: {text}"
            );
        }
    }
}

#[test]
fn every_program_starts_when_few_files_may_be_open() {
    let dir = tempfile::tempdir().unwrap();
    for number in 0..60 {
        std::fs::write(dir.path().join(format!("{number}.rb")), "a = 1\n").unwrap();
    }
    let tools = tempfile::tempdir().unwrap();
    let formatter = fake_formatter::that_prints(tools.path(), "cat");
    let output = limited(dir.path(), 16, "fmt --check")
        .env(fake_formatter::VARIABLE, &formatter)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", said(&output));
}

#[test]
fn every_python_file_is_saved_when_few_files_may_be_open() {
    for limit in [14, 16] {
        let dir = tempfile::tempdir().unwrap();
        for number in 0..60 {
            std::fs::write(dir.path().join(format!("{number}.py")), "x=1\n").unwrap();
        }
        let output = limited(dir.path(), limit, "fmt").output().unwrap();
        assert!(output.status.success(), "{limit}: {}", said(&output));
        for number in 0..60 {
            let text = std::fs::read_to_string(dir.path().join(format!("{number}.py"))).unwrap();
            assert_eq!(text, "x = 1\n", "{limit}: {number}");
        }
    }
}

#[test]
fn long_files_are_copied_for_a_formatter_when_few_files_may_be_open() {
    let dir = tempfile::tempdir().unwrap();
    let text = format!("a = 1\n# {}\n", "x".repeat(400_000));
    for number in 0..60 {
        std::fs::write(dir.path().join(format!("{number}.rb")), &text).unwrap();
    }
    let tools = tempfile::tempdir().unwrap();
    let formatter = fake_formatter::that_prints(tools.path(), "cat");
    for _ in 0..10 {
        let output = limited(dir.path(), 16, "fmt --check")
            .env(fake_formatter::VARIABLE, &formatter)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", said(&output));
    }
}

#[cfg(target_os = "linux")]
#[test]
fn an_interrupt_ends_the_wait_for_a_program_that_cannot_start() {
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    signals::are_heard();

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.rb"), "a = 1\n").unwrap();
    let mut run = limited(dir.path(), 8, "fmt --check")
        .env(fake_formatter::VARIABLE, "/bin/cat")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(2));
    assert!(run.try_wait().unwrap().is_none(), "it does not wait");
    let asked = Instant::now();
    let id = run.id().to_string();
    let sent = Command::new("kill").args(["-INT", &id]).status().unwrap();
    assert!(sent.success());
    _ = run.wait().unwrap();
    let took = asked.elapsed();
    assert!(took < Duration::from_secs(4), "{took:?}");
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

#[cfg(all(target_os = "linux", target_env = "gnu"))]
const TAKEN: &str = r#"
#define _GNU_SOURCE
#include <dirent.h>
#include <dlfcn.h>
#include <errno.h>
#include <string.h>
static int seen;
DIR *opendir(const char *name) {
    DIR *(*real)(const char *) = dlsym(RTLD_NEXT, "opendir");
    const char *last = strrchr(name, '/');
    if (last && !strcmp(last, "/taken") && __sync_add_and_fetch(&seen, 1) > 1) {
        errno = EMFILE;
        return 0;
    }
    return real(name);
}
"#;

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn a_folder_that_no_free_file_was_left_for_is_named_and_the_others_are_linted() {
    let tools = tempfile::tempdir().unwrap();
    let source = tools.path().join("taken.c");
    let library = tools.path().join("taken.so");
    std::fs::write(&source, TAKEN).unwrap();
    let built = Command::new("cc")
        .args(["-shared", "-fPIC", "-o"])
        .args([&library, &source])
        .arg("-ldl")
        .status()
        .unwrap();
    assert!(built.success());
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("taken")).unwrap();
    for (name, text) in [
        (".oxlintrc.json", "{\"rules\":{\"no-var\":\"error\"}}\n"),
        ("one.js", "var text = 1;\nconsole.log(text);\n"),
        ("taken/two.js", "var text = 2;\nconsole.log(text);\n"),
    ] {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .current_dir(dir.path())
        .env("LD_PRELOAD", &library)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = said(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("one.js\n"), "{text}");
    let named = text.lines().filter(|line| line.contains("taken")).count();
    assert_eq!(named, 1, "{text}");
}
