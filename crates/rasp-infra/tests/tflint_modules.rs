use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::Instant;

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

fn errors(root: &Path, dir: &str) -> Result<Vec<String>, rasp_infra::Error> {
    let report = lint(root, &[PathBuf::from(dir)], None)?;
    Ok(report
        .findings
        .iter()
        .filter(|finding| finding.rule == "error")
        .map(|finding| {
            format!(
                "{}:{}:{} {}",
                finding.path, finding.line, finding.column, finding.message
            )
        })
        .collect())
}

fn calls(sources: &[&str]) -> String {
    let mut text = String::new();
    for (index, source) in sources.iter().enumerate() {
        text.extend([
            "module \"m",
            &index.to_string(),
            "\" {\n  source = \"",
            source,
            "\"\n}\n",
        ]);
    }
    text
}

#[test]
fn modules_in_a_circle_are_one_finding() -> Outcome {
    let start = Instant::now();
    let files = [
        ("self/main.tf", calls(&["./", "./", "./", "./", "./"])),
        ("pair/main.tf", calls(&["./x"])),
        ("pair/x/main.tf", calls(&["../", "../", "../../pair", "./../"])),
        ("later/main.tf", calls(&["../pair/x", "./none"])),
        (
            "ends/main.tf",
            "variable \"n\" {\n  default = 3\n}\nmodule \"a\" {\n  count  = var.n > 0 ? 1 : 0\n  source = \"./\"\n  n      = var.n - 1\n}\n".to_owned(),
        ),
        (
            "off/main.tf",
            "module \"a\" {\n  count  = 0\n  source = \"./\"\n}\n".to_owned(),
        ),
    ];
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, text)| (*path, text.as_bytes()))
        .collect();
    let root = directory("circles", &files)?;
    let itself = "this module calls itself, which Terraform cannot install";
    let circle = "these modules call each other in a circle";
    assert_eq!(
        errors(&root, "self")?,
        [format!("self/main.tf:1:1 {itself}")]
    );
    assert_eq!(
        errors(&root, "pair")?,
        [format!(
            "pair/main.tf:1:1 {circle}: `pair` -> `pair/x` -> `pair`"
        )]
    );
    assert_eq!(
        errors(&root, "later")?,
        [
            "later/main.tf:4:1 the module directory `./none` cannot be used".to_owned(),
            format!("pair/main.tf:1:1 {circle}: `pair/x` -> `pair` -> `pair/x`"),
        ]
    );
    assert_eq!(
        errors(&root, "ends")?,
        [format!("ends/main.tf:4:1 {itself}")]
    );
    assert_eq!(errors(&root, "off")?, [""; 0]);
    assert!(start.elapsed().as_secs() < 5);
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_link_to_a_module_that_is_open_is_a_circle() -> Outcome {
    let main = calls(&["./link", "./link", "./link", "./link", "./link"]);
    let root = directory("links", &[("main.tf", main.as_bytes())])?;
    std::os::unix::fs::symlink(".", root.join("link"))?;
    assert_eq!(
        errors(&root, "")?,
        ["main.tf:1:1 this module calls itself, which Terraform cannot install"]
    );
    Ok(())
}

fn layers(count: usize, wide: bool) -> Vec<(String, String)> {
    let mut files = Vec::new();
    for layer in 0..count {
        for own in 0..5 {
            let sources: Vec<String> = (0..5)
                .map(|next| {
                    let next = if wide { next } else { own };
                    format!("../l{}-{next}", layer + 1)
                })
                .collect();
            let sources: Vec<&str> = sources.iter().map(String::as_str).collect();
            files.push((format!("l{layer}-{own}/main.tf"), calls(&sources)));
        }
    }
    for own in 0..5 {
        let text = "module \"x\" {\n  source = \"${path.module}/none\"\n}\n";
        files.push((format!("l{count}-{own}/main.tf"), text.to_owned()));
    }
    files
}

#[test]
fn modules_that_share_modules_are_visited_once() -> Outcome {
    let start = Instant::now();
    for (name, count, wide, expected) in [
        ("narrow", 9, false, 1),
        ("wide", 9, true, 5),
        ("the last level", 10, true, 5),
        ("too deep", 12, true, 5),
    ] {
        let files = layers(count, wide);
        let files: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_bytes()))
            .collect();
        let root = directory(name, &files)?;
        let found = errors(&root, "l0-0")?;
        assert_eq!(found.len(), expected, "{name}: {found:?}");
    }
    assert!(start.elapsed().as_secs() < 20);
    Ok(())
}

#[test]
fn a_byte_order_mark_has_no_column() -> Outcome {
    let text = "\u{feff}variable \"a\" {}\n";
    let note = "\u{feff}# tflint-ignore-file: all\nvariable \"a\" {}\n";
    let root = directory(
        "mark",
        &[("main.tf", text.as_bytes()), ("b/main.tf", note.as_bytes())],
    )?;
    let report = lint(&root, &[PathBuf::new(), PathBuf::from("b")], None)?;
    let places: Vec<_> = report
        .findings
        .iter()
        .map(|finding| (finding.path.as_str(), finding.line, finding.column))
        .collect();
    assert_eq!(places, [("main.tf", 1, 1); 3]);
    Ok(())
}

#[test]
fn columns_count_whole_characters() -> Outcome {
    let wide = "日".repeat(3000);
    let texts = [
        "locals {\r\n  a = \"e\u{301}👨‍👩‍👧🇩🇪${data.x.y.0}\"\r\n}\r\n".to_owned(),
        format!("\u{feff}locals {{ a = \"{wide}${{data.x.y.0}}\" }}"),
        format!("locals {{ a = \"{wide}${{data.x.y.0}}\" }}"),
    ];
    let mut columns = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        let root = directory(&format!("columns {index}"), &[("main.tf", text.as_bytes())])?;
        let report = lint(&root, &[PathBuf::new()], None)?;
        columns.extend(
            report
                .findings
                .iter()
                .filter(|finding| finding.rule == "terraform_deprecated_index")
                .map(|finding| finding.column),
        );
    }
    assert_eq!(columns, [21, 3025, 3025]);
    Ok(())
}
