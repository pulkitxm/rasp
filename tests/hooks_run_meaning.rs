use std::path::{Path, PathBuf};
use std::process::Command;

struct Project {
    root: PathBuf,
    _dir: tempfile::TempDir,
}

impl Project {
    fn rasp(&self, args: &[&str]) -> (Option<i32>, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&self.root)
            .env_remove("GITHUB_ACTIONS")
            .env_remove("GITHUB_STEP_SUMMARY")
            .output()
            .unwrap();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        let said = format!("{}{}", text(&output.stdout), text(&output.stderr));
        (output.status.code(), said)
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn with(files: &[(&str, &str)]) -> Project {
    let dir = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(dir.path()).unwrap();
    for (name, text) in files {
        write(&root.join(name), text);
    }
    git(&root, &["init", "-q"]);
    Project { root, _dir: dir }
}

fn git(root: &Path, args: &[&str]) {
    let git = Command::new("git").args(args).current_dir(root).status();
    assert!(git.unwrap().success());
}

#[test]
fn a_commit_msg_hook_without_a_message_is_an_error() {
    let project = with(&[("rasp.toml", "[hooks.commit-msg]\nconventional = true\n")]);
    let (code, said) = project.rasp(&["hooks", "run", "commit-msg"]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("needs the file with the message"), "{said}");
}

#[cfg(unix)]
#[test]
fn a_hook_finds_the_tools_of_the_project() {
    use std::os::unix::fs::PermissionsExt as _;
    let project = with(&[
        (
            "rasp.toml",
            "[[hooks.pre-push.commands]]\nrun = \"own-tool\"\n",
        ),
        ("node_modules/.bin/own-tool", "#!/bin/sh\necho found it\n"),
    ]);
    let tool = project.root.join("node_modules/.bin/own-tool");
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (code, said) = project.rasp(&["hooks", "run", "pre-push"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("found it"), "{said}");
}

#[test]
fn a_hook_leaves_the_variables_of_the_shell_alone() {
    let run = "files=own; echo \"[${files}] [${1}] {1} {files}\"";
    let project = with(&[
        (
            "rasp.toml",
            &format!("[[hooks.pre-commit.commands]]\nrun = '{run}'\n"),
        ),
        ("a{1}.txt", "a\n"),
    ]);
    git(&project.root, &["add", "a{1}.txt"]);
    let (code, said) = project.rasp(&["hooks", "run", "pre-commit", "--", "one"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("[own] [one] one"), "{said}");
    assert!(said.contains("a{1}.txt"), "{said}");
}

#[test]
fn a_name_that_is_no_git_hook_is_an_error() {
    let project = with(&[]);
    let (code, said) = project.rasp(&["hooks", "run", "pre-commits"]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("`pre-commits` is not a git hook"), "{said}");
    let (code, said) = project.rasp(&["hooks", "run", "pre-commit"]);
    assert_eq!(code, Some(0), "{said}");
}

#[test]
fn a_file_name_between_quotes_starts_no_program() {
    let name = "$(echo ran).txt";
    for (run, wanted) in [
        ("echo \"{staged_files}\"", "$(echo ran).txt"),
        ("echo '{staged_files}'", "$(echo ran).txt"),
        ("echo \"new: {staged_files}\"", "new: '$(echo ran).txt'"),
        ("sh -c 'echo new: {staged_files}'", "new: $(echo ran).txt"),
        ("sh -c \"echo new: {staged_files}\"", "new: $(echo ran).txt"),
        ("echo new: {staged_files}", "new: $(echo ran).txt"),
    ] {
        let config =
            format!("[[hooks.pre-commit.commands]]\nglob = \"*.txt\"\nrun = '''\n{run}'''\n");
        let project = with(&[("rasp.toml", &config), (name, "a\n")]);
        git(&project.root, &["add", "."]);
        let (code, said) = project.rasp(&["hooks", "run", "pre-commit"]);
        assert_eq!(code, Some(0), "{run}: {said}");
        assert!(said.lines().any(|line| line == wanted), "{run}: {said}");
        let has_run = said.lines().any(|line| line.contains("ran.txt"));
        assert!(!has_run, "{run}: {said}");
    }
}

#[test]
fn a_hook_names_no_file_to_rasp_that_rasp_leaves_out() {
    let hook = |name: &str, run: &str| {
        format!("[[hooks.pre-commit.commands]]\nname = \"{name}\"\nrun = \"{run}\"\n")
    };
    let config = [
        "[files]\nexclude = [\"out/**\"]\n".to_owned(),
        hook("own", "echo {staged_files}"),
        hook("fmt", "rasp fmt {staged_files}"),
        hook("lint", "rasp lint {staged_files}"),
    ]
    .concat();
    let broken = "const a = ( ;\n";
    let project = with(&[
        ("rasp.toml", &config),
        (".raspignore", "/gen/\n"),
        ("gen/a.js", broken),
        ("out/a.js", broken),
        ("ui/vendor/a.js", broken),
    ]);
    git(&project.root, &["add", "gen", "out", "ui"]);
    let (code, said) = project.rasp(&["hooks", "run", "pre-commit"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("gen/a.js out/a.js ui/vendor/a.js"), "{said}");
    assert!(said.contains("rasp leaves these files out"), "{said}");
    write(&project.root.join("a.js"), broken);
    git(&project.root, &["add", "a.js"]);
    let (code, said) = project.rasp(&["hooks", "run", "pre-commit"]);
    assert_eq!(code, Some(1), "{said}");
}
