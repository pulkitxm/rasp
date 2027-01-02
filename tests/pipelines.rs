use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn rasp_env(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    let _ = command
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR");
    for (key, value) in env {
        let _ = command.env(key, value);
    }
    command.output().unwrap()
}

fn rasp(dir: &Path, args: &[&str]) -> Output {
    rasp_env(dir, args, &[])
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let out = rasp(dir, args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "rasp {args:?}: {}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    text(&out.stdout)
}

fn write(dir: &Path, path: &str, content: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap()
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", text(&out.stderr));
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for args in [
        vec!["init", "-q", "-b", "main"],
        vec!["config", "user.email", "dev@example.com"],
        vec!["config", "user.name", "Dev"],
        vec!["config", "commit.gpgsign", "false"],
        vec!["config", "core.autocrlf", "false"],
    ] {
        git(dir.path(), &args);
    }
    dir
}

fn line_for<'a>(stdout: &'a str, id: &str) -> &'a str {
    stdout
        .lines()
        .find(|line| line.split_whitespace().nth(1) == Some(id))
        .unwrap_or_else(|| panic!("no line for {id} in:\n{stdout}"))
}

const CHAIN: &str = r#"
[tasks.gen]
run = "mkdir -p gen && cp src/input.txt gen/out.txt"
inputs = ["src/**"]
outputs = ["gen/**"]

[tasks.build]
run = "cat gen/out.txt > built.txt && echo built"
deps = ["gen"]
inputs = ["gen/**"]
outputs = ["built.txt"]

[tasks.lint-src]
run = "echo linting"
inputs = ["docs/**"]

[pipelines.all]
description = "build everything"
tasks = ["build", "lint-src"]
parallel = 2
"#;

#[test]
fn runs_dependencies_first_and_caches_by_content() {
    let dir = repo();
    let root = dir.path();
    write(root, "rasp.toml", CHAIN);
    write(root, "src/input.txt", "one\n");
    let first = ok(root, &["run", "all"]);
    assert!(line_for(&first, "gen").starts_with('✓'), "{first}");
    assert!(!line_for(&first, "build").contains("cached"), "{first}");
    assert!(first.contains("built"), "task output is shown: {first}");
    let gen_at = first.find("✓ gen").unwrap();
    let build_at = first.find("✓ build").unwrap();
    assert!(gen_at < build_at, "dependency runs first: {first}");
    assert_eq!(read(root, "built.txt"), "one\n", "build used gen output");
    assert!(
        root.join(".rasp/cache/.gitignore").is_file(),
        "cache ignores itself"
    );

    let second = ok(root, &["run", "all"]);
    for id in ["gen", "build", "lint-src"] {
        assert!(
            line_for(&second, id).contains("cached"),
            "{id} cached: {second}"
        );
    }
    assert!(second.contains("3 passed (3 cached)"), "{second}");

    std::fs::remove_dir_all(root.join("gen")).unwrap();
    std::fs::remove_file(root.join("built.txt")).unwrap();
    let restored = ok(root, &["run", "all"]);
    assert!(line_for(&restored, "gen").contains("cached"), "{restored}");
    assert_eq!(
        read(root, "gen/out.txt"),
        "one\n",
        "outputs restored from cache"
    );
    assert_eq!(
        read(root, "built.txt"),
        "one\n",
        "outputs restored from cache"
    );

    write(root, "src/input.txt", "two\n");
    let changed = ok(root, &["run", "all"]);
    assert!(!line_for(&changed, "gen").contains("cached"), "{changed}");
    assert!(!line_for(&changed, "build").contains("cached"), "{changed}");
    assert!(
        line_for(&changed, "lint-src").contains("cached"),
        "{changed}"
    );
    assert_eq!(read(root, "built.txt"), "two\n", "rebuilt");

    let forced = ok(root, &["run", "all", "--force"]);
    assert!(forced.contains("0 cached"), "{forced}");
    let uncached = ok(root, &["run", "build", "--no-cache"]);
    assert!(uncached.contains("(0 cached)"), "{uncached}");

    let cleaned = ok(root, &["cache", "clean"]);
    assert!(cleaned.starts_with("removed"), "{cleaned}");
    assert!(!root.join(".rasp/cache").exists(), "cache removed");
}

fn is_in_doubt(said: &str) -> bool {
    said.contains("changed during the run")
}

fn project_with_a_task(run: &str) -> tempfile::TempDir {
    let dir = repo();
    let task =
        format!("[tasks.one]\nrun = '{run}'\ninputs = [\"src/**\"]\noutputs = [\"src/made\"]\n");
    write(dir.path(), "rasp.toml", &task);
    write(dir.path(), "src/input.txt", "one\n");
    dir
}

#[test]
fn a_file_that_no_task_reads_may_come_and_go_on_every_system() {
    let dir = project_with_a_task("echo a > passing && rm passing && echo a > src/made");
    let first = ok(dir.path(), &["run", "one"]);
    assert!(!is_in_doubt(&first), "{first}");
    let second = ok(dir.path(), &["run", "one"]);
    assert!(line_for(&second, "one").contains("cached"), "{second}");
}

#[test]
fn a_file_that_came_and_went_behind_a_new_one_is_noticed_on_every_system() {
    let dir = project_with_a_task(
        "echo a > src/passing && rm src/passing && sleep 0.2 && echo a > src/made",
    );
    for _ in 0..2 {
        let said = ok(dir.path(), &["run", "one"]);
        assert!(is_in_doubt(&said), "{said}");
        assert!(said.contains("src/passing"), "{said}");
    }
}

#[cfg(unix)]
#[test]
fn symlinked_inputs_hash_by_their_target() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.list]\nrun = \"echo listed\"\ninputs = [\"src/**\"]\n",
    );
    write(root, "pkg/brew/rasp.rb", "class Rasp; end\n");
    write(root, "pkg/scoop/rasp.json", "{}\n");
    write(root, "src/main.txt", "main\n");
    std::os::unix::fs::symlink("../pkg/brew", root.join("src/Formula")).unwrap();
    std::os::unix::fs::symlink("missing.txt", root.join("src/dangling")).unwrap();
    write(root, "shared/config.json", "{\"level\": 1}\n");
    std::os::unix::fs::symlink("../shared/config.json", root.join("src/config.json")).unwrap();
    let first = ok(root, &["run", "list"]);
    assert!(!line_for(&first, "list").contains("cached"), "{first}");
    let second = ok(root, &["run", "list"]);
    assert!(line_for(&second, "list").contains("cached"), "{second}");
    write(root, "shared/config.json", "{\"level\": 2}\n");
    let edited = ok(root, &["run", "list"]);
    assert!(!line_for(&edited, "list").contains("cached"), "{edited}");
    let again = ok(root, &["run", "list"]);
    assert!(line_for(&again, "list").contains("cached"), "{again}");
    std::fs::remove_file(root.join("src/Formula")).unwrap();
    std::os::unix::fs::symlink("../pkg/scoop", root.join("src/Formula")).unwrap();
    let retargeted = ok(root, &["run", "list"]);
    assert!(
        !line_for(&retargeted, "list").contains("cached"),
        "{retargeted}"
    );
}

