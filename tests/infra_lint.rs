use std::path::Path;
use std::process::Command;

struct Run {
    code: Option<i32>,
    found: Vec<String>,
    failed: Vec<String>,
    stderr: String,
}

const VERSIONS: &str = "terraform {\n  required_version = \">= 1.2\"\n}\n";
const AWS: &str = "plugin \"aws\" {\n  enabled = true\n}\n";

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = project.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    project
}

fn lint(root: &Path, args: &[&str], settings: &[(&str, &Path)]) -> Run {
    let tools = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .args(args)
        .env("RASP_CACHE_DIR", tools.path().join("cache"))
        .env("RASP_OFFLINE", "1")
        .env("PATH", tools.path())
        .env_remove("RASP_TFLINT")
        .env_remove("RASP_BUF")
        .env_remove("RASP_TERRAFORM")
        .envs(settings.iter().copied())
        .current_dir(root)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{stderr}"));
    let list = |key: &str, show: &dyn Fn(&serde_json::Value) -> String| -> Vec<String> {
        let mut shown: Vec<String> = report[key].as_array().unwrap().iter().map(show).collect();
        shown.sort();
        shown
    };
    Run {
        code: output.status.code(),
        found: list("diagnostics", &|found| {
            format!(
                "{}:{} {}",
                found["path"].as_str().unwrap(),
                found["line"],
                found["rule"].as_str().unwrap()
            )
        }),
        failed: list("failed", &|failed| {
            failed["message"].as_str().unwrap().to_owned()
        }),
        stderr,
    }
}

