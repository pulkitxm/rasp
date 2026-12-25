use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

type Key = (String, u64, u64, String);

fn official() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RASP_PARITY_TFLINT") {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "RASP_PARITY_TFLINT must point at the official tflint binary in CI"
    );
    None
}

const FILES: &[(&str, &str)] = &[
    (
        "main.tf",
        "variable \"unused\" {}\n\nresource \"null_resource\" \"x\" {\n  triggers = {\n    a = \"${var.region}\"\n  }\n}\n\nvariable \"region\" {\n  type = string\n}\n",
    ),
    (
        "modules/net/main.tf",
        "variable \"cidr\" {}\n\noutput \"id\" {\n  value = \"x\"\n}\n",
    ),
    (".hidden/main.tf", "variable \"unused\" {}\n"),
];

fn project(config: Option<&str>) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    for (rel, text) in FILES {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    if let Some(config) = config {
        std::fs::write(root.join(".tflint.hcl"), config).unwrap();
    }
    (dir, root)
}

fn tflint_findings(tflint: &Path, root: &Path) -> BTreeSet<Key> {
    let mut command = Command::new(tflint);
    _ = command.args(["--recursive", "--format=json", "--force"]);
    if root.join(".tflint.hcl").is_file() {
        _ = command.arg(format!("--config={}", root.join(".tflint.hcl").display()));
    }
    let output = command.current_dir(root).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "tflint printed invalid JSON ({e}): {}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    report["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|issue| {
            (
                issue["range"]["filename"]
                    .as_str()
                    .unwrap()
                    .replace('\\', "/"),
                issue["range"]["start"]["line"].as_u64().unwrap().max(1),
                issue["range"]["start"]["column"].as_u64().unwrap().max(1),
                format!("tflint/{}", issue["rule"]["name"].as_str().unwrap()),
            )
        })
        .collect()
}