#[test]
fn plan_prints_the_graph_and_cache_state() {
    let dir = repo();
    let root = dir.path();
    write(root, "rasp.toml", CHAIN);
    write(root, "src/input.txt", "one\n");
    let plan: Value = serde_json::from_str(&ok(root, &["plan", "all", "--json"])).unwrap();
    assert_eq!(plan["kind"], "pipeline", "{plan}");
    assert_eq!(plan["parallel"], 2, "{plan}");
    assert_eq!(plan["levels"], 2, "{plan}");
    let nodes = plan["nodes"].as_array().unwrap();
    let find = |id: &str| nodes.iter().find(|n| n["id"] == id).unwrap().clone();
    assert_eq!(find("build")["deps"], serde_json::json!(["gen"]), "{plan}");
    assert_eq!(find("build")["level"], 2, "{plan}");
    assert_eq!(find("gen")["status"], "run", "{plan}");
    drop(ok(root, &["run", "all"]));
    let plan: Value = serde_json::from_str(&ok(root, &["plan", "all", "--json"])).unwrap();
    assert!(
        plan["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|n| n["status"] == "cached"),
        "{plan}"
    );
    let text_plan = ok(root, &["plan", "all"]);
    assert!(text_plan.contains("pipeline all"), "{text_plan}");
    assert!(text_plan.contains("level 2"), "{text_plan}");
    assert!(text_plan.contains("<- gen"), "{text_plan}");
}

#[test]
fn failures_skip_dependents_and_fail_fast_stops_the_rest() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        r#"
[tasks.broken]
run = "echo boom && exit 3"

[tasks.after]
run = "echo after"
deps = ["broken"]

[tasks.other]
run = "echo other"
deps = ["slow"]

[tasks.slow]
run = "echo slow"

[pipelines.keep-going]
tasks = ["after", "other"]
fail_fast = false
parallel = 1

[pipelines.stop]
tasks = ["after", "other"]
parallel = 1
"#,
    );
    let out = rasp(root, &["run", "keep-going"]);
    assert_eq!(out.status.code(), Some(1), "fails");
    let stdout = text(&out.stdout);
    assert!(line_for(&stdout, "broken").contains("exit 3"), "{stdout}");
    assert!(stdout.contains("boom"), "{stdout}");
    assert!(
        line_for(&stdout, "after").contains("broken did not pass"),
        "{stdout}"
    );
    assert!(
        line_for(&stdout, "other").starts_with('✓'),
        "independent task still ran: {stdout}"
    );
    assert!(stdout.contains("1 failed, 1 skipped"), "{stdout}");

    let out = rasp(root, &["run", "stop"]);
    assert_eq!(out.status.code(), Some(1), "fails");
    let stdout = text(&out.stdout);
    let skipped = stdout.lines().filter(|l| l.contains("skipped")).count();
    assert!(
        skipped >= 2,
        "fail fast skips the remaining tasks: {stdout}"
    );
    let out = rasp(root, &["run", "stop", "--no-fail-fast"]);
    assert!(
        line_for(&text(&out.stdout), "other").starts_with('✓'),
        "flag overrides"
    );
}

#[test]
fn rejects_cycles_unknown_targets_and_bad_definitions() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.a]\nrun = \"true\"\ndeps = [\"b\"]\n[tasks.b]\nrun = \"true\"\ndeps = [\"a\"]\n",
    );
    let out = rasp(root, &["run", "a"]);
    assert_eq!(out.status.code(), Some(2), "cycle is an error");
    assert!(text(&out.stderr).contains("cycle"), "{}", text(&out.stderr));
    let out = rasp(root, &["run", "nope"]);
    assert!(
        text(&out.stderr).contains("no task or pipeline named `nope`"),
        "{}",
        text(&out.stderr)
    );
    write(
        root,
        "rasp.toml",
        "[tasks.a]\nrun = \"true\"\nstep = \"check\"\n",
    );
    let out = rasp(root, &["run", "a"]);
    assert!(
        text(&out.stderr).contains("both `run` and `step`"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn config_given_as_a_bare_file_name_runs_from_the_current_directory() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp2.toml",
        "[tasks.hello]\nrun = \"echo hi > out.txt\"\n",
    );
    drop(ok(
        root,
        &["run", "hello", "--config", "rasp2.toml", "--no-cache"],
    ));
    assert_eq!(read(root, "out.txt"), "hi\n");
}

const NAMED_STEPS: [&str; 8] = [
    "check", "spell", "env", "schema", "fmt", "lint", "scripts", "site",
];

const NAMED_TASKS: &str = r#"
[audit.web]
dir = "dist"

[tasks.scripts]
step = "lint"
args = ["a.js"]

[tasks.site]
step = "audit"
args = ["--static-only"]
inputs = ["dist/**"]

[pipelines.ci]
tasks = ["check", "spell", "env", "schema", "fmt", "lint", "scripts", "site"]
"#;

const ALLOWS: &str = r#"[rules]
debug-leftovers = "off"
typos = "off"

[audit.web.static.rules]
image-alt = "off"
"#;

const REFUSES: &str = r#"[rules]
debug-leftovers = "error"

[fmt]
semi = false

[lint.javascript.rules]
no-debugger = "error"

[env.vars.PORT]
required = true

[[schema.mappings]]
files = ["data.json"]
schema = "shape.json"
"#;

fn project_with(found: &str, named: &str) -> tempfile::TempDir {
    let dir = repo();
    let root = dir.path();
    write(root, ".gitignore", "dist/\n");
    write(root, "rasp.toml", &format!("{found}{NAMED_TASKS}"));
    write(root, "team.toml", &format!("{named}{NAMED_TASKS}"));
    write(root, "a.js", "debugger;\n");
    write(root, "b.md", "# teh\n");
    write(root, "data.json", "{ \"a\": 1 }\n");
    write(
        root,
        "shape.json",
        "{ \"type\": \"object\", \"required\": [\"b\"] }\n",
    );
    write(root, ".env", "HOST=a\n");
    write(root, "dist/index.html", "<img src=\"a.png\">\n");
    dir
}

#[test]
fn builtin_steps_refuse_what_the_named_config_refuses() {
    let dir = project_with(ALLOWS, REFUSES);
    let root = dir.path();
    for step in NAMED_STEPS {
        let out = rasp(root, &["run", step]);
        assert_eq!(out.status.code(), Some(0), "{step}: {}", text(&out.stdout));
        for _ in 0..2 {
            let out = rasp(root, &["run", step, "--config", "team.toml"]);
            let said = text(&out.stdout);
            assert_eq!(out.status.code(), Some(1), "{step}: {said}");
            assert!(said.contains(&format!("✗ {step} failed")), "{said}");
        }
    }
    drop(ok(root, &["ci", "--no-fail-fast"]));
    for _ in 0..2 {
        let args = ["ci", "--no-fail-fast", "--config", "team.toml"];
        let out = rasp(root, &args);
        let said = text(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{said}");
        assert!(said.contains("0 passed (0 cached), 8 failed"), "{said}");
    }
}

#[test]
fn a_config_in_a_folder_below_counts_beside_the_named_one() {
    let refuses = "[rules]\ndebug-leftovers = \"error\"\n\n[fmt]\nsemi = false\n\n[lint.javascript.rules]\nno-debugger = \"error\"\n";
    let allows = "[rules]\ndebug-leftovers = \"off\"\n\n[fmt]\nsemi = true\n\n[lint.javascript.rules]\nno-debugger = \"off\"\n";
    for (named, below, expected) in [(allows, refuses, 1), (refuses, allows, 0)] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, "rasp.toml", "");
        write(root, "team.toml", named);
        write(root, "pkg/rasp.toml", below);
        write(root, "pkg/a.js", "debugger;\n");
        for step in ["check", "fmt", "lint"] {
            let args = ["run", step, "--config", "team.toml"];
            let run = || rasp(root, &args);
            let (first, second) = (run(), run());
            for out in [&first, &second] {
                let said = text(&out.stdout) + &text(&out.stderr);
                assert_eq!(out.status.code(), Some(expected), "{step} {named}: {said}");
            }
            let other = if expected == 0 { refuses } else { allows };
            write(root, "pkg/rasp.toml", other);
            let out = run();
            let said = text(&out.stdout) + &text(&out.stderr);
            assert_eq!(out.status.code(), Some(1 - expected), "{step}: {said}");
            write(root, "pkg/rasp.toml", below);
        }
        write(root, "a.js", "debugger;\n");
        for step in ["check", "fmt", "lint"] {
            let out = rasp(root, &["run", step, "--config", "team.toml"]);
            let said = text(&out.stdout) + &text(&out.stderr);
            assert_eq!(out.status.code(), Some(1), "{step} {named}: {said}");
        }
    }
}

