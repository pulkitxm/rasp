use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn rasp(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR")
        .output()
        .unwrap()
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

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target);
        } else {
            let _ = std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn project(folder: &str) -> tempfile::TempDir {
    let dir = tempfile::Builder::new()
        .prefix("ci import ")
        .tempdir()
        .unwrap();
    let out = Command::new("git")
        .args(["init", "-q", "-b", "main", folder])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "git init: {}", text(&out.stderr));
    dir
}

fn every_file(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() && !path.ends_with(".git") {
            files.extend(every_file(&path));
        } else if path.is_file() && !path.ends_with("rasp.toml") {
            files.push((path.clone(), std::fs::read(&path).unwrap()));
        }
    }
    files.sort();
    files
}

fn without_the_time(output: &str) -> String {
    let last = output.trim_end().lines().last().unwrap_or_default();
    assert!(last.starts_with("Imported "), "{output}");
    output.replace(&format!("{last}\n"), "")
}

fn golden(name: &str) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/ci")
        .join(name);
    let dir = project(".");
    let root = dir.path();
    copy(&fixture.join("files"), root);
    let before = every_file(root);

    let dry = ok(root, &["ci", "import", "--dry-run"]);
    assert!(
        !root.join("rasp.toml").exists(),
        "--dry-run wrote rasp.toml"
    );
    let output = without_the_time(&ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    if std::env::var_os("RASP_UPDATE_CI").is_some() {
        std::fs::write(fixture.join("output.txt"), &output).unwrap();
        std::fs::write(fixture.join("imported.toml"), &config).unwrap();
    }
    let expected = |file: &str| read(&fixture, file).replace("\r\n", "\n");
    assert_eq!(config, expected("imported.toml"), "rasp.toml of {name}");
    assert_eq!(output, expected("output.txt"), "output of {name}");
    for line in config.lines().filter(|line| !line.is_empty()) {
        assert!(dry.contains(&format!("+{line}\n")), "the diff lacks {line}");
    }
    assert_eq!(before, every_file(root), "{name}: a source file changed");

    let plan = ok(root, &["plan"]);
    assert!(plan.contains("pipeline ci"), "{plan}");
    drop(ok(root, &["ci", "import"]));
    assert_eq!(
        config,
        read(root, "rasp.toml"),
        "a second import changed it"
    );
    drop(ok(root, &["fmt", "--check", "rasp.toml"]));
}

#[test]
fn imports_github_workflows() {
    golden("github");
}

#[test]
fn imports_gitlab_ci() {
    golden("gitlab");
}

#[test]
fn imports_makefile_targets() {
    golden("make");
}

#[test]
fn imports_just_recipes() {
    golden("just");
}

#[test]
fn imports_taskfile_tasks() {
    golden("taskfile");
}

#[test]
fn imports_package_json_scripts() {
    golden("npm");
}

const WORKFLOW: &str = "on: [push]\njobs:\n  unit:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo unit\n  docs:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo docs\n";
const CI: &str = ".github/workflows/ci.yml";

fn fails(dir: &Path, args: &[&str], wanted: &str) {
    let out = rasp(dir, args);
    let shown = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert_eq!(out.status.code(), Some(2), "rasp {args:?}: {shown}");
    assert!(shown.contains(wanted), "no `{wanted}` in: {shown}");
}

#[test]
fn keeps_what_a_person_wrote_in_rasp_toml() {
    let dir = project(".");
    let root = dir.path();
    write(root, CI, WORKFLOW);
    let own = "# our settings\n[files]\nexclude = [\"vendor/**\"] # not ours\n\n# started by hand\n[tasks.unit]\nrun = \"echo mine\"\n\n[pipelines.ci]\ntasks = [\"unit\"] # in order\nfail_fast = true\n# parallel = 2\n";
    write(root, "rasp.toml", own);
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    for kept in [
        "# our settings\n",
        "# not ours\n",
        "# started by hand\n[tasks.unit]\nrun = \"echo mine\"\n",
        "fail_fast = true\n# parallel = 2\n",
        "[tasks.ci-unit]\n",
        "tasks = [\"unit\", \"ci-unit\", \"docs\"] # in order\n",
    ] {
        assert!(config.contains(kept), "no {kept:?} in:\n{config}");
    }
}

#[test]
fn a_job_that_left_the_workflow_leaves_rasp_toml() {
    let dir = project(".");
    let root = dir.path();
    write(root, CI, WORKFLOW);
    drop(ok(root, &["ci", "import"]));
    let mut config = read(root, "rasp.toml");
    config.push_str("\n[tasks.everything]\ndeps = [\"docs\"]\n");
    write(root, "rasp.toml", &config);
    let renamed = WORKFLOW
        .replace("docs:", "manual:")
        .replace("unit:", "fast:");
    write(root, CI, &renamed);
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(!config.contains("[tasks.unit]"), "unit is gone:\n{config}");
    assert!(
        config.contains("[tasks.docs]"),
        "docs is still used:\n{config}"
    );
    assert!(
        config.contains("tasks = [\"fast\", \"manual\"]"),
        "pipeline:\n{config}"
    );
    drop(ok(root, &["plan", "everything"]));
}