fn rasp_findings(root: &Path) -> BTreeSet<Key> {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root)
        .env("RASP_OFFLINE", "1")
        .env("RASP_TOOLS_DIR", root.join("no-tools"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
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
        .filter(|d| d["rule"].as_str().unwrap().starts_with("tflint/"))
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
fn lint_matches_tflint() {
    let Some(tflint) = official() else {
        return;
    };
    let (_dir, root) = project(None);
    let want = tflint_findings(&tflint, &root);
    assert!(
        want.iter()
            .any(|(_, _, _, rule)| rule == "tflint/terraform_deprecated_interpolation"),
        "{want:?}"
    );
    assert!(
        want.iter().any(|(path, ..)| path == "modules/net/main.tf"),
        "{want:?}"
    );
    assert_eq!(rasp_findings(&root), want);
}

#[test]
fn modules_with_json_files_match_tflint() {
    let Some(tflint) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (path, text) in [
        (
            "mixed/main.tf.json",
            "{\n  \"resource\": {\n    \"null_resource\": {\"a\": {\"triggers\": {\"x\": \"${var.used}\"}}}\n  },\n  \"variable\": {\"unused\": {}}\n}\n",
        ),
        (
            "mixed/variables.tf",
            "variable \"used\" {\n  type = string\n}\n",
        ),
        ("only/main.tf.json", "{\"locals\": {\"never\": 1}}\n"),
        ("broken/main.tf.json", "{\"locals\": {\n"),
    ] {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let want = tflint_findings(&tflint, &root);
    for path in ["mixed/main.tf.json", "only/main.tf.json"] {
        assert!(want.iter().any(|(at, ..)| at == path), "{want:?}");
    }
    let found = rasp_findings(&root);
    assert!(
        found
            .iter()
            .any(|(at, _, _, rule)| at == "broken/main.tf.json" && rule == "tflint/error"),
        "{found:?}"
    );
    let found: BTreeSet<Key> = found
        .into_iter()
        .filter(|(_, _, _, rule)| rule != "tflint/error")
        .collect();
    let want: BTreeSet<Key> = want
        .into_iter()
        .filter(|(_, _, _, rule)| rule != "tflint/error")
        .collect();
    assert_eq!(found, want);
}

#[test]
fn lint_reads_the_plugin_config() {
    let Some(tflint) = official() else {
        return;
    };
    let config = "plugin \"terraform\" {\n  enabled = true\n  preset  = \"all\"\n}\n\nrule \"terraform_typed_variables\" {\n  enabled = false\n}\n";
    let (_dir, root) = project(Some(config));
    let want = tflint_findings(&tflint, &root);
    assert!(
        want.iter()
            .any(|(_, _, _, rule)| rule == "tflint/terraform_documented_variables"),
        "the all preset is on: {want:?}"
    );
    assert!(
        want.iter()
            .all(|(_, _, _, rule)| rule != "tflint/terraform_typed_variables"),
        "{want:?}"
    );
    assert_eq!(rasp_findings(&root), want);
}

#[test]
fn a_module_that_does_not_parse_is_a_finding_and_the_rest_is_still_linted() {
    let Some(tflint) = official() else {
        return;
    };
    let (_dir, root) = project(None);
    std::fs::create_dir_all(root.join("fixtures")).unwrap();
    std::fs::write(root.join("fixtures/bad.tf"), "this is { not hcl\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(&root)
        .env("RASP_OFFLINE", "1")
        .env("RASP_TOOLS_DIR", root.join("no-tools"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let shown = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(1), "{shown}");
    let found = rasp_findings(&root);
    assert!(
        found.contains(&(
            "fixtures/bad.tf".to_owned(),
            1,
            11,
            "tflint/error".to_owned()
        )),
        "{found:?}"
    );
    std::fs::remove_file(root.join("fixtures/bad.tf")).unwrap();
    let want = tflint_findings(&tflint, &root);
    assert!(!want.is_empty());
    assert!(want.is_subset(&found), "{want:?} {found:?}");
}

#[test]
fn a_problem_in_a_module_with_two_callers_is_reported_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (path, text) in [
        ("group/main.tf", "variable \"text\" {\n  type = string\n}\n"),
        (
            "app/main.tf",
            "module \"group\" {\n  source = \"../group\"\n  text   = templatefile(\"${path.module}/missing.sh\", {})\n}\n",
        ),
        (
            "live/main.tf",
            "module \"app\" {\n  source = \"../app\"\n}\n",
        ),
        (
            "stage/main.tf",
            "module \"app\" {\n  source = \"../app\"\n}\n",
        ),
    ] {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "concise", "."])
        .current_dir(&root)
        .env("RASP_OFFLINE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let shown = String::from_utf8(output.stdout).unwrap();
    let errors: Vec<&str> = shown
        .lines()
        .filter(|line| line.contains("[tflint/error]"))
        .collect();
    let mut once = errors.clone();
    once.sort_unstable();
    once.dedup();
    assert!(
        errors
            .iter()
            .any(|line| line.starts_with("app/main.tf:3:28:")),
        "{shown}"
    );
    assert_eq!(errors.len(), once.len(), "{shown}");
}

#[test]
fn a_wrong_variable_in_the_config_is_reported_in_the_config() {
    for (value, what) in [("a", "`a`"), ("zz=1", "zz")] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::write(
            root.join(".tflint.hcl"),
            format!("config {{\n  variables = [\"{value}\"]\n}}\n"),
        )
        .unwrap();
        std::fs::write(
            root.join("main.tf"),
            "terraform {\n  required_version = \"1.0\"\n}\n",
        )
        .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "concise", "."])
            .current_dir(&root)
            .env("RASP_OFFLINE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let shown = String::from_utf8(output.stdout).unwrap();
        assert!(
            shown.contains(".tflint.hcl:1:1: error [tflint/error]") && shown.contains(what),
            "{shown}"
        );
        assert_eq!(output.status.code(), Some(1), "{shown}");
    }
}

fn module_findings(tflint: &Path, root: &Path, module: &str) -> BTreeSet<Key> {
    let output = Command::new(tflint)
        .args(["--format=json", "--force"])
        .current_dir(root.join(module))
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    report["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|issue| {
            (
                format!("{module}/{}", issue["range"]["filename"].as_str().unwrap()),
                issue["range"]["start"]["line"].as_u64().unwrap().max(1),
                issue["range"]["start"]["column"].as_u64().unwrap().max(1),
                format!("tflint/{}", issue["rule"]["name"].as_str().unwrap()),
            )
        })
        .collect()
}

#[test]
fn a_module_with_its_own_config_is_linted_with_it() {
    let Some(tflint) = official() else {
        return;
    };
    let nested = "rule \"terraform_typed_variables\" {\n  enabled = false\n}\n";
    for config in [
        None,
        Some("rule \"terraform_required_version\" {\n  enabled = false\n}\n"),
    ] {
        let (_dir, root) = project(config);
        std::fs::write(root.join("modules/net/.tflint.hcl"), nested).unwrap();
        let mut want = tflint_findings(&tflint, &root);
        want.retain(|(path, ..)| path == "main.tf");
        let module = module_findings(&tflint, &root, "modules/net");
        assert!(
            module
                .iter()
                .any(|(_, _, _, rule)| rule == "tflint/terraform_required_version"),
            "{module:?}"
        );
        assert!(
            module
                .iter()
                .all(|(_, _, _, rule)| rule != "tflint/terraform_typed_variables"),
            "{module:?}"
        );
        want.extend(module);
        assert_eq!(rasp_findings(&root), want, "root config {config:?}");
    }
}

#[test]
fn a_module_that_tflint_cannot_check_is_linted_with_the_others() {
    let Some(tflint) = official() else {
        return;
    };
    let (_dir, root) = project(None);
    let want = tflint_findings(&tflint, &root);
    std::fs::create_dir_all(root.join("broken")).unwrap();
    std::fs::write(
        root.join("broken/main.tf"),
        "module \"a\" {\n  source = \"file:///%%BASE%%/child\"\n}\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "."])
        .current_dir(&root)
        .env_remove("RASP_TFLINT")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let shown = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(shown.contains("broken/main.tf"), "{shown}");
    let found = rasp_findings(&root);
    assert!(want.is_subset(&found), "{want:?} {found:?}");
}

#[test]
fn a_tflint_config_that_cannot_be_used_is_reported() {
    if official().is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.tf"), "variable \"a\" {}\n").unwrap();
    std::fs::write(
        dir.path().join(".tflint.hcl"),
        "config {\n  varfile = [\"missing.tfvars\"]\n}\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .current_dir(dir.path())
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        value["diagnostics"][0]["path"] == "missing.tfvars"
            && value["diagnostics"][0]["rule"] == "tflint/error"
            && output.status.code() == Some(1),
        "{value}"
    );
}

fn failures(root: &Path, args: &[&str]) -> Vec<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .args(args)
        .current_dir(root)
        .env_remove("RASP_TFLINT")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let failed = report["failed"].as_array().unwrap();
    assert_eq!(report["summary"]["complete"], failed.is_empty(), "{report}");
    failed
        .iter()
        .map(|failure| failure["message"].as_str().unwrap().replace('\\', "/"))
        .collect()
}

