use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn project(files: &[(&str, String)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in files {
        std::fs::write(root.join(rel), text).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .output()
        .unwrap()
}

fn printed(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn nested(depth: usize) -> Vec<(&'static str, String)> {
    vec![
        (
            "styles.css",
            format!("{}color:red;{}\n", "a{".repeat(depth), "}".repeat(depth)),
        ),
        ("quotes.md", format!("{} x\n", ">".repeat(depth))),
        (
            "loops.js",
            format!("let c = 0;\n{}c++;\n", "for (;;) ".repeat(depth)),
        ),
        (
            "data.json",
            format!("{}{}\n", "[".repeat(depth), "]".repeat(depth)),
        ),
        (
            "page.html",
            format!("{}x{}\n", "<div>".repeat(depth), "</div>".repeat(depth)),
        ),
        (
            "config.yaml",
            (0..depth).fold(String::new(), |mut yaml, level| {
                yaml.push_str(&"  ".repeat(level));
                yaml.push_str("a:\n");
                yaml
            }) + &"  ".repeat(depth)
                + "b: 1\n",
        ),
    ]
}

#[test]
fn deeply_nested_files_format_on_large_stacks() {
    let files = nested(400);
    let (_dir, root) = project(&files);
    let output = rasp(&root, &["fmt", "."]);
    assert!(output.status.success(), "{}", printed(&output));
    let again = rasp(&root, &["fmt", "--check", "."]);
    assert!(again.status.success(), "{}", printed(&again));
    for (rel, _) in &files {
        let (_one, single) = project(&[(rel, std::fs::read_to_string(root.join(rel)).unwrap())]);
        let output = rasp(&single, &["fmt", "--check", rel]);
        assert!(output.status.success(), "{rel}: {}", printed(&output));
    }
}

#[test]
fn files_nested_too_deep_are_errors_and_the_rest_still_formats() {
    let mut files = nested(5000);
    files.push(("messy.json", "{\"a\":1,\n\"b\":[1,2]}\n".to_owned()));
    let (_dir, root) = project(&files);
    let output = rasp(&root, &["fmt", "."]);
    let text = printed(&output);
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(!text.contains("overflowed"), "{text}");
    for (rel, original) in &files {
        let now = std::fs::read_to_string(root.join(rel)).unwrap();
        if *rel == "messy.json" {
            assert_eq!(now, "{ \"a\": 1, \"b\": [1, 2] }\n");
        } else {
            assert!(
                text.lines()
                    .any(|line| line.starts_with(&format!("failed {rel} "))
                        && line.ends_with("nested more than 1000 levels deep, too deep to format")),
                "{rel} not reported in {text}"
            );
            assert_eq!(&now, original, "{rel} was rewritten");
        }
    }
}
