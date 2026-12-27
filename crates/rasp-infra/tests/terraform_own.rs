use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use rasp_infra::tflint::{Project, Severity, lint};

type Outcome = Result<(), Box<dyn Error>>;

const STACK: usize = 1 << 20;

fn directory(name: &str, files: &[(&str, &str)]) -> std::io::Result<PathBuf> {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("terraform_own")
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

fn check_in(root: &Path, dir: &str) -> Result<Vec<String>, Box<dyn Error>> {
    let report = lint(root, &[PathBuf::from(dir)], None)?;
    Ok(report
        .findings
        .iter()
        .filter_map(|found| {
            let rule = match found.rule {
                "error" => "error",
                rule => rule.strip_prefix("terraform/")?,
            };
            Some(format!(
                "{}:{}:{} {rule}: {}",
                found.path, found.line, found.column, found.message
            ))
        })
        .collect())
}

fn check(name: &str, files: &[(&str, &str)]) -> Result<Vec<String>, Box<dyn Error>> {
    check_in(&directory(name, files)?, "")
}

fn none() -> Vec<String> {
    Vec::new()
}

const CHILD: &str = r#"variable "name" {
  type = string
}
variable "size" {
  type    = object({ width = number, height = optional(number, 2) })
  default = { width = 1 }
}
variable "tags" {
  type     = map(string)
  default  = {}
  nullable = false
}
output "id" {
  value = var.name
}
"#;

fn call(arguments: &str) -> String {
    format!("module \"m\" {{\n  source = \"./m\"\n{arguments}}}\n")
}

#[test]
fn arguments_are_compared_with_the_variables() -> Outcome {
    let main = call("  nmae  = \"x\"\n  zzz = 1\n  count = 1\n  size = { height = 1 }\n");
    let found = check("arguments", &[("main.tf", &main), ("m/main.tf", CHILD)])?;
    assert_eq!(
        found,
        [
            "main.tf:1:1 missing-argument: the argument `name` of the module `./m` is missing",
            "main.tf:3:3 unknown-argument: the module `./m` has no variable `nmae`. Did you mean `name`?",
            "main.tf:4:3 unknown-argument: the module `./m` has no variable `zzz`",
            "main.tf:6:10 argument-type: the attribute `size.width` is missing, in the module `./m`",
        ]
    );
    Ok(())
}

#[test]
fn values_that_can_be_converted_are_fine() -> Outcome {
    let main = format!(
        "{}variable \"any\" {{}}\n",
        call(
            "  name = 12\n  size = { width = \"3\", other = var.any }\n  tags = { a = 1, b = true, c = null }\n"
        )
    );
    assert_eq!(
        check("converted", &[("main.tf", &main), ("m/main.tf", CHILD)])?,
        none()
    );
    let main = format!(
        "{}variable \"any\" {{}}\n",
        call("  name = var.any\n  size = null\n  tags = merge(var.any, { a = [1] }, var.any)\n")
    );
    assert_eq!(
        check("unknown", &[("main.tf", &main), ("m/main.tf", CHILD)])?,
        none()
    );
    Ok(())
}

#[test]
fn the_message_names_the_part_that_is_wrong() -> Outcome {
    let child = r#"variable "a" {
  type    = list(object({ name = string, ports = list(number) }))
}
variable "b" {
  type     = string
  nullable = false
}
variable "c" {
  type = map(bool)
}
"#;
    let main = call(
        "  a = [{ name = \"x\", ports = [1] }, { name = \"y\", ports = [\"z\"] }]\n  b = null\n  c = { x = true, y = [] }\n",
    );
    assert_eq!(
        check("parts", &[("main.tf", &main), ("m/main.tf", child)])?,
        [
            "main.tf:3:7 argument-type: `a[1].ports[0]` must be `number`, but this is a string, in the module `./m`",
            "main.tf:4:7 argument-type: `b` has no default value and must not be `null`, in the module `./m`",
            "main.tf:5:7 argument-type: `c[\"y\"]` must be `bool`, but this is a list, in the module `./m`",
        ]
    );
    Ok(())
}

#[test]
fn types_of_variables_reach_the_call() -> Outcome {
    let main = format!(
        "{}variable \"list\" {{\n  type = list(object({{ a = string }}))\n}}\n",
        call("  name = var.list\n  many = var.list\n")
    );
    let child = format!(
        "{CHILD}variable \"many\" {{\n  type = list(object({{ a = string, b = number }}))\n}}\n"
    );
    assert_eq!(
        check("typed", &[("main.tf", &main), ("m/main.tf", &child)])?,
        [
            "main.tf:3:10 argument-type: `name` must be `string`, but this is a list, in the module `./m`",
            "main.tf:4:10 argument-type: the attribute `many[*].b` is missing, in the module `./m`",
        ]
    );
    Ok(())
}