fn tasks(root: &Path, names: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("run")
        .args(names)
        .env_remove("GITHUB_ACTIONS")
        .current_dir(root)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn rules_of_a_plugin_that_cannot_run_fail_the_run() {
    let project = project(&[(".tflint.hcl", AWS), ("main.tf", VERSIONS)]);
    let run = lint(project.path(), &["."], &[]);
    assert_eq!(run.code, Some(2), "{}", run.stderr);
    let [failed] = &run.failed[..] else {
        panic!("{:?}", run.failed)
    };
    for part in [".tflint.hcl", "aws", "RASP_TFLINT", "skip_plugins = true"] {
        assert!(failed.contains(part), "{failed}");
    }
}

#[test]
fn rules_of_a_plugin_can_be_given_up_in_the_config() {
    let project = project(&[
        ("rasp.toml", "[lint.terraform]\nskip_plugins = true\n"),
        (".tflint.hcl", AWS),
        ("main.tf", VERSIONS),
    ]);
    let run = lint(project.path(), &["."], &[]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    assert!(run.failed.is_empty(), "{:?}", run.failed);
    assert!(
        run.stderr.contains("aws in .tflint.hcl did not run"),
        "{}",
        run.stderr
    );
}

#[cfg(unix)]
fn script(folder: &Path, text: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = folder.join("tool");
    std::fs::write(&path, format!("#!/bin/sh\n{text}")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn an_installed_tflint_runs_the_rules_of_the_plugins() {
    let project = project(&[
        (".tflint.hcl", AWS),
        ("net/main.tf", "variable \"unused\" {}\n"),
    ]);
    let tools = tempfile::tempdir().unwrap();
    let issue = |rule: &str| {
        format!(
            r#"{{"rule":{{"name":"{rule}","severity":"error"}},"message":"wrong","range":{{"filename":"main.tf","start":{{"line":1,"column":1}},"end":{{"line":1,"column":9}}}}}}"#
        )
    };
    let tflint = script(
        tools.path(),
        &format!(
            "echo '{{\"issues\":[{},{}],\"errors\":[]}}'\n",
            issue("aws_instance_invalid_type"),
            issue("terraform_unused_declarations")
        ),
    );
    let run = lint(project.path(), &["."], &[("RASP_TFLINT", &tflint)]);
    assert_eq!(run.code, Some(1), "{}", run.stderr);
    assert!(run.failed.is_empty(), "{:?}", run.failed);
    let count = |rule: &str| {
        let line = format!("net/main.tf:1 tflint/{rule}");
        run.found.iter().filter(|found| **found == line).count()
    };
    assert_eq!(count("aws_instance_invalid_type"), 1, "{:?}", run.found);
    assert_eq!(count("terraform_unused_declarations"), 1, "{:?}", run.found);
}

#[cfg(unix)]
#[test]
fn a_tflint_without_the_plugin_fails_the_run() {
    let project = project(&[(".tflint.hcl", AWS), ("main.tf", VERSIONS)]);
    let tools = tempfile::tempdir().unwrap();
    let error = r#"{"message":"Failed to initialize plugins; Plugin \"aws\" not found. Did you run \"tflint --init\"?","severity":"error"}"#;
    let tflint = script(
        tools.path(),
        &format!("cat <<'END'\n{{\"issues\":[],\"errors\":[{error}]}}\nEND\nexit 1\n"),
    );
    let run = lint(project.path(), &["."], &[("RASP_TFLINT", &tflint)]);
    assert_eq!(run.code, Some(2), "{}", run.stderr);
    assert!(run.failed[0].contains("not found"), "{:?}", run.failed);
}

#[test]
fn a_broken_file_beside_the_chosen_one_is_named() {
    let project = project(&[
        ("a.tf", "variable \"unused\" {}\n"),
        ("b.tf", "locals {\n  x = = 1\n}\n"),
    ]);
    let run = lint(project.path(), &["a.tf"], &[]);
    assert_eq!(run.code, Some(2), "{}", run.stderr);
    let [failed] = &run.failed[..] else {
        panic!("{:?}", run.failed)
    };
    assert!(
        failed.starts_with(
            "tflint could not lint a.tf: it needs b.tf, which has an error in line 2: "
        ),
        "{failed}"
    );
    let run = lint(project.path(), &["."], &[]);
    assert_eq!(run.found, ["b.tf:2 tflint/error"]);
    assert!(run.failed.is_empty(), "{:?}", run.failed);
}

#[test]
fn a_variable_for_a_tool_that_is_not_used_is_named() {
    let project = project(&[("main.tf", VERSIONS), ("a.proto", "syntax = \"proto3\";\n")]);
    let tool = Path::new("/nowhere/tool");
    let settings = [("RASP_TFLINT", tool), ("RASP_BUF", tool)];
    let run = lint(project.path(), &["."], &settings);
    for name in ["RASP_TFLINT", "RASP_BUF"] {
        assert!(
            run.stderr.contains(&format!("{name} is set but not used")),
            "{}",
            run.stderr
        );
    }
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", "main.tf"])
        .env("RASP_TERRAFORM", tool)
        .current_dir(project.path())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("RASP_TERRAFORM is set but not used"),
        "{stderr}"
    );
}

#[test]
fn plugins_of_buf_that_cannot_run_fail_the_run() {
    let config = "version: v2\nplugins:\n  - plugin: buf-plugin-mine\n";
    let files = [
        ("buf.yaml", config),
        ("a/v1/a.proto", "syntax = \"proto3\";\npackage a.v1;\n"),
    ];
    let first = project(&files);
    let run = lint(first.path(), &["."], &[]);
    assert_eq!(run.code, Some(2), "{}", run.stderr);
    assert!(run.failed[0].contains("RASP_BUF"), "{:?}", run.failed);
    let settings = ("rasp.toml", "[lint.protobuf]\nskip_plugins = true\n");
    let second = project(&[files[0], files[1], settings]);
    let run = lint(second.path(), &["."], &[]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
}

#[cfg(unix)]
#[test]
fn linked_folders_are_read_once() {
    let project = project(&[
        (
            "proto/a.proto",
            "syntax = \"proto3\";\npackage a;\nmessage A { string B = 1; }\n",
        ),
        (".gitignore", "node_modules\n"),
    ]);
    let root = project.path();
    std::fs::create_dir_all(root.join("node_modules/@acme")).unwrap();
    std::os::unix::fs::symlink("../../proto", root.join("node_modules/@acme/proto")).unwrap();
    std::os::unix::fs::symlink("..", root.join("proto/up")).unwrap();
    std::fs::write(root.join("buf.yaml"), "version: v2\n").unwrap();
    let run = lint(root, &["."], &[]);
    assert!(run.failed.is_empty(), "{:?}", run.failed);
    assert_eq!(
        run.found,
        [
            "proto/a.proto:2 buf/PACKAGE_DIRECTORY_MATCH",
            "proto/a.proto:2 buf/PACKAGE_VERSION_SUFFIX",
            "proto/a.proto:3 buf/FIELD_LOWER_SNAKE_CASE"
        ]
    );
}

#[test]
fn a_file_with_a_syntax_error_is_reported_and_left_alone() {
    let source = "syntax = \"proto3\";\nmessage  A {\n  int32   a = = 1;\n}\n";
    let project = project(&[("a.proto", source)]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", "a.proto"])
        .current_dir(project.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let after = std::fs::read_to_string(project.path().join("a.proto")).unwrap();
    assert_eq!(after, source);
    let shown = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert!(shown.contains("3:"), "{shown}");
}

#[test]
fn a_file_that_is_not_utf_8_is_a_finding() {
    let project = project(&[(
        "good.proto",
        "syntax = \"proto3\";\npackage a;\nmessage A { string B = 1; }\n",
    )]);
    std::fs::write(
        project.path().join("bad.proto"),
        b"syntax = \"proto3\";\n// \xff\n",
    )
    .unwrap();
    let run = lint(project.path(), &["."], &[]);
    assert_eq!(run.code, Some(1), "{}", run.stderr);
    assert!(
        run.found
            .iter()
            .any(|found| found.starts_with("bad.proto:") && found.ends_with("buf/COMPILE")),
        "{:?}",
        run.found
    );
    assert!(
        run.found
            .contains(&"good.proto:3 buf/FIELD_LOWER_SNAKE_CASE".to_owned()),
        "{:?}",
        run.found
    );
}

#[test]
fn many_findings_on_one_long_line_show_only_its_start() {
    let enums: Vec<String> = (0..400)
        .map(|at| format!("enum low{at} {{ low{at}_zero = 0; }}"))
        .collect();
    let enums = enums.concat();
    let text = format!("syntax = \"proto3\";package demo.v1;{enums}\n");
    let project = project(&[("demo/v1/demo.proto", &text)]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "--no-cache", "."])
        .current_dir(project.path())
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let found = report["diagnostics"].as_array().unwrap();
    assert!(found.len() > 800, "{}", found.len());
    for finding in found {
        let source = finding["source"].as_str().unwrap();
        assert!(text.starts_with(source) && source.len() <= 240, "{source}");
    }
}

#[test]
fn files_that_wait_for_a_broken_one_are_counted() {
    let user = |name: &str| {
        format!(
            "syntax = \"proto3\";\npackage p.v1;\nimport \"p/v1/broken.proto\";\nmessage {name} {{\n  A a = 1;\n}}\n"
        )
    };
    let project = project(&[
        (
            "p/v1/broken.proto",
            "syntax = \"proto3\";\npackage p.v1;\nmessage A {\n  Missing b = 1;\n}\n",
        ),
        ("p/v1/one.proto", &user("One")),
        ("p/v1/two.proto", &user("Two")),
    ]);
    let run = lint(project.path(), &["."], &[]);
    assert_eq!(run.found, ["p/v1/broken.proto:4 buf/COMPILE"]);
    let shown = "2 files need p/v1/broken.proto and will be checked when its errors are fixed";
    assert!(run.stderr.contains(shown), "{}", run.stderr);
}

#[test]
fn a_rule_that_fails_at_run_time_is_named() {
    let cases = include_str!("../crates/rasp-infra/tests/buf_lint/protovalidate.txt");
    let (_, rest) = cases.split_once("validate.proto --\n").unwrap();
    let validate = rest.split("\n-- ").next().unwrap().replace(
        "min_len = 2;",
        "min_len = 2;\n  repeated string example = 34;",
    );
    let rule = "{string: {example: \"a\"}, cel: {id: \"x\", expression: \"size(this) / int(size(this) - 1) == 1\"}}";
    let project = project(&[
        (
            "buf.yaml",
            "version: v2\nmodules:\n  - path: m\n  - path: deps\n    lint:\n      ignore: [deps]\n",
        ),
        (
            "m/a/v1/a.proto",
            &format!(
                "syntax = \"proto3\";\npackage a.v1;\nimport \"buf/validate/validate.proto\";\nmessage M {{\n  string a = 1 [(buf.validate.field) = {rule}];\n}}\n"
            ),
        ),
        ("deps/buf/validate/validate.proto", &validate),
    ]);
    let run = lint(project.path(), &["m"], &[]);
    let [failed] = &run.failed[..] else {
        panic!("{:?} {:?}", run.found, run.failed)
    };
    assert!(
        failed.contains("m/a/v1/a.proto") && failed.contains("division by zero"),
        "{failed}"
    );
    assert_eq!(run.code, Some(2));
}

#[test]
fn a_broken_tflint_config_fails_the_run_once() {
    let broken = "config {\n  varfile = 3 \n";
    let files = [
        (".tflint.hcl", broken),
        ("main.tf", VERSIONS),
        ("net/main.tf", VERSIONS),
    ];
    let run = lint(project(&files).path(), &["."], &[]);
    assert_eq!(run.code, Some(2), "{}", run.stderr);
    let [failed] = &run.failed[..] else {
        panic!("{:?}", run.failed)
    };
    assert!(failed.contains(".tflint.hcl"), "{failed}");
    let files = [
        ("rasp.toml", "[lint.terraform]\nconfig = \"none.hcl\"\n"),
        ("main.tf", VERSIONS),
    ];
    let run = lint(project(&files).path(), &["."], &[]);
    assert_eq!(run.code, Some(2), "{}", run.stderr);
    assert!(run.failed[0].contains("none.hcl"), "{:?}", run.failed);
}

#[test]
fn an_old_config_inside_a_workspace_is_a_part_of_it() {
    let bad = "syntax = \"proto3\";\npackage lib.v1;\nmessage bad_name {}\n";
    let inner = "version: v1\nlint:\n  use: [PACKAGE_DEFINED]\n";
    let with = |outer: &str| {
        project(&[
            ("buf.yaml", outer),
            ("libs/lib/buf.yaml", inner),
            ("libs/lib/lib/v1/a.proto", bad),
        ])
    };
    let root = "version: v2\nmodules:\n  - path: libs\nlint:\n  use: [MESSAGE_PASCAL_CASE]\n";
    let run = lint(with(root).path(), &["."], &[]);
    assert_eq!(
        run.found,
        ["libs/lib/lib/v1/a.proto:3 buf/MESSAGE_PASCAL_CASE"]
    );
    assert_eq!((run.code, run.failed.len()), (Some(1), 0));
    let apart = "version: v2\nmodules:\n  - path: .\n    excludes: [libs]\n";
    let run = lint(with(apart).path(), &["."], &[]);
    assert_eq!(
        (run.code, run.found.len(), run.failed.len()),
        (Some(0), 0, 0),
        "{}",
        run.stderr
    );
}

#[test]
fn chosen_files_that_no_rule_reads_are_named() {
    let project = project(&[
        ("buf.yaml", "version: v2\nmodules:\n  - path: proto\n"),
        (
            "proto/a/v1/a.proto",
            "syntax = \"proto3\";\npackage a.v1;\n",
        ),
        ("other/b.proto", "syntax = \"proto3\";\n"),
        (".hid/main.tf", VERSIONS),
    ]);
    let run = lint(project.path(), &["other/b.proto", ".hid/main.tf"], &[]);
    assert!(
        run.stderr.contains("buf does not lint other/b.proto"),
        "{}",
        run.stderr
    );
    assert!(
        run.stderr.contains(".hid/main.tf is not linted"),
        "{}",
        run.stderr
    );
}

#[test]
fn a_folder_with_an_error_says_that_rules_are_missing() {
    let project = project(&[
        ("rasp.toml", "[rules]\n\"tflint/error\" = \"off\"\n"),
        ("net/a.tf", VERSIONS),
        ("net/b.tf", "locals {\n"),
    ]);
    let run = lint(project.path(), &["."], &[]);
    assert!(
        run.stderr.contains("net was not linted completely"),
        "{}",
        run.stderr
    );
}

#[test]
fn a_folder_may_have_its_own_tflint_config() {
    let off = "{\"config\": {\"disabled_by_default\": true}}";
    let untyped = "variable \"a\" {}\n";
    let all = [
        (".tflint.json", off),
        ("main.tf", untyped),
        ("sub/main.tf", untyped),
        ("own/main.tf", untyped),
        (
            "own/.tflint.hcl",
            "rule \"terraform_unused_declarations\" {\n  enabled = false\n}\n",
        ),
    ];
    let run = lint(project(&all).path(), &["."], &[]);
    let paths: std::collections::BTreeSet<&str> = run
        .found
        .iter()
        .filter_map(|found| found.split(':').next())
        .collect();
    assert_eq!(paths.into_iter().collect::<Vec<_>>(), ["own/main.tf"]);
    assert!(
        run.found.iter().all(|found| !found.contains("unused")),
        "{:?}",
        run.found
    );
    let with_plugin = [
        ("own/.tflint.hcl", AWS),
        (".tflint.hcl", ""),
        ("own/main.tf", VERSIONS),
    ];
    let run = lint(project(&with_plugin).path(), &["."], &[]);
    assert_eq!(run.code, Some(2), "{}", run.stderr);
    assert!(
        run.failed[0].contains("own/.tflint.hcl"),
        "{:?}",
        run.failed
    );
}

#[test]
fn value_files_without_a_module_are_named_and_not_checked() {
    let terragrunt = "terragrunt = {\n  terraform {\n    source = \"x\"\n  }\n}\n";
    let project = project(&[("main.tf", VERSIONS), ("live/terraform.tfvars", terragrunt)]);
    let run = lint(project.path(), &["."], &[]);
    assert_eq!((run.code, run.found.len()), (Some(0), 0), "{}", run.stderr);
    let named = "live/terraform.tfvars is not linted";
    assert!(run.stderr.contains(named), "{}", run.stderr);
}

const USERS: &str = "syntax = \"proto3\";\n\npackage a.v1;\n\nmessage User {\n  string name = 1;\n  int32 age = 2;\n}\n";
const SMALL_USERS: &str =
    "syntax = \"proto3\";\n\npackage a.v1;\n\nmessage User {\n  string name = 1;\n}\n";
const TEAMS: &str =
    "syntax = \"proto3\";\n\npackage a.v1;\n\nmessage Team {\n  string name = 1;\n}\n";
const AGE_IS_GONE: &str = "a/v1/user.proto:5 buf/FIELD_NO_DELETE";
const TEAM_IS_GONE: &str = "a/v1/team.proto:1 buf/FILE_NO_DELETE";

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(["-c", "user.name=demo", "-c", "user.email=demo@example.com"])
        .args(["-c", "protocol.file.allow=always"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "git {args:?}: {stderr}");
}

fn commit(root: &Path) {
    git(root, &["add", "-A"]);
    git(
        root,
        &[
            "commit",
            "-q",
            "--no-verify",
            "--allow-empty",
            "-m",
            "state",
        ],
    );
}

fn committed(files: &[(&str, &str)]) -> tempfile::TempDir {
    let project = project(files);
    git(project.path(), &["init", "-q", "-b", "main"]);
    commit(project.path());
    project
}

fn against(name: &str) -> String {
    format!("[lint.protobuf]\nagainst = \"{name}\"\n")
}

fn compare(root: &Path, args: &[&str]) -> Run {
    let path = std::env::var_os("PATH").unwrap();
    lint(root, args, &[("PATH", Path::new(&path))])
}

fn users_and_teams(settings: &str) -> tempfile::TempDir {
    committed(&[
        ("rasp.toml", settings),
        ("buf.yaml", "version: v2\n"),
        ("a/v1/user.proto", USERS),
        ("a/v1/team.proto", TEAMS),
    ])
}

#[test]
fn changes_that_break_others_are_found_when_the_config_names_a_commit() {
    let project = users_and_teams("");
    let root = project.path();
    git(root, &["tag", "v1"]);
    std::fs::write(root.join("a/v1/user.proto"), SMALL_USERS).unwrap();
    std::fs::remove_file(root.join("a/v1/team.proto")).unwrap();
    let run = compare(root, &["."]);
    assert_eq!(run.code, Some(0), "{:?} {}", run.found, run.stderr);
    for name in ["HEAD", "main", "v1"] {
        std::fs::write(root.join("rasp.toml"), against(name)).unwrap();
        let run = compare(root, &["."]);
        assert_eq!(run.code, Some(1), "{}", run.stderr);
        assert_eq!(run.found, [TEAM_IS_GONE, AGE_IS_GONE], "{name}");
        assert!(run.failed.is_empty(), "{:?}", run.failed);
    }
    std::fs::write(
        root.join("rasp.toml"),
        against("v1") + "[rules]\n\"buf/FIELD_NO_DELETE\" = \"off\"\n",
    )
    .unwrap();
    assert_eq!(compare(root, &["."]).found, [TEAM_IS_GONE]);
}

#[test]
fn a_moved_branch_changes_the_answer_at_once() {
    let project = users_and_teams(&against("main"));
    let root = project.path();
    git(root, &["checkout", "-q", "-b", "feature"]);
    std::fs::write(root.join("a/v1/user.proto"), SMALL_USERS).unwrap();
    commit(root);
    let config = "[tasks.lint]\nstep = \"lint\"\n";
    std::fs::write(root.join("rasp.toml"), against("feature") + config).unwrap();
    let run = |expected: i32| {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["run", "lint"])
            .env("RASP_OFFLINE", "1")
            .env_remove("RASP_BUF")
            .env_remove("GITHUB_ACTIONS")
            .current_dir(root)
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&output.stdout).into_owned();
        assert_eq!(output.status.code(), Some(expected), "{shown}");
        shown
    };
    assert_eq!(compare(root, &["."]).code, Some(0));
    assert!(run(0).contains("1 passed"));
    assert!(run(0).contains("1 cached"));
    git(root, &["branch", "-q", "-f", "old", "main"]);
    git(root, &["checkout", "-q", "--detach"]);
    git(root, &["branch", "-q", "-f", "feature", "main"]);
    assert_eq!(compare(root, &["."]).found, [AGE_IS_GONE]);
    assert!(run(1).contains("FIELD_NO_DELETE"));
}

#[test]
fn a_comparison_that_cannot_be_made_fails_the_run() {
    let project = users_and_teams(&against("no-such-branch"));
    let root = project.path();
    let fails = |parts: &[&str]| {
        for args in [&["."][..], &["a/v1/user.proto"]] {
            let run = compare(root, args);
            assert_eq!(run.code, Some(2), "{}", run.stderr);
            let [failed] = &run.failed[..] else {
                panic!("{:?}", run.failed)
            };
            for part in parts {
                assert!(failed.contains(part), "{failed}");
            }
        }
    };
    fails(&["`no-such-branch` is not a commit in this repository"]);
    std::fs::write(root.join("rasp.toml"), against("--all")).unwrap();
    fails(&["`--all` is not a git revision"]);
    std::fs::write(root.join("rasp.toml"), against("")).unwrap();
    fails(&["`` is not a git revision"]);

    std::fs::write(root.join("rasp.toml"), against("HEAD")).unwrap();
    std::fs::write(
        root.join("a/v1/team.proto"),
        "syntax = \"proto3\";\nmessage {\n",
    )
    .unwrap();
    commit(root);
    std::fs::write(root.join("a/v1/team.proto"), TEAMS).unwrap();
    fails(&["`HEAD`", "the old files do not compile: a/v1/team.proto:2"]);
    std::fs::remove_dir_all(root.join("a")).unwrap();
    std::fs::remove_dir_all(root.join(".git")).unwrap();
    let run = compare(root, &["."]);
    assert_eq!(run.code, Some(2), "{}", run.stderr);
    assert!(run.failed[0].contains("not inside a git work tree"));
}

#[test]
fn a_branch_that_only_the_remote_has_is_named() {
    let project = users_and_teams(&against("main"));
    let clone = tempfile::tempdir().unwrap();
    git(project.path(), &["checkout", "-q", "-b", "feature"]);
    let from = project.path().to_str().unwrap();
    git(clone.path(), &["clone", "-q", from, "copy"]);
    let run = compare(&clone.path().join("copy"), &["."]);
    assert_eq!(run.code, Some(2), "{}", run.stderr);
    assert!(
        run.failed[0].contains("but `origin/main` is"),
        "{:?}",
        run.failed
    );
}

#[test]
fn a_commit_without_protobuf_files_breaks_nothing() {
    let project = committed(&[
        ("rasp.toml", &against("HEAD")),
        ("buf.yaml", "version: v2\n"),
    ]);
    let root = project.path();
    std::fs::create_dir_all(root.join("a/v1")).unwrap();
    std::fs::write(root.join("a/v1/user.proto"), USERS).unwrap();
    let run = compare(root, &["."]);
    assert_eq!(run.code, Some(0), "{:?} {}", run.failed, run.stderr);
}

#[test]
fn deleted_files_are_reported_when_no_file_is_left_or_chosen() {
    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    std::fs::remove_file(root.join("a/v1/team.proto")).unwrap();
    let run = compare(root, &["a/v1/user.proto"]);
    assert!(run.found.is_empty(), "{:?}", run.found);
    let note = "the first in a/v1/team.proto:1 (buf/FILE_NO_DELETE)";
    assert!(run.stderr.contains(note), "{}", run.stderr);
    assert_eq!(compare(root, &["."]).found, [TEAM_IS_GONE]);
    std::fs::remove_file(root.join("a/v1/user.proto")).unwrap();
    let both = [TEAM_IS_GONE, "a/v1/user.proto:1 buf/FILE_NO_DELETE"];
    assert_eq!(compare(root, &["."]).found, both);
    std::fs::remove_file(root.join("buf.yaml")).unwrap();
    assert_eq!(compare(root, &["."]).found, both);
}

#[test]
fn changes_in_files_that_were_not_chosen_are_named() {
    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    std::fs::write(root.join("a/v1/user.proto"), SMALL_USERS).unwrap();
    let run = compare(root, &["a/v1/team.proto"]);
    assert_eq!(run.code, Some(0), "{:?}", run.found);
    let note = "the first in a/v1/user.proto:5 (buf/FIELD_NO_DELETE)";
    assert!(run.stderr.contains(note), "{}", run.stderr);
}

#[test]
fn a_project_in_a_folder_of_the_repository_is_compared_with_that_folder() {
    let settings = against("HEAD");
    let project = committed(&[
        ("other/a/v1/user.proto", USERS),
        ("api folder/rasp.toml", &settings),
        (
            "api folder/buf.yaml",
            "version: v2\nlint:\n  except: [FILE_LOWER_SNAKE_CASE]\n",
        ),
        ("api folder/a/v1/\u{fc}ser one.proto", USERS),
    ]);
    std::fs::remove_dir_all(project.path().join("other")).unwrap();
    let root = project.path().join("api folder");
    assert_eq!(compare(&root, &["."]).code, Some(0));
    std::fs::write(root.join("a/v1/\u{fc}ser one.proto"), SMALL_USERS).unwrap();
    let run = compare(&root, &["."]);
    let found = "a/v1/\u{fc}ser one.proto:5 buf/FIELD_NO_DELETE";
    assert_eq!(run.found, [found], "{}", run.stderr);
}

#[test]
fn files_that_a_sparse_checkout_leaves_out_are_not_deleted() {
    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    let sparse = [
        "sparse-checkout",
        "set",
        "--no-cone",
        "/*",
        "!/a/v1/team.proto",
    ];
    git(root, &sparse);
    assert!(!root.join("a/v1/team.proto").exists());
    let run = compare(root, &["."]);
    assert_eq!(run.code, Some(0), "{:?}", run.found);
    let note = "1 file is left out of this checkout and not compared, the first is a/v1/team.proto";
    assert!(run.stderr.contains(note), "{}", run.stderr);
    std::fs::remove_file(root.join("a/v1/user.proto")).unwrap();
    let found = compare(root, &["."]).found;
    assert_eq!(found, ["a/v1/user.proto:1 buf/FILE_NO_DELETE"]);
}

#[test]
fn files_that_git_ignores_now_are_not_deleted() {
    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    std::fs::write(root.join(".gitignore"), "team.proto\n").unwrap();
    assert_eq!(compare(root, &["."]).code, Some(0));
    std::fs::remove_file(root.join("a/v1/team.proto")).unwrap();
    assert_eq!(compare(root, &["."]).code, Some(0));
    std::fs::rename(root.join(".gitignore"), root.join(".ignore")).unwrap();
    assert_eq!(compare(root, &["."]).code, Some(0));
    std::fs::remove_file(root.join(".ignore")).unwrap();
    assert_eq!(compare(root, &["."]).found, [TEAM_IS_GONE]);
}

#[test]
fn each_module_without_a_config_is_compared_by_its_own_folder() {
    let uses = "syntax = \"proto3\";\npackage c;\nimport \"c/base.proto\";\nmessage C {\n  Base base = 1;\n}\n";
    let base = "syntax = \"proto3\";\npackage c;\nmessage Base {}\n";
    let project = committed(&[
        ("rasp.toml", &against("HEAD")),
        ("one/c/c.proto", uses),
        ("one/c/base.proto", base),
    ]);
    let root = project.path();
    let run = compare(root, &["."]);
    let breaking = |run: &Run| {
        let found = run
            .found
            .iter()
            .filter(|found| found.contains("_NO_DELETE"));
        found.cloned().collect::<Vec<_>>()
    };
    assert!(
        breaking(&run).is_empty() && run.failed.is_empty(),
        "{:?}",
        run.failed
    );
    std::fs::remove_dir_all(root.join("one")).unwrap();
    let run = compare(root, &["."]);
    assert!(run.failed.is_empty(), "{:?}", run.failed);
    let gone = [
        "one/c/base.proto:1 buf/FILE_NO_DELETE",
        "one/c/c.proto:1 buf/FILE_NO_DELETE",
    ];
    assert_eq!(breaking(&run), gone);
}

#[cfg(unix)]
#[test]
fn links_and_submodules_are_read_at_the_commit() {
    let library = committed(&[("lib/v1/base.proto", USERS)]);
    let project = committed(&[
        ("rasp.toml", &against("HEAD")),
        (
            "buf.yaml",
            "version: v2\nmodules:\n  - path: proto\n  - path: third\n",
        ),
        ("shared/team.proto", TEAMS),
        ("proto/a/v1/user.proto", USERS),
    ]);
    let root = project.path();
    std::os::unix::fs::symlink(
        "../../../shared/team.proto",
        root.join("proto/a/v1/team.proto"),
    )
    .unwrap();
    let from = library.path().to_str().unwrap();
    git(root, &["submodule", "--quiet", "add", from, "third"]);
    commit(root);
    let run = compare(root, &["proto", "third"]);
    assert!(run.failed.is_empty(), "{:?} {}", run.failed, run.stderr);
    std::fs::write(root.join("third/lib/v1/base.proto"), SMALL_USERS).unwrap();
    std::fs::write(
        root.join("shared/team.proto"),
        TEAMS.replace("string name", "bytes name"),
    )
    .unwrap();
    let run = compare(root, &["proto", "third"]);
    assert!(run.failed.is_empty(), "{:?}", run.failed);
    let found = |line: &str| run.found.iter().any(|found| found == line);
    assert!(
        found("third/lib/v1/base.proto:5 buf/FIELD_NO_DELETE"),
        "{:?}",
        run.found
    );
    assert!(
        run.stderr.contains("team.proto:6 (buf/FIELD_SAME_TYPE)")
            || run
                .found
                .iter()
                .any(|found| found.contains("team.proto:6 buf/FIELD_SAME_TYPE")),
        "{:?} {}",
        run.found,
        run.stderr
    );
    std::fs::remove_dir_all(root.join("third/.git")).unwrap_or_else(|_| {
        std::fs::remove_file(root.join("third/.git")).unwrap();
    });
    let run = compare(root, &["proto", "third"]);
    assert!(run.stderr.contains("the submodule third"), "{}", run.stderr);
}

const CALL: &str = "terraform {\n  required_version = \">= 1.2\"\n}\nmodule \"m\" {\n  source = \"./modules/net\"\n  nmae   = \"x\"\n}\noutput \"a\" {\n  value = module.m.id\n}\n";
const NET: &str = "terraform {\n  required_version = \">= 1.2\"\n}\nvariable \"name\" {\n  type    = string\n  default = \"\"\n}\noutput \"id\" {\n  value = var.name\n}\noutput \"other\" {\n  value = var.name\n}\n";

#[test]
fn module_calls_are_checked_by_rules_of_rasp() {
    let project = project(&[("main.tf", CALL), ("modules/net/main.tf", NET)]);
    let run = lint(project.path(), &["."], &[]);
    assert_eq!(run.found, ["main.tf:6 terraform/unknown-argument"]);
    assert_eq!(run.code, Some(1), "{}", run.stderr);
}

#[test]
fn rules_of_rasp_for_terraform_can_be_silenced() {
    let above = CALL.replace(
        "  nmae",
        "  # rasp-ignore-next-line terraform/unknown-argument\n  nmae",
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
        let run = lint(project.path(), &["."], &[]);
        assert!(run.found.is_empty(), "{settings}: {:?}", run.found);
        assert_eq!(run.code, Some(0), "{}", run.stderr);
    }
}

#[test]
fn optional_terraform_rules_run_only_when_they_are_named() {
    let call = CALL.replace("  nmae   = \"x\"\n", "");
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
        let run = lint(project.path(), &["."], &[]);
        assert_eq!(run.found, wanted, "{settings}");
        assert_eq!(run.code, Some(0), "{}", run.stderr);
    }
}

#[test]
fn unused_locals_are_removed_and_nothing_else_changes() {
    let main = "terraform {\n  required_version = \">= 1.2\"\n}\n\n# the values\nlocals {\r\n  a   =   local.b\n\n  # about c\n  c = 1\n  d = \"\u{e9}\" # about d\n  used=[ 1 ]\n}\noutput \"x\" {\n  value = local.used\n}\n";
    let more = "locals {\n  b = local.e\n  e = <<EOT\nlocal\nEOT\n}\n";
    let project = project(&[("main.tf", main), ("more.tf", more)]);
    let read = |name: &str| std::fs::read_to_string(project.path().join(name)).unwrap();
    let run = lint(project.path(), &["--fix", "."], &[]);
    assert_eq!(read("main.tf"), main.replace("  a   =   local.b\n", ""));
    assert_eq!(read("more.tf"), "locals {\n}\n");
    let left = [
        "main.tf:10 tflint/terraform_unused_declarations",
        "main.tf:9 tflint/terraform_unused_declarations",
    ];
    assert_eq!(run.found, left);
    let after = (read("main.tf"), read("more.tf"));
    let run = lint(project.path(), &["--fix", "."], &[]);
    assert_eq!(run.found, left);
    assert_eq!((read("main.tf"), read("more.tf")), after);
}

#[test]
fn a_rule_that_is_off_fixes_nothing() {
    let main = format!("{VERSIONS}locals {{\n  a = 1\n}}\n");
    for settings in [
        "[rules]\n\"tflint/terraform_unused_declarations\" = \"off\"\n",
        "[rules]\ntflint = \"off\"\n",
        "[[overrides]]\nfiles = [\"*.tf\"]\nrules = { tflint = \"off\" }\n",
    ] {
        let project = project(&[("main.tf", &main), ("rasp.toml", settings)]);
        let run = lint(project.path(), &["--fix", "."], &[]);
        assert!(run.found.is_empty(), "{:?}", run.found);
        let text = std::fs::read_to_string(project.path().join("main.tf")).unwrap();
        assert_eq!(text, main, "{settings}");
    }
}

#[test]
fn a_hidden_folder_with_its_own_config_is_linted() {
    let project = project(&[
        ("main.tf", VERSIONS),
        (".ci/tf/main.tf", "variable \"a\" {}\n"),
        (".ci/tf/.tflint.hcl", "config {\n  force = false\n}\n"),
        (".other/main.tf", "variable \"a\" {}\n"),
    ]);
    let run = lint(project.path(), &[".ci/tf", ".other"], &[]);
    let shown = format!("{:?} {}", run.found, run.stderr);
    assert!(!run.found.is_empty(), "{shown}");
    assert!(
        run.found
            .iter()
            .all(|found| found.starts_with(".ci/tf/main.tf:1 tflint/")),
        "{shown}"
    );
    std::fs::write(
        project.path().join("rasp.toml"),
        "[lint.terraform]\nconfig = \"shared.hcl\"\n",
    )
    .unwrap();
    std::fs::write(project.path().join("shared.hcl"), "").unwrap();
    let run = lint(project.path(), &[".ci/tf"], &[]);
    assert!(run.found.is_empty(), "{:?}", run.found);
    assert!(run.stderr.contains(".ci/tf/main.tf is not linted"));
}

#[test]
fn downloaded_modules_are_not_linted() {
    let project = project(&[
        ("main.tf", VERSIONS),
        (".terraform/modules/a/main.tf", "variable \"a\" {}\n"),
        (".terraform/modules/a/.tflint.hcl", "config {}\n"),
        (".terragrunt-cache/b/main.tf", "variable \"a\" {}\n"),
        (".terragrunt-cache/b/.tflint.hcl", "config {}\n"),
    ]);
    let run = lint(project.path(), &["."], &[]);
    assert!(run.found.is_empty(), "{:?}", run.found);
}

#[cfg(unix)]
#[test]
fn a_config_that_cannot_be_read_stops_only_the_folders_that_use_it() {
    let project = project(&[
        ("main.tf", VERSIONS),
        ("own/main.tf", "variable \"a\" {}\n"),
        ("own/.tflint.hcl", "config {\n  force = false\n}\n"),
    ]);
    std::fs::write(project.path().join(".tflint.hcl"), b"\xff\xfe").unwrap();
    let own = lint(project.path(), &["own"], &[]);
    assert!(own.failed.is_empty(), "{:?}", own.failed);
    assert_eq!(own.found.len(), 3, "{:?}", own.found);
    let all = lint(project.path(), &["."], &[]);
    assert_eq!(all.code, Some(2));
    assert_eq!(all.failed.len(), 1, "{:?}", all.failed);
    assert_eq!(all.found, own.found);
}

#[test]
fn only_chosen_deleted_files_are_errors() {
    let project = users_and_teams(&against("HEAD~1"));
    let root = project.path();
    std::fs::write(root.join("README.md"), "one\n").unwrap();
    commit(root);
    std::fs::remove_file(root.join("a/v1/team.proto")).unwrap();
    std::fs::write(root.join("README.md"), "two\n").unwrap();
    git(root, &["add", "README.md"]);
    let run = compare(root, &["--staged"]);
    assert_eq!(run.code, Some(0), "{:?} {:?}", run.found, run.failed);
    assert_eq!(compare(root, &["--changed"]).found, [TEAM_IS_GONE]);
    git(root, &["add", "-A"]);
    assert_eq!(compare(root, &["--staged"]).found, [TEAM_IS_GONE]);
    commit(root);
    std::fs::write(root.join("README.md"), "three\n").unwrap();
    let run = compare(root, &["--changed", "HEAD"]);
    assert_eq!(run.code, Some(0), "{:?} {:?}", run.found, run.failed);
    std::fs::write(root.join("rasp.toml"), against("HEAD~2")).unwrap();
    let run = compare(root, &["--changed", "HEAD~1"]);
    assert_eq!(run.found, [TEAM_IS_GONE], "{}", run.stderr);
}

#[test]
fn a_folder_that_the_commit_does_not_have_is_named() {
    let project = committed(&[
        ("old/rasp.toml", &against("HEAD")),
        ("old/a/v1/user.proto", USERS),
    ]);
    let root = project.path();
    git(root, &["mv", "old", "new"]);
    std::fs::write(root.join("new/a/v1/user.proto"), SMALL_USERS).unwrap();
    let run = compare(&root.join("new"), &["."]);
    let note = "`HEAD` has no .proto files in this folder, so no change is reported";
    assert!(run.stderr.contains(note), "{}", run.stderr);
}

#[test]
fn a_checkout_without_any_protobuf_file_is_named() {
    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    git(
        root,
        &["sparse-checkout", "set", "--no-cone", "/*", "!*.proto"],
    );
    assert!(!root.join("a/v1/team.proto").exists());
    let run = compare(root, &["."]);
    assert_eq!(run.code, Some(0), "{:?}", run.found);
    let note = "2 files are left out of this checkout and not compared";
    assert!(run.stderr.contains(note), "{}", run.stderr);
}

#[cfg(unix)]
#[test]
fn strange_folder_names_are_compared() {
    for name in [":(top)x", "a[b]", "p*", "a \"b\"\nc"] {
        let project = committed(&[
            (&*format!("{name}/rasp.toml"), &against("HEAD")),
            (&format!("{name}/a/v1/user.proto"), USERS),
        ]);
        let root = project.path().join(name);
        std::fs::write(root.join("a/v1/user.proto"), SMALL_USERS).unwrap();
        let run = compare(&root, &["."]);
        assert_eq!(run.found, [AGE_IS_GONE], "{name} {}", run.stderr);
    }
}

#[cfg(unix)]
#[test]
fn files_behind_new_links_are_named_or_read() {
    use std::os::unix::fs::symlink;
    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    let outside = tempfile::tempdir().unwrap();
    std::fs::rename(root.join("a/v1"), outside.path().join("v1")).unwrap();
    symlink(outside.path().join("v1"), root.join("a/v1")).unwrap();
    std::fs::write(outside.path().join("v1/user.proto"), SMALL_USERS).unwrap();
    let run = compare(root, &["."]);
    let note = "2 files are behind a link now and not compared at the old path, the first is a/v1/team.proto";
    assert!(run.stderr.contains(note), "{}", run.stderr);

    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    let file = root.join("a/v1/user.proto");
    std::fs::rename(&file, root.join("a/v1/user.txt")).unwrap();
    symlink("user.txt", &file).unwrap();
    let run = compare(root, &["."]);
    assert_eq!(run.code, Some(0), "{:?} {:?}", run.found, run.failed);
    commit(root);
    let run = compare(root, &["."]);
    let note = "a/v1/user.proto was a link at `HEAD` and led to no .proto file";
    assert!(run.stderr.contains(note), "{}", run.stderr);
}

#[cfg(unix)]
#[test]
fn programs_that_a_repository_names_do_not_run() {
    let project = users_and_teams(&against("HEAD"));
    let root = project.path();
    let mark = root.join("ran");
    let tool = script(root, &format!("touch '{}'\nexit 1\n", mark.display()));
    let tool = tool.to_str().unwrap();
    for name in [
        "core.fsmonitor",
        "core.sshCommand",
        "remote.origin.uploadpack",
        "core.gitProxy",
    ] {
        git(root, &["config", name, tool]);
    }
    std::fs::remove_file(root.join("a/v1/team.proto")).unwrap();
    assert_eq!(compare(root, &["."]).found, [TEAM_IS_GONE]);
    assert!(!mark.exists());

    git(root, &["config", "remote.origin.url", "file:///nowhere"]);
    git(root, &["config", "remote.origin.promisor", "true"]);
    git(
        root,
        &["config", "remote.origin.partialclonefilter", "blob:none"],
    );
    git(root, &["config", "core.repositoryformatversion", "1"]);
    let id = Command::new("git")
        .args(["rev-parse", "HEAD:a/v1/user.proto"])
        .current_dir(root)
        .output()
        .unwrap();
    let id = String::from_utf8(id.stdout).unwrap();
    let (folder, name) = id.trim().split_at(2);
    std::fs::remove_file(root.join(".git/objects").join(folder).join(name)).unwrap();
    let run = compare(root, &["."]);
    assert_eq!(run.code, Some(2), "{:?}", run.found);
    let failed = run.failed.join("\n");
    assert!(
        failed.contains("git fetch --refetch --no-filter"),
        "{failed}"
    );
    assert!(!mark.exists());
}

#[test]
fn a_bare_repository_inside_a_repository_is_not_trusted() {
    let project = tempfile::tempdir().unwrap();
    git(project.path(), &["init", "-q", "--bare", "inner"]);
    let root = project.path().join("inner");
    let config = "[core]\n\trepositoryformatversion = 0\n\tbare = false\n\tworktree = .\n";
    std::fs::write(root.join("config"), config).unwrap();
    std::fs::write(root.join("rasp.toml"), against("HEAD")).unwrap();
    std::fs::write(root.join("a.proto"), USERS).unwrap();
    let run = compare(&root, &["."]);
    assert_eq!(run.code, Some(2), "{:?} {}", run.found, run.stderr);
    assert_ne!(run.failed, [""; 0]);
}

#[test]
fn a_folder_outside_of_the_current_one_is_linted() {
    let project = project(&[
        ("here/rasp.toml", ""),
        ("there/buf.yaml", "version: v2\nmodules:\n  - path: proto\n"),
        ("there/proto/a/v1/user.proto", SMALL_USERS),
        (
            "there/proto/a/v1/bad.proto",
            "syntax = \"proto3\";\npackage a.v1;\nimport \"a/v1/user.proto\";\nmessage bad {}\n",
        ),
        ("there/proto/a/v1/broken.proto", "message {\n"),
    ]);
    let run = lint(&project.path().join("here"), &["../there"], &[]);
    let place = "there/proto/a/v1/bad.proto:4 buf/MESSAGE_PASCAL_CASE";
    assert!(
        run.found.iter().any(|found| found.ends_with(place)),
        "{:?} {:?}",
        run.found,
        run.failed
    );
    let broken = "there/proto/a/v1/broken.proto";
    let all = [run.found, run.failed].concat();
    assert!(all.iter().any(|line| line.contains(broken)), "{all:?}");
}

#[test]
fn a_task_runs_again_when_a_module_outside_of_its_folder_changes() {
    let project = project(&[
        ("env/rasp.toml", "[tasks.lint]\nstep = \"lint\"\n"),
        (
            "env/main.tf",
            &CALL
                .replace("./modules/net", "../net")
                .replace("nmae  ", "name  "),
        ),
        ("net/main.tf", NET),
    ]);
    let run = || {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["run", "lint"])
            .env("RASP_OFFLINE", "1")
            .env_remove("GITHUB_ACTIONS")
            .current_dir(project.path().join("env"))
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&output.stdout).into_owned();
        (output.status.code(), shown)
    };
    assert_eq!(run().0, Some(0), "{}", run().1);
    assert!(run().1.contains("1 cached"));
    let renamed = NET.replace("variable \"name\"", "variable \"title\"");
    std::fs::write(project.path().join("net/main.tf"), renamed).unwrap();
    let (code, shown) = run();
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains("terraform/unknown-argument"), "{shown}");
}

