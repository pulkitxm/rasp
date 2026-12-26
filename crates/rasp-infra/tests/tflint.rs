use std::error::Error;
use std::path::{Path, PathBuf};

use rasp_infra::tflint::{Plugin, Report, has_rule, lint, modules};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    Recommended,
    All,
    Explicit,
}

const SYNTAX: &[(&str, &[(usize, usize)])] = &[
    ("this is { not hcl\n", &[(1, 11)]),
    ("a =\n", &[(1, 4)]),
    ("a = 1 b = 2\n", &[(1, 7)]),
    ("a = \"x\n", &[(1, 7)]),
    ("a = \"x", &[(1, 7)]),
    ("a = \"%", &[(1, 6)]),
    ("a = \"\\q\"\n", &[(1, 6)]),
    ("a = <<E\nx\n", &[(3, 1)]),
    ("a = [1 2]\n", &[(1, 8)]),
    ("a = f(1 2)\n", &[(1, 9)]),
    ("a = f(\n", &[(2, 1)]),
    ("a = {b 1}\n", &[(1, 8)]),
    ("a = ..b\n", &[(1, 5), (1, 6)]),
    ("a = ../b\n", &[(1, 5), (1, 6), (1, 7)]),
    ("a = 'x'\n", &[(1, 5)]),
    ("a = 1 & 2\n", &[(1, 7)]),
    ("a = b.c.d..e\n", &[(1, 11)]),
    ("x {{\n}\nr \"a\" \"\n", &[(1, 4), (3, 8)]),
    ("x \"a\" {\n", &[(1, 7)]),
    ("x \"a${b}\" {}\n", &[(1, 5)]),
    ("x { a = 1, b = 2 }\n", &[(1, 10)]),
    ("}\n", &[(1, 1)]),
    ("a = 1\na = 2\n", &[(2, 1)]),
    ("a = \"${b\"\n", &[(1, 6), (1, 10)]),
    ("a = \"%{ if b }c\"\n", &[(1, 16)]),
    ("a = .b\nc = f({\n", &[(1, 5), (2, 5)]),
    (
        "x \"b\" {\n  a = f(\"c)\n}\n\noutput \"v\" {\n  value = d\n}\n",
        &[(2, 12), (3, 2), (5, 13), (6, 12), (7, 2)],
    ),
];

const JSON: &[(&str, &[&str])] = &[
    ("", &["main.tf.json:1:1 error"]),
    ("{", &["main.tf.json:1:1 error", "main.tf.json:1:2 error"]),
    (
        "{\"a\": 1,}",
        &["main.tf.json:1:1 error", "main.tf.json:1:8 error"],
    ),
    (
        "{\"a\" 1}",
        &["main.tf.json:1:1 error", "main.tf.json:1:6 error"],
    ),
    (
        "{\"a\": 1 \"b\": 2}",
        &["main.tf.json:1:1 error", "main.tf.json:1:16 error"],
    ),
    (
        "{\"a\": [1, 2}",
        &["main.tf.json:1:1 error", "main.tf.json:1:13 error"],
    ),
    (
        "[\"a\" \"b\"]",
        &["main.tf.json:1:1 error", "main.tf.json:1:10 error"],
    ),
    ("{\"a\": \"\\q\"}", &["main.tf.json:1:10 error"]),
    ("{\"a\": foo}", &["main.tf.json:1:7 error"]),
    ("{\"a\": 01}", &["main.tf.json:1:7 error"]),
    (
        "{\n\t\"variable\": {\n\t\t\"a\": {}\n\t}\n}\n",
        &[
            "main.tf.json:1:1 terraform_required_version",
            "main.tf.json:3:10 terraform_typed_variables",
            "main.tf.json:3:10 terraform_unused_declarations",
        ],
    ),
    ("{\"variable\": {\"a\": 1}}", &["main.tf.json:1:20 error"]),
    ("{\"variable\": []}", &["main.tf.json:1:14 error"]),
    (
        "{\"variable\": {\"a\": {\"type\": \"foo\"}}}",
        &["main.tf.json:1:29 error"],
    ),
    ("[null]", &["main.tf.json:1:2 error"]),
    ("{\"locals\": 1}", &["main.tf.json:1:12 error"]),
    (
        "{\"output\": 1}",
        &["main.tf.json:1:1 terraform_required_version"],
    ),
    (
        "{\"resource\": {\"a\": {\"b\": {\"c\": \"${x.y.0}\"}}}}",
        &[
            "main.tf.json:1:1 terraform_required_version",
            "main.tf.json:1:26 terraform_required_providers",
            "main.tf.json:1:38 terraform_deprecated_index",
        ],
    ),
    (
        "{\"resource\": {\"a\": {\"b\": {\"c\": \"\\n${x.y.0}\"}}}}",
        &[
            "main.tf.json:1:1 terraform_required_version",
            "main.tf.json:1:26 terraform_required_providers",
        ],
    ),
];