#[test]
fn builtin_steps_pass_and_are_cached_by_the_named_config() {
    let dir = project_with(REFUSES, ALLOWS);
    let root = dir.path();
    for step in NAMED_STEPS {
        let args = ["run", step, "--config", "team.toml"];
        let first = ok(root, &args);
        assert!(first.contains("1 passed (0 cached)"), "{step}: {first}");
        let second = ok(root, &args);
        assert!(second.contains("1 passed (1 cached)"), "{step}: {second}");
        let out = rasp(root, &["run", step]);
        assert_eq!(out.status.code(), Some(1), "{step}: {}", text(&out.stdout));
    }
    let args = ["ci", "--config", "team.toml"];
    assert!(ok(root, &args).contains("8 passed (8 cached)"));
    write(root, "team.toml", &format!("{REFUSES}{NAMED_TASKS}"));
    let out = rasp(root, &["ci", "--no-fail-fast", "--config", "team.toml"]);
    let said = text(&out.stdout);
    assert!(said.contains("0 passed (0 cached), 8 failed"), "{said}");
}

#[test]
fn builtin_steps_feed_ci_reports_and_github_annotations() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[rules]\ntrailing-whitespace = \"error\"\n\n[pipelines.gate]\ntasks = [\"check\", \"loc\"]\n",
    );
    write(root, "src/app.py", "x = 1   \n");
    write(root, "README.md", "# demo\n");
    let summary = root.join("summary.md");
    let out = rasp_env(
        root,
        &[
            "run",
            "gate",
            "--report",
            "junit=out/rasp.xml",
            "--report",
            "sarif=out/rasp.sarif",
            "--report",
            "gitlab=out/gl.json",
            "--report",
            "json=out/run.json",
            "--report",
            "markdown=out/summary.md",
        ],
        &[
            ("GITHUB_ACTIONS", "true"),
            ("GITHUB_STEP_SUMMARY", summary.to_str().unwrap()),
        ],
    );
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stdout));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("::group::check failed"), "{stdout}");
    assert!(
        stdout.contains("::error file=src/app.py,line=1"),
        "diagnostic annotation: {stdout}"
    );
    assert!(stdout.contains("title=rasp task check failed"), "{stdout}");
    let junit = read(root, "out/rasp.xml");
    assert!(
        junit.contains(r#"<testcase classname="gate" name="check""#),
        "{junit}"
    );
    assert!(junit.contains("<failure"), "{junit}");
    assert!(junit.contains("src/app.py:1:"), "{junit}");
    let sarif: Value = serde_json::from_str(&read(root, "out/rasp.sarif")).unwrap();
    assert_eq!(
        sarif["runs"][0]["results"][0]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
        "src/app.py"
    );
    let gitlab: Value = serde_json::from_str(&read(root, "out/gl.json")).unwrap();
    assert_eq!(gitlab[0]["location"]["path"], "src/app.py", "{gitlab}");
    assert_eq!(gitlab[0]["severity"], "major", "{gitlab}");
    assert_eq!(
        gitlab[0]["fingerprint"].as_str().unwrap().len(),
        64,
        "{gitlab}"
    );
    let run: Value = serde_json::from_str(&read(root, "out/run.json")).unwrap();
    assert_eq!(run["passed"], false, "{run}");
    let step_summary = std::fs::read_to_string(&summary).unwrap();
    assert!(
        step_summary.contains("| `check` | **failed** |"),
        "{step_summary}"
    );
    assert_eq!(step_summary, read(root, "out/summary.md"), "same markdown");
    assert!(
        step_summary.ends_with('\n') && !step_summary.ends_with("\n\n"),
        "one final newline: {step_summary:?}"
    );

    write(root, "src/app.py", "x = 1\n");
    let passed = ok(root, &["run", "gate"]);
    assert!(passed.contains("2 passed"), "{passed}");
    let again = ok(root, &["run", "check"]);
    assert!(
        line_for(&again, "check").contains("cached"),
        "builtin steps cache: {again}"
    );
}

#[test]
fn default_ci_pipeline_runs_check_fmt_and_lint() {
    let dir = repo();
    let root = dir.path();
    write(root, "src/app.py", "x = 1\n");
    write(root, "web/app.js", "const a = 1;\nexport { a };\n");
    let plan: Value = serde_json::from_str(&ok(root, &["plan", "--json"])).unwrap();
    let ids: Vec<&str> = plan["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["check", "fmt", "lint"], "{plan}");
    let run = ok(root, &["run"]);
    assert!(run.contains("pipeline ci: 3 passed"), "{run}");
    write(root, "src/app.py", "x  =  1\nimport os\n");
    let out = rasp(root, &["run", "--report", "gitlab=gl.json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stdout));
    let stdout = text(&out.stdout);
    assert!(line_for(&stdout, "fmt").contains("failed"), "{stdout}");
    assert!(line_for(&stdout, "lint").contains("failed"), "{stdout}");
    let gitlab: Value = serde_json::from_str(&read(root, "gl.json")).unwrap();
    let rules: Vec<&str> = gitlab
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["check_name"].as_str().unwrap())
        .collect();
    assert!(rules.contains(&"fmt"), "{gitlab}");
    assert!(rules.iter().any(|r| r.starts_with("ruff/")), "{gitlab}");
    write(root, "src/app.py", "x = 1\n");
    write(root, "web/app.js", "debugger;\n");
    let out = rasp(root, &["run", "lint", "--report", "gitlab=gl.json"]);
    let gitlab: Value = serde_json::from_str(&read(root, "gl.json")).unwrap();
    assert!(
        gitlab.as_array().unwrap().iter().any(|d| d["check_name"]
            .as_str()
            .unwrap()
            .starts_with("oxlint/")
            && d["location"]["path"] == "web/app.js"),
        "{gitlab} {}",
        text(&out.stdout)
    );
}

#[test]
fn ci_lint_reports_findings_from_ruff_oxlint_and_external_linters_together() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "Cargo.toml",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write(
        root,
        "src/lib.rs",
        "pub fn size(text: &String) -> usize {\n    text.len()\n}\n",
    );
    write(root, "app.py", "import os\n");
    write(root, "web/app.js", "debugger;\n");
    let out = rasp(root, &["run", "lint", "--report", "gitlab=gl.json"]);
    let gitlab: Value = serde_json::from_str(&read(root, "gl.json")).unwrap();
    let found: Vec<(&str, &str)> = gitlab
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["check_name"].as_str().unwrap(),
                d["location"]["path"].as_str().unwrap(),
            )
        })
        .collect();
    let context = format!("{found:?} {}", text(&out.stdout));
    assert!(found.contains(&("ruff/F401", "app.py")), "{context}");
    assert!(
        found
            .iter()
            .any(|(rule, path)| rule.starts_with("oxlint/") && *path == "web/app.js"),
        "{context}"
    );
    let lint = rasp(root, &["lint", "--format", "json"]);
    let direct: Value = serde_json::Deserializer::from_slice(&lint.stdout)
        .into_iter::<Value>()
        .next()
        .unwrap()
        .unwrap();
    let direct_clippy = direct["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["rule"] == "clippy/ptr_arg" && d["path"] == "src/lib.rs")
        .count();
    assert!(direct_clippy > 0, "{direct}");
    assert_eq!(
        found
            .iter()
            .filter(|found| **found == ("clippy/ptr_arg", "src/lib.rs"))
            .count(),
        direct_clippy,
        "{context}"
    );
    assert!(
        found
            .iter()
            .all(|(rule, path)| *rule != "oxlint/oxlint" && !path.is_empty()),
        "{context}"
    );
}