#[cfg(unix)]
#[test]
fn a_task_with_a_script_runs_again_when_the_branch_moves() {
    let project = users_and_teams(&against("main"));
    let root = project.path();
    git(root, &["checkout", "-q", "-b", "feature"]);
    std::fs::write(root.join("a/v1/user.proto"), SMALL_USERS).unwrap();
    commit(root);
    let config = "[tasks.ci]\nrun = \"echo rasp\"\ncache = true\n";
    std::fs::write(root.join("rasp.toml"), against("other") + config).unwrap();
    git(root, &["branch", "-q", "other", "main"]);
    let run = || tasks(root, &["ci"]);
    assert!(run().contains("0 cached"));
    assert!(run().contains("1 cached"));
    git(root, &["branch", "-q", "-f", "other", "feature"]);
    assert!(run().contains("0 cached"));
}

#[test]
fn a_long_chain_of_unused_locals_is_removed_at_once() {
    let lines: Vec<String> = (0..150)
        .map(|at| format!("  a{at} = local.a{}\n", at + 1))
        .collect();
    let lines = lines.concat();
    let main = format!("{VERSIONS}locals {{\n{lines}  a150 = 1\n}}\n");
    let project = project(&[("main.tf", &main)]);
    let run = lint(project.path(), &["--fix", "."], &[]);
    assert!(run.found.is_empty(), "{:?}", run.found);
    let text = std::fs::read_to_string(project.path().join("main.tf")).unwrap();
    assert_eq!(text, format!("{VERSIONS}locals {{\n}}\n"));
}