type Files = &'static [(&'static str, &'static str)];
type Outcome = Result<(), Box<dyn Error>>;

const MODULES: &[(&str, Files, &[&str])] = &[
    (
        "an override changes the block in place",
        &[
            (
                "main.tf",
                "terraform {\n  required_version = \">= 1\"\n}\nprovider \"p\" {}\n",
            ),
            ("a_override.tf", "provider \"p\" {\n  alias = \"z\"\n}\n"),
        ],
        &[
            "main.tf:4:1 terraform_required_providers",
            "main.tf:4:1 terraform_unused_declarations",
        ],
    ),
    (
        "a missing directory",
        &[(
            "main.tf",
            "terraform {\n  required_version = \">= 1\"\n}\nmodule \"m\" {\n  source = \"./m\"\n}\n",
        )],
        &["main.tf:4:1 error"],
    ),
    (
        "an undeclared variable in a call",
        &[
            (
                "main.tf",
                "terraform {\n  required_version = \">= 1\"\n}\nmodule \"m\" {\n  source = \"./m\"\n  y      = var.x\n}\n",
            ),
            (
                "m/main.tf",
                "terraform {\n  required_version = \">= 1\"\n}\nvariable \"y\" {\n  type = string\n}\noutput \"y\" {\n  value = var.y\n}\n",
            ),
        ],
        &["main.tf:6:12 error"],
    ),
    (
        "a module that calls itself",
        &[(
            "main.tf",
            "terraform {\n  required_version = \">= 1\"\n}\nmodule \"m\" {\n  source = \"./\"\n}\n",
        )],
        &["main.tf:4:1 error"],
    ),
    (
        "wrong values of a variable",
        &[(
            "main.tf",
            "terraform {\n  required_version = \">= 1\"\n}\nvariable \"a\" {\n  type    = number\n  default = \"x\"\n}\nvariable \"b\" {\n  type = foo\n}\nvariable \"c\" {\n  sensitive = 1\n}\n",
        )],
        &[
            "main.tf:6:13 error",
            "main.tf:9:10 error",
            "main.tf:12:15 error",
        ],
    ),
    (
        "text for a bool",
        &[(
            "main.tf",
            "terraform {\n  required_version = \">= 1\"\n}\nvariable \"a\" {\n  type    = bool\n  default = \"1\"\n}\nvariable \"b\" {\n  type    = bool\n  default = 1\n}\n",
        )],
        &["main.tf:10:13 error"],
    ),
    (
        "a wrong type for an argument of a module",
        &[
            (
                "main.tf",
                "terraform {\n  required_version = \">= 1\"\n}\nvariable \"x\" {\n  type = number\n}\nmodule \"m\" {\n  source = \"./m\"\n  y      = var.x\n}\n",
            ),
            (
                "m/main.tf",
                "terraform {\n  required_version = \">= 1\"\n}\nvariable \"y\" {\n  type = list(string)\n}\nmodule \"z\" {\n  source = \"./z\"\n  q      = var.y\n}\n",
            ),
            (
                "m/z/main.tf",
                "terraform {\n  required_version = \">= 1\"\n}\nvariable \"q\" {\n  type = any\n}\noutput \"q\" {\n  value = var.q\n}\n",
            ),
        ],
        &["m/main.tf:4:1 error"],
    ),
    (
        "missing and extra names",
        &[
            (
                "main.tf",
                "terraform {\n  required_version = \">= 1\"\n}\nvariable {}\nresource \"a\" {}\n",
            ),
            ("b.tf", "variable \"a\" \"b\" {}\n"),
        ],
        &[
            "b.tf:1:14 error",
            "main.tf:4:10 error",
            "main.tf:5:14 error",
        ],
    ),
    (
        "annotations",
        &[
            (
                "main.tf",
                "terraform {\n  required_version = \">= 1\"\n}\n# tflint-ignore: terraform_typed_variables\nvariable \"a\" {}\nvariable \"b\" {} # tflint-ignore: all\nvariable \"c\" {} # tflint-ignore: terraform_typed_variables, terraform_unused_declarations\n",
            ),
            (
                "b.tf",
                "# tflint-ignore-file: terraform_unused_declarations\nvariable \"d\" {}\n",
            ),
            ("c/main.tf", "\n# tflint-ignore-file: all\n"),
        ],
        &[
            "b.tf:2:1 terraform_typed_variables",
            "c/main.tf:2:1 error",
            "main.tf:5:1 terraform_unused_declarations",
        ],
    ),
    (
        "hidden files and directories",
        &[
            (".x/main.tf", "variable \"a\" {}\n"),
            (".a.tf", "variable \"a\" {}\n"),
            ("a.tf~", "x"),
            (
                "main.tf",
                "terraform {\n  required_version = \">= 1\"\n}\nvariable \"b\" {}\n",
            ),
        ],
        &[
            "main.tf:4:1 terraform_typed_variables",
            "main.tf:4:1 terraform_unused_declarations",
        ],
    ),
];