#[test]
fn calls_that_are_not_known_have_no_findings() -> Outcome {
    let main = r#"module "meta" {
  source                     = "./m"
  name                       = "x"
  count                      = 1
  providers                  = {}
  depends_on                 = []
  ignore_nested_deprecations = true
}
module "registry" {
  source  = "acme/thing/aws"
  version = "1.0.0"
  zzz     = 1
}
module "git" {
  source = "git::https://example.com/x.git//m"
  zzz    = 1
}
module "escaped" {
  source = "./m"
  _ {
    name = "x"
  }
}
module "tofu" {
  source = "./tofu"
  zzz    = 1
}
output "a" {
  value = [module.registry.zzz, module.git.zzz, module.tofu.zzz]
}
"#;
    let files = [
        ("main.tf", main),
        ("m/main.tf", CHILD),
        ("tofu/main.tf", CHILD),
        ("tofu/more.tofu", "variable \"zzz\" {}\n"),
    ];
    assert_eq!(check("unknown_calls", &files)?, none());
    Ok(())
}

#[test]
fn blocks_are_no_arguments() -> Outcome {
    let main = call("  name = \"x\"\n  tags {\n  }\n");
    assert_eq!(
        check("blocks", &[("main.tf", &main), ("m/main.tf", CHILD)])?,
        ["main.tf:4:3 unknown-argument: a module call takes no `tags` block"]
    );
    Ok(())
}

#[test]
fn a_module_that_does_not_parse_has_only_its_own_error() -> Outcome {
    let main = call("  zzz = 1\n");
    let found = check(
        "broken",
        &[("main.tf", &main), ("m/main.tf", "variable \"a\" {\n")],
    )?;
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found.iter().all(|found| found.starts_with("m/main.tf:")),
        "{found:?}"
    );
    Ok(())
}

#[test]
fn a_call_outside_of_the_project_is_checked_too() -> Outcome {
    let main = "module \"m\" {\n  source = \"../m\"\n  zzz = 1\n  name = \"\"\n}\n";
    let root = directory("outside", &[("app/main.tf", main), ("m/main.tf", CHILD)])?;
    let found = check_in(&root.join("app"), "")?;
    assert_eq!(
        found,
        ["main.tf:3:3 unknown-argument: the module `../m` has no variable `zzz`"]
    );
    Ok(())
}

#[test]
fn override_files_change_both_sides() -> Outcome {
    let child = "variable \"name\" {}\nvariable \"more\" {}\n";
    let files = [
        ("main.tf", &*call("  name = var.gone\n  zzz = 1\n")),
        (
            "main_override.tf",
            "module \"m\" {\n  name = \"x\"\n}\nvariable \"a\" {}\n",
        ),
        ("m/main.tf", child),
        ("m/override.tf", "variable \"more\" {\n  default = 1\n}\n"),
    ];
    assert_eq!(check("override", &files)?, none());
    Ok(())
}

#[test]
fn json_is_read_like_native_syntax() -> Outcome {
    let main = r#"{
  "//": "${var.comment}",
  "variable": { "a": { "type": "list(string)" } },
  "module": { "m": { "source": "./m", "name": "${var.a}", "zzz": 1, "depends_on": ["null_resource.x"] } },
  "resource": { "null_resource": { "x": {
    "//": "${var.comment}",
    "count": "${length(var.b)}",
    "dynamic": { "set": { "for_each": "${var.a}", "content": { "x": "${set.value}${path.module}" } } }
  } } },
  "output": { "o": { "value": "${module.m.nope}" } }
}
"#;
    let child =
        r#"{ "variable": { "name": { "type": "string" } }, "output": { "id": { "value": 1 } } }"#;
    assert_eq!(
        check("json", &[("main.tf.json", main), ("m/x.tf.json", child)])?,
        [
            "main.tf.json:4:47 argument-type: `name` must be `string`, but this is a list, in the module `./m`",
            "main.tf.json:4:59 unknown-argument: the module `./m` has no variable `zzz`",
            "main.tf.json:7:24 unknown-reference: the variable `b` is not declared",
            "main.tf.json:10:42 unknown-attribute: the module `m` has no output `nope`",
        ]
    );
    Ok(())
}

