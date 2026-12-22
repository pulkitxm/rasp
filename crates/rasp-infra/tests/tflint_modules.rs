use std::error::Error;
use std::path::{Path, PathBuf};

use rasp_infra::tflint::{Report, lint};

type Outcome = Result<(), Box<dyn Error>>;

const VERSION: &str = "terraform {\n  required_version = \">= 1\"\n}\n";

fn directory(name: &str, files: &[(&str, &[u8])]) -> std::io::Result<PathBuf> {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("tflint_modules")
        .join(name);
    if root.exists() {
        std::fs::remove_dir_all(&root)?;
    }
    std::fs::create_dir_all(&root)?;
    for (path, text) in files {
        let path = root.join(path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, text)?;
    }
    Ok(root)
}

fn stops(report: &Report) -> Vec<String> {
    report
        .unchecked
        .iter()
        .map(|unchecked| {
            let cause = &unchecked.cause;
            assert!(!cause.message.is_empty(), "no message for {cause:?}");
            assert!(report.findings.contains(cause), "no finding for {cause:?}");
            format!(
                "{}: {}:{}:{}",
                unchecked.dir, cause.path, cause.line, cause.column
            )
        })
        .collect()
}

#[test]
fn names_the_modules_that_are_not_checked() -> Outcome {
    let call = format!("{VERSION}module \"m\" {{\n  source = \"../m\"\n}}\n");
    let root = directory(
        "unchecked",
        &[
            ("main.tf", VERSION.as_bytes()),
            ("syntax/a.tf", b"variable \"a\" {}\n"),
            ("syntax/b.tf", b"locals {\n  a =\n}\n"),
            ("m/main.tf", b"\n)\n"),
            ("caller/main.tf", call.as_bytes()),
            ("text/main.tf", b"# \xc3\xa9\na = \"\xff\"\n"),
            ("values/main.tf", VERSION.as_bytes()),
            ("values/terraform.tfvars", b"a = 1\nb\n"),
            ("config/main.tf", VERSION.as_bytes()),
            ("config/.tflint.hcl", b"\nother {}\n"),
            ("given/main.tf", VERSION.as_bytes()),
            (
                "given/.tflint.hcl",
                b"config {\n  variables = [\"x=1\"]\n}\n",
            ),
        ],
    )?;
    let modules = [
        "", "syntax", "caller", "m", "text", "values", "config", "given",
    ]
    .map(PathBuf::from);
    let report = lint(&root, &modules, None)?;
    assert_eq!(
        stops(&report),
        [
            "syntax: syntax/b.tf:2:6",
            "caller: m/main.tf:2:1",
            "m: m/main.tf:2:1",
            "text: text/main.tf:2:6",
            "values: values/terraform.tfvars:2:1",
            "config: config/.tflint.hcl:2:1",
            "given: given/.tflint.hcl:1:1",
        ]
    );
    Ok(())
}
