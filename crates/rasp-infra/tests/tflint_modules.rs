use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use rasp_infra::tflint::{Report, lint};

#[path = "../../../tests/support/growth.rs"]
mod growth;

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
    assert!(start.elapsed().as_secs() < 60);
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
    assert!(start.elapsed().as_secs() < 60);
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

#[test]
fn the_time_limit_ends_calls_that_multiply() -> Outcome {
    let calls = |next: usize| {
        let calls: Vec<String> = (0..8)
            .map(|at| {
                format!(
                    "module \"m{at}\" {{\n  source = \"./m{next}\"\n  x = \"${{var.x}}{at}\"\n}}\n"
                )
            })
            .collect();
        calls.concat()
    };
    let mut files = vec![(
        "main.tf".to_owned(),
        format!("variable \"x\" {{\n  default = \"\"\n}}\n{}", calls(0)),
    )];
    for at in 0..8 {
        let folder: Vec<String> = (0..=at).map(|at| format!("m{at}")).collect();
        files.push((
            format!("{}/main.tf", folder.join("/")),
            format!("variable \"x\" {{}}\n{}", calls(at + 1)),
        ));
    }
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .collect();
    let root = directory("multiply", &files)?;
    let start = Instant::now();
    let time = Some(std::time::Duration::from_millis(500));
    let report = rasp_infra::limit::within(time, || lint(&root, &[PathBuf::from(".")], None));
    let path = report.err().map(|over| over.path);
    assert_eq!(path.as_deref(), Some("main.tf"));
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
    Ok(())
}

