use std::path::Path;
use std::process::Command;

const KEPT: &[(&str, &str)] = &[
    (
        "import  B\n\n// first\n\n// second\n\nimport A\n",
        "import B\n\n// first\n\n// second\n\nimport A\n",
    ),
    (
        "let x=1\n/* lost */\n\nimport A\n",
        "let x = 1\n/* lost */\n\nimport A\n",
    ),
    (
        "import B // b\nimport A // a\nlet x=1 // c\n",
        "import A // a\nimport B // b\n\nlet x = 1 // c\n",
    ),
    (
        "let a=1 // a\r\nlet b = 2\r\n/* c */\r\nlet s = \"\"\"\r\n  x\r\n  \"\"\"\r\n",
        "let a = 1 // a\nlet b = 2\n/* c */\nlet s = \"\"\"\n  x\n  \"\"\"\n",
    ),
    (
        "#!/usr/bin/swift\r\nlet a=1 // a\r\nlet b = 2\r\n",
        "#!/usr/bin/swift\nlet a = 1 // a\nlet b = 2\n",
    ),
    (
        "let a = 1\rlet  b = 2 // x\r",
        "let a = 1\nlet b = 2 // x\n",
    ),
    (
        "let s = \"\\(kind ?? \"image/*\")\"\nlet xs: Array<Int> = []\n",
        "let s = \"\\(kind ?? \"image/*\")\"\nlet xs: [Int] = []\n",
    ),
    (
        "let r = \"\"\"\n  a 5\" disk\n  \"\"\"\nlet m = \"image/*\"\nlet x: Array<Int> = []\n",
        "let r = \"\"\"\n  a 5\" disk\n  \"\"\"\nlet m = \"image/*\"\nlet x: [Int] = []\n",
    ),
];

const TWICE: &str = "e/*k\n*/()\n";
const LOST: &str = "func f() {\n  if (a /* == */) { return }\n}\n";

fn fmt(root: &Path, text: &str) -> (Option<i32>, String, String) {
    let path = root.join("a.swift");
    std::fs::write(&path, text).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    if let Some(binary) = std::env::var_os("RASP_PARITY_SWIFT_FORMAT") {
        _ = command.env("RASP_SWIFT_FORMAT", binary);
    }
    let output = command
        .args(["fmt", "a.swift"])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let text = std::fs::read_to_string(&path).unwrap();
    (output.status.code(), printed, text)
}

#[test]
fn comments_stay_once_and_in_place() {
    if std::env::var_os("RASP_PARITY_SWIFT_FORMAT").is_none() {
        assert!(
            cfg!(windows) || std::env::var_os("CI").is_none(),
            "RASP_PARITY_SWIFT_FORMAT must be set in CI"
        );
        return;
    }
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    std::fs::write(
        project.path().join(".swift-format"),
        "{\"version\": 1, \"spacesBeforeEndOfLineComments\": 1}\n",
    )
    .unwrap();
    for (source, want) in KEPT {
        for _ in 0..2 {
            let (code, printed, text) = fmt(project.path(), source);
            assert_eq!(text, *want, "{printed}");
            assert_eq!(code, Some(0), "{printed}");
        }
    }
    for source in [TWICE, "e/*/**/\nk*/()\n"] {
        let (code, printed, text) = fmt(project.path(), source);
        assert_eq!(text, source, "{printed}");
        assert_eq!(code, Some(2), "{printed}");
    }
    let (code, printed, text) = fmt(project.path(), LOST);
    assert_eq!(text, LOST, "{printed}");
    assert!(
        printed.contains("would drop the comment with `/* == */`"),
        "{printed}"
    );
    assert_eq!(code, Some(2), "{printed}");
}