#[test]
fn a_tflint_config_that_does_not_parse_is_reported() {
    if official().is_none() {
        return;
    }
    let broken = "rule \"x\" {\n";
    let (_dir, root) = project(None);
    std::fs::write(root.join("modules/net/.tflint.hcl"), broken).unwrap();
    let found = rasp_findings(&root);
    let error = "tflint/error".to_owned();
    assert!(
        found.contains(&("modules/net/.tflint.hcl".to_owned(), 1, 10, error)),
        "{found:?}"
    );
    assert!(
        found.iter().any(|(path, ..)| path == "main.tf"),
        "{found:?}"
    );

    let (_dir, root) = project(Some(broken));
    let shared = failures(&root, &["."]);
    assert_eq!(shared.len(), 1, "{shared:?}");
    assert!(
        shared[0].starts_with("tflint could not lint .tflint.hcl: 1:10: "),
        "{shared:?}"
    );
}

#[test]
fn a_file_beside_one_that_does_not_parse_is_not_reported_as_clean() {
    if official().is_none() {
        return;
    }
    let (_dir, root) = project(None);
    std::fs::write(root.join("modules/net/broken.tf"), "variable \"a\" {\n").unwrap();
    let failed = failures(&root, &["modules/net/main.tf"]);
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(
        failed[0].starts_with(
            "tflint could not lint modules/net/main.tf: it needs modules/net/broken.tf, which has an error in line 1"
        ),
        "{failed:?}"
    );
    assert_eq!(failures(&root, &["main.tf"]), Vec::<String>::new());
}

