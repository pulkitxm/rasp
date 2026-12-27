use std::path::Path;
use std::process::Command;

struct Run {
    code: Option<i32>,
    found: Vec<String>,
    stderr: String,
}

const VERSIONS: &str = "terraform {\n  required_version = \">= 1.2\"\n}\n";
const CALL: &str = "terraform {\n  required_version = \">= 1.2\"\n}\nmodule \"m\" {\n  source = \"./modules/net\"\n  names   = \"x\"\n}\noutput \"a\" {\n  value = module.m.id\n}\n";
const NET: &str = "terraform {\n  required_version = \">= 1.2\"\n}\nvariable \"name\" {\n  type    = string\n  default = \"\"\n}\noutput \"id\" {\n  value = var.name\n}\noutput \"other\" {\n  value = var.name\n}\n";

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = project.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    project
}

fn lint(root: &Path, args: &[&str]) -> Run {
    let tools = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .args(args)
        .env("RASP_CACHE_DIR", tools.path().join("cache"))
        .env("RASP_OFFLINE", "1")
        .env("PATH", tools.path())
        .env_remove("RASP_TFLINT")
        .current_dir(root)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{stderr}"));
    let mut found: Vec<String> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            format!(
                "{}:{} {}",
                found["path"].as_str().unwrap(),
                found["line"],
                found["rule"].as_str().unwrap()
            )
        })
        .collect();
    found.sort();
    Run {
        code: output.status.code(),
        found,
        stderr,
    }
}

#[test]
fn module_calls_are_checked_by_rules_of_rasp() {
    let project = project(&[("main.tf", CALL), ("modules/net/main.tf", NET)]);
    let run = lint(project.path(), &["."]);
    assert_eq!(run.found, ["main.tf:6 terraform/unknown-argument"]);
    assert_eq!(run.code, Some(1), "{}", run.stderr);
}

#[test]
fn the_names_of_the_terraform_tools_turn_off_what_the_page_says() {
    let own = "main.tf:6 terraform/unknown-argument";
    let ported = "extra.tf:1 tflint/terraform_unused_declarations";
    for (rules, wanted) in [
        ("", &[ported, own][..]),
        ("terraform = \"off\"\n", &[ported]),
        ("tflint = \"off\"\n", &[]),
        ("tflint = \"off\"\nterraform = \"error\"\n", &[own]),
    ] {
        let config = format!("[rules]\n{rules}");
        let project = project(&[
            ("main.tf", CALL),
            ("extra.tf", "variable \"lost\" {\n  type = string\n}\n"),
            ("modules/net/main.tf", NET),
            ("rasp.toml", &config),
        ]);
        let run = lint(project.path(), &["."]);
        assert_eq!(run.found, wanted, "{rules}: {}", run.stderr);
    }
}

#[test]
fn rules_of_rasp_for_terraform_can_be_silenced() {
    let above = CALL.replace(
        "  names",
        "  # rasp-ignore-next-line terraform/unknown-argument\n  names",
    );
    let beside = CALL.replace(
        "\"x\"\n",
        "\"x\" # tflint-ignore: terraform/unknown-argument\n",
    );
    for (main, settings) in [
        (&*above, ""),
        (&*beside, ""),
        (CALL, "[rules]\nterraform = \"off\"\n"),
        (CALL, "[rules]\n\"terraform/unknown-argument\" = \"off\"\n"),
        (
            CALL,
            "[[overrides]]\nfiles = [\"main.tf\"]\nrules = { \"terraform/unknown-argument\" = \"off\" }\n",
        ),
    ] {
        let project = project(&[
            ("main.tf", main),
            ("modules/net/main.tf", NET),
            ("rasp.toml", settings),
        ]);
        let run = lint(project.path(), &["."]);
        assert!(run.found.is_empty(), "{settings}: {:?}", run.found);
        assert_eq!(run.code, Some(0), "{}", run.stderr);
    }
}

#[test]
fn optional_terraform_rules_run_only_when_they_are_named() {
    let call = CALL.replace("  names   = \"x\"\n", "");
    let files = [
        ("main.tf", &*call),
        ("modules/net/main.tf", NET),
        ("modules/old/main.tf", VERSIONS),
    ];
    let output = "modules/net/main.tf:11 terraform/unused-output";
    let module = "modules/old/main.tf:1 terraform/unused-module";
    let both: &[&str] = &[output, module];
    for (settings, wanted) in [
        ("", &[][..]),
        ("[rules]\nterraform = \"error\"\n", &[]),
        (
            "[rules]\n\"terraform/unused-output\" = \"warn\"\n\"terraform/unused-module\" = \"warn\"\n",
            both,
        ),
        (
            "[[overrides]]\nfiles = [\"modules/old/**\"]\nrules = { \"terraform/unused-module\" = \"warn\", \"terraform/unused-output\" = \"warn\" }\n",
            &both[1..],
        ),
        (
            "[rules]\n\"terraform/unused-output\" = \"warn\"\n\"terraform/unused-module\" = \"warn\"\n[[overrides]]\nfiles = [\"modules/old/**\"]\nrules = { terraform = \"off\" }\n",
            &both[..1],
        ),
    ] {
        let mut files = files.to_vec();
        files.push(("rasp.toml", settings));
        let project = project(&files);
        let run = lint(project.path(), &["."]);
        assert_eq!(run.found, wanted, "{settings}");
        assert_eq!(run.code, Some(0), "{}", run.stderr);
    }
}
