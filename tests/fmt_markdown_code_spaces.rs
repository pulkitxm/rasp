#![cfg(feature = "js")]

use std::process::Command;

fn formatted(name: &str, source: &str) -> String {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join(name);
    std::fs::write(&path, source).unwrap();
    let mut runs = Vec::new();
    for _ in 0..2 {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--no-cache", name])
            .current_dir(project.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(
            !String::from_utf8_lossy(&output.stderr).contains("left unformatted"),
            "{output:?}"
        );
        runs.push(std::fs::read_to_string(&path).unwrap());
    }
    assert_eq!(runs[0], runs[1], "second run of {source:?}");
    runs.swap_remove(0)
}

#[test]
fn a_code_block_keeps_the_spaces_at_the_end_of_its_lines() {
    for code in [
        "```txt\na  \nb\t\n\n  \n```\n",
        "```diff\n a\n \n-b \n+b\n```\n",
        "```\n  \n```\n",
        "```json\n  \n```\n",
        "    c  \n\n    d\n",
        "- a\n\n  ```sh\n  echo a \\ \n\n  echo b\n  ```\n",
        "> ```txt\n> a  \n> ```\n",
    ] {
        for name in ["a.md", "a.mdx"] {
            if name == "a.mdx" && code.starts_with("    ") {
                continue;
            }
            assert_eq!(
                formatted(name, &format!("*  x\n\ny\n\n{code}")),
                format!("- x\n\ny\n\n{code}"),
                "{name}"
            );
        }
    }
}