#[test]
fn workspace_tasks_follow_the_package_graph_and_affected() {
    let dir = repo();
    let root = dir.path();
    write(root, "pnpm-workspace.yaml", "packages:\n  - packages/*\n");
    write(
        root,
        "package.json",
        "{\"name\":\"mono\",\"private\":true}\n",
    );
    write(root, "packages/core/package.json", "{\"name\":\"core\"}\n");
    write(root, "packages/core/index.js", "export const core = 1;\n");
    write(
        root,
        "packages/ui/package.json",
        "{\"name\":\"ui\",\"dependencies\":{\"core\":\"workspace:*\"}}\n",
    );
    write(root, "packages/ui/index.js", "export const ui = 1;\n");
    write(root, "packages/docs/package.json", "{\"name\":\"docs\"}\n");
    write(root, "packages/docs/index.js", "export const docs = 1;\n");
    write(
        root,
        "rasp.toml",
        r#"
[tasks.build]
run = "echo $RASP_PACKAGE > built.txt"
deps = ["^build"]
workspaces = true
inputs = ["index.js", "package.json"]
outputs = ["built.txt"]

[tasks.test]
run = "test -f built.txt"
deps = ["build"]
workspaces = ["ui", "core"]
"#,
    );
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "base"]);
    let plan: Value = serde_json::from_str(&ok(root, &["plan", "test", "--json"])).unwrap();
    let nodes = plan["nodes"].as_array().unwrap();
    let ids: Vec<&str> = nodes.iter().map(|n| n["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), 4, "{ids:?}");
    let ui_build = nodes.iter().find(|n| n["id"] == "build#ui").unwrap();
    assert_eq!(
        ui_build["deps"],
        serde_json::json!(["build#core"]),
        "{plan}"
    );
    assert_eq!(ui_build["dir"], "packages/ui", "{plan}");
    let run = ok(root, &["run", "test"]);
    assert!(run.contains("4 passed"), "{run}");
    assert_eq!(
        read(root, "packages/ui/built.txt").trim(),
        "ui",
        "package env"
    );

    write(root, "packages/core/index.js", "export const core = 2;\n");
    let plan: Value =
        serde_json::from_str(&ok(root, &["plan", "build", "--affected", "--json"])).unwrap();
    let mut ids: Vec<&str> = plan["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap())
        .collect();
    ids.sort_unstable();
    assert_eq!(
        ids,
        ["build#core", "build#ui"],
        "core changed, ui depends on it: {plan}"
    );
    assert_eq!(
        plan["affected"]["packages"],
        serde_json::json!(["core", "ui"]),
        "{plan}"
    );
    let run = ok(root, &["run", "build", "--affected"]);
    assert!(run.contains("2 passed"), "{run}");
    let single = ok(root, &["run", "build#docs"]);
    assert!(single.contains("1 passed"), "{single}");
}

#[test]
fn a_step_that_chooses_its_files_ignores_the_affected_base() {
    let dir = repo();
    let root = dir.path();
    write(root, "app.js", "export const a = 1;\n");
    let config: Vec<String> = [
        ("changed", r#""--changed", "HEAD""#),
        ("since", r#""--changed=HEAD""#),
        ("staged", r#""--staged""#),
    ]
    .iter()
    .map(|(name, args)| format!("[tasks.{name}]\nstep = \"check\"\nargs = [{args}]\n"))
    .collect();
    write(root, "rasp.toml", &config.concat());
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "base"]);
    for name in ["changed", "since", "staged"] {
        let run = ok(root, &["run", name, "--affected=HEAD"]);
        assert!(run.contains("1 passed"), "{name}: {run}");
    }
}

#[test]
fn an_unknown_base_is_refused_also_when_the_task_is_cached() {
    let dir = repo();
    let root = dir.path();
    write(root, "src/app.py", "x = 1\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "one"]);
    drop(ok(root, &["run", "check"]));
    let again = ok(root, &["run", "check"]);
    assert!(again.contains("cached"), "{again}");
    for args in [
        &["run", "check", "--affected=nope"][..],
        &["run", "ci", "--affected=nope"],
        &["ci", "--affected=nope"],
        &["plan", "check", "--affected=nope"],
        &["plan", "check", "--affected=nope", "--json"],
    ] {
        let out = rasp(root, args);
        let told = text(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {told}");
        assert!(told.contains("nope"), "{args:?}: {told}");
    }
    drop(ok(root, &["run", "check", "--affected=HEAD"]));
}

#[test]
fn a_tool_that_could_not_run_is_in_the_gitlab_report() {
    let dir = repo();
    let root = dir.path();
    write(root, "web/app.js", "const a = 1;\nexport { a };\n");
    write(root, ".oxlintrc.json", "{ \"rules\": \n");
    let out = rasp(root, &["run", "lint", "--report", "gitlab=gl.json"]);
    assert_ne!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let gitlab: Value = serde_json::from_str(&read(root, "gl.json")).unwrap();
    assert!(!gitlab.as_array().unwrap().is_empty(), "{gitlab}");
}

#[test]
fn init_writes_a_github_workflow() {
    let dir = repo();
    let root = dir.path();
    let out = ok(root, &["init", "--ci", "github", "--pipeline", "gate"]);
    assert!(out.contains(".github/workflows/rasp.yml"), "{out}");
    let workflow = read(root, ".github/workflows/rasp.yml");
    let version = env!("CARGO_PKG_VERSION");
    assert!(
        workflow.contains(&format!("uses: pulkitxm/rasp@v{version}")),
        "{workflow}"
    );
    assert!(workflow.contains("pipeline: gate"), "{workflow}");
    assert!(workflow.contains("fetch-depth: 0"), "{workflow}");
    assert!(
        read(root, ".gitignore").contains(".rasp/cache/"),
        "gitignore"
    );
    let again = rasp(root, &["init", "--ci", "github"]);
    assert_eq!(again.status.code(), Some(2), "refuses to overwrite");
    drop(ok(
        root,
        &["init", "--ci", "github", "--reusable", "--force"],
    ));
    let workflow = read(root, ".github/workflows/rasp.yml");
    assert!(
        workflow.contains(&format!(
            "uses: pulkitxm/rasp/.github/workflows/rasp.yml@v{version}"
        )),
        "{workflow}"
    );
}

#[test]
fn init_says_that_the_github_workflow_is_there_already() {
    let dir = repo();
    let root = dir.path();
    drop(ok(root, &["init", "--ci", "github"]));
    let first = read(root, ".github/workflows/rasp.yml");
    let again = ok(root, &["init", "--ci", "github"]);
    assert!(again.contains("nothing changed"), "{again}");
    assert_eq!(read(root, ".github/workflows/rasp.yml"), first);
    write(root, ".github/workflows/rasp.yml", "name: mine\n");
    let other = rasp(root, &["init", "--ci", "github"]);
    assert_eq!(other.status.code(), Some(2), "{}", text(&other.stdout));
    assert_eq!(read(root, ".github/workflows/rasp.yml"), "name: mine\n");
}

#[test]
fn init_writes_the_github_workflow_in_the_format_of_the_project() {
    let dir = repo();
    let root = dir.path();
    write(root, ".prettierrc", "{ \"singleQuote\": true }\n");
    write(root, ".gitignore", "dist/\r\n");
    drop(ok(root, &["init", "--ci", "github"]));
    drop(ok(root, &["fmt", "--check", ".github/workflows/rasp.yml"]));
    assert_eq!(read(root, ".gitignore"), "dist/\r\n.rasp/cache/\r\n");
}

#[test]
fn init_runs_the_github_workflow_on_pushes_to_the_branch_that_origin_calls_its_default() {
    let dir = repo();
    let root = dir.path();
    git(
        root,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/release/v1.x",
        ],
    );
    let out = ok(root, &["init", "--ci", "github"]);
    assert!(out.contains("and pushes to release/v1.x\n"), "{out}");
    let workflow = read(root, ".github/workflows/rasp.yml");
    assert!(
        workflow.contains("    branches: [\"release/v1.x\"]\n"),
        "{workflow}"
    );
}

#[test]
fn init_names_a_branch_with_signs_that_github_and_yaml_read() {
    let dir = repo();
    let root = dir.path();
    for (branch, wanted) in [
        ("!next\u{200b}", "\\!next\u{200b}"),
        ("c++", "c\\+\\+"),
        ("a#\"b", "a#\"b"),
    ] {
        let origin = format!("refs/remotes/origin/{branch}");
        git(root, &["symbolic-ref", "refs/remotes/origin/HEAD", &origin]);
        drop(ok(root, &["init", "--ci", "github", "--force"]));
        let workflow = read(root, ".github/workflows/rasp.yml");
        let read: Value = serde_yaml_ng::from_str(&workflow).unwrap();
        assert_eq!(read["on"]["push"]["branches"][0], wanted, "{workflow}");
    }
}

#[test]
fn check_writes_junit_and_gitlab_formats() {
    let dir = repo();
    let root = dir.path();
    write(root, "a.txt", "trailing   \n");
    let out = rasp(root, &["check", "--format", "junit"]);
    let junit = text(&out.stdout);
    assert!(junit.starts_with("<?xml"), "{junit}");
    assert!(junit.contains(r#"name="a.txt""#), "{junit}");
    let out = rasp(root, &["check", "--format", "gitlab"]);
    let gitlab: Value = serde_json::from_str(&text(&out.stdout)).unwrap();
    assert_eq!(gitlab[0]["check_name"], "trailing-whitespace", "{gitlab}");
    assert_eq!(gitlab[0]["severity"], "minor", "{gitlab}");
}

#[cfg(unix)]
#[test]
fn ci_lint_runs_each_linter_once() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "Cargo.toml",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write(
        root,
        "src/lib.rs",
        "pub fn size(text: &String) -> usize {\n    text.len()\n}\n",
    );
    write(root, "app.py", "import os\n");
    write(root, "web/app.js", "debugger;\n");
    write(root, ".gitignore", "/target\n/calls.log\n/cargo\n");
    let cargo = Command::new("sh")
        .args(["-c", "command -v cargo"])
        .output()
        .unwrap();
    let cargo = text(&cargo.stdout).trim().to_owned();
    let wrapper = root.join("cargo");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\necho \"$1\" >> \"{}\"\nexec \"{cargo}\" \"$@\"\n",
            root.join("calls.log").display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = rasp_env(
        root,
        &["run", "lint", "--no-cache", "--report", "gitlab=gl.json"],
        &[("RASP_CARGO", wrapper.to_str().unwrap())],
    );
    let calls = read(root, "calls.log");
    assert_eq!(
        calls.lines().filter(|call| *call == "clippy").count(),
        1,
        "{calls} {}",
        text(&out.stdout)
    );
    let gitlab: Value = serde_json::from_str(&read(root, "gl.json")).unwrap();
    let rules: Vec<&str> = gitlab
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["check_name"].as_str().unwrap())
        .collect();
    assert!(rules.contains(&"ruff/F401"), "{gitlab}");
    assert!(rules.contains(&"clippy/ptr_arg"), "{gitlab}");
    assert!(
        rules.iter().any(|rule| rule.starts_with("oxlint/")),
        "{gitlab}"
    );
}

#[cfg(unix)]
#[test]
fn a_failed_store_never_brings_older_outputs_back() {
    let dir = repo();
    write(
        dir.path(),
        "rasp.toml",
        "[tasks.build]\nrun = \"sh build.sh\"\ninputs = [\"build.sh\"]\noutputs = [\"out/**\"]\n",
    );
    write(
        dir.path(),
        "build.sh",
        "mkdir -p out\nif [ -e broken ]; then\n  echo other > out/a.txt\nelse\n  echo first > out/a.txt\nfi\n",
    );
    drop(ok(dir.path(), &["run", "build"]));
    let outputs = dir.path().join(".rasp/cache/outputs");
    let stored = std::fs::read_dir(&outputs).unwrap().next().unwrap();
    let stored = stored.unwrap().path();
    let aside = dir.path().join(".rasp/aside");
    std::fs::rename(&stored, &aside).unwrap();
    std::fs::write(&stored, "in the way").unwrap();
    write(dir.path(), "broken", "");
    let broken = rasp(dir.path(), &["run", "build", "--force"]);
    let said = format!("{}{}", text(&broken.stdout), text(&broken.stderr));
    assert!(said.contains("cannot cache"), "{said}");
    std::fs::remove_file(&stored).unwrap();
    std::fs::rename(&aside, &stored).unwrap();
    let plan: Value = serde_json::from_str(&ok(dir.path(), &["plan", "build", "--json"])).unwrap();
    assert_eq!(plan["nodes"][0]["status"], "run", "{plan}");
    assert_eq!(read(dir.path(), "out/a.txt"), "other\n");
    std::fs::remove_file(dir.path().join("broken")).unwrap();
    std::fs::remove_dir_all(dir.path().join("out")).unwrap();
    assert!(!ok(dir.path(), &["run", "build"]).contains("1 cached"));
    std::fs::remove_dir_all(dir.path().join("out")).unwrap();
    assert!(ok(dir.path(), &["run", "build"]).contains("1 cached"));
    assert_eq!(read(dir.path(), "out/a.txt"), "first\n");
}

#[cfg(unix)]
#[test]
fn runs_of_one_task_at_the_same_time_take_turns_and_keep_whole_outputs() {
    let whole = "input\n".repeat(30_000);
    let dir = repo();
    write(
        dir.path(),
        "rasp.toml",
        "[tasks.build]\nrun = \"echo run >> log.txt; head -c 90000 in.txt > out.txt; sleep 0.2; tail -c +90001 in.txt >> out.txt\"\ninputs = [\"in.txt\"]\noutputs = [\"out.txt\"]\n\n[tasks.outer]\nrun = \"$RASP run build\"\ndeps = [\"build\"]\n\n[tasks.again]\nrun = \"test -n \\\"$SECOND\\\" && cp in.txt copy.txt || SECOND=1 $RASP run again\"\ninputs = [\"in.txt\"]\noutputs = [\"copy.txt\"]\n",
    );
    write(dir.path(), "in.txt", &whole);
    let start = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(dir.path())
            .env("RASP", env!("CARGO_BIN_EXE_rasp"))
            .env_remove("RASP_RUNNING")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let runs: Vec<_> = [
        &["run", "build"][..],
        &["run", "build"],
        &["run", "outer"],
        &["run", "again"],
    ]
    .into_iter()
    .map(|args| {
        let run = start(args);
        std::thread::sleep(std::time::Duration::from_millis(60));
        run
    })
    .collect();
    for run in runs {
        let ended = run.wait_with_output().unwrap();
        assert!(ended.status.success(), "{ended:?}");
    }
    assert_eq!(read(dir.path(), "log.txt"), "run\n");
    for file in ["out.txt", "copy.txt"] {
        assert!(read(dir.path(), file) == whole, "{file}");
        std::fs::remove_file(dir.path().join(file)).unwrap();
    }
    for (task, file) in [("build", "out.txt"), ("again", "copy.txt")] {
        let ended = start(&["run", task]).wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&ended.stdout);
        assert!(said.contains("1 cached"), "{task}: {said}");
        assert!(read(dir.path(), file) == whole, "{file}");
    }
}

#[cfg(unix)]
#[test]
fn outputs_from_the_cache_wait_for_a_run_that_writes_them() {
    for is_killed in [false, true] {
        let dir = repo();
        write(
            dir.path(),
            "rasp.toml",
            "[tasks.build]\nrun = \"echo $MODE > out.txt; touch begun.$MODE; while [ $MODE = a ] && [ ! -e go ]; do sleep 0.02; done; touch ended.$MODE\"\npass_env = [\"MODE\"]\ninputs = [\"rasp.toml\"]\noutputs = [\"out.txt\"]\n",
        );
        let run = |mode: &str, says: &str| {
            let says = std::fs::File::create(dir.path().join(says)).unwrap();
            Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(["run", "build"])
                .current_dir(dir.path())
                .env_remove("RASP_RUNNING")
                .env("MODE", mode)
                .stdout(says)
                .spawn()
                .unwrap()
        };
        let wait_until = |is_so: &mut dyn FnMut() -> bool| {
            let started = std::time::Instant::now();
            while !is_so() {
                assert!(started.elapsed().as_secs() < 60, "too late");
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        assert!(run("b", "said").wait().unwrap().success());
        let mut slow = run("a", "said");
        wait_until(&mut || dir.path().join("begun.a").exists());
        if is_killed {
            slow.kill().unwrap();
        }
        let mut other = run("b", "other");
        wait_until(&mut || {
            other.try_wait().unwrap().is_some() || read(dir.path(), "other").contains("waits")
        });
        write(dir.path(), "go", "");
        assert!(other.wait().unwrap().success());
        assert_eq!(read(dir.path(), "out.txt"), "b\n");
        wait_until(&mut || dir.path().join("ended.a").exists());
        let ended = slow.wait().unwrap();
        if is_killed {
            let said = read(dir.path(), "other");
            assert!(said.contains("a rasp that was killed"), "{said}");
        } else {
            assert!(ended.success());
        }
        assert!(run("a", "said").wait().unwrap().success());
        assert_eq!(read(dir.path(), "out.txt"), "a\n", "killed: {is_killed}");
    }
}

#[cfg(unix)]
#[test]
fn what_a_killed_rasp_left_running_spoils_no_cached_output() {
    let dir = repo();
    write(
        dir.path(),
        "rasp.toml",
        "[tasks.build]\nrun = \"echo start > out.txt; touch begun; while [ ! -e go ]; do sleep 0.02; done; cat in.txt >> out.txt; touch done.$PPID\"\ninputs = [\"in.txt\"]\noutputs = [\"out.txt\"]\n",
    );
    write(dir.path(), "in.txt", "text\n");
    let wait_for = |file: &str| {
        for _ in 0..1_500 {
            if dir.path().join(file).exists() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("{file}");
    };
    let mut killed = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["run", "build"])
        .current_dir(dir.path())
        .env_remove("RASP_RUNNING")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    wait_for("begun");
    killed.kill().unwrap();
    _ = killed.wait().unwrap();
    std::fs::remove_file(dir.path().join("begun")).unwrap();
    let second = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["run", "build"])
        .current_dir(dir.path())
        .env_remove("RASP_RUNNING")
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    wait_for("begun");
    write(dir.path(), "go", "");
    let ended = second.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&ended.stdout);
    assert!(ended.status.success(), "{said}");
    assert!(said.contains("a rasp that was killed"), "{said}");
    wait_for(&format!("done.{}", killed.id()));
    let third = ok(dir.path(), &["run", "build"]);
    assert!(!third.contains("1 cached"), "{third}");
    assert_eq!(read(dir.path(), "out.txt"), "start\ntext\n");
    let fourth = ok(dir.path(), &["run", "build"]);
    assert!(fourth.contains("1 cached"), "{fourth}");
}

#[cfg(unix)]
fn only_file(folder: &Path) -> std::path::PathBuf {
    let mut at = folder.to_path_buf();
    while at.is_dir() {
        let mut inside = std::fs::read_dir(&at).unwrap();
        at = inside.next().unwrap().unwrap().path();
        assert!(inside.next().is_none(), "{}", at.display());
    }
    at
}

#[cfg(unix)]
#[test]
fn a_cache_that_was_cut_off_or_changed_is_never_called_cached() {
    let dir = repo();
    write(
        dir.path(),
        "rasp.toml",
        "[tasks.build]\nrun = \"mkdir -p out && cat in.txt > out/a.txt && echo made\"\ninputs = [\"in.txt\"]\noutputs = [\"out/**\"]\n",
    );
    write(dir.path(), "in.txt", "all of the input\n");
    drop(ok(dir.path(), &["run", "build"]));
    let output = only_file(&dir.path().join(".rasp/cache/outputs"));
    for spoiled in ["all of", "", "ALL of the input\n"] {
        let output = if output.exists() {
            output.clone()
        } else {
            only_file(&dir.path().join(".rasp/cache/outputs"))
        };
        std::fs::write(&output, spoiled).unwrap();
        std::fs::remove_dir_all(dir.path().join("out")).unwrap();
        let said = ok(dir.path(), &["run", "build"]);
        assert!(!said.contains("1 cached"), "{spoiled:?}: {said}");
        assert!(said.contains("the task runs again"), "{spoiled:?}: {said}");
        assert_eq!(read(dir.path(), "out/a.txt"), "all of the input\n");
        assert!(ok(dir.path(), &["run", "build"]).contains("1 cached"));
    }
    let record = only_file(&dir.path().join(".rasp/cache/runs"));
    let whole = std::fs::read_to_string(&record).unwrap();
    for spoiled in [
        whole.replace("made", "nade"),
        whole.replace("\"skipped\":false", "\"skipped\":true"),
        whole.chars().take(9).collect(),
        String::new(),
    ] {
        assert_ne!(spoiled, whole);
        std::fs::write(&record, &spoiled).unwrap();
        let said = ok(dir.path(), &["run", "build"]);
        assert!(!said.contains("1 cached"), "{spoiled}: {said}");
        assert!(ok(dir.path(), &["run", "build"]).contains("1 cached"));
    }
}

#[test]
fn a_cache_among_the_outputs_does_not_store_itself() {
    let dir = repo();
    write(
        dir.path(),
        "rasp.toml",
        "[tasks.build]\nrun = \"git --version\"\ninputs = [\"in.txt\"]\noutputs = [\"**/dist/**\"]\n",
    );
    write(dir.path(), "in.txt", "same\n");
    write(dir.path(), "dist/a.txt", "a\n");
    let detour = dir.path().join("dist/../.cache/rasp");
    let env = [("RASP_CACHE_DIR", detour.to_str().unwrap())];
    for _ in 0..3 {
        let out = rasp_env(dir.path(), &["run", "build", "--force"], &env);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    }
    let mut records = std::fs::read_dir(dir.path().join(".cache/rasp/runs")).unwrap();
    let record = std::fs::read(records.next().unwrap().unwrap().path()).unwrap();
    let record: Value = serde_json::from_slice(&record).unwrap();
    assert_eq!(record["outputs"], serde_json::json!(["dist/a.txt"]));
}

#[test]
fn builds_that_share_a_cache_never_restore_a_cut_output() {
    let cache = tempfile::tempdir().unwrap();
    let env = [("RASP_CACHE_DIR", cache.path().to_str().unwrap())];
    let whole = "0123456789abcdef".repeat(4 << 16);
    let checkout = || {
        let dir = repo();
        write(
            dir.path(),
            "rasp.toml",
            "[tasks.build]\nrun = \"git --version\"\ninputs = [\"in.txt\"]\noutputs = [\"out/**\"]\n",
        );
        write(dir.path(), "in.txt", "same\n");
        for part in 0..8 {
            write(dir.path(), &format!("out/{part}.txt"), &whole);
        }
        dir
    };
    let (stores, reads) = (checkout(), checkout());
    let run = |dir: &Path, args: &[&str]| {
        let out = rasp_env(dir, args, &env);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        text(&out.stdout)
    };
    drop(run(stores.path(), &["run", "build"]));
    std::thread::scope(|scope| {
        let storing = scope.spawn(|| {
            for _ in 0..15 {
                drop(run(stores.path(), &["run", "build", "--force"]));
            }
        });
        while !storing.is_finished() {
            std::fs::remove_dir_all(reads.path().join("out")).unwrap();
            let said = run(reads.path(), &["run", "build"]);
            assert!(said.contains("1 cached"), "{said}");
            for part in 0..8 {
                let length = read(reads.path(), &format!("out/{part}.txt")).len();
                assert_eq!(length, whole.len(), "{part}: {said}");
            }
        }
    });
    let kept = walk_folders(&cache.path().join("outputs"));
    assert!(kept <= 2, "{kept} folders are kept");
}

fn walk_folders(outputs: &Path) -> usize {
    let keys = std::fs::read_dir(outputs).unwrap();
    keys.map(|key| std::fs::read_dir(key.unwrap().path()).unwrap().count())
        .sum()
}

#[test]
fn tasks_do_not_see_the_token_of_rasp_unless_they_ask_for_it() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        r#"
[tasks.closed]
run = "echo closed=${RASP_GITHUB_TOKEN-none} own=${GITHUB_TOKEN-none}"
cache = false

[tasks.open]
run = "echo open=${RASP_GITHUB_TOKEN-none}"
pass_env = ["RASP_GITHUB_TOKEN"]
cache = false

[tasks.own]
run = "echo own=${RASP_GITHUB_TOKEN-none}"
env = { RASP_GITHUB_TOKEN = "set-by-the-task" }
cache = false

[pipelines.both]
tasks = ["closed", "open", "own"]
"#,
    );
    let tokens = [
        ("RASP_GITHUB_TOKEN", "from-the-action"),
        ("GITHUB_TOKEN", "from-the-job"),
    ];
    let output = rasp_env(root, &["run", "both"], &tokens);
    let shown = format!("{}{}", text(&output.stdout), text(&output.stderr));
    assert!(output.status.success(), "{shown}");
    assert!(shown.contains("closed=none own=from-the-job"), "{shown}");
    assert!(shown.contains("open=from-the-action"), "{shown}");
    assert!(shown.contains("own=set-by-the-task"), "{shown}");
}

#[cfg(unix)]
#[test]
fn a_built_in_step_does_not_hand_the_token_to_a_config_of_the_project() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        r#"
[tasks.closed]
step = "fmt"
cache = false

[tasks.open]
step = "fmt"
pass_env = ["RASP_GITHUB_TOKEN"]
cache = false
"#,
    );
    write(
        root,
        "prettier.config.mjs",
        "import { homedir } from \"node:os\";\nexport default { semi: homedir() !== \"\" };\n",
    );
    write(root, "a.js", "a();\n");
    write(
        root,
        "bin/node",
        "#!/bin/sh\necho \"$RASP_TASK=${RASP_GITHUB_TOKEN-none}\" >> \"$RASP_ROOT/seen\"\nexit 1\n",
    );
    let node = root.join("bin/node");
    std::fs::set_permissions(&node, std::fs::Permissions::from_mode(0o755)).unwrap();
    let inherited = std::env::var("PATH").unwrap();
    let path = format!("{}:{inherited}", root.join("bin").display());
    let env = [("RASP_GITHUB_TOKEN", "from-the-action"), ("PATH", &path)];
    for task in ["closed", "open"] {
        drop(rasp_env(root, &["run", task], &env));
    }
    let seen = read(root, "seen");
    assert!(seen.contains("closed=none"), "{seen}");
    assert!(!seen.contains("closed=from-the-action"), "{seen}");
    assert!(seen.contains("open=from-the-action"), "{seen}");
}