#[test]
fn a_local_that_another_file_may_use_stays() {
    let common = format!("{VERSIONS}locals {{\n  used = 1\n}}\n");
    let big = format!("value = local.other\n{}", "#\n".repeat(1 << 21));
    let uses = [
        (
            "env/main.tf",
            "module \"m\" {\n  source = \"x/y/z\"\n  used = local.used\n}\n",
        ),
        (
            "env/main.tf",
            "locals {\n  a = {\n    used = local.used\n  }\n}\noutput \"x\" {\n  value = local.a\n}\n",
        ),
        ("env/broken.tf", "locals {\n  used = local.used\n"),
        (
            ".common/main.tf",
            "output \"x\" {\n  value = local.used\n}\n",
        ),
        ("env/main.tf.tpl", "x = local.used\n"),
        ("env/main.tftpl", "x = local.used\n"),
        ("env/main.tftpl", "x = local /* a */ . # b\n used\n"),
        (
            "env/main.tf.json",
            r#"{"output": {"x": {"value": "${\u006cocal.used}"}}}"#,
        ),
        (
            "tests/a.tftest.json",
            r#"{"run": {"x": {"a": "${local\n.used}"}}}"#,
        ),
        (
            "tests/a.tftest.json",
            r#"{"run": {"x": {"a": "${local.\tused}"}}}"#,
        ),
        ("tests/a.tftest.hcl", &big),
        (
            "a.tofutest.json",
            r#"{"run": {"x": {"a": "${local.used}"}}}"#,
        ),
    ];
    for (path, text) in uses {
        let project = project(&[("main.tf", &common), (path, text)]);
        _ = lint(project.path(), &["--fix", "."], &[]).found.len();
        let left = std::fs::read_to_string(project.path().join("main.tf")).unwrap();
        assert_eq!(left, common, "{path}: {}", text.get(..99).unwrap_or(text));
    }
    let own = "locals {\n  used = 2\n}\noutput \"x\" {\n  value = local.used\n}\n";
    let project = project(&[("main.tf", &common), ("env/main.tf", own)]);
    _ = lint(project.path(), &["--fix", "."], &[]).found.len();
    let left = std::fs::read_to_string(project.path().join("main.tf")).unwrap();
    assert_eq!(left, common.replace("  used = 1\n", ""));
}

