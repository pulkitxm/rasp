#![cfg(all(unix, feature = "python", feature = "js"))]

use std::process::Command;

#[test]
fn a_file_and_the_link_to_it_count_once_however_the_folder_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("sub");
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("main.py"), "x = 1\n").unwrap();
    std::fs::write(sub.join("x.js"), "export const a = 1;\n").unwrap();
    std::os::unix::fs::symlink("main.py", sub.join("run.sh")).unwrap();
    std::os::unix::fs::symlink("x.js", sub.join("y.sh")).unwrap();
    for target in ["sub", "./sub", "./sub/", "sub//", "sub/."] {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", target, "--format", "json"])
            .current_dir(dir.path())
            .env("RASP_NO_CACHE", "1")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        let report: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(report["filesChecked"], 2, "{target}: {text}");
    }
}