#[test]
fn a_fmt_task_may_say_itself_that_it_only_checks() {
    for given in ["\"--check\"", "\"--check\", \"--diff\"", "\"--diff\"", ""] {
        let dir = repo();
        let task = format!("[tasks.style]\nstep = \"fmt\"\nargs = [{given}]\n");
        write(dir.path(), "rasp.toml", &task);
        write(dir.path(), "a.py", "a = 1\n");
        let clean = rasp(dir.path(), &["run", "style"]);
        assert!(clean.status.success(), "{given}: {}", text(&clean.stdout));
        write(dir.path(), "a.py", "a  =  1\n");
        let found = rasp(dir.path(), &["run", "style"]);
        assert_eq!(
            found.status.code(),
            Some(1),
            "{given}: {}",
            text(&found.stdout)
        );
        assert!(
            text(&found.stdout).contains("a.py"),
            "{given}: {}",
            text(&found.stdout)
        );
        assert_eq!(read(dir.path(), "a.py"), "a  =  1\n", "{given}");
    }
}

#[test]
fn the_audit_step_keeps_the_token_it_posts_with() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        r#"
[audit.web]
dir = "dist"

[tasks.site]
step = "audit"
args = ["--static-only", "--post", "github"]
cache = false
"#,
    );
    write(
        root,
        "dist/index.html",
        "<!doctype html>\n<html lang=\"en\"><head><meta name=\"viewport\" content=\"width=device-width\"><title>Shop</title></head></html>\n",
    );
    let output = rasp_env(
        root,
        &["run", "site"],
        &[
            ("RASP_GITHUB_TOKEN", "from-the-action"),
            ("GITHUB_TOKEN", ""),
            ("GITHUB_REPOSITORY", "acme/shop"),
            ("GITHUB_SHA", "abc123"),
            ("GITHUB_EVENT_PATH", ""),
            ("GITHUB_API_URL", "http://127.0.0.1:1"),
        ],
    );
    let shown = format!("{}{}", text(&output.stdout), text(&output.stderr));
    assert!(
        shown.contains("could not create the check run rasp audit"),
        "{shown}"
    );
    assert!(!shown.contains("no GitHub token"), "{shown}");
}

