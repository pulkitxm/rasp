#![cfg(all(feature = "python", feature = "js"))]

use std::process::Command;

#[test]
fn the_number_of_threads_for_scripts_holds_beside_ruff_configs() {
    let nested: [&[&str]; 3] = [&[], &["a"], &["a", "b", "c"]];
    for folders in nested {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join("a.js"), "export const a = 1;\n").unwrap();
        for folder in folders {
            let folder = dir.path().join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("ruff.toml"), "line-length = 90\n").unwrap();
        }
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--threads=1", "--format=default"])
            .current_dir(dir.path())
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let text =
            String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
        assert!(text.contains("using 1 threads"), "{folders:?}: {text}");
    }
}
