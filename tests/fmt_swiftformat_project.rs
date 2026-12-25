#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;

const UNTIDY: &str = "func  greet(){\n    print( 1 )\n}\n";

#[test]
fn swift_files_of_a_swiftformat_project_are_skipped_on_every_run() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for folder in [".git", "Sources", "Tools"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    for (name, text) in [
        (".swiftformat", "--indent 4\n"),
        ("Sources/a.swift", UNTIDY),
        ("Tools/.swift-format", "{ \"version\": 1 }\n"),
        ("Tools/b.swift", UNTIDY),
        (
            ".git/swift-format",
            "#!/bin/sh\ncase \"$1\" in --version) echo 1 ;; *) echo formatted ;; esac\n",
        ),
    ] {
        std::fs::write(root.join(name), text).unwrap();
    }
    let tool = root.join(".git/swift-format");
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let rasp_with = |tool: &std::path::Path, args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("fmt")
            .args(args)
            .current_dir(&root)
            .env("RASP_CACHE_DIR", root.join(".git/cache"))
            .env("RASP_SWIFT_FORMAT", tool)
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr);
        (output.status.code(), said)
    };
    let rasp = |args: &[&str]| rasp_with(&tool, args);
    for _ in 0..3 {
        let (code, said) = rasp(&["."]);
        assert_eq!(code, Some(0), "{said}");
        assert_eq!(
            said.matches(
                "warning: Sources/a.swift belongs to SwiftFormat, which .swiftformat sets up (add a .swift-format file to use swift-format), so it was left unformatted"
            )
            .count(),
            1,
            "{said}"
        );
        assert!(said.contains("1 file skipped"), "{said}");
    }
    let sources = root.join("Sources");
    let sources = sources.to_str().unwrap();
    let (_, said) = rasp(&["--check", sources]);
    assert!(said.contains("which .swiftformat sets up"), "{said}");
    let (code, said) = rasp(&["--check", "--strict"]);
    assert_eq!(code, Some(2), "{said}");
    let (code, said) = rasp_with(&root.join("gone"), &["--check", "Sources"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("a.swift belongs to SwiftFormat"), "{said}");
    let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
    assert_eq!(read("Sources/a.swift"), UNTIDY);
    assert_eq!(read("Tools/b.swift"), "formatted\n");
}