#[test]
fn folders_outside_of_the_current_one_are_projects_of_their_own() {
    let message = |package: &str| {
        format!("syntax = \"proto3\";\npackage {package};\nmessage M {{\n  string a = 1;\n}}\n")
    };
    let project = project(&[
        ("here/rasp.toml", "[lint.protobuf]\nagainst = \"HEAD\"\n"),
        ("x/a/v1/a.proto", &message("a.v1")),
        ("x/a/v1/b.proto", &message("a.v1").replace('M', "N")),
        ("y/a/v1/a.proto", &message("a.v1")),
    ]);
    let here = project.path().join("here");
    let missing = compare(&here, &["../x", "../y"]);
    assert_eq!(missing.failed.len(), 2, "{:?}", missing.failed);
    for name in ["x", "y"] {
        let root = project.path().join(name);
        git(&root, &["init", "-q", "-b", "main", "."]);
        commit(&root);
    }
    let run = compare(&here, &["../x", "../y"]);
    assert_eq!((run.found, run.failed), (Vec::new(), Vec::new()));
    std::fs::remove_file(project.path().join("x/a/v1/b.proto")).unwrap();
    let run = compare(&here, &["../x", "../y"]);
    assert_eq!(run.found.len(), 1, "{:?}", run.found);
    assert!(run.found[0].ends_with("x/a/v1/b.proto:1 buf/FILE_NO_DELETE"));
    std::fs::remove_file(project.path().join("x/a/v1/a.proto")).unwrap();
    let run = compare(&here, &["../x"]);
    assert_eq!(run.found.len(), 2, "{:?}", run.found);
}

