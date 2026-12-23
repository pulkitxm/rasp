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

#[test]
fn check_fix_keeps_ignored_lines_in_a_file_with_a_bom_and_windows_line_ends() {
    let dir = fix(
        "check",
        &[(
            "a b.txt",
            "\u{feff}\u{e4}  # rasp-ignore\r\n# rasp-ignore-next-line trailing-whitespace, final-newline\r\n\u{1f600}\t\r\nc  \r\nlast  # rasp-ignore final-newline",
        )],
    );
    assert_eq!(
        read(dir.path(), "a b.txt"),
        "\u{feff}\u{e4}  # rasp-ignore\r\n# rasp-ignore-next-line trailing-whitespace, final-newline\r\n\u{1f600}\t\r\nc\r\nlast  # rasp-ignore final-newline"
    );
}
