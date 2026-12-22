use std::path::Path;
use std::process::Command;

fn fix(command: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args([command, "--fix"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.contains("fixed 1 problem in 1 file"), "{text}");
    dir
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

#[test]
fn check_fix_keeps_lines_with_an_ignore_comment() {
    let dir = fix(
        "check",
        &[(
            "a.txt",
            "a   rasp-ignore trailing-whitespace  \nrasp-ignore-next-line\nb  \nc  \n",
        )],
    );
    assert_eq!(
        read(dir.path(), "a.txt"),
        "a   rasp-ignore trailing-whitespace  \nrasp-ignore-next-line\nb  \nc\n"
    );
}

#[test]
fn check_fix_keeps_a_custom_match_with_an_ignore_comment() {
    let dir = fix(
        "check",
        &[
            (
                "rasp.toml",
                "[[custom]]\nid = \"old\"\npattern = \"old\"\nmessage = \"old\"\nreplace = \"new\"\n",
            ),
            ("a.txt", "old # rasp-ignore custom/old\nold\n"),
        ],
    );
    assert_eq!(
        read(dir.path(), "a.txt"),
        "old # rasp-ignore custom/old\nnew\n"
    );
}

#[test]
fn spell_fix_keeps_lines_with_an_ignore_comment() {
    let dir = fix(
        "spell",
        &[("a.txt", "t\u{65}h cat # rasp-ignore typos\nt\u{65}h dog\n")],
    );
    assert_eq!(
        read(dir.path(), "a.txt"),
        "t\u{65}h cat # rasp-ignore typos\nthe dog\n"
    );
}