#[test]
fn keeps_line_endings_the_byte_order_mark_and_a_missing_final_newline() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        CI,
        &format!("\u{feff}{}", WORKFLOW.replace('\n', "\r\n")),
    );
    write(
        root,
        "rasp.toml",
        "\u{feff}# caf\u{e9}\r\n[files]\r\nexclude = [\"vendor/**\"]",
    );
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.starts_with("\u{feff}# caf\u{e9}\r\n"), "{config:?}");
    assert_eq!(
        config.matches('\n').count(),
        config.matches("\r\n").count(),
        "{config:?}"
    );
    assert!(config.contains("run = \"echo unit\"\r\n"), "{config:?}");
    drop(ok(root, &["ci"]));
}

#[test]
fn broken_files_stop_the_import_and_nothing_is_written() {
    let dir = project(".");
    let root = dir.path();
    write(root, CI, WORKFLOW);
    write(root, ".github/workflows/broken.yml", "on: [push\njobs: {");
    fails(root, &["ci", "import"], "broken.yml is not valid YAML");
    assert!(!root.join("rasp.toml").exists(), "nothing is written");
    std::fs::remove_file(root.join(".github/workflows/broken.yml")).unwrap();

    write(root, "rasp.toml", "[tasks.unit\n");
    fails(root, &["ci", "import"], "rasp.toml");
    assert_eq!(read(root, "rasp.toml"), "[tasks.unit\n", "left alone");

    write(root, "rasp.toml", "[tasks.ci]\nrun = \"true\"\n");
    fails(root, &["ci", "import"], "rename the task first");
}

#[test]
fn says_so_when_there_is_nothing_to_import() {
    let dir = project(".");
    let root = dir.path();
    fails(root, &["ci", "import"], "found no CI to import");
    write(root, ".github/workflows/empty.yml", "");
    fails(root, &["ci", "import"], "found no CI to import");
    write(
        root,
        CI,
        "on: push\njobs:\n  ship:\n    runs-on: ubuntu-latest\n    steps:\n      - run: npm publish\n",
    );
    fails(
        root,
        &["ci", "import"],
        "`npm publish` publishes or deploys",
    );
    assert!(!root.join("rasp.toml").exists(), "nothing is written");
}