const OPTIONS: &[(&str, &str, &[&str])] = &[
    (
        "rule \"terraform_naming_convention\" {\n  enabled = true\n  format = \"mixed_snake_case\"\n}\n",
        "locals {\n  A_b = 1\n  a-b = 2\n}\n",
        &["main.tf:3:3 terraform_naming_convention"],
    ),
    (
        "rule \"terraform_naming_convention\" {\n  enabled = true\n  custom = \"^x\"\n  variable {\n    format = \"none\"\n  }\n}\n",
        "locals {\n  a = 1\n  xa = 2\n}\nvariable \"B-c\" {}\n",
        &["main.tf:2:3 terraform_naming_convention"],
    ),
    (
        "rule \"terraform_unused_required_providers\" {\n  enabled = true\n}\n",
        "terraform {\n  required_providers {\n    a = \"1\"\n    b = { version = \"2\" }\n  }\n}\nresource \"a_b\" \"c\" {}\n",
        &["main.tf:4:5 terraform_unused_required_providers"],
    ),
    (
        "rule \"terraform_required_providers\" {\n  enabled = true\n  source  = false\n  version = true\n}\n",
        "terraform {\n  required_providers {\n    a = { source = \"x/a\" }\n    b = { version = \"2\" }\n  }\n}\nresource \"a_b\" \"c\" {}\nresource \"b_b\" \"c\" {}\nresource \"d_b\" \"c\" {}\n",
        &[
            "main.tf:3:9 terraform_required_providers",
            "main.tf:9:1 terraform_required_providers",
        ],
    ),
    (
        "rule \"terraform_module_version\" {\n  enabled = true\n  exact = true\n}\n",
        "module \"a\" {\n  source  = \"a/b/c\"\n  version = \">= 1.0.0\"\n}\nmodule \"b\" {\n  source  = \"a/b/c\"\n  version = \"1.0.0\"\n}\n",
        &["main.tf:3:3 terraform_module_version"],
    ),
    (
        "rule \"terraform_module_pinned_source\" {\n  enabled = true\n  style = \"semver\"\n}\n",
        "module \"a\" {\n  source = \"git::https://x.com/a.git?ref=v1.0.0\"\n}\nmodule \"b\" {\n  source = \"git::https://x.com/a.git?ref=main\"\n}\n",
        &["main.tf:5:12 terraform_module_pinned_source"],
    ),
    (
        "rule \"terraform_module_pinned_source\" {\n  enabled = true\n  default_branches = [\"dev\"]\n}\n",
        "module \"a\" {\n  source = \"git::https://x.com/a.git?ref=dev\"\n}\nmodule \"b\" {\n  source = \"git::https://x.com/a.git?ref=main\"\n}\n",
        &["main.tf:2:12 terraform_module_pinned_source"],
    ),
    (
        "rule \"terraform_module_shallow_clone\" {\n  enabled = true\n}\n",
        "module \"a\" {\n  source = \"git::https://x.com/a.git?ref=v1.0.0\"\n}\nmodule \"b\" {\n  source = \"git::https://x.com/a.git?ref=v1.0.0&depth=1\"\n}\n",
        &["main.tf:2:12 terraform_module_shallow_clone"],
    ),
    (
        "rule \"terraform_documented_outputs\" {\n  enabled = true\n}\nrule \"terraform_documented_variables\" {\n  enabled = true\n}\n",
        "variable \"a\" {}\nvariable \"b\" {\n  description = \"b\"\n}\noutput \"c\" {\n  value       = 1\n  description = \"\"\n}\n",
        &[
            "main.tf:1:1 terraform_documented_variables",
            "main.tf:5:1 terraform_documented_outputs",
        ],
    ),
    (
        "rule \"terraform_typed_variables\" {\n  enabled = true\n}\n",
        "variable \"a\" {\n  type = any\n}\nvariable \"b\" {}\n",
        &["main.tf:4:1 terraform_typed_variables"],
    ),
];