#[test]
fn a_name_that_json_repeats_is_an_error() -> Outcome {
    let cases: [(&str, &[usize]); 9] = [
        (r#"{"output":{"o":{"value":1},"o":{"value":2}}}"#, &[28]),
        (r#"{"resource":{"a_b":{"x":{},"x":{}}}}"#, &[28]),
        (r#"{"variable":{"a":{}},"variable":{"b":{}}}"#, &[22]),
        (r#"{"output":{"o":{"value":{"a":1,"a":2}}}}"#, &[32]),
        (
            r#"{"resource":{"a_b":{"x":{"f":1,"f":2,"f":3}}}}"#,
            &[32, 38],
        ),
        (
            r#"{"variable":{"a":{"type":"string","//":1,"//":2}}}"#,
            &[42],
        ),
        (r#"{"module":{"m":{"source":"x","source":"y"}}}"#, &[30]),
        (r#"{"//":"a","//":"b"}"#, &[]),
        (r#"{"resource":[{"a_b":{"x":{}}},{"a_b":{"x":{}}}]}"#, &[]),
    ];
    for (text, columns) in cases {
        let root = directory("repeated", &[("main.tf.json", text.as_bytes())])?;
        let report = lint(&root, &[PathBuf::from(".")], None)?;
        let errors = report.findings.iter().filter(|found| found.rule == "error");
        let mut found: Vec<usize> = errors.map(|found| found.column).collect();
        found.sort_unstable();
        assert_eq!(found, columns, "{text}");
    }
    Ok(())
}

#[test]
fn the_paths_of_a_module_are_the_ones_of_terraform() -> Outcome {
    let files: [(&str, &[u8]); 5] = [
        (
            "m/main.tf",
            b"module \"a\" {\n  source = \"./a/../a\"\n}\nmodule \"o\" {\n  source = \"../o\"\n}\n",
        ),
        (
            "m/a/main.tf",
            b"module \"b\" {\n  source = \"./b\"\n  y = file(\"${path.module}/none\")\n}\n",
        ),
        ("m/a/b/main.tf", b"variable \"y\" {}\n"),
        (
            "o/main.tf",
            b"module \"b\" {\n  source = \"../m/a/b\"\n  y = file(\"${path.module}/none\")\n}\nmodule \"c\" {\n  source = \"${path.module}/c\"\n}\n",
        ),
        ("o/c/main.tf", b""),
    ];
    let root = directory("paths", &files)?;
    let report = lint(&root, &[PathBuf::from("m")], None)?;
    let errors = report.findings.iter().filter(|found| found.rule == "error");
    let errors: Vec<String> = errors
        .map(|found| format!("{}: {}", found.path, found.message))
        .collect();
    assert_eq!(
        errors,
        [
            "m/a/main.tf: the file `a/none` does not exist",
            "o/main.tf: the file `../o/none` does not exist",
        ]
    );
    Ok(())
}

#[test]
fn many_calls_with_the_same_wrong_argument_are_quick() -> Outcome {
    let mut text = String::new();
    for at in 0..5000 {
        _ = writeln!(
            text,
            "module \"m{at}\" {{\n  source = \"./child\"\n  count  = local.gone\n  q      = \"${{var.gone}}\"\n}}"
        );
    }
    let child = b"variable \"q\" {}\n";
    let files: [(&str, &[u8]); 2] = [("main.tf", text.as_bytes()), ("child/main.tf", child)];
    let root = directory("wrong_argument", &files)?;
    let start = Instant::now();
    let report = lint(&root, &[PathBuf::from(".")], None)?;
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
    let mut lines: Vec<(usize, usize)> = report
        .findings
        .iter()
        .map(|finding| (finding.line, finding.column))
        .collect();
    let wanted = (0..5000).flat_map(|at| [(at * 5 + 3, 12), (at * 5 + 4, 15)]);
    lines.sort_unstable();
    assert_eq!(lines, wanted.collect::<Vec<_>>());
    Ok(())
}

#[test]
fn a_call_with_a_wrong_map_still_has_its_arguments_checked() -> Outcome {
    let other = "module \"a\" {\n  source = \"./child\"\n  zones  = 1\n}\n";
    let main = "locals {
  size = var.gone
}
module \"b\" {
  source   = \"./child\"
  for_each = { web = local.size }
  zones    = tolist(5)
}
";
    for text in [main.to_owned(), format!("{other}{main}")] {
        let files: [(&str, &[u8]); 2] = [
            ("main.tf", text.as_bytes()),
            ("child/main.tf", b"variable \"zones\" {}\n"),
        ];
        let found = errors(&directory("wrong_map", &files)?, ".")?;
        assert_eq!(found.len(), 2, "{found:?}");
    }
    Ok(())
}

#[test]
fn the_same_folder_always_has_the_same_findings() -> Outcome {
    let main = b"locals {
  a = local.b
  b = local.a
}
module \"m\" {
  source = \"./child\"
  x      = local.a
  y      = local.b
}
";
    let child = b"variable \"x\" {}\nvariable \"y\" {}\n";
    let root = directory("same", &[("main.tf", main), ("child/main.tf", child)])?;
    let first = errors(&root, ".")?;
    assert_eq!(first.len(), 1, "{first:?}");
    for _ in 0..40 {
        assert_eq!(errors(&root, ".")?, first);
    }
    Ok(())
}

#[test]
fn a_long_chain_of_locals_is_followed_to_its_end() -> Outcome {
    let child = b"variable \"x\" {}\n";
    for (count, end, wanted) in [
        (
            66,
            "var.gone",
            "main.tf:72:9 the variable `gone` is not declared",
        ),
        (
            20_000,
            "var.gone",
            "main.tf:20006:12 the variable `gone` is not declared",
        ),
        (70, "local.c3", "main.tf:76:9 `local.c3` depends on itself"),
        (
            20_000,
            "local.c0",
            "main.tf:20006:12 `local.c0` depends on itself",
        ),
        (20_000, "1", ""),
    ] {
        let mut text = String::from("module \"m\" {\n  source = \"./child\"\n  x = local.c0\n}\n");
        text.push_str("locals {\n");
        for at in 0..count {
            _ = writeln!(text, "  c{at} = local.c{}", at + 1);
        }
        _ = writeln!(text, "  c{count} = {end}\n}}");
        let files: [(&str, &[u8]); 2] = [("main.tf", text.as_bytes()), ("child/main.tf", child)];
        let start = Instant::now();
        let found = errors(&directory("chain", &files)?, ".")?;
        assert_eq!(found.join("\n"), wanted);
        assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
    }
    Ok(())
}

#[test]
fn a_repeat_that_fails_ends_the_call_only_when_it_has_no_value() -> Outcome {
    let undeclared = "the variable `gone` is not declared";
    let cases = [
        ("for_each = { a = 1, b = 1 + \"x\" }", vec!["4:31"]),
        ("for_each = [\"a\", 1 + \"x\"]", vec!["4:24"]),
        ("for_each = { a = 1, b = var.gone }", vec!["4:27", "3:18"]),
        ("for_each = { a = local.v }", vec!["7:11", "3:18"]),
        ("count = 1 + \"x\"", vec!["4:15"]),
        ("count = local.v", vec!["7:11"]),
        ("count = true ? 2 : var.gone", vec!["4:22", "3:18"]),
        ("count = true ? 2 : local.v", vec!["7:11", "3:18"]),
    ];
    for (repeat, wanted) in cases {
        let text = format!(
            "module \"b\" {{\n  source = \"./child\"\n  zones = tolist(5)\n  {repeat}\n}}\nlocals {{\n  v = 1 + \"x\"\n}}\n"
        );
        let files: [(&str, &[u8]); 2] = [
            ("main.tf", text.as_bytes()),
            ("child/main.tf", b"variable \"zones\" {}\n"),
        ];
        let found = errors(&directory("repeat", &files)?, ".")?;
        let mut places: Vec<&str> = found
            .iter()
            .filter_map(|text| text.strip_prefix("main.tf:")?.split(' ').next())
            .collect();
        let mut wanted = wanted;
        places.sort_unstable();
        wanted.sort_unstable();
        assert_eq!(places, wanted, "{repeat}: {found:?}");
        assert_eq!(
            repeat.contains("var.gone"),
            found.iter().any(|text| text.ends_with(undeclared))
        );
    }
    Ok(())
}

#[test]
fn a_local_after_a_long_chain_fails_with_the_local_that_it_needs() -> Outcome {
    let mut text = String::from(
        "module \"a\" {\n  source = \"./child\"\n  x = local.c0\n}\nmodule \"b\" {\n  source = \"./child\"\n  count = local.c69\n  x = 1\n}\nlocals {\n",
    );
    for at in 0..69 {
        _ = writeln!(text, "  c{at} = local.c{}", at + 1);
    }
    text.push_str("  c69 = [local.c70]\n  c70 = var.gone\n}\n");
    let files: [(&str, &[u8]); 2] = [
        ("main.tf", text.as_bytes()),
        ("child/main.tf", b"variable \"x\" {}\n"),
    ];
    let found = errors(&directory("chain_end", &files)?, ".")?;
    assert_eq!(found, ["main.tf:81:9 the variable `gone` is not declared"]);
    Ok(())
}

#[test]
fn a_version_that_cannot_be_evaluated_is_an_error() -> Outcome {
    for (version, wanted) in [
        (
            "var.gone",
            "main.tf:3:13 the variable `gone` is not declared",
        ),
        ("path.nope", "main.tf:3:13 `path.nope` does not exist"),
        ("var.known", ""),
        ("each.value", ""),
        ("aws_x.y.z", ""),
        ("\"~> 1.2\"", ""),
    ] {
        let text = format!(
            "module \"a\" {{\n  source  = \"hashicorp/x/aws\"\n  version = {version}\n}}\nvariable \"known\" {{}}\n"
        );
        let root = directory("version", &[("main.tf", text.as_bytes())])?;
        assert_eq!(errors(&root, ".")?.join("\n"), wanted, "{version}");
    }
    Ok(())
}

#[test]
fn a_local_that_needs_a_wrong_local_has_no_error_of_its_own() -> Outcome {
    let child = b"variable \"x\" {}\nvariable \"y\" {}\n";
    let mut long = String::new();
    for at in 0..70 {
        _ = writeln!(long, "  c{at} = local.c{}", at + 1);
    }
    let long_with_object = long.replace("  c50 = local.c51\n", "  c50 = { a = local.c51 }\n");
    let cases = [
        (
            "  x = var.gone\n  b = local.x\n  c = [local.x]\n".to_owned(),
            "local.b",
            "local.c.b",
        ),
        (
            long_with_object + "  c70 = var.gone\n",
            "local.c0",
            "local.c50.b",
        ),
    ];
    for (locals, x, y) in cases {
        let text = format!(
            "module \"a\" {{\n  source = \"./child\"\n  x = {x}\n  y = {y}\n}}\nlocals {{\n{locals}}}\n"
        );
        let files: [(&str, &[u8]); 2] = [("main.tf", text.as_bytes()), ("child/main.tf", child)];
        let found = errors(&directory("needs_wrong", &files)?, ".")?;
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].ends_with("the variable `gone` is not declared"));
    }
    Ok(())
}

#[test]
fn circles_after_a_long_chain_are_found_where_tflint_finds_them() -> Outcome {
    let child = b"variable \"x\" {}\n";
    for count in [3, 70] {
        let mut text = String::from(
            "variable \"c1\" {}\nmodule \"a\" {\n  source = \"./child\"\n  x = local.c0\n}\nlocals {\n",
        );
        for at in 0..count {
            _ = writeln!(text, "  c{at} = [local.c{}, var.c1]", at + 1);
        }
        _ = writeln!(
            text,
            "  c{count} = [local.a, local.b]\n  a = local.b\n  b = local.a\n}}"
        );
        let files: [(&str, &[u8]); 2] = [("main.tf", text.as_bytes()), ("child/main.tf", child)];
        let found = errors(&directory("circle_end", &files)?, ".")?;
        let line = 9 + count;
        assert_eq!(
            found,
            [format!("main.tf:{line}:7 `local.a` depends on itself")]
        );
    }
    Ok(())
}

#[test]
fn many_calls_that_need_a_wrong_local_are_quick() {
    let input = |count: usize| {
        let mut text = String::from("locals {\n");
        for at in 0..2 * count {
            _ = writeln!(text, "  c{at} = local.c{}", at + 1);
        }
        _ = writeln!(text, "  c{} = var.gone\n}}", 2 * count);
        for at in 0..count {
            _ = writeln!(
                text,
                "module \"m{at}\" {{\n  source = \"./child\"\n  x = local.c{at}\n}}"
            );
        }
        let files: [(&str, &[u8]); 2] = [
            ("main.tf", text.as_bytes()),
            ("child/main.tf", b"variable \"x\" {}\n"),
        ];
        let root = directory(&format!("wrong_locals_{count}"), &files);
        (count, root.map_err(|error| error.to_string()))
    };
    growth::in_a_straight_line("calls", 2000, input, |(count, root)| {
        let found = root.as_ref().map(|root| errors(root, ".").ok());
        let line = 2 * count + 2;
        let start = format!("main.tf:{line}:");
        let end = " the variable `gone` is not declared";
        assert!(
            matches!(&found, Ok(Some(found)) if matches!(found.as_slice(), [one] if one.starts_with(&start) && one.ends_with(end))),
            "{found:?}"
        );
    });
}