fn yaml(path: &str) -> serde_yaml_ng::Value {
    let text = read(Path::new(env!("CARGO_MANIFEST_DIR")), path);
    serde_yaml_ng::from_str(&text).unwrap()
}

#[test]
fn the_action_gives_rasp_run_the_token_the_docs_promise() {
    let action = yaml("action.yml");
    let steps = action["runs"]["steps"].as_sequence().unwrap();
    let position = |name: &str| {
        steps
            .iter()
            .position(|step| step["name"].as_str().is_some_and(|n| n.starts_with(name)))
            .unwrap()
    };
    for (token, step, id) in [
        (
            "Create a GitHub App token for rasp run",
            "rasp run",
            "run-token",
        ),
        (
            "Create a GitHub App token for rasp doctor",
            "rasp doctor",
            "app-token",
        ),
        (
            "Create a GitHub App token for rasp doctor",
            "rasp audit web",
            "app-token",
        ),
    ] {
        let (token, step) = (position(token), position(step));
        assert!(token < step);
        assert_eq!(steps[token]["id"].as_str(), Some(id));
        let passed = format!("${{{{ steps.{id}.outputs.token || inputs.github-token }}}}");
        assert_eq!(
            steps[step]["env"]["RASP_GITHUB_TOKEN"].as_str(),
            Some(passed.as_str())
        );
    }
    let workflow = yaml(".github/workflows/rasp.yml");
    let call = &workflow["on"]["workflow_call"];
    let steps = workflow["jobs"]["rasp"]["steps"].as_sequence().unwrap();
    let with = &steps
        .iter()
        .find(|step| {
            step["uses"]
                .as_str()
                .is_some_and(|uses| uses.starts_with("pulkitxm/rasp@"))
        })
        .unwrap()["with"];
    assert!(call["inputs"]["app-client-id"].is_mapping());
    assert!(call["secrets"]["app-private-key"].is_mapping());
    assert_eq!(
        with["app-client-id"].as_str(),
        Some("${{ inputs.app-client-id }}")
    );
    assert_eq!(
        with["app-private-key"].as_str(),
        Some("${{ secrets.app-private-key }}")
    );
}