const RULES: &[(&str, Level, &str, &str)] = &[
    (
        "terraform_comment_syntax",
        Level::All,
        "main.tf",
        "// a\nterraform {\n  required_version = \">= 1\"\n}\n",
    ),
    (
        "terraform_deprecated_index",
        Level::Recommended,
        "main.tf",
        "output \"a\" {\n  value = data.x.y.0\n}\n",
    ),
    (
        "terraform_deprecated_interpolation",
        Level::Recommended,
        "main.tf",
        "output \"a\" {\n  value = \"${data.x.y}\"\n}\n",
    ),
    (
        "terraform_deprecated_lookup",
        Level::Recommended,
        "main.tf",
        "output \"a\" {\n  value = lookup({ a = 1 }, \"a\")\n}\n",
    ),
    (
        "terraform_documented_outputs",
        Level::All,
        "main.tf",
        "output \"a\" {\n  value = 1\n}\n",
    ),
    (
        "terraform_documented_variables",
        Level::All,
        "main.tf",
        "variable \"a\" {\n  type = string\n}\n",
    ),
    (
        "terraform_empty_list_equality",
        Level::Recommended,
        "main.tf",
        "output \"a\" {\n  value = data.x.y == []\n}\n",
    ),
    (
        "terraform_json_syntax",
        Level::Recommended,
        "a.tf.json",
        "[{\"locals\": {\"a\": 1}}]\n",
    ),
    (
        "terraform_map_duplicate_keys",
        Level::Recommended,
        "main.tf",
        "output \"a\" {\n  value = { a = 1, a = 2 }\n}\n",
    ),
    (
        "terraform_module_pinned_source",
        Level::Recommended,
        "main.tf",
        "module \"a\" {\n  source = \"git://x.com/a.git\"\n}\nmodule \"b\" {\n  source = \"git::https://x.com/a.git\"\n}\n",
    ),
    (
        "terraform_module_shallow_clone",
        Level::Explicit,
        "main.tf",
        "module \"a\" {\n  source = \"git::https://x.com/a.git?ref=v1.0.0\"\n}\nmodule \"b\" {\n  source = \"github.com/a/b?ref=v1.0.0\"\n}\nmodule \"c\" {\n  source = \"git::ssh://git@github.com/hashicorp/consul.git?ref=v1.0.0\"\n}\n",
    ),
    (
        "terraform_module_version",
        Level::Recommended,
        "main.tf",
        "module \"a\" {\n  source = \"a/b/c\"\n}\n",
    ),
    (
        "terraform_naming_convention",
        Level::All,
        "main.tf",
        "locals {\n  A-b = 1\n}\n",
    ),
    (
        "terraform_required_providers",
        Level::Recommended,
        "main.tf",
        "resource \"x_y\" \"a\" {}\n",
    ),
    (
        "terraform_required_version",
        Level::Recommended,
        "main.tf",
        "locals {}\n",
    ),
    (
        "terraform_standard_module_structure",
        Level::All,
        "a.tf",
        "variable \"a\" {}\n",
    ),
    (
        "terraform_typed_variables",
        Level::Recommended,
        "main.tf",
        "variable \"a\" {}\n",
    ),
    (
        "terraform_unused_declarations",
        Level::Recommended,
        "main.tf",
        "variable \"a\" {}\nlocals {\n  b = 1\n}\n",
    ),
    (
        "terraform_unused_required_providers",
        Level::All,
        "main.tf",
        "terraform {\n  required_version = \">= 1\"\n  required_providers {\n    a = {\n      source  = \"a/a\"\n      version = \"1\"\n    }\n  }\n}\n",
    ),
    (
        "terraform_workspace_remote",
        Level::Recommended,
        "main.tf",
        "terraform {\n  required_version = \">= 1\"\n  backend \"remote\" {}\n}\noutput \"a\" {\n  value = terraform.workspace\n}\n",
    ),
];