#[test]
fn names_that_are_not_declared_are_reported() -> Outcome {
    let main = r#"variable "region" {}
locals {
  kept = var.regoin
  more = local.kapt
}
data "aws_ami" "here" {}
resource "aws_instance" "web" {
  ami  = data.aws_ami.there.id
  old  = aws_ami.here.id
  user = "${aws_instance.wbe.id}-${try(aws_instance.none.id, 1)}"
  dynamic "disk" {
    for_each = [1]
    content {
      size = disk.value + disk.key + other.value
    }
  }
  dynamic "net" {
    for_each = [for item in [1] : item.id + key.id]
    iterator = card
    content {
      size = card.value
    }
  }
}
module "m" {
  source = "./m"
}
output "a" {
  value      = module.n.id
  depends_on = [aws_instance.zzz]
}
"#;
    assert_eq!(
        check(
            "names",
            &[
                ("main.tf", main),
                ("m/main.tf", "output \"id\" {\n  value = 1\n}\n")
            ]
        )?,
        [
            "main.tf:3:10 unknown-reference: the variable `regoin` is not declared. Did you mean `region`?",
            "main.tf:4:10 unknown-reference: the local value `kapt` is not declared. Did you mean `kept`?",
            "main.tf:8:10 unknown-reference: the data source `data.aws_ami.there` is not declared. Did you mean `here`?",
            "main.tf:9:10 unknown-reference: the resource `aws_ami.here` is not declared. Did you mean `data.aws_ami.here`?",
            "main.tf:10:13 unknown-reference: the resource `aws_instance.wbe` is not declared",
            "main.tf:10:40 unknown-reference: the resource `aws_instance.none` is not declared",
            "main.tf:14:38 unknown-reference: the resource `other.value` is not declared",
            "main.tf:18:45 unknown-reference: the resource `key.id` is not declared",
            "main.tf:29:16 unknown-reference: the module `n` is not declared",
            "main.tf:30:17 unknown-reference: the resource `aws_instance.zzz` is not declared",
        ]
    );
    Ok(())
}

#[test]
fn a_brace_that_is_missing_does_not_hide_what_is_declared() -> Outcome {
    let main = r#"resource "a_database" "first" {
  scaling {
  }

resource "a_database" "second" {
}

resource "a_key" "second" {
  database = a_database.second.id
}

output "key" {
  value = a_key.second.id
}
}
"#;
    assert_eq!(check("missing_brace", &[("main.tf", main)])?, none());
    Ok(())
}

#[test]
fn names_of_the_language_are_known() -> Outcome {
    let main = r#"variable "a" {
  validation {
    condition     = var.a != null
    error_message = path.root
  }
}
resource "x_y" "z" {
  count = 2
  o     = [caller.x, list.x.y, template.x, lazy.x, arg.x, tofu.workspace, action.x_y.z]
  a     = [count.index, each.key, self.id, path.module, path.cwd, terraform.workspace]
  b     = resource.x_y.z[0].any.thing
  c     = provider::aws::arn_parse(var.a).region
  lifecycle {
    ignore_changes       = [tags, x.y]
    replace_triggered_by = [x_y.z]
    precondition {
      condition     = self.id == x_y.z[1].id
      error_message = "x"
    }
  }
}
moved {
  from = x_y.old
  to   = x_y.z
}
removed {
  from = x_y.gone
  lifecycle {
    destroy = false
  }
}
import {
  to = x_y.new
  id = "x"
}
check "c" {
  data "x_d" "inner" {}
  assert {
    condition     = data.x_d.inner.ok
    error_message = "x"
  }
}
ephemeral "x_e" "token" {}
provider "x" {
  token = ephemeral.x_e.token.value
}
"#;
    assert_eq!(check("language", &[("main.tf", main)])?, none());
    Ok(())
}

#[test]
fn attributes_are_checked_only_where_they_are_certain() -> Outcome {
    let main = r#"variable "o" {
  type = object({ a = string, list = list(object({ b = string })) })
}
variable "any" {}
locals {
  tree = { leaf = 1 }
}
resource "x_y" "z" {
  a = var.any.anything
  b = x_y.z.anything
  c = local.tree.loaf
  d = var.o.zzz
  e = var.o.list[0].zzz
  f = var.o["zzz"]
  g = try(var.o.zzz, local.tree.loaf)
  h = var.any ? var.o.zzz : 1
  i = var.o == null || var.o.zzz
  j = [for x in var.any : var.o.zzz]
  k = var.o[var.any]
}
"#;
    assert_eq!(
        check("attributes", &[("main.tf", main)])?,
        [
            "main.tf:11:17 unknown-attribute: `local.tree` has no attribute `loaf`",
            "main.tf:12:12 unknown-attribute: `var.o` has no attribute `zzz`",
            "main.tf:13:20 unknown-attribute: `var.o.list[0]` has no attribute `zzz`",
            "main.tf:14:12 unknown-attribute: `var.o` has no attribute `zzz`",
        ]
    );
    Ok(())
}