#[cfg(unix)]
#[test]
fn a_linked_file_is_linted_where_its_link_is() {
    let text = "syntax = \"proto3\";\npackage other;\nmessage m {}\n";
    let project = project(&[
        ("here/rasp.toml", ""),
        (
            "here/buf.yaml",
            "version: v2\nlint:\n  use: [MESSAGE_PASCAL_CASE]\n",
        ),
        ("there/m.proto", text),
    ]);
    let here = project.path().join("here");
    std::os::unix::fs::symlink("../there/m.proto", here.join("m.proto")).unwrap();
    for target in [".", "m.proto", "../here/m.proto"] {
        let run = lint(&here, &[target], &[]);
        assert_eq!(run.found, ["m.proto:3 buf/MESSAGE_PASCAL_CASE"], "{target}");
    }
    std::fs::remove_file(here.join("m.proto")).unwrap();
    std::os::unix::fs::symlink("../there", here.join("lib")).unwrap();
    let run = lint(&here, &["lib"], &[]);
    assert_eq!(run.found, ["lib/m.proto:3 buf/MESSAGE_PASCAL_CASE"]);
}

#[test]
fn a_file_whose_name_is_a_folder_now_is_deleted() {
    let text = "syntax = \"proto3\";\npackage a.v1;\nmessage M {}\n";
    let project = committed(&[
        ("rasp.toml", "[lint.protobuf]\nagainst = \"HEAD\"\n"),
        ("a/v1/a.proto", text),
        ("a/v1/b.proto", &text.replace('M', "N")),
    ]);
    let file = project.path().join("a/v1/b.proto");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir_all(&file).unwrap();
    let run = compare(project.path(), &["."]);
    assert_eq!(run.found, ["a/v1/b.proto:1 buf/FILE_NO_DELETE"]);
}