const RULES_OFF: &str = "config {\n  disabled_by_default = true\n}\n";

fn directory(name: &str, files: &[(&str, &str)]) -> std::io::Result<PathBuf> {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("tflint")
        .join(name);
    if root.exists() {
        std::fs::remove_dir_all(&root)?;
    }
    for (path, text) in files {
        let path = root.join(path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, text)?;
    }
    Ok(root)
}

fn run(root: &Path, config: &str) -> Result<Report, rasp_infra::Error> {
    let config = (!config.is_empty()).then_some((Path::new(".tflint.hcl"), config));
    lint(root, &modules(root), config)
}

fn found(report: &Report) -> Vec<String> {
    let mut found: Vec<_> = report
        .findings
        .iter()
        .map(|finding| {
            assert!(!finding.message.is_empty(), "no message for {finding:?}");
            (&finding.path, finding.line, finding.column, finding.rule)
        })
        .collect();
    found.sort();
    found.dedup();
    found
        .into_iter()
        .map(|(path, line, column, rule)| {
            let rule = rule.strip_prefix("tflint/").unwrap_or(rule);
            format!("{path}:{line}:{column} {rule}")
        })
        .collect()
}

#[test]
fn reports_syntax_errors_where_tflint_does() -> Outcome {
    for (index, (text, expected)) in SYNTAX.iter().enumerate() {
        let root = directory(&format!("syntax{index}"), &[("main.tf", text)])?;
        let expected: Vec<String> = expected
            .iter()
            .map(|(line, column)| format!("main.tf:{line}:{column} error"))
            .collect();
        assert_eq!(found(&run(&root, "")?), expected, "{text:?}");
    }
    Ok(())
}

#[test]
fn reads_json_like_tflint() -> Outcome {
    for (index, (text, expected)) in JSON.iter().enumerate() {
        let root = directory(&format!("json{index}"), &[("main.tf.json", text)])?;
        assert_eq!(found(&run(&root, "")?), *expected, "{text:?}");
    }
    Ok(())
}

#[test]
fn groups_files_into_modules() -> Outcome {
    for (index, (name, files, expected)) in MODULES.iter().enumerate() {
        let root = directory(&format!("module{index}"), files)?;
        assert_eq!(found(&run(&root, "")?), *expected, "{name}");
    }
    Ok(())
}