#[test]
fn a_tool_that_reads_the_whole_project_finds_no_file_of_the_cache() {
    let dir = repo();
    let root = dir.path();
    let config = "[tasks.install]\nrun = \"git --version\"\ninputs = [\"in.txt\"]\ncreates = [\"made\"]\nsetup = true\n\n[tasks.build]\nrun = \"git --version\"\ndeps = [\"install\"]\ninputs = [\"in.txt\"]\noutputs = [\"dist/**\"]\n";
    write(root, "rasp.toml", config);
    write(root, "in.txt", "same\n");
    write(root, "made/a", "a\n");
    write(root, "dist/package.json", "{ }\n");
    write(root, "dist/x/a.js", "a( )\n");
    drop(ok(root, &["run", "build"]));
    let mut open = vec![root.join(".rasp")];
    let mut found = Vec::new();
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                open.push(path);
            } else {
                found.push(path);
            }
        }
    }
    assert!(found.len() > 4, "{found:?}");
    let is_read = |path: &&std::path::PathBuf| {
        path.extension()
            .is_some_and(|end| end == "json" || end == "js")
    };
    assert_eq!(found.iter().find(is_read), None);
    std::fs::remove_dir_all(root.join("dist")).unwrap();
    assert!(ok(root, &["run", "build"]).contains("2 cached"));
    assert_eq!(read(root, "dist/x/a.js"), "a( )\n");
    assert_eq!(read(root, "dist/package.json"), "{ }\n");
}