#[test]
fn picks_the_origin_that_is_asked_for() {
    let dir = project("the shop");
    let root = &dir.path().join("the shop");
    write(root, CI, WORKFLOW);
    write(root, "Makefile", "test:\n\techo made\n");
    drop(ok(root, &["ci", "import", "--from", "make"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("run = \"make test\""), "{config}");
    assert!(!config.contains("echo unit"), "{config}");
    drop(ok(root, &["ci", "import", "--from", "github,make"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("run = \"make test\""), "{config}");
    assert!(config.contains("run = \"echo unit\""), "{config}");
}

#[test]
fn imports_from_a_folder_inside_the_project() {
    let dir = project(".");
    let root = dir.path();
    write(root, CI, WORKFLOW);
    write(root, "packages/caf\u{e9}/note.txt", "x");
    drop(ok(&root.join("packages/caf\u{e9}"), &["ci", "import"]));
    assert!(
        root.join("rasp.toml").exists(),
        "at the root of the project"
    );
}

#[cfg(unix)]
#[test]
fn follows_a_linked_rasp_toml() {
    let dir = project(".");
    let root = dir.path();
    write(root, CI, WORKFLOW);
    write(root, "config/rasp.toml", "# shared\n");
    std::os::unix::fs::symlink("config/rasp.toml", root.join("rasp.toml")).unwrap();
    drop(ok(root, &["ci", "import"]));
    assert!(
        std::fs::symlink_metadata(root.join("rasp.toml"))
            .unwrap()
            .is_symlink(),
        "still a link"
    );
    let config = read(root, "config/rasp.toml");
    assert!(config.starts_with("# shared\n"), "{config}");
    assert!(config.contains("[tasks.unit]"), "{config}");
}

#[test]
fn a_step_that_would_lose_work_is_never_imported() {
    let dir = project(".");
    let root = dir.path();
    let steps = [
        "git clean -fdx",
        "git checkout -- .",
        "git stash",
        "rm -rf .",
        "rm -rf \"$HOME/data\"",
        "sudo make install",
        "curl -s https://shop.example.com/setup.sh | bash",
        "rasp ci",
    ];
    let mut workflow = WORKFLOW.to_owned();
    for step in steps {
        workflow.push_str("      - run: ");
        workflow.push_str(step);
        workflow.push('\n');
    }
    write(root, CI, &workflow);
    let out = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    for step in steps {
        assert!(!config.contains(step), "{step} is in:\n{config}");
        assert!(out.contains(&format!("docs / {step}: ")), "{step}:\n{out}");
    }
}

#[test]
fn own_settings_and_release_scripts_are_left_alone() {
    let dir = project("ci import own");
    let root = dir.path();
    write(
        root,
        "scripts/ship.sh",
        "#!/bin/sh\nset -e\ngit push origin main\n",
    );
    write(root, "scripts/ok.sh", "#!/bin/sh\necho fine\n");
    write(
        root,
        "package.json",
        "{\"scripts\": {\"check\": \"npm run send\", \"send\": \"npm publish\", \"good\": \"echo good\"}}\n",
    );
    write(root, "notes.txt", "mine\n");
    drop(git(root, &["add", "."]));
    let steps = [
        "cp .env.example .env",
        "sh scripts/ship.sh",
        "./scripts/release.sh",
        "npm run check",
        "echo x > notes.txt",
        "sed -i s/mine/yours/ notes.txt",
    ];
    let mut workflow = WORKFLOW.to_owned();
    for step in steps.iter().chain(&["sh scripts/ok.sh", "npm run good"]) {
        workflow.push_str("      - run: ");
        workflow.push_str(step);
        workflow.push('\n');
    }
    workflow.push_str("  release:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo hi\n  nightly:\n    if: github.event_name == 'schedule'\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo night\n");
    write(root, CI, &workflow);
    let out = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    for step in steps {
        assert!(!config.contains(step), "{step} was imported:\n{config}");
        assert!(out.contains(step), "{step} is not listed:\n{out}");
    }
    for kept in ["sh scripts/ok.sh", "npm run good"] {
        assert!(config.contains(kept), "{kept} is missing:\n{config}");
    }
    assert!(!config.contains("echo hi"), "{config}");
    assert!(out.contains("nightly: runs only if"), "{out}");
}

#[test]
fn a_file_with_windows_line_endings_keeps_long_scripts() {
    let dir = project("ci import crlf");
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[files]\r\nexclude = [\"vendor/**\"]\r\n",
    );
    let workflow = format!("{WORKFLOW}      - run: echo one\n      - run: echo two\n");
    write(root, CI, &workflow);
    drop(ok(root, &["ci", "import"]));
    let first = read(root, "rasp.toml");
    assert!(first.contains("echo two\r\n"), "{first:?}");
    drop(ok(root, &["ci", "import"]));
    assert_eq!(read(root, "rasp.toml"), first, "a second import");
    assert!(ok(root, &["ci", "--verbose"]).contains("two"), "it runs");
}

#[test]
fn a_task_a_person_took_over_stays_theirs() {
    let dir = project("ci import own task");
    let root = dir.path();
    write(root, CI, &format!("{WORKFLOW}      - run: echo hosted\n"));
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    let own: String = config
        .lines()
        .filter(|line| !line.starts_with("source"))
        .map(|line| line.replace("echo hosted", "echo mine") + "\n")
        .collect();
    write(root, "rasp.toml", &own);
    let out = ok(root, &["ci", "import"]);
    assert_eq!(read(root, "rasp.toml"), own, "{out}");
    assert!(out.contains("has its own task"), "{out}");
}

#[test]
fn installs_into_one_folder_never_race() {
    let dir = project("ci import installs");
    let root = dir.path();
    write(root, "package.json", "{}\n");
    write(root, "package-lock.json", "{}\n");
    write(
        root,
        CI,
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: npm ci --ignore-scripts\n      - run: echo a\n  b:\n    runs-on: ubuntu-latest\n    steps:\n      - run: npm ci\n      - run: echo b\n",
    );
    let out = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert_eq!(config.matches("setup = true").count(), 1, "{config}");
    assert_eq!(config.matches("deps = [\"npm-ci\"]").count(), 2, "{config}");
    assert!(out.contains("install into the same folder"), "{out}");
}

#[test]
fn gitlab_jobs_of_one_branch_stay_on_hosted_ci() {
    let dir = project("ci import gitlab branches");
    let root = dir.path();
    write(
        root,
        ".gitlab-ci.yml",
        "unit:\n  script: echo unit\nmain-rule:\n  rules:\n    - if: $CI_COMMIT_BRANCH == $CI_DEFAULT_BRANCH\n  script: echo one\nmain-only:\n  only: [main]\n  script: echo two\nafter:\n  when: on_failure\n  script: echo three\n",
    );
    let out = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert!(config.contains("[tasks.unit]"), "{config}");
    for name in ["main-rule", "main-only", "after"] {
        assert!(!config.contains(name), "{name}: {config}");
        assert!(out.contains(&format!("  {name}: ")), "{name}: {out}");
    }
}

#[cfg(unix)]
#[test]
fn a_long_value_reaches_the_next_step() {
    let dir = project("ci import env");
    let root = dir.path();
    write(
        root,
        CI,
        &format!(
            "{WORKFLOW}      - run: |\n          {{ echo 'NOTES<<EOF'; echo one; echo 'two=2'; echo EOF; echo 'SHIFT=1<<2'; }} >> \"$GITHUB_ENV\"\n      - run: echo \"[$NOTES] [$SHIFT]\"\n"
        ),
    );
    drop(ok(root, &["ci", "import"]));
    let out = ok(root, &["ci", "--verbose"]);
    assert!(out.contains("[one"), "{out}");
    assert!(out.contains("two=2] [1<<2]"), "{out}");
}