#[test]
fn reads_rule_options() -> Outcome {
    for (index, (config, text, expected)) in OPTIONS.iter().enumerate() {
        let root = directory(&format!("option{index}"), &[("main.tf", text)])?;
        let config = format!("{RULES_OFF}{config}");
        assert_eq!(found(&run(&root, &config)?), *expected, "{config}");
    }
    Ok(())
}

#[test]
fn runs_the_rules_that_each_preset_selects() -> Outcome {
    let paths: Vec<String> = RULES
        .iter()
        .map(|(rule, _, path, _)| format!("{rule}/{path}"))
        .collect();
    let files: Vec<(&str, &str)> = paths
        .iter()
        .zip(RULES)
        .map(|(path, (_, _, _, text))| (path.as_str(), *text))
        .collect();
    let root = directory("presets", &files)?;
    let recommended: &[Level] = &[Level::Recommended];
    let all: &[Level] = &[Level::Recommended, Level::All];
    let plugin =
        |options: &str| format!("plugin \"terraform\" {{\n  enabled = true\n{options}}}\n");
    let configs = [
        (String::new(), recommended),
        (RULES_OFF.to_owned(), &[]),
        (plugin(""), all),
        (plugin("") + RULES_OFF, &[]),
        (plugin("  preset = \"all\"\n"), all),
        (plugin("  preset = \"all\"\n") + RULES_OFF, all),
        (plugin("  preset = \"recommended\"\n"), recommended),
        (
            plugin("  preset = \"recommended\"\n") + RULES_OFF,
            recommended,
        ),
        (
            "plugin \"terraform\" {\n  enabled = false\n}\n".to_owned(),
            &[],
        ),
    ];
    for (config, levels) in configs {
        check_rules(&root, &config, &|rule| {
            RULES
                .iter()
                .any(|(name, level, _, _)| *name == rule && levels.contains(level))
        })?;
        if config.contains("enabled = false") {
            continue;
        }
        for (changed, _, _, _) in RULES {
            for enabled in [true, false] {
                let config = format!("{config}rule \"{changed}\" {{\n  enabled = {enabled}\n}}\n");
                check_rules(&root, &config, &|rule| {
                    if rule == *changed {
                        return enabled;
                    }
                    RULES
                        .iter()
                        .any(|(name, level, _, _)| *name == rule && levels.contains(level))
                })?;
            }
        }
    }
    Ok(())
}

fn check_rules(root: &Path, config: &str, expected: &dyn Fn(&str) -> bool) -> Outcome {
    let report = run(root, config)?;
    for (rule, _, _, _) in RULES {
        assert_eq!(
            report.findings.iter().any(|finding| finding.rule == *rule),
            expected(rule),
            "{rule} with {config}"
        );
    }
    Ok(())
}

#[test]
fn names_the_plugins_that_do_not_run() -> Outcome {
    let root = directory("plugins", &[("main.tf", "variable \"a\" {}\n")])?;
    let aws = "plugin \"aws\" {\n  enabled = true\n  version = \"0.1.0\"\n  source  = \"github.com/a/b\"\n}\n";
    let google = "plugin \"google\" {\n  enabled = false\n}\n";
    let rule = "rule \"aws_instance_invalid_type\" {\n  enabled = true\n}\n";
    let report = run(&root, &format!("{aws}{google}{rule}"))?;
    let plugin = Plugin {
        name: "aws".to_owned(),
        config: ".tflint.hcl".to_owned(),
    };
    assert_eq!(report.plugins, [plugin]);
    assert_eq!(report.notices, [""; 0]);
    assert_eq!(report.findings.len(), 3);
    let report = run(&root, &format!("{google}{rule}"))?;
    assert_eq!(report.plugins, []);
    let expected = [
        ".tflint.hcl:4:1 error",
        "main.tf:1:1 terraform_required_version",
        "main.tf:1:1 terraform_typed_variables",
        "main.tf:1:1 terraform_unused_declarations",
    ];
    assert_eq!(found(&report), expected);
    assert!(has_rule("terraform_typed_variables") && !has_rule("aws_instance_invalid_type"));
    Ok(())
}