#[test]
fn a_module_that_calls_one_that_does_not_parse_is_not_reported_as_clean() {
    let Some(tflint) = official() else {
        return;
    };
    let (_dir, root) = project(None);
    let caller = "module \"n\" {\n  source = \"../broken\"\n}\n\nvariable \"unused\" {}\n";
    for (rel, text) in [
        ("caller/main.tf", caller),
        ("broken/main.tf", "variable \"z\" {\n"),
    ] {
        std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
        std::fs::write(root.join(rel), text).unwrap();
    }
    assert_eq!(module_findings(&tflint, &root, "caller"), BTreeSet::new());
    for args in [&["."][..], &["caller"], &["caller/main.tf"]] {
        let failed = failures(&root, args);
        assert_eq!(failed.len(), 1, "{args:?}: {failed:?}");
        assert!(
            failed[0].starts_with("tflint could not lint caller: broken/main.tf, line 1: "),
            "{args:?}: {failed:?}"
        );
    }
    assert_eq!(failures(&root, &["modules"]), Vec::<String>::new());

    let stuck = "module \"n\" {\n  source = \"file:///%%BASE%%/child\"\n}\n";
    std::fs::create_dir_all(root.join("caller/mid")).unwrap();
    std::fs::write(root.join("caller/mid/main.tf"), stuck).unwrap();
    let failed = failures(&root, &["caller"]);
    assert!(
        failed
            .iter()
            .any(|failure| failure.starts_with("tflint could not lint caller: ")),
        "{failed:?}"
    );
}

#[test]
fn a_variable_file_that_does_not_parse_is_reported() {
    if official().is_none() {
        return;
    }
    let (_dir, root) = project(Some("config {\n  varfile = [\"vars/p.tfvars\"]\n}\n"));
    std::fs::create_dir_all(root.join("vars")).unwrap();
    std::fs::write(root.join("vars/p.tfvars"), "x = [\n").unwrap();
    let failed = failures(&root, &["main.tf"]);
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(
        failed[0].starts_with("tflint could not lint "),
        "{failed:?}"
    );
}

#[test]
fn a_module_in_a_folder_whose_name_starts_with_a_dot_is_linted() {
    let Some(tflint) = official() else {
        return;
    };
    let (_dir, root) = project(None);
    std::fs::create_dir_all(root.join(".hidden/sub")).unwrap();
    std::fs::write(root.join(".hidden/main.tf"), "variable \"a\" {}\n").unwrap();
    std::fs::write(root.join(".hidden/sub/main.tf"), "x = \n").unwrap();
    let downloaded = root.join(".terraform/modules/x");
    std::fs::create_dir_all(&downloaded).unwrap();
    std::fs::write(downloaded.join("main.tf"), "x = \n").unwrap();
    assert!(!module_findings(&tflint, &root, ".hidden").is_empty());
    for args in [&["."][..], &[".hidden"]] {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "concise"])
            .args(args)
            .current_dir(&root)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout).replace('\\', "/");
        assert!(stdout.contains(".hidden/main.tf:1:1: "), "{stdout}");
        assert!(stdout.contains(".hidden/sub/main.tf:1:"), "{stdout}");
        assert!(!stdout.contains(".terraform"), "{stdout}");
    }
}

#[test]
fn a_module_that_tflint_cannot_load_in_a_dot_folder_keeps_the_findings_of_the_others() {
    let Some(_) = official() else {
        return;
    };
    let (_dir, root) = project(None);
    for (name, text) in [
        ("a/main.tf", "variable \"a\" {}\n"),
        (
            ".hidden/main.tf",
            "module \"n\" {\n  source = \"file:///%%BASE%%/child\"\n}\n",
        ),
        (".other/main.tf", "variable \"b\" {}\n"),
    ] {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "concise", "."])
        .current_dir(&root)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).replace('\\', "/");
    let stderr = String::from_utf8_lossy(&output.stderr);
    for path in ["a/main.tf:1:1: ", ".other/main.tf:1:1: "] {
        assert!(stdout.contains(path), "{stdout}{stderr}");
    }
    assert!(
        stderr.contains("tflint could not lint .hidden: "),
        "{stdout}{stderr}"
    );
    assert!(stdout.contains("incomplete"), "{stdout}{stderr}");
}
