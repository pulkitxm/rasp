use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

struct Ran {
    code: Option<i32>,
    stdout: String,
    both: String,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("a project");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let project = Self { _dir: dir, root };
        project.write("home/.config/none", "");
        for (rel, text) in files {
            project.write(rel, text);
        }
        project
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        let settings = self.root.join("home");
        _ = command
            .args(args)
            .current_dir(&self.root)
            .env("PATH", "")
            .env("HOME", &settings)
            .env("AppData", settings.join(".config"))
            .env_remove("XDG_CONFIG_HOME")
            .env("RASP_CACHE_DIR", self.root.join("cache"))
            .env("RASP_TOOLS_DIR", self.root.join("tools"))
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .env("https_proxy", "http://127.0.0.1:9")
            .env("NO_COLOR", "1")
            .env_remove("GITHUB_ACTIONS");
        command
    }

    fn rasp(&self, args: &[&str]) -> Ran {
        Ran::from(&self.command(args).output().unwrap())
    }

    fn rasp_reads(&self, args: &[&str], text: &str) -> Ran {
        let mut child = self
            .command(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(text.as_bytes()).unwrap();
        drop(stdin);
        Ran::from(&child.wait_with_output().unwrap())
    }
}

impl Ran {
    fn from(output: &std::process::Output) -> Self {
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr);
        Self {
            code: output.status.code(),
            both: format!("{stdout}{stderr}"),
            stdout,
        }
    }
}

const UGLY: &str = "if a; then\n  b   >c\nfi\n";
const NEAT: &str = "if a; then\n\tb >c\nfi\n";

#[test]
fn every_kind_of_script_is_formatted_without_a_program_or_a_download() {
    let kinds = [
        ("a.sh", UGLY, NEAT),
        ("b.bash", "a=( 1  2 )\n", "a=(1 2)\n"),
        (
            "c.bats",
            "@test \"x\" {\n  a  b\n}\n",
            "@test \"x\" {\n\ta b\n}\n",
        ),
        ("d.ksh", UGLY, NEAT),
        ("e.mksh", "x=${ a  b; }\n", "x=${ a b;}\n"),
        (
            "f.sh",
            "#!/bin/mksh\nx=${ a  b; }\n",
            "#!/bin/mksh\nx=${ a b;}\n",
        ),
        (
            "g.sh",
            "#!/usr/bin/env zsh\na  b\n",
            "#!/usr/bin/env zsh\na b\n",
        ),
    ];
    let project = Project::new(&kinds.map(|(name, ugly, _)| (name, ugly)));
    let first = project.rasp(&["fmt", "."]);
    assert_eq!(first.code, Some(0), "{}", first.both);
    assert!(first.stdout.contains("formatted 7 files"), "{}", first.both);
    for (name, _, neat) in kinds {
        assert_eq!(project.read(name), neat, "{name}");
    }
    let second = project.rasp(&["fmt", "--check", "."]);
    assert_eq!(second.code, Some(0), "{}", second.both);
    assert!(!project.root.join("tools").exists());
}

#[test]
fn a_script_from_stdin_is_formatted_without_a_program() {
    let project = Project::new(&[]);
    let ran = project.rasp_reads(&["fmt", "--stdin-filepath", "a.sh"], UGLY);
    assert_eq!(
        (ran.code, ran.stdout.as_str()),
        (Some(0), NEAT),
        "{}",
        ran.both
    );
    let ran = project.rasp_reads(&["fmt", "--stdin-filepath", "a.sh"], "if a; then\n");
    assert_eq!(ran.code, Some(2), "{}", ran.both);
    assert!(
        ran.both
            .contains("a.sh:1:7: `then` must be followed by a statement list"),
        "{}",
        ran.both
    );
}

#[test]
fn a_changed_user_config_formats_the_scripts_again() {
    let project = Project::new(&[("a.sh", UGLY)]);
    let config = if cfg!(target_os = "macos") {
        "home/Library/Application Support/shfmt/editorconfig"
    } else {
        "home/.config/shfmt/editorconfig"
    };
    for width in [2, 3] {
        project.write(
            config,
            &format!("[*]\nindent_style = space\nindent_size = {width}\n"),
        );
        let ran = project.rasp(&["fmt", "."]);
        assert_eq!(ran.code, Some(0), "{}", ran.both);
        let indent = " ".repeat(width);
        assert_eq!(
            project.read("a.sh"),
            format!("if a; then\n{indent}b >c\nfi\n")
        );
    }
}

#[test]
fn a_script_that_prints_its_own_lines_is_left_and_named() {
    let script = "a;b\ntail -n +4 \"$0\"\nexit\nsome   text\n";
    let project = Project::new(&[("a.sh", script), ("b.sh", UGLY)]);
    let check = project.rasp(&["fmt", "--check", "a.sh"]);
    assert_eq!(check.code, Some(2), "{}", check.both);
    let ran = project.rasp(&["fmt", "."]);
    assert_eq!(ran.code, Some(0), "{}", ran.both);
    assert!(
        ran.both
            .contains("reads its own lines, which formatting would change"),
        "{}",
        ran.both
    );
    assert_eq!(project.read("a.sh"), script);
    assert_eq!(project.read("b.sh"), NEAT);
}

#[test]
fn a_script_with_data_that_is_not_text_stays_as_it_is() {
    let project = Project::new(&[("b.sh", UGLY)]);
    let script = b"a  b\ntail -n +4 \"$0\" | tar xz\nexit\n\x1f\x8b\x08\x00\xff\xfe\n";
    std::fs::write(project.root.join("a.sh"), script).unwrap();
    let ran = project.rasp(&["fmt", "."]);
    assert!(ran.both.contains("a.sh"), "{}", ran.both);
    assert_eq!(std::fs::read(project.root.join("a.sh")).unwrap(), script);
    assert_eq!(project.read("b.sh"), NEAT);
}