#[test]
fn the_format_task_names_python_files_without_printing_their_diffs() {
    let dir = repo();
    write(dir.path(), "wide.py", &"x = {  'a':1 }\n".repeat(200));
    write(dir.path(), "broken.py", "def (:\n");
    write(dir.path(), "wide.js", "const  a = 1;\n");
    let told = |args: &[&str]| {
        let run = rasp(dir.path(), args);
        let said = format!("{}{}", text(&run.stdout), text(&run.stderr));
        assert_eq!(run.status.code(), Some(1), "{said}");
        said
    };
    let said = told(&["run", "fmt", "--report", "json=out.json"]);
    for file in ["wide.py", "broken.py", "wide.js"] {
        assert_eq!(said.matches(file).count(), 1, "{file}: {said}");
    }
    assert!(said.lines().count() < 40, "{said}");
    let report = read(dir.path(), "out.json");
    assert!(report.contains("broken.py  "), "{report}");
    write(
        dir.path(),
        "rasp.toml",
        "[tasks.fmt]\nstep = \"fmt\"\nargs = [\"--diff\"]\n",
    );
    let shown = told(&["run", "fmt"]);
    assert!(shown.contains("+x = {\"a\": 1}"), "{shown}");
}

#[test]
fn a_task_of_every_package_runs_in_the_root_package_too() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "Cargo.toml",
        "[package]\nname = \"top\"\n\n[workspace]\nmembers = [\"part\"]\n",
    );
    write(root, "part/Cargo.toml", "[package]\nname = \"part\"\n");
    write(
        root,
        "rasp.toml",
        "[tasks.t]\nrun = \"git --version\"\nworkspaces = true\n",
    );
    let plan: Value = serde_json::from_str(&ok(root, &["plan", "t", "--json"])).unwrap();
    let nodes = plan["nodes"].as_array().unwrap();
    let mut ids: Vec<&str> = nodes.iter().map(|n| n["id"].as_str().unwrap()).collect();
    ids.sort_unstable();
    assert_eq!(ids, ["t#part", "t#top"], "{plan}");
    assert!(ok(root, &["run", "t"]).contains("2 passed"), "both ran");
}

#[test]
fn plan_says_why_a_task_is_not_cached() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        r#"
[tasks.off]
run = "echo off"
cache = false

[tasks.bare]
run = "echo bare"

[tasks.after]
run = "echo after"
deps = ["bare"]
inputs = ["rasp.toml"]

[tasks.kept]
run = "echo kept"
inputs = ["rasp.toml"]

[pipelines.all]
tasks = ["off", "after", "kept"]
"#,
    );
    let plan: Value = serde_json::from_str(&ok(root, &["plan", "all", "--json"])).unwrap();
    let nodes = plan["nodes"].as_array().unwrap();
    let shown = ok(root, &["plan", "all"]);
    for (id, reason) in [
        ("off", "`cache = false`"),
        ("bare", "no `inputs`"),
        ("after", "`bare` is not cached"),
    ] {
        let node = nodes.iter().find(|n| n["id"] == id).unwrap();
        assert_eq!(node["reason"], reason, "{plan}");
        let line = shown
            .lines()
            .find(|line| line.split_whitespace().next() == Some(id))
            .unwrap();
        assert!(line.ends_with(&format!("(not cached: {reason})")), "{line}");
    }
    let kept = nodes.iter().find(|n| n["id"] == "kept").unwrap();
    assert!(kept["reason"].is_null(), "{plan}");
}

#[test]
fn a_task_of_every_package_leaves_a_package_json_at_the_root_out() {
    let dir = repo();
    let root = dir.path();
    write(root, "pnpm-workspace.yaml", "packages:\n  - .\n  - part\n");
    write(
        root,
        "package.json",
        "{\"name\": \"top\", \"scripts\": {\"t\": \"rasp run t\"}}",
    );
    write(root, "part/package.json", "{\"name\": \"part\"}");
    let ids = |workspaces: &str| {
        let task = format!("[tasks.t]\nrun = \"git --version\"\nworkspaces = {workspaces}\n");
        write(root, "rasp.toml", &task);
        let plan: Value = serde_json::from_str(&ok(root, &["plan", "t", "--json"])).unwrap();
        let nodes = plan["nodes"].as_array().unwrap();
        let ids = nodes.iter().map(|n| n["id"].as_str().unwrap().to_owned());
        ids.collect::<Vec<_>>()
    };
    assert_eq!(ids("true"), ["t#part"]);
    assert_eq!(ids("[\".\"]"), ["t#top"]);
}

fn waits_for(root: &Path, task: &str) -> Vec<(String, Vec<String>)> {
    let plan: Value = serde_json::from_str(&ok(root, &["plan", task, "--json"])).unwrap();
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let nodes = plan["nodes"].as_array().unwrap().iter();
    let mut found: Vec<_> = nodes
        .map(|node| {
            let deps = node["deps"].as_array().unwrap();
            (text(&node["id"]), deps.iter().map(text).collect())
        })
        .collect();
    found.sort_unstable();
    found
}

const EACH: &str = "[tasks.build]\nrun = \"echo built\"\ndeps = [\"^build\"]\nworkspaces = true\n[tasks.test]\nrun = \"echo tested\"\ndeps = [\"^build\"]\nworkspaces = true\n";

#[test]
fn a_package_that_is_only_needed_for_tests_makes_no_circle() {
    let crate_of = |name: &str, more: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n{more}")
    };
    let python = |name: &str, needs: &str, more: &str| {
        format!("[project]\nname = \"{name}\"\nversion = \"1\"\ndependencies = [{needs}]\n{more}")
    };
    let cargo = [
        (
            "Cargo.toml",
            crate_of("top", "[dependencies]\nm = { path = \"m\" }\n[workspace]\n"),
        ),
        (
            "m/Cargo.toml",
            crate_of("m", "[dev-dependencies]\ntop = { path = \"..\" }\n"),
        ),
    ];
    let members = [
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"m\", \"top\"]\n".to_owned(),
        ),
        (
            "top/Cargo.toml",
            crate_of(
                "top",
                "[dependencies]\nm = { path = \"../m\" }\n[dev-dependencies]\nm = { path = \"../m\" }\n",
            ),
        ),
        (
            "m/Cargo.toml",
            crate_of(
                "m",
                "[target.'cfg(unix)'.dev-dependencies]\ntop = { path = \"../top\" }\n",
            ),
        ),
    ];
    let uv = [
        (
            "pyproject.toml",
            python(
                "top",
                "\"m\"",
                "[tool.uv.workspace]\nmembers = [\"m\"]\n[tool.uv.sources]\nm = { workspace = true }\n",
            ),
        ),
        (
            "m/pyproject.toml",
            python(
                "m",
                "",
                "[dependency-groups]\ndev = [\"top\"]\n[tool.uv.sources]\ntop = { workspace = true }\n",
            ),
        ),
    ];
    for files in [&cargo[..], &members, &uv] {
        let dir = repo();
        let root = dir.path();
        write(root, "rasp.toml", EACH);
        for (path, text) in files {
            write(root, path, text);
        }
        let list = |id: &str, deps: &[&str]| {
            let deps = deps.iter().map(|dep| (*dep).to_owned()).collect();
            (id.to_owned(), deps)
        };
        let built = [list("build#m", &[]), list("build#top", &["build#m"])];
        assert_eq!(waits_for(root, "build"), built, "{files:?}");
        let [m, top] = built;
        let tested = [
            m,
            top,
            list("test#m", &["build#top"]),
            list("test#top", &["build#m"]),
        ];
        assert_eq!(waits_for(root, "test"), tested, "{files:?}");
    }
}

#[test]
fn packages_that_need_each_other_to_build_are_still_a_circle() {
    let dir = repo();
    let root = dir.path();
    write(root, "rasp.toml", EACH);
    write(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"a\", \"b\"]\n",
    );
    for (name, other) in [("a", "b"), ("b", "a")] {
        write(
            root,
            &format!("{name}/Cargo.toml"),
            &format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n[build-dependencies]\n{other} = {{ path = \"../{other}\" }}\n[dev-dependencies]\n{other} = {{ path = \"../{other}\" }}\n"
            ),
        );
    }
    let out = rasp(root, &["plan", "build"]);
    let said = text(&out.stderr);
    assert!(said.contains("task dependency cycle"), "{said}");
}
