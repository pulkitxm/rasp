use std::path::Path;
use std::process::Command;

const BAD: &str = "fun bad() {\n    if (a)\n        //\n    else {\n        b()\n    }\n}\n";

#[test]
fn a_fix_that_would_change_the_code_is_not_written() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    write("Bad.kt", BAD);
    write("Good.kt", "val  good=1\n");
    let cache = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "."])
        .current_dir(Path::new(dir.path()))
        .env("RASP_CACHE_DIR", cache.path())
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
    let text = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert_ne!(output.status.code(), Some(0), "{text}");
    assert_eq!(read("Good.kt"), "val good = 1\n", "{text}");
    assert_eq!(read("Bad.kt"), BAD, "{text}");
    assert!(
        text.contains("Kotlin fixes left Bad.kt as it was")
            && text.contains("would change what the code in this file does"),
        "{text}"
    );
}