#[test]
fn outputs_are_checked_for_every_form_of_a_call() -> Outcome {
    let main = r#"module "one" {
  source = "./m"
}
module "many" {
  source = "./m"
  count  = 2
}
module "each" {
  source   = "./m"
  for_each = { a = 1 }
}
output "good" {
  value = [module.one.id, module.many[0].id, module.many[*].id, module.each["a"].id, module.each.a.id, module.each[*].a, module.one]
}
output "bad" {
  value = [
    module.one.ids,
    module.many[0].ids,
    module.many[*].ids,
    module.each["a"].ids,
    try(module.one.ids, 1),
  ]
}
"#;
    assert_eq!(
        check(
            "outputs",
            &[
                ("main.tf", main),
                ("m/main.tf", "output \"id\" {\n  value = 1\n}\n")
            ]
        )?,
        [
            "main.tf:17:15 unknown-attribute: the module `one` has no output `ids`. Did you mean `id`?",
            "main.tf:18:19 unknown-attribute: the module `many` has no output `ids`. Did you mean `id`?",
            "main.tf:19:19 unknown-attribute: the module `many` has no output `ids`. Did you mean `id`?",
            "main.tf:20:21 unknown-attribute: the module `each` has no output `ids`. Did you mean `id`?",
        ]
    );
    Ok(())
}

const GONE: &str = "output \"a\" {\n  value = var.gone\n}\n";