#[test]
fn a_cached_lint_step_sees_the_whole_project() {
    let config = "[tasks.check]\nstep = \"lint\"\ncwd = \"pk/a\"\n[tasks.script]\nrun = \"echo rasp\"\ncache = true\ncwd = \"pk/a\"\n[tasks.other]\nrun = \"true\"\ncache = true\ncwd = \"pk/a\"\n";
    let a = "syntax = \"proto3\";\npackage pk.a;\nmessage A {}\n";
    let project = committed(&[
        ("rasp.toml", config),
        (".gitignore", "gen.proto\n"),
        ("pk/a/a.proto", a),
        ("pk/b/b.proto", &a.replace("pk.a", "pk.b")),
        ("pk/b/gen.proto", &a.replace("pk.a", "pk.c")),
        (
            "buf.yaml",
            "version: v2\nlint:\n  use: [MINIMAL]\n  except: [PACKAGE_DIRECTORY_MATCH]\n",
        ),
    ]);
    let plan = || {
        ["check", "script", "other"].map(|name| tasks(project.path(), &[name]).contains("1 cached"))
    };
    _ = plan();
    assert_eq!(plan(), [true; 3]);
    for file in ["pk/b/b.proto", "pk/b/gen.proto", "buf.yaml"] {
        let path = project.path().join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("{text}\n")).unwrap();
        assert_eq!(plan(), [false, false, true], "{file}");
        assert_eq!(plan(), [true; 3], "{file}");
    }
}

#[test]
fn a_selection_of_deleted_files_needs_the_commit() {
    let project = committed(&[
        ("rasp.toml", &against("nope")),
        ("package.json", r#"{"name": "all", "workspaces": ["pk/*"]}"#),
        ("pk/a/package.json", r#"{"name": "a"}"#),
        ("pk/a/a/v1/user.proto", USERS),
        ("pk/a/a/v1/team.proto", TEAMS),
    ]);
    git(project.path(), &["rm", "-q", "pk/a/a/v1/team.proto"]);
    for args in [
        &["--staged"][..],
        &["--changed", "HEAD"],
        &["--affected", "HEAD"],
    ] {
        let run = compare(project.path(), args);
        assert_eq!(run.code, Some(2), "{args:?}: {}", run.stderr);
        assert!(
            run.failed[0].contains("`nope` is not a commit"),
            "{:?}",
            run.failed
        );
    }
    std::fs::write(project.path().join("rasp.toml"), against("HEAD")).unwrap();
    for args in [&["--staged"][..], &["--affected", "HEAD"]] {
        let run = compare(project.path(), args);
        let gone = "pk/a/a/v1/team.proto:1 buf/FILE_NO_DELETE";
        assert!(
            run.found.iter().any(|found| found == gone),
            "{:?}",
            run.found
        );
    }
}

#[test]
fn a_file_full_of_open_comments_is_searched_quickly() {
    let main = format!("{VERSIONS}locals {{\n  used = 1\n}}\n");
    for part in ["local/*", "# local /* x\n", "local.\n", "source/*"] {
        let text = part.repeat(1 << 18);
        let project = project(&[("main.tf", &main), ("env/a.tofu", &text)]);
        let started = std::time::Instant::now();
        let run = lint(project.path(), &["."], &[]);
        assert_eq!(run.found.len(), 1, "{:?}", run.found);
        let seconds = started.elapsed().as_secs();
        assert!(seconds < 20, "{part:?} took {seconds} seconds");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_local_stays_when_a_folder_cannot_be_searched() {
    use std::os::unix::ffi::OsStrExt as _;
    use std::os::unix::fs::PermissionsExt as _;
    let common = format!("{VERSIONS}locals {{\n  used = 1\n}}\n");
    let user = "output \"x\" {\n  value = local.used\n}\n";
    let project = project(&[("main.tf", &common)]);
    let folder = project.path().join(std::ffi::OsStr::from_bytes(b"caf\xe9"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("main.tf"), user).unwrap();
    let read = || std::fs::read_to_string(project.path().join("main.tf")).unwrap();
    drop(lint(project.path(), &["--fix", "."], &[]));
    assert_eq!(read(), common);
    std::fs::remove_dir_all(&folder).unwrap();
    let folder = project.path().join("closed");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("main.tf"), user).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o000)).unwrap();
    drop(lint(project.path(), &["--fix", "."], &[]));
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(read(), common);
}

#[test]
fn a_diff_writes_nothing() {
    let main = format!("{VERSIONS}locals {{\n  used = 1\n}}\n");
    let project = project(&[("main.tf", &main)]);
    for args in [["--fix", "--diff", "."], ["--fix", "--no-fix", "."]] {
        drop(lint(project.path(), &args, &[]));
        let left = std::fs::read_to_string(project.path().join("main.tf")).unwrap();
        assert_eq!(left, main, "{args:?}");
    }
}

#[test]
fn a_target_inside_another_one_is_a_part_of_it() {
    let text = "syntax = \"proto3\";\npackage a.v1;\n";
    let project = project(&[
        ("here/rasp.toml", ""),
        ("o/a/v1/x.proto", &format!("{text}message X {{}}\n")),
        (
            "o/a/v1/more/z.proto",
            &format!("{text}import \"a/v1/x.proto\";\nmessage Z {{\n  X x = 1;\n}}\n"),
        ),
    ]);
    let here = project.path().join("here");
    let whole = lint(&here, &["../o"], &[]);
    let both = lint(&here, &["../o", "../o/a/v1/more"], &[]);
    assert_eq!(both.found, whole.found);
    assert!(!both.found.iter().any(|found| found.contains("COMPILE")));
}

#[test]
fn a_cached_lint_step_sees_the_other_files_that_rules_read() {
    let config = "[tasks.check]\nstep = \"lint\"\ncwd = \"pk/a\"\n[lint.terraform]\nconfig = \"ci/tflint.conf\"\n[rules]\n\"terraform/unused-output\" = \"error\"\n";
    let project = project(&[
        ("rasp.toml", config),
        ("ci/tflint.conf", ""),
        ("buf.mod", "version: v1\n"),
        ("pk/a/main.tf", VERSIONS),
        ("pk/a/a.proto", "syntax = \"proto3\";\npackage pk.a;\n"),
        ("scripts/x.sh", "echo\n"),
        ("pk/net/more.tofu", ""),
    ]);
    let plan = || {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["plan", "check", "--json"])
            .current_dir(project.path())
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    for file in [
        "scripts/x.sh",
        "ci/tflint.conf",
        "buf.mod",
        "pk/net/more.tofu",
    ] {
        let before = plan();
        assert_eq!(plan(), before);
        let path = project.path().join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("{text}# more\n")).unwrap();
        assert_ne!(plan(), before, "{file}");
    }
}

#[test]
fn a_hook_of_one_repository_does_not_change_what_another_one_is_compared_with() {
    let user = |name: &str| format!("syntax = \"proto3\";\npackage b.v1;\nmessage {name} {{}}\n");
    let project = project(&[
        ("here/rasp.toml", &against("HEAD")),
        ("here/a/v1/a.proto", &user("A").replace("b.v1", "a.v1")),
        ("x/b/v1/b.proto", &user("B")),
        ("x/b/v1/c.proto", &user("C")),
    ]);
    let (here, other) = (project.path().join("here"), project.path().join("x"));
    for root in [&here, &other] {
        git(root, &["init", "-q", "-b", "main", "."]);
        commit(root);
    }
    std::fs::remove_file(other.join("b/v1/c.proto")).unwrap();
    let path = std::env::var_os("PATH").unwrap();
    let settings: [(&str, &Path); 4] = [
        ("PATH", Path::new(&path)),
        ("GIT_DIR", &here.join(".git")),
        ("GIT_WORK_TREE", &here),
        ("GIT_INDEX_FILE", &here.join(".git/index")),
    ];
    for count in [1, 2, 4] {
        let run = lint(&here, &["../x"], &settings[..count]);
        assert_eq!(run.failed, Vec::<String>::new(), "{count}");
        assert_eq!(run.found.len(), 1, "{count}: {:?}", run.found);
        assert!(run.found[0].ends_with("x/b/v1/c.proto:1 buf/FILE_NO_DELETE"));
    }
}

#[test]
fn the_root_of_a_folder_outside_is_found_without_a_repository() {
    let user = "syntax = \"proto3\";\npackage p.a.v1;\nmessage User {}\n";
    let team = "syntax = \"proto3\";\npackage p.a.v1;\nimport \"p/a/v1/user.proto\";\nmessage Team {\n  User user = 1;\n}\n";
    let project = project(&[
        ("here/rasp.toml", ""),
        ("x/p/a/v1/user.proto", user),
        ("x/p/a/v1/team.proto", team),
        (
            "y/buf.yaml",
            "version: v2\nmodules:\n  - path: p\nlint:\n  use: [MESSAGE_PASCAL_CASE]\n",
        ),
        ("y/p/buf.yaml", "version: v1\n"),
        ("y/p/any.proto", "syntax = \"proto3\";\nmessage any {}\n"),
    ]);
    let here = project.path().join("here");
    let run = lint(&here, &["../x/p/a/v1"], &[]);
    assert_eq!((run.found, run.failed), (Vec::new(), Vec::new()));
    let run = lint(&here, &["../y/p"], &[]);
    assert_eq!(run.found.len(), 1, "{:?}", run.found);
    assert!(run.found[0].ends_with("y/p/any.proto:2 buf/MESSAGE_PASCAL_CASE"));
}

#[test]
fn a_local_that_only_a_removed_one_used_goes_too() {
    let project = project(&[
        (
            "a/main.tf",
            &format!("{VERSIONS}locals {{\n  one = local.two\n}}\n"),
        ),
        (
            "b/main.tf",
            &format!("{VERSIONS}locals {{\n  two = 1\n}}\n"),
        ),
    ]);
    drop(lint(project.path(), &["--fix", "."], &[]));
    for file in ["a/main.tf", "b/main.tf"] {
        let left = std::fs::read_to_string(project.path().join(file)).unwrap();
        assert!(!left.contains("one =") && !left.contains("two ="), "{left}");
    }
}

#[cfg(unix)]
#[test]
fn a_lint_step_sees_what_an_earlier_task_of_the_run_wrote() {
    let config = "[tasks.first]\nstep = \"lint\"\ncwd = \"env\"\n[tasks.make]\nrun = \"cp source.txt net/main.tf\"\ndeps = [\"first\"]\n[tasks.last]\nstep = \"lint\"\ncwd = \"env\"\ndeps = [\"make\"]\n";
    let call = CALL
        .replace("./modules/net", "../net")
        .replace("nmae  ", "name  ");
    let project = project(&[
        ("rasp.toml", config),
        ("source.txt", NET),
        ("env/main.tf", &call),
        ("net/main.tf", NET),
    ]);
    let shown = tasks(project.path(), &["last"]);
    assert!(!shown.contains("terraform/unknown-argument"), "{shown}");
    let renamed = NET.replace("variable \"name\"", "variable \"title\"");
    std::fs::write(project.path().join("source.txt"), renamed).unwrap();
    let shown = tasks(project.path(), &["last"]);
    assert!(shown.contains("terraform/unknown-argument"), "{shown}");
}

#[test]
fn projects_in_one_repository_are_apart_from_outside_too() {
    let user = "syntax = \"proto3\";\npackage foo;\nmessage user {}\n";
    let config = "[rules]\n\"buf/PACKAGE_DIRECTORY_MATCH\" = \"off\"\n\"buf/PACKAGE_VERSION_SUFFIX\" = \"off\"\n";
    let project = committed(&[
        ("one/rasp.toml", config),
        ("one/user.proto", user),
        ("two/rasp.toml", ""),
        ("two/user.proto", user),
        ("here/rasp.toml", config),
    ]);
    let run = lint(&project.path().join("here"), &["../one"], &[]);
    assert_eq!(run.found.len(), 1, "{:?}", run.found);
    assert!(run.found[0].ends_with("one/user.proto:3 buf/MESSAGE_PASCAL_CASE"));
}

#[cfg(unix)]
#[test]
fn links_in_a_folder_outside_are_linted_in_its_project() {
    let text =
        |package: &str| format!("syntax = \"proto3\";\npackage {package};\nmessage bad {{}}\n");
    let project = project(&[
        ("here/rasp.toml", ""),
        ("here/a/v1/a.proto", &text("a.v1").replace("bad", "Good")),
        ("other/buf.yaml", "version: v2\n"),
        ("other/b/v1/b.proto", &text("b.v1").replace("bad", "Good")),
        ("third/z/v1/z.proto", &text("z.v1")),
    ]);
    let other = project.path().join("other");
    std::os::unix::fs::symlink("../third/z", other.join("z")).unwrap();
    std::fs::create_dir_all(other.join("c/v1")).unwrap();
    for (link, real) in [
        ("c/v1/z.proto", "third/z/v1/z.proto"),
        ("b/v1/a.proto", "here/a/v1/a.proto"),
    ] {
        std::os::unix::fs::symlink(Path::new("../../..").join(real), other.join(link)).unwrap();
    }
    let sorted = |mut found: Vec<String>| {
        found.sort();
        found
    };
    let inside = sorted(lint(&other, &["."], &[]).found);
    assert_eq!(inside.len(), 5, "{inside:?}");
    let outside = lint(&project.path().join("here"), &["../other"], &[]).found;
    let outside: Vec<String> = outside
        .iter()
        .map(|line| {
            line.rsplit_once("/other/")
                .map_or("", |(_, line)| line)
                .to_owned()
        })
        .collect();
    assert_eq!(sorted(outside), inside);
}

#[cfg(unix)]
#[test]
fn a_named_folder_behind_a_link_is_said_not_to_be_compared() {
    let project = users_and_teams(&against("HEAD"));
    let other = users_and_teams("");
    std::fs::write(other.path().join("a/v1/user.proto"), SMALL_USERS).unwrap();
    std::os::unix::fs::symlink(other.path(), project.path().join("more")).unwrap();
    let run = compare(project.path(), &["more"]);
    let note = "is behind a link that leads out of the project, so it is not compared with `HEAD`";
    assert!(run.stderr.contains(note), "{}", run.stderr);
}

#[cfg(unix)]
#[test]
fn a_local_stays_when_a_linked_folder_leads_out() {
    let common = format!("{VERSIONS}locals {{\n  used = 1\n}}\n");
    let project = project(&[
        ("here/main.tf", &common),
        ("out/more.tf", "output \"x\" {\n  value = local.used\n}\n"),
    ]);
    let here = project.path().join("here");
    std::os::unix::fs::symlink("../out", here.join("env")).unwrap();
    drop(lint(&here, &["--fix", "."], &[]));
    assert_eq!(
        std::fs::read_to_string(here.join("main.tf")).unwrap(),
        common
    );
}

#[cfg(unix)]
#[test]
fn a_link_that_leads_nowhere_is_not_the_whole_project() {
    let common = format!("{VERSIONS}locals {{\n  used = 1\n}}\n");
    let project = project(&[("main.tf", &common)]);
    std::os::unix::fs::symlink("nope", project.path().join("gone")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "gone"])
        .env("RASP_OFFLINE", "1")
        .current_dir(project.path())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr.contains("no such path gone"), "{stderr}");
    let left = std::fs::read_to_string(project.path().join("main.tf")).unwrap();
    assert_eq!(left, common);
}

