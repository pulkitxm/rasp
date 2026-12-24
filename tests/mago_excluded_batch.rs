use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

type Key = (String, u64, u64, String);

fn official(env: &str, name: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(env) {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "{env} must point at the official {name} in CI"
    );
    None
}

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, args: &[&str], env: &[(&str, &Path)]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(root)
        .env_remove("RASP_MAGO")
        .env_remove("GITHUB_ACTIONS");
    for (key, value) in env {
        _ = command.env(key, value);
    }
    command.output().unwrap()
}

fn rasp_findings(root: &Path, env: &[(&str, &Path)]) -> BTreeSet<Key> {
    let output = rasp(root, &["lint", "--output-format", "json", "."], env);
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "rasp lint printed invalid JSON ({e}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["path"].as_str().unwrap().to_owned(),
                d["line"].as_u64().unwrap(),
                d["column"].as_u64().unwrap(),
                d["rule"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn a_batch_of_files_mago_excludes_does_not_hide_other_findings() {
    let Some(_) = official("RASP_PARITY_MAGO", "mago") else {
        return;
    };
    let source = "<?php\n\n$a = array(1);\necho $a;\n";
    let names: Vec<_> = (0..300).map(|n| format!("generated/f{n:03}.php")).collect();
    let mut files = vec![
        ("mago.toml", "[source]\nexcludes = [\"generated/\"]\n"),
        ("src/a.php", source),
    ];
    files.extend(names.iter().map(|name| (name.as_str(), source)));
    let (_dir, root) = project(&files);
    let output = rasp(&root, &["lint", "."], &[]);
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(!text.contains("could not run"), "{text}");
    let found: BTreeSet<_> = rasp_findings(&root, &[])
        .into_iter()
        .map(|(path, ..)| path)
        .collect();
    assert_eq!(found, ["src/a.php".to_owned()].into());
}

#[test]
fn files_linted_in_several_parts_have_the_findings_of_one_run() {
    let Some(mago) = official("RASP_PARITY_MAGO", "mago") else {
        return;
    };
    let texts: Vec<(String, String)> = (0..700)
        .map(|n| {
            let text = match n % 7 {
                0 => String::new(),
                1 => format!("<?php\r\n\r\n$a = array({n});\r\necho $a;\r\n"),
                2 => format!("\u{feff}<?php\nfunction same($a) {{ return array('\u{e9}{n}'); }}"),
                3 => "<?php\nfunction broken( {\n".to_owned(),
                4 => "<?php\n\nclass Same { var $a = array(); }\n".to_owned(),
                _ => format!("<?php\n\n$a = array({n});\necho $a;\n"),
            };
            (format!("dir {}/f{n:03}.php", n % 5), text)
        })
        .collect();
    let files: Vec<_> = texts
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let (_dir, root) = project(&files);
    let output = Command::new(mago)
        .args(["lint", "--reporting-format", "json"])
        .args(files.iter().map(|(name, _)| name))
        .current_dir(&root)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut expected: Vec<Key> = Vec::new();
    for issue in report["issues"].as_array().unwrap() {
        let annotations = issue["annotations"].as_array().unwrap();
        let at = annotations
            .iter()
            .find(|a| a["kind"] == "Primary")
            .unwrap_or(&annotations[0]);
        expected.push((
            at["span"]["file_id"]["name"].as_str().unwrap().to_owned(),
            at["span"]["start"]["line"].as_u64().unwrap(),
            at["span"]["start"]["column"].as_u64().unwrap(),
            format!("mago/{}", issue["code"].as_str().unwrap()),
        ));
    }
    let expected: BTreeSet<Key> = expected.into_iter().collect();
    assert!(expected.len() > 700, "{}", expected.len());
    assert_eq!(rasp_findings(&root, &[]), expected);
}