#[test]
fn a_part_of_a_module_has_no_unknown_names() -> Outcome {
    let known = format!("variable \"here\" {{}}\n{GONE}");
    let root = directory(
        "fragments",
        &[
            ("none/main.tf", GONE),
            ("some/main.tf", &known),
            ("shared/variables.tf", "variable \"gone\" {}\n"),
            ("shared/part/main.tf", &known),
            ("examples/resources/x_y/resource.tf", &known),
            ("template/main.tf", &known),
            ("template/variables.tf.tmpl", "variable \"gone\" {}\n"),
            ("terragrunt/main.tf", &known),
            ("terragrunt/terragrunt.hcl", "generate \"x\" {}\n"),
            ("called/main.tf", GONE),
            (
                "caller/main.tf",
                "module \"m\" {\n  source = \"../called\"\n}\n",
            ),
        ],
    )?;
    for quiet in [
        "none",
        "shared/part",
        "examples/resources/x_y",
        "template",
        "terragrunt",
        "caller",
    ] {
        assert_eq!(check_in(&root, quiet)?, none(), "{quiet}");
    }
    for loud in ["some", "called"] {
        let found = check_in(&root, loud)?;
        let [found] = &found[..] else {
            return Err(format!("{loud}: {found:?}").into());
        };
        assert!(
            found.contains("the variable `gone` is not declared"),
            "{found}"
        );
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn files_and_folders_behind_links_are_read_once_and_right() -> Outcome {
    let known = format!("variable \"here\" {{}}\n{GONE}");
    let root = directory(
        "links",
        &[
            ("part/main.tf", &known),
            ("whole/variables.tf", "variable \"gone\" {}\n"),
            ("real/main.tf", CHILD),
            ("main.tf", &call("  zzz = 1\n  name = 1\n")),
        ],
    )?;
    std::os::unix::fs::symlink("../part/main.tf", root.join("whole/main.tf"))?;
    std::os::unix::fs::symlink("real", root.join("m"))?;
    assert_eq!(check_in(&root, "part")?, none());
    assert_eq!(check_in(&root, "whole")?, none());
    assert_eq!(
        check_in(&root, "")?,
        ["main.tf:3:3 unknown-argument: the module `./m` has no variable `zzz`"]
    );
    Ok(())
}

#[test]
fn comments_silence_the_own_rules() -> Outcome {
    let known = |comment: &str| format!("variable \"b\" {{}}\noutput \"a\" {{\n{comment}}}\n");
    for (name, text, count) in [
        (
            "above",
            known("  # tflint-ignore: terraform/unknown-reference\n  value = var.gone\n"),
            0,
        ),
        (
            "beside",
            known("  value = var.gone # tflint-ignore: terraform/unknown-reference\n"),
            0,
        ),
        (
            "several",
            known("  value = var.gone /* tflint-ignore: a, terraform/unknown-reference */\n"),
            0,
        ),
        ("all", known("  value = var.gone # tflint-ignore: all\n"), 0),
        (
            "other",
            known("  value = var.gone # tflint-ignore: terraform/missing-argument\n"),
            1,
        ),
        (
            "file",
            format!(
                "# tflint-ignore-file: terraform/unknown-reference\n{}",
                known("  value = var.gone\n")
            ),
            0,
        ),
    ] {
        let found = check(&format!("comments/{name}"), &[("main.tf", &text)])?;
        assert_eq!(found.len(), count, "{name}: {found:?}");
    }
    Ok(())
}

fn cuts(name: &str, files: &[(&str, &str)]) -> Result<Vec<String>, Box<dyn Error>> {
    let root = directory(name, files)?;
    let report = Project::new(&root).lint(&[PathBuf::new()], None)?;
    let mut found = Vec::new();
    for finding in &report.findings {
        if let Some(cut) = &finding.cut {
            let text = std::fs::read_to_string(root.join(&finding.path))?;
            let part = text
                .get(cut.start..cut.end)
                .ok_or("a cut is not in the file")?;
            found.push(part.to_owned());
        }
    }
    Ok(found)
}

#[test]
fn an_unused_local_can_be_cut_out_with_its_lines() -> Outcome {
    let main = "locals {\n  a = 1\n\n  b = <<-EOT\n    text\n  EOT\n  c = {\r\n    x = [1,\r\n    2]\r\n  }\r\n  d = (\n    1\n  )\n  used = 1\n}\noutput \"o\" {\n  value = local.used\n}\n";
    assert_eq!(
        cuts("cut", &[("main.tf", main)])?,
        [
            "  a = 1\n",
            "  b = <<-EOT\n    text\n  EOT\n",
            "  c = {\r\n    x = [1,\r\n    2]\r\n  }\r\n",
            "  d = (\n    1\n  )\n",
        ]
    );
    Ok(())
}

#[test]
fn a_local_stays_when_a_cut_is_not_certain() -> Outcome {
    let main = "locals {\n  # about a\n  a = 1\n  b = 1 # about b\n  c = [ # inside\n    1,\n  ]\n  /* x */ d = 1\n}\nlocals { e = 1 }\nlocals {\n  f = 1\n  g = 1\n  h = 1\n  i = 1\n  k = 1\n  l = 1\n}\n";
    let files = [
        ("main.tf", main),
        ("x_override.tf", "locals {\n  f = 2\n}\n"),
        (
            "tests/x.tftest.hcl",
            "run \"x\" {\n  assert {\n    condition = local.g == 1\n  }\n  assert {\n    condition = (local # x\n . /* y */ k == 1)\n  }\n}\n",
        ),
        ("y.tftest.json", "{ \"a\": \"\\u006cocal.l\" }\n"),
        ("other/main.tf", "output \"x\" {\n  value = local.h\n}\n"),
        (
            "live/terragrunt.hcl",
            "generate \"x\" {\n  contents = \"${local.i}\"\n}\n",
        ),
        ("data.tf.json", "{ \"locals\": { \"j\": 1 } }\n"),
    ];
    assert_eq!(cuts("not_cut", &files)?, none());
    Ok(())
}

fn unused(name: &str, files: &[(&str, &str)]) -> Result<Vec<String>, Box<dyn Error>> {
    let project = Project::new(&directory(name, files)?);
    let outlines: Vec<_> = project
        .folders()
        .iter()
        .map(|folder| project.outline(folder))
        .collect();
    let mut found: Vec<String> = project
        .unused(&outlines)
        .iter()
        .map(|found| format!("{}:{} {}", found.path, found.line, found.rule))
        .collect();
    found.sort();
    Ok(found)
}

const OUTPUTS: &str = "output \"read\" {\n  value = 1\n}\noutput \"unread\" {\n  value = 1\n}\n";

#[test]
fn outputs_that_no_caller_reads_are_found() -> Outcome {
    let call = "module \"m\" {\n  source = \"./modules/net\"\n}\noutput \"x\" {\n  value = module.m.read\n}\n";
    let files = [("main.tf", call), ("modules/net/main.tf", OUTPUTS)];
    let unread = ["modules/net/main.tf:4 terraform/unused-output"];
    assert_eq!(unused("unread", &files)?, unread);
    for (name, more) in [
        (
            "whole",
            ("more.tf", "output \"y\" {\n  value = module.m\n}\n"),
        ),
        (
            "loop",
            (
                "more.tf",
                "output \"y\" {\n  value = [for k, v in module.m : v]\n}\n",
            ),
        ),
        (
            "other_caller",
            (
                "app/main.tf",
                "module \"n\" {\n  source = \"../modules/net\"\n}\nlocals {\n  x = module.n.unread\n}\n",
            ),
        ),
        (
            "tests",
            (
                "tests/a.tftest.hcl",
                "run \"x\" {\n  assert {\n    condition = output.unread == 1\n  }\n}\n",
            ),
        ),
        (
            "hcl_caller",
            (
                "live/terragrunt.hcl",
                "terraform {\n  source = \"../modules/net\"\n}\n",
            ),
        ),
        ("script", ("check.sh", "terraform output unread\n")),
        (
            "broken",
            (
                "broken/main.tf",
                "module \"n\" {\n  source = \"../modules/net\"\n",
            ),
        ),
        (
            "dynamic",
            (
                "dyn/main.tf",
                "module \"n\" {\n  source = \"${var.x}/net\"\n}\n",
            ),
        ),
        (
            "ignored",
            (
                "modules/net/main.tf",
                "# tflint-ignore-file: terraform/unused-output\noutput \"read\" {\n  value = 1\n}\noutput \"unread\" {\n  value = 1\n}\n",
            ),
        ),
    ] {
        let mut files = files.to_vec();
        files.push(more);
        assert_eq!(unused(&format!("unread_{name}"), &files)?, none(), "{name}");
    }
    let example = [
        (
            "examples/a/main.tf",
            "module \"m\" {\n  source = \"../../\"\n}\n",
        ),
        ("main.tf", OUTPUTS),
    ];
    assert_eq!(unused("unread_example", &example)?, none());
    Ok(())
}

#[test]
fn modules_that_nothing_calls_are_found() -> Outcome {
    let files = [
        (
            "main.tf",
            "module \"a\" {\n  source = \"./modules/called\"\n}\n",
        ),
        ("modules/called/main.tf", "locals {}\n"),
        ("modules/lonely/main.tf", "locals {}\n"),
        ("modules/lonely/examples/x/main.tf", "locals {}\n"),
        (
            "modules/state/main.tf",
            "terraform {\n  backend \"s3\" {}\n}\n",
        ),
        ("modules/self/main.tf", "locals {}\n"),
        ("modules/named/main.tf", "locals {}\n"),
        (
            "app/main.tf",
            "module \"b\" {\n  source = \"git::https://example.com/me.git//modules/self?ref=v1\"\n}\n",
        ),
        (
            ".github/workflows/x.yml",
            "run: terraform -chdir=modules/named plan\n",
        ),
    ];
    assert_eq!(
        unused("lonely", &files)?,
        ["modules/lonely/main.tf:1 terraform/unused-module"]
    );
    Ok(())
}

fn small<T: Send>(work: impl FnOnce() -> T + Send) -> std::io::Result<T> {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(scope, work)?;
        thread
            .join()
            .or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn repeated(count: usize, line: impl Fn(usize) -> String) -> String {
    let mut text = String::new();
    for index in 0..count {
        _ = writeln!(text, "{}", line(index));
    }
    text
}

#[test]
fn large_inputs_are_read_to_the_end() -> Outcome {
    let many = 10_000;
    let child = repeated(many, |at| {
        format!("variable \"v{at}\" {{}}\noutput \"o{at}\" {{\n  value = 1\n}}")
    });
    let arguments = repeated(many, |at| format!("  w{at} = [[[{{ a = {at} }}]]]"));
    let outputs = repeated(many, |at| {
        format!("output \"p{at}\" {{\n  value = module.m.p{at}\n}}")
    });
    let unknown = repeated(many, |at| {
        format!("  l{at} = local.k{at} + var.u{at} + x_y.z{at}.id")
    });
    let nested = format!("  a = {}1{}\n", "[".repeat(60), "]".repeat(60));
    let dynamic = repeated(many, |at| {
        format!("  dynamic \"d{at}\" {{\n    for_each = d{at}.x\n    content {{}}\n  }}")
    });
    let names = repeated(many, |at| {
        format!(
            "\"d{at}\": {{ \"for_each\": \"${{d{at}.x}}\", \"content\": {{ \"//\": \"${{x.y}}\" }} }},"
        )
    });
    let json = format!(
        "{{ \"resource\": {{ \"x\": {{ \"y\": {{ \"dynamic\": {{ {names} \"z\": {{}} }} }} }} }} }}"
    );
    let main = format!(
        "{}{outputs}variable \"a\" {{}}\nlocals {{\n{unknown}{nested}}}\nresource \"x\" \"y\" {{\n{dynamic}}}\n",
        call(&arguments)
    );
    let counted = |name: &str, files: &[(&str, &str)]| {
        let root = directory(name, files)?;
        small(|| {
            let project = Project::new(&root);
            let linted = project.lint(&[PathBuf::new()], None);
            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
            for finding in linted.map_or_default(|report| report.findings) {
                *counts.entry(finding.rule.to_string()).or_default() += 1;
            }
            let outlines: Vec<_> = project
                .folders()
                .iter()
                .map(|folder| project.outline(folder))
                .collect();
            (counts, project.unused(&outlines).len())
        })
    };
    let (found, unused) = counted("large", &[("main.tf", &main), ("m/main.tf", &child)])?;
    assert_eq!(found.get("terraform/unknown-argument"), Some(&many));
    assert_eq!(found.get("terraform/unknown-attribute"), Some(&many));
    assert_eq!(found.get("terraform/unknown-reference"), Some(&(4 * many)));
    assert_eq!(unused, many);
    let (found, _) = counted("large_json", &[("main.tf.json", &json)])?;
    assert_eq!(found.get("terraform_required_version"), Some(&1));
    Ok(())
}

#[test]
fn a_missing_or_extra_index_is_reported() -> Outcome {
    let main = r#"module "one" {
  source = "./m"
}
module "many" {
  source = "./m"
  count  = 2
}
module "each" {
  source   = "registry/x/y"
  for_each = {}
}
resource "x_y" "one" {}
resource "x_y" "many" {
  count = 2
}
data "x_y" "each" {
  for_each = {}
}
resource "x_y" "twice" {}
resource "x_y" "twice" {
  count = 2
}
variable "k" {}
locals {
  k = "id"
}
output "good" {
  depends_on = [x_y.many, data.x_y.each, module.many]
  value = [x_y.many[0].id, x_y.many.0.id, x_y.many[*].id, x_y.many.*.id, x_y.many, x_y.one[*].id, x_y.one.id, data.x_y.each["a"].id, module.each.a.id, module.many, try(module.many.id, 1), x_y.twice.id, x_y.twice[0].id, module.one["id"], module.one[var.k], x_y.one[var.k], x_y.one["${var.k}"], x_y.one[local.k]]
}
output "bad" {
  value = [
    module.many.id,
    module.one[0].id,
    x_y.many.id,
    x_y.one[0].id,
    x_y.one.0,
    data.x_y.each.id,
    try(x_y.many.id, 1),
    x_y.one["id"],
  ]
}
"#;
    let child = "output \"id\" {\n  value = 1\n}\n";
    let count =
        "`x_y.many` has `count`, so `id` needs an index before it, such as `x_y.many[0].id`";
    let once = "`x_y.one` has no `count` or `for_each`, so it takes no index";
    assert_eq!(
        check("indexes", &[("main.tf", main), ("m/main.tf", child)])?,
        [
            "main.tf:33:16 unknown-attribute: `module.many` has `count`, so `id` needs an index before it, such as `module.many[0].id`".to_owned(),
            "main.tf:34:15 unknown-attribute: `module.one` has no `count` or `for_each`, so it takes no index".to_owned(),
            format!("main.tf:35:5 unknown-attribute: {count}"),
            format!("main.tf:36:5 unknown-attribute: {once}"),
            format!("main.tf:37:5 unknown-attribute: {once}"),
            "main.tf:38:5 unknown-attribute: `data.x_y.each` has `for_each`, so `id` needs a key before it, such as `data.x_y.each[\"key\"].id`".to_owned(),
            format!("main.tf:39:9 unknown-attribute: {count}"),
            format!("main.tf:40:5 unknown-attribute: {once}"),
        ]
    );
    Ok(())
}

#[test]
fn the_end_of_a_name_in_depends_on_is_not_checked() -> Outcome {
    let main = "module \"m\" {\n  source = \"./m\"\n}\noutput \"x\" {\n  value      = 1\n  depends_on = [module.m.nope]\n}\n";
    let child = "output \"id\" {\n  value = 1\n}\n";
    let files = [("main.tf", main), ("m/main.tf", child)];
    assert_eq!(check("depends", &files)?, none());
    Ok(())
}

#[test]
fn an_override_file_changes_what_terraform_checks() -> Outcome {
    let child = "variable \"name\" {\n  type = number\n}\n";
    let test = |name: &str, main: &str, other: &str| {
        let other = format!("module \"m\" {{\n{other}}}\n");
        let files = [
            ("main.tf", &*call(main)),
            ("main_override.tf", &other),
            ("m/main.tf", child),
        ];
        check(name, &files)
    };
    assert_eq!(
        test("over_unknown", "  name = 1\n  a = 1\n", "  b = 1\n  c {}\n")?,
        none()
    );
    assert_eq!(
        test("over_missing", "", "  name = 1\n")?,
        ["main.tf:1:1 missing-argument: the argument `name` of the module `./m` is missing"]
    );
    assert_eq!(
        test("over_type", "  name = 1\n", "  name = \"x\"\n")?,
        [
            "main_override.tf:2:10 argument-type: `name` must be `number`, but this is a string, in the module `./m`"
        ]
    );
    Ok(())
}

#[test]
fn numbers_and_lists_are_named_right() -> Outcome {
    let child = "variable \"n\" {\n  type = number\n}\nvariable \"l\" {\n  type = list(any)\n}\n";
    let wrong = call("  n = \"1p\"\n  l = { a = 1 }\n");
    let right = call("  n = \"1P2\"\n  l = [1]\n");
    let run = |name, main: &str| check(name, &[("main.tf", main), ("m/main.tf", child)]);
    assert_eq!(run("numbers", &right)?, none());
    assert_eq!(
        run("no_numbers", &wrong)?,
        [
            "main.tf:3:7 argument-type: `n` must be `number`, but this is a string, in the module `./m`",
            "main.tf:4:7 argument-type: `l` must be `list(any)`, but this is an object, in the module `./m`",
        ]
    );
    Ok(())
}

#[test]
fn unclear_calls_and_comments_give_no_finding() -> Outcome {
    let twice = [call("  a = 1\n"), call("  b = 1\n")].concat();
    let json = r#"{ "resource": { "x_y": { "z": { "//": "${var.gone}", "a": 1 } } } }"#;
    let files = [
        ("main.tf", &*twice),
        ("more.tf.json", json),
        ("m/main.tf", "variable \"c\" {}\n"),
    ];
    assert_eq!(check("unclear", &files)?, none());
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_local_in_a_linked_file_or_folder_stays() -> Outcome {
    let main = "locals {\n  a = 1\n}\n";
    let files = [
        ("lib/main.tf", main),
        ("env/main.tf", "output \"x\" {\n  value = local.a\n}\n"),
    ];
    let root = directory("linked_cut", &files)?;
    let run = || -> Result<usize, Box<dyn Error>> {
        let report = Project::new(&root).lint(&[PathBuf::from("lib")], None)?;
        Ok(report
            .findings
            .iter()
            .filter(|found| found.cut.is_some())
            .count())
    };
    std::fs::write(root.join("env/main.tf"), "")?;
    assert_eq!(run()?, 1);
    std::os::unix::fs::symlink("../lib/main.tf", root.join("env/lib.tf"))?;
    assert_eq!(run()?, 0);
    Ok(())
}

#[test]
fn a_local_in_the_documentation_stays() -> Outcome {
    let root = directory(
        "documented_cut",
        &[("examples/resources/x/main.tf", "locals {\n  a = 1\n}\n")],
    )?;
    let report = Project::new(&root).lint(&[PathBuf::from("examples/resources/x")], None)?;
    assert!(
        report
            .findings
            .iter()
            .any(|found| found.rule == "terraform_unused_declarations")
    );
    assert!(report.findings.iter().all(|found| found.cut.is_none()));
    Ok(())
}

#[test]
fn a_name_that_terraform_may_never_read_is_a_warning() -> Outcome {
    let main = r#"variable "all" {
  type = list(string)
}
resource "a_b" "c" {
  dynamic "set" {
    for_each = var.all
    content {
      name = each_item.value
      dynamic "inner" {
        for_each = [1]
        content {
          name = inner.value + var.alll
        }
      }
    }
  }
  dynamic "get" {
    for_each = [1]
    content {
      name = var.alll
    }
  }
  dynamic "put" {
    for_each = var.alll
    content {}
  }
}
output "x" {
  value = a_b.c
}
"#;
    let backend = "terraform {\n  backend \"local\" {}\n}\n";
    let root = directory("doubtful", &[("main.tf", main), ("run.tf", backend)])?;
    let report = lint(&root, &[PathBuf::new()], None)?;
    let found: Vec<(usize, Severity)> = report
        .findings
        .iter()
        .filter(|found| found.rule == "terraform/unknown-reference")
        .map(|found| (found.line, found.severity))
        .collect();
    assert_eq!(
        found,
        [
            (8, Severity::Warning),
            (12, Severity::Warning),
            (20, Severity::Error),
            (24, Severity::Error),
        ]
    );
    Ok(())
}

#[test]
fn a_backup_beside_a_module_does_not_turn_the_rules_off() -> Outcome {
    let main = "variable \"a\" {}\noutput \"x\" {\n  value = var.zz\n}\n";
    let expected = ["main.tf:3:11 unknown-reference: the variable `zz` is not declared"];
    for (at, other) in [".main.tf.swp", "main.tf.bak", "main.tf.orig", "main.tf~"]
        .iter()
        .enumerate()
    {
        let found = check(&format!("backup-{at}"), &[("main.tf", main), (other, "")])?;
        assert_eq!(found, expected, "{other}");
    }
    for (at, other) in ["more.tf.tpl", "more.tf.j2", "more.tofu"]
        .iter()
        .enumerate()
    {
        let found = check(&format!("part-{at}"), &[("main.tf", main), (other, "")])?;
        assert_eq!(found, none(), "{other}");
    }
    Ok(())
}