#[test]
fn removed_locals_are_counted() {
    let common = format!("{VERSIONS}locals {{\n  one = local.two\n  two = 1\n}}\n");
    let project = project(&[("main.tf", &common), ("ok.py", "x = 1\n")]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "--output-format", "json", "."])
        .env("RASP_OFFLINE", "1")
        .env("RASP_NO_CACHE", "1")
        .current_dir(project.path())
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stdout);
    assert!(shown.contains("\"fixesApplied\": 2"), "{shown}");
}

#[test]
fn a_cache_in_the_project_is_not_an_input_of_a_lint_step() {
    let config =
        "[tasks.check]\nstep = \"lint\"\n[rules]\n\"terraform/unused-output\" = \"error\"\n";
    let project = committed(&[("rasp.toml", config), ("main.tf", VERSIONS)]);
    let run = || {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["run", "check"])
            .env("RASP_CACHE_DIR", ".cache/rasp")
            .env("RASP_OFFLINE", "1")
            .env_remove("GITHUB_ACTIONS")
            .current_dir(project.path())
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    assert!(run().contains("0 cached"));
    assert!(run().contains("✓"));
    let shown = run();
    assert!(shown.contains("1 cached"), "{shown}");
}

#[test]
fn nothing_outside_of_the_project_is_cut() {
    let common = format!("{VERSIONS}locals {{\n  used = 1\n}}\n");
    let project = project(&[("here/rasp.toml", ""), ("there/main.tf", &common)]);
    let run = lint(&project.path().join("here"), &["--fix", "../there"], &[]);
    let unused = "../there/main.tf:10 tflint/terraform_unused_declarations";
    assert_eq!(run.found.len(), 1, "{unused}: {:?}", run.found);
    let left = std::fs::read_to_string(project.path().join("there/main.tf")).unwrap();
    assert_eq!(left, common);
}

#[cfg(unix)]
#[test]
fn a_local_that_a_folder_outside_of_the_project_uses_stays() {
    let common = format!("{VERSIONS}locals {{\n  region = \"x\"\n  zone = \"y\"\n}}\n");
    let project = committed(&[
        ("base/common.tf", &common),
        ("base/rasp.toml", ""),
        ("env/main.tf", "output \"r\" {\n  value = local.region\n}\n"),
    ]);
    let fix = || drop(lint(&project.path().join("base"), &["--fix", "."], &[]));
    let read = || std::fs::read_to_string(project.path().join("base/common.tf")).unwrap();
    std::os::unix::fs::symlink("../base/common.tf", project.path().join("env/common.tf")).unwrap();
    fix();
    assert_eq!(read(), common);
    std::fs::remove_file(project.path().join("env/common.tf")).unwrap();
    fix();
    assert_eq!(read(), common.replace("  zone = \"y\"\n", ""));
}