#[test]
fn rejects_wrong_configurations() -> Outcome {
    let root = directory("config", &[("main.tf", "")])?;
    for (config, line) in [
        ("rule \"terraform_unknown\" {\n  enabled = true\n}\n", 1),
        ("rule \"terraform_typed_variables\" {}\n", 1),
        ("\nother {}\n", 2),
        ("a = \n", 1),
        (
            "plugin \"terraform\" {\n  enabled = false\n}\nrule \"terraform_typed_variables\" {\n  enabled = true\n}\n",
            4,
        ),
    ] {
        let line_of_error = lint(
            &root,
            &modules(&root),
            Some((Path::new(".tflint.hcl"), config)),
        )
        .err()
        .map(|error| error.line);
        assert_eq!(line_of_error, Some(line), "{config}");
    }
    Ok(())
}

const REASONS: &[(&str, &str)] = &[
    (
        "file(\"${path.module}/user-data.sh\")",
        "the file `./user-data.sh` does not exist",
    ),
    ("file(\"m\")", "`m` is a directory, not a file"),
    ("filemd5(\"none\")", "the file `none` does not exist"),
    (
        "templatefile(\"none\", {})",
        "the file `none` does not exist",
    ),
    (
        "templatefile(\"t.tpl\", { a = 1 })",
        "the template `t.tpl` uses `b`, which is not in the given variables",
    ),
    (
        "templatefile(\"t.tpl\", 1)",
        "the second argument of `templatefile` must be a map of variables",
    ),
    (
        "lookup({ a = 1 }, \"b\")",
        "the map has no key `b`, and `lookup` has no default value",
    ),
    (
        "concat([1], \"a\")",
        "every argument of `concat` must be a list",
    ),
    ("jsondecode(\"{\")", "the text is not valid JSON"),
    ("upper([])", "`upper` needs a string here"),
    ("upper(null)", "`upper` cannot use `null` here"),
    ("nope(1)", "the function `nope` does not exist"),
];

#[test]
fn says_why_a_function_fails() -> Outcome {
    for (index, (call, reason)) in REASONS.iter().enumerate() {
        let main =
            format!("module \"m\" {{\n  source = \"./m\"\n  count  = length([{call}])\n}}\n");
        let root = directory(
            &format!("reasons-{index}"),
            &[
                ("main.tf", &main),
                ("m/main.tf", ""),
                ("t.tpl", "${a} ${b}\n"),
            ],
        )?;
        let report = lint(&root, &[PathBuf::new()], None)?;
        let messages: Vec<&str> = report
            .findings
            .iter()
            .map(|finding| finding.message.as_str())
            .collect();
        assert_eq!(messages, [*reason], "{call}");
    }
    Ok(())
}

#[test]
fn a_block_with_the_wrong_number_of_names_is_an_error_beside_the_findings() -> Outcome {
    for (index, (text, place)) in [
        ("data \"aws_ami\" {\n}\n", "1:16"),
        ("data {\n}\n", "1:6"),
        ("data \"a\" \"b\" \"c\" {\n}\n", "1:14"),
        ("ephemeral \"a\" {\n}\n", "1:15"),
        ("provider {\n}\n", "1:10"),
        ("provider \"a\" \"b\" {\n}\n", "1:14"),
        ("check {\n}\n", "1:7"),
        ("check \"a\" {\n  data \"b\" {\n  }\n}\n", "2:12"),
        ("terraform \"x\" {\n}\n", "1:11"),
        ("terraform {\n  backend {\n  }\n}\n", "2:11"),
        (
            "terraform {\n  required_providers \"x\" {\n  }\n}\n",
            "2:22",
        ),
        ("variable \"a\" {\n  validation \"x\" {\n  }\n}\n", "2:14"),
    ]
    .iter()
    .enumerate()
    {
        let root = directory(&format!("names{index}"), &[("main.tf", text)])?;
        let found = found(&run(&root, "")?);
        let errors: Vec<&String> = found
            .iter()
            .filter(|found| found.ends_with(" error"))
            .collect();
        assert_eq!(errors, [&format!("main.tf:{place} error")], "{text:?}");
        assert!(found.iter().any(|found| found.contains("terraform_")));
    }
    Ok(())
}

