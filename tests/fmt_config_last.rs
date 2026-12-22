#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;

#[test]
fn a_formatter_config_is_formatted_after_the_files_it_applies_to() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    let config = root.join(".clang-format");
    std::fs::write(&config, "IndentWidth:   8\n").unwrap();
    for n in 0..60 {
        std::fs::write(root.join(format!("src/part{n}.c")), "int a;\n").unwrap();
    }
    let seen = dir.path().join("seen");
    let tool = dir.path().join("clang-format");
    std::fs::write(
        &tool,
        format!(
            "#!/bin/sh\nsleep 0.05\ncat '{}' >> '{}'\nexec cat\n",
            config.display(),
            seen.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(&root)
        .env("RASP_CLANG_FORMAT", &tool)
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let seen = std::fs::read_to_string(seen).unwrap();
    assert_ne!(seen, "");
    assert!(
        seen.lines().all(|line| line == "IndentWidth:   8"),
        "{seen}"
    );
    assert_eq!(std::fs::read_to_string(config).unwrap(), "IndentWidth: 8\n");
}
