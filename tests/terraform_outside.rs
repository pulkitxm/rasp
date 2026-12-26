use std::path::Path;
use std::process::Command;

const UNUSED: &str = "terraform {\n  required_version = \">= 1.2\"\n}\nlocals {\n  used = 1\n}\n";

fn lint(root: &Path, target: &str) -> (Vec<String>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", target])
        .current_dir(root)
        .env("RASP_OFFLINE", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}"));
    let mut found: Vec<String> = report["diagnostics"]
        .as_array()
        .unwrap_or_else(|| panic!("{report}"))
        .iter()
        .map(|found| {
            let path = found["path"]
                .as_str()
                .unwrap_or_default()
                .replace('\\', "/");
            let place = path
                .rsplit_once("/.all/")
                .map_or(&*path, |(_, below)| below);
            format!("{place} {}", found["rule"].as_str().unwrap_or_default())
        })
        .collect();
    found.sort();
    (found, String::from_utf8_lossy(&output.stderr).into_owned())
}

#[test]
fn only_the_dot_folders_of_a_project_outside_are_skipped() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let all = dir.path().join(".all");
    for (name, text) in [
        ("here/rasp.toml", ""),
        ("loose/main.tf", UNUSED),
        ("loose/.terraform/modules/x/main.tf", UNUSED),
        ("project/.git/HEAD", ""),
        ("project/net/main.tf", UNUSED),
        ("project/.old/main.tf", UNUSED),
    ] {
        let path = all.join(name);
        std::fs::create_dir_all(path.parent().unwrap_or(&all))
            .unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
    }
    let here = all.join("here");
    let rule = "tflint/terraform_unused_declarations";
    let (found, shown) = lint(&here, "../loose");
    assert_eq!(found, [format!("loose/main.tf {rule}")], "{shown}");
    let (found, shown) = lint(&here, "../project");
    assert_eq!(found, [format!("project/net/main.tf {rule}")], "{shown}");
    let (found, shown) = lint(&here, "../loose/.terraform/modules/x/main.tf");
    assert_eq!(found, [""; 0], "{shown}");
    assert!(shown.contains("is not linted"), "{shown}");
}
