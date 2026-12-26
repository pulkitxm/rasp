use std::process::Command;

#[test]
fn a_wrong_pattern_in_a_raspignore_is_named_in_every_folder() {
    for folder in ["", "sub/"] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("rasp.toml"), "root = true\n").unwrap();
        std::fs::write(dir.path().join("sub/a.md"), "x \n").unwrap();
        let ignore = dir.path().join(folder).join(".raspignore");
        std::fs::write(ignore, "a.md\nb[z-a]\n").unwrap();
        for args in [&["check"][..], &["fmt", "--check"], &["spell"]] {
            let ran = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(args)
                .current_dir(dir.path())
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&ran.stderr).replace('\\', "/");
            assert_eq!(ran.status.code(), Some(0), "{args:?}: {said}");
            let wanted = format!("warning: {folder}.raspignore: error parsing glob 'b[z-a]'");
            assert_eq!(said.matches(&wanted).count(), 1, "{args:?}: {said}");
        }
    }
}