#[test]
fn a_version_is_read_as_terraform_reads_it() -> Outcome {
    for (index, (version, is_right)) in [
        (">= 1.2.0beta1", true),
        ("1.0.0rc1", true),
        ("1.0.0beta.1+linux-x", true),
        ("1.0.0~x", true),
        ("1.0.0-", true),
        ("~> 1.0.0-beta-1", true),
        ("9223372036854775807", true),
        ("9223372036854775808", false),
        ("1.0.0+", false),
        ("1.0.0+1+2", false),
        ("1.0.0-a_b", false),
        ("1.0.0-a..b", false),
        ("1.0.0-a.", false),
        ("1.0.x", false),
        ("1..0", false),
        ("latest", false),
    ]
    .iter()
    .enumerate()
    {
        let text = format!(
            "terraform {{\n  required_version = \"{version}\"\n}}\nmodule \"a\" {{\n  source  = \"a/b/c\"\n  version = \"{version}\"\n}}\n"
        );
        let root = directory(&format!("version{index}"), &[("main.tf", &text)])?;
        let expected: &[&str] = if *is_right {
            &[]
        } else {
            &["main.tf:2:22 error", "main.tf:6:13 error"]
        };
        assert_eq!(found(&run(&root, "")?), expected, "{version}");
    }
    Ok(())
}

#[test]
fn a_provider_source_that_terraform_refuses_is_an_error() -> Outcome {
    for (index, (source, is_right)) in [
        ("hashicorp/aws", true),
        ("aws", true),
        ("registry.example.com/a_b/c-d", true),
        ("terraform.io/builtin/terraform", true),
        ("terraform-providers/aws", true),
        ("日本/x1", true),
        ("a//b\"\n      source  = \"a/b", true),
        ("hashicorp/terraform-provider-aws", false),
        ("hashicorp/terraform-aws", false),
        ("a/Terraform-b", false),
        ("a/terraform", true),
        ("terraform-aws", true),
        ("-/aws", true),
        ("registry.terraform.io/-/aws", true),
        ("x.y/-/aws", false),
        ("https://github.com/a/b", false),
        ("hashicorp/aws/5.0", false),
        ("hashicorp//aws", false),
        ("a.b/c", false),
        ("a/b_c", false),
        ("a/b--c", false),
        ("_a/b", false),
        ("a/b ", false),
        ("", false),
    ]
    .iter()
    .enumerate()
    {
        let text = format!(
            "terraform {{\n  required_version = \"1\"\n  required_providers {{\n    p = {{\n      source  = \"{source}\"\n      version = \"1\"\n    }}\n  }}\n}}\nprovider \"p\" {{}}\n"
        );
        let root = directory(&format!("source{index}"), &[("main.tf", &text)])?;
        let expected: &[&str] = if *is_right {
            &[]
        } else {
            &["main.tf:5:17 error"]
        };
        let mut found = found(&run(&root, "")?);
        found.retain(|found| found.ends_with(" error"));
        assert_eq!(found, expected, "{source}");
    }
    Ok(())
}

#[test]
fn a_provider_without_a_source_and_a_version_names_both() -> Outcome {
    for (index, (fields, expected)) in [
        ("", "the provider `p` has no `source` and no `version`"),
        ("version = \"1\"", "the provider `p` has no `source`"),
        ("source = \"a/b\"", "the provider `p` has no `version`"),
    ]
    .iter()
    .enumerate()
    {
        let text = format!(
            "terraform {{\n  required_version = \"1\"\n  required_providers {{\n    p = {{ {fields} }}\n  }}\n}}\nprovider \"p\" {{}}\n"
        );
        let root = directory(&format!("both{index}"), &[("main.tf", &text)])?;
        let report = run(&root, "")?;
        let messages: Vec<&str> = report
            .findings
            .iter()
            .map(|finding| finding.message.as_str())
            .collect();
        assert_eq!(messages, [*expected]);
    }
    Ok(())
}
