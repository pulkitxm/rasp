use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[path = "support/work.rs"]
mod work;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR");
    command
}

fn rasp(dir: &Path, args: &[&str]) -> Output {
    command(dir, args).output().unwrap()
}

fn quickly_imported(dir: &Path, most_seconds: u64) -> String {
    let out = work::output(most_seconds, &mut command(dir, &["ci", "import"]));
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    text(&out.stdout)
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

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", text(&out.stderr));
    text(&out.stdout).trim().to_owned()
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
    let own = "# our settings\n[files]\nexclude = [\"vendor/**\"] # not ours\n\n# started by hand\n[tasks.unit]\nrun = \"echo mine\"\n\n[pipelines.ci]\ntasks = [\"unit\"] # in order\nfail_fast = true\n# parallel = 2\n\n[tasks.docs]\nrun = \"echo my docs\"\n";
    write(root, "rasp.toml", own);
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    for kept in [
        "# our settings\n",
        "# not ours\n",
        "# started by hand\n[tasks.unit]\nrun = \"echo mine\"\n",
        "fail_fast = true\n# parallel = 2\n",
        "[tasks.ci-docs]\n",
        "tasks = [\"unit\", \"ci-docs\"] # in order\n",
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
        "\u{feff}# jos\u{e9}\r\n[files]\r\nexclude = [\"vendor/**\"]",
    );
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.starts_with("\u{feff}# jos\u{e9}\r\n"), "{config:?}");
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
    write(root, "packages/jos\u{e9}/note.txt", "x");
    drop(ok(&root.join("packages/jos\u{e9}"), &["ci", "import"]));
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
    let dir = project(".");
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
fn the_task_of_a_deleted_job_goes_when_every_other_job_has_its_own() {
    let dir = project(".");
    let root = dir.path();
    let job = |name: &str| {
        format!("  {name}:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo {name}\n")
    };
    let head = "on: push\njobs:\n";
    write(
        root,
        CI,
        &format!("{head}{}{}", job("first"), job("second")),
    );
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    let (before, after) = config.split_once("[tasks.first]").unwrap();
    let after: String = after
        .split_inclusive('\n')
        .enumerate()
        .filter(|(at, line)| *at > 4 || !line.starts_with("source"))
        .map(|(_, line)| line)
        .collect();
    write(root, "rasp.toml", &format!("{before}[tasks.first]{after}"));
    write(root, CI, &format!("{head}{}", job("first")));
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("[tasks.first]"), "{config}");
    assert!(!config.contains("second"), "{config}");
    let again = ok(root, &["ci", "import"]);
    assert!(again.contains("its own task for each job"), "{again}");
}

#[test]
fn a_file_with_windows_line_endings_keeps_long_scripts() {
    let dir = project(".");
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
    let dir = project(".");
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
    let dir = project(".");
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
    let dir = project(".");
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
    let dir = project(".");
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

#[test]
fn comments_survive_a_second_import() {
    let dir = project(".");
    let root = dir.path();
    write(root, CI, WORKFLOW);
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml")
        .replace("[tasks.docs]", "# why docs exist\n[tasks.docs]")
        .replace("run = \"echo docs\"", "run = \"echo docs\" # beside docs")
        .replace(
            "run = \"echo unit\"",
            "# above unit\nrun = \"echo unit\" # beside unit",
        )
        .replace(
            "tasks = [\"unit\", \"docs\"]",
            "tasks = [\n  # the quick one\n  \"unit\", # first\n  \"docs\",\n]",
        );
    write(root, "rasp.toml", &config);
    let changed = WORKFLOW
        .replace("echo unit", "echo units")
        .replace("  docs:", "  site:");
    write(root, CI, &changed);
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    for comment in [
        "# why docs exist",
        "# beside docs",
        "# above unit\nrun = \"echo units\" # beside unit",
        "# the quick one",
        "# first",
    ] {
        assert!(config.contains(comment), "no {comment} in:\n{config}");
    }
    let once = config;
    drop(ok(root, &["ci", "import"]));
    assert_eq!(read(root, "rasp.toml"), once, "a second import");
}

#[test]
fn reading_one_origin_keeps_the_tasks_of_another() {
    let dir = project(".");
    let root = dir.path();
    write(root, CI, WORKFLOW);
    write(root, "Makefile", "lint:\n\techo lint\n");
    drop(ok(root, &["ci", "import"]));
    drop(ok(root, &["ci", "import", "--from", "make"]));
    let config = read(root, "rasp.toml");
    for task in ["[tasks.unit]", "[tasks.docs]", "make lint"] {
        assert!(config.contains(task), "no {task} in:\n{config}");
    }
    assert!(config.contains("\"unit\", \"docs\""), "{config}");
}

#[test]
fn a_read_only_config_is_not_replaced() {
    let dir = project(".");
    let root = dir.path();
    write(root, CI, WORKFLOW);
    write(root, "rasp.toml", "# mine\n");
    let path = root.join("rasp.toml");
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    let before = permissions.clone();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions).unwrap();
    fails(root, &["ci", "import"], "rasp.toml is read-only");
    assert_eq!(read(root, "rasp.toml"), "# mine\n", "unchanged");
    std::fs::set_permissions(&path, before).unwrap();
}

#[test]
fn a_called_workflow_keeps_the_place_of_its_caller() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        ".github/workflows/shared.yml",
        "on: workflow_call\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo shared\n",
    );
    write(
        root,
        CI,
        "on: push\njobs:\n  first:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo first\n  call:\n    needs: first\n    uses: ./.github/workflows/shared.yml\n  main:\n    if: github.ref == 'refs/heads/main'\n    uses: ./.github/workflows/shared.yml\n  last:\n    needs: call\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo last\n",
    );
    let out = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert!(config.contains("deps = [\"first\"]"), "{config}");
    assert!(config.contains("deps = [\"call-test\"]"), "{config}");
    assert!(!config.contains("main-test"), "{config}");
    assert!(out.contains("main: runs only if"), "{out}");
}

#[test]
fn steps_mean_what_they_mean_on_the_runner() {
    let dir = project(".");
    let root = dir.path();
    let steps = [
        "- run: false; echo loose\n        shell: bash {0}",
        "- run: echo '${{ github.workspace }}'",
        "- run: ls\n        working-directory: /srv/shop",
        "- run: echo soft\n        continue-on-error: ${{ true }}",
        "- run: mkdir -p bin && printf '#!/bin/sh\\necho found-it\\n' > bin/tool-x && chmod +x bin/tool-x && echo \"$PWD/bin\" >> \"$GITHUB_PATH\"",
        "- run: tool-x",
        "- uses: actions/checkout@v4\n        with:\n          repository: acme/other\n          path: other",
        "- uses: crate-ci/typos@v1\n        if: runner.os == 'Windows'",
    ];
    let mut workflow =
        "on: push\njobs:\n  unit:\n    runs-on: ubuntu-latest\n    env:\n      API_KEY: ${{ secrets.API_KEY }}\n    steps:\n"
            .to_owned();
    for step in steps {
        workflow.push_str("      ");
        workflow.push_str(step);
        workflow.push('\n');
    }
    write(root, CI, &workflow);
    write(root, ".gitignore", "bin\n");
    let out = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert!(!config.contains("typos"), "{config}");
    for wanted in [
        "where the shell does not fill it in",
        "runs outside the project",
        "checks out another folder",
        "gets API_KEY from a secret",
    ] {
        assert!(out.contains(wanted), "no {wanted} in:\n{out}");
    }
    let shown = ok(root, &["ci", "--verbose"]);
    assert!(shown.contains("found-it"), "{shown}");
}

#[test]
fn risky_scripts_behind_runners_are_left_out() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        "Makefile",
        "check:\n\t$(MAKE) reset\nreset:\n\tgit reset --hard\ntest:\n\trm -rf $(HOME)/.cache/shop\nlint:\n\techo lint\n",
    );
    let out = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert!(config.contains("make lint"), "{config}");
    for name in ["make check", "make test"] {
        assert!(!config.contains(name), "{name}:\n{config}\n{out}");
    }
}

#[test]
fn a_gitlab_file_is_read_the_way_gitlab_reads_it() {
    let dir = project(".");
    let root = dir.path();
    write(root, "one.yml", "variables:\n  WHERE: one\n");
    write(root, "two.yml", "variables:\n  WHERE: two\n");
    write(
        root,
        ".gitlab-ci.yml",
        "include:\n  - local: one.yml\n  - local: two.yml\nvariables:\n  A: x\n  AB: y\n  BOTH: \"$A-$AB\"\nunit:\n  script:\n    - echo \"$BOTH in $WHERE\"\nship:\n  stage: deploy\n  script:\n    - echo ship\nnever:\n  script:\n    - echo never\n  except:\n    - branches\n",
    );
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(!config.contains("echo ship"), "{config}");
    assert!(!config.contains("echo never"), "{config}");
    let shown = ok(root, &["ci", "--verbose"]);
    assert!(shown.contains("x-y in two"), "{shown}");
}

#[test]
fn a_job_outside_the_pipeline_is_written_and_can_be_run() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        CI,
        "on: push\njobs:\n  db:\n    runs-on: ubuntu-latest\n    services:\n      postgres:\n        image: postgres:16\n    env:\n      API_KEY: ${{ secrets.API_KEY }}\n    steps:\n      - run: echo db-ran\n",
    );
    let out = ok(root, &["ci", "import"]);
    assert!(out.contains("no task can go into the ci pipeline"), "{out}");
    let config = read(root, "rasp.toml");
    assert!(!config.contains("[pipelines"), "{config}");
    assert!(config.contains("pass_env = [\"API_KEY\"]"), "{config}");
    let shown = ok(root, &["ci", "--job", "db", "--verbose"]);
    assert!(shown.contains("db-ran"), "{shown}");
    std::fs::remove_file(root.join(CI)).unwrap();
    drop(ok(root, &["ci", "import"]));
    assert!(!root.join("rasp.toml").exists(), "nothing is left in it");
}

#[test]
fn powershell_steps_do_not_end_up_in_bash() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        CI,
        "on: push\njobs:\n  win:\n    runs-on: windows-latest\n    steps:\n      - run: $env:FOO = 'x'\n      - run: printf bash\n        shell: bash\n",
    );
    let out = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert!(!config.contains("$env:FOO"), "{config}");
    assert!(out.contains("runs in PowerShell"), "{out}");
}

#[test]
fn gitlab_conditions_with_several_parts_are_read_whole() {
    let dir = project(".");
    let root = dir.path();
    let rule = |name: &str, condition: &str| {
        format!("{name}:\n  script:\n    - echo {name}-ran\n  rules:\n    - if: '{condition}'\n")
    };
    write(
        root,
        ".gitlab-ci.yml",
        &format!(
            "{}{}",
            rule(
                "either",
                "$CI_PIPELINE_SOURCE == \"merge_request_event\" || $CI_COMMIT_TAG"
            ),
            rule(
                "both",
                "$CI_PIPELINE_SOURCE != \"schedule\" && $CI_COMMIT_TAG"
            ),
        ),
    );
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("either-ran"), "{config}");
    assert!(!config.contains("both-ran"), "{config}");
}

fn workflow(steps: &str) -> String {
    format!("on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n{steps}")
}

#[test]
fn scripts_of_package_json_keep_their_order_and_their_hooks() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        "package.json",
        r#"{"scripts": {"ci": "npm run lint && npm run build && npm run test", "lint": "true", "build": "mkdir -p dist", "pretest": "exit 7", "test": "npm run one && npm run two", "one": "true", "two": "true"}}"#,
    );
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(
        config.contains("run = \"npm run test\""),
        "with its hook: {config}"
    );
    assert!(
        config.contains("deps = [\"npm-build\"]") || config.contains("deps = [\"build\"]"),
        "after the build: {config}"
    );
}

#[test]
fn a_step_left_with_a_comment_is_valid() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        CI,
        &workflow(
            "      - run: |\n          # needed by the tests\n          sudo apt-get install -y libssl-dev\n      - run: '# nothing'\n        env:\n          A: b\n      - run: printf ran\n",
        ),
    );
    drop(ok(root, &["ci", "import"]));
    let out = ok(root, &["ci", "--verbose"]);
    assert!(out.contains("ran"), "{out}");
}

#[test]
fn strict_shells_stay_strict() {
    let dir = project(".");
    let root = dir.path();
    for (shell, run) in [
        ("bash -euo pipefail {0}", "echo $NOT_SET_HERE"),
        ("bash -o errexit {0}", "false; echo done"),
    ] {
        write(
            root,
            CI,
            &workflow(&format!("      - run: {run}\n        shell: {shell}\n")),
        );
        drop(ok(root, &["ci", "import"]));
        let out = rasp(root, &["ci"]);
        assert_eq!(out.status.code(), Some(1), "{shell}: {}", text(&out.stdout));
    }
}

#[test]
fn a_variable_of_the_runner_only_blocks_the_lines_that_read_it() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        ".gitlab-ci.yml",
        "variables:\n  IMAGE_TAG: $CI_REGISTRY_IMAGE:$CI_COMMIT_REF_SLUG\n  FULL: x/$IMAGE_TAG\ntest:\n  script:\n    - printf 'run the tests'\n    - echo build $FULL\nflaky:\n  script: [exit 3]\n  allow_failure:\n    exit_codes: 3\n",
    );
    let out = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert!(config.contains("run the tests"), "{config}");
    assert!(!config.contains("echo build"), "{config}");
    assert!(
        out.contains("CI_REGISTRY_IMAGE") || out.contains("CI_COMMIT_REF_SLUG"),
        "{out}"
    );
    drop(ok(root, &["ci"]));
}

#[test]
fn an_install_inside_a_job_never_runs_beside_the_shared_one() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        "package.json",
        r#"{"scripts": {"lint": "true", "test": "true"}}"#,
    );
    write(root, "package-lock.json", "{}");
    let two = |steps: &str| {
        format!(
            "on: push\njobs:\n  lint:\n    runs-on: ubuntu-latest\n    steps:\n      - run: {steps}\n      - run: npm ci\n      - run: npm run lint\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - run: npm ci\n      - run: npm test\n"
        )
    };
    write(root, CI, &two("node --version"));
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert_eq!(config.matches("npm ci").count(), 1, "shared: {config}");
    write(root, "prepare.sh", "mkdir -p gen\n");
    write(root, CI, &two("./prepare.sh"));
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("parallel = 1"), "{config}");
}

#[test]
fn an_import_is_the_same_before_and_after_a_build() {
    let dir = project(".");
    let root = dir.path();
    write(root, ".gitignore", "dist/\n");
    write(
        root,
        CI,
        &workflow(
            "      - run: npm run build\n      - uses: actions/upload-artifact@v4\n        with:\n          path: dist\n",
        ),
    );
    drop(ok(root, &["ci", "import"]));
    let first = read(root, "rasp.toml");
    std::fs::create_dir_all(root.join("dist")).unwrap();
    drop(ok(root, &["ci", "import"]));
    assert_eq!(read(root, "rasp.toml"), first);
}

#[test]
fn gitlab_includes_literal_variables_and_folders_are_followed() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        ".gitlab-ci.yml",
        "include:\n  - local: 'ci/*.yml'\n  - local: 'more/**.yml'\nvariables:\n  PATTERN: {value: 'a$b', expand: false}\n  USES: \"x-$PATTERN\"\nseen:\n  script:\n    - test \"$PATTERN\" = 'a$b'\n    - test \"$USES\" = 'x-a$b'\nshared:\n  script:\n    - cd web\n    - rm -rf src\n    - printf rest\n  artifacts:\n    reports: {dotenv: build.env}\nhollow:\n  script:\n    - cd web\n    - rm -rf src\n",
    );
    write(root, "ci/one.yml", "one:\n  script: [echo one]\n");
    write(root, "ci/deep/two.yml", "two:\n  script: [echo two]\n");
    write(root, "more/a/b.yml", "three:\n  script: [echo three]\n");
    write(root, "web/src/a.ts", "x\n");
    drop(git(root, &["add", "."]));
    let shown = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert!(config.contains("[tasks.one]"), "{config}");
    assert!(config.contains("[tasks.three]"), "{config}");
    assert!(!config.contains("[tasks.two]"), "one level: {config}");
    assert!(!config.contains("rm -rf src"), "{config}");
    assert!(shown.contains("rm -rf src"), "{shown}");
    assert!(shown.contains("dotenv"), "{shown}");
    assert!(!config.contains("[tasks.hollow]"), "{config}");
    assert!(shown.contains("hollow: has no command"), "{shown}");
    drop(ok(root, &["ci", "--job", "seen"]));
}

#[test]
fn an_unknown_command_waits_for_its_name_in_allow() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        CI,
        "on: push\njobs:\n  check:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo first\n      - run: frobnicate --all\n      - run: python -c 'import json; print(1)'\n",
    );
    let shown = ok(root, &["ci", "import"]);
    assert!(
        shown.contains("name it in `allow` under [ci]"),
        "says what to do: {shown}"
    );
    let config = read(root, "rasp.toml");
    assert!(!config.contains("frobnicate"), "{config}");
    write(
        root,
        "rasp.toml",
        &format!("[ci]\nallow = [\"frobnicate\"]\n\n{config}"),
    );
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("frobnicate --all"), "{config}");
    assert!(config.starts_with("[ci]\nallow"), "{config}");
}

#[test]
fn jobs_that_install_different_versions_do_not_share_an_environment() {
    let dir = project(".");
    let root = dir.path();
    let matrix = |install: &str| {
        format!(
            "on: push\njobs:\n  test:\n    strategy:\n      matrix:\n        six: ['1.15.0', '1.17.0']\n    runs-on: ubuntu-latest\n    steps:\n      - run: {install}\n      - run: python -m pytest\n"
        )
    };
    write(root, CI, &matrix("pip install six==${{ matrix.six }}"));
    let shown = ok(root, &["ci", "import"]);
    assert!(shown.contains("into one environment"), "{shown}");
    let config = read(root, "rasp.toml");
    assert!(!config.contains("setup = true"), "{config}");
    assert!(config.contains("parallel = 1"), "one at a time: {config}");
    for version in ["six==1.15.0", "six==1.17.0"] {
        let task = config
            .split("[tasks.")
            .find(|task| task.contains(version))
            .unwrap();
        assert!(task.contains("python -m pytest"), "{version}: {task}");
    }
    write(root, CI, &matrix("pip install six"));
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert_eq!(config.matches("pip install six").count(), 1, "{config}");
    assert!(config.contains("setup = true"), "{config}");
}

#[test]
fn many_jobs_that_wait_for_each_other_are_read_quickly() {
    use std::fmt::Write as _;
    let dir = project(".");
    let root = dir.path();
    let mut text = "on: push\njobs:\n".to_owned();
    for index in 0..200 {
        let needs = if index == 0 {
            String::new()
        } else {
            format!("    needs: j{}\n", index - 1)
        };
        write!(
            text,
            "  j{index}:\n{needs}    runs-on: ubuntu-latest\n    steps:\n      - run: make build\n"
        )
        .unwrap();
    }
    write(root, CI, &text);
    write(root, "Makefile", "build:\n\techo built\n");
    drop(quickly_imported(root, 30));
    assert!(read(root, "rasp.toml").contains("j199"));
}

#[test]
fn text_that_grows_without_end_is_not_followed() {
    use std::fmt::Write as _;
    let dir = project(".");
    let root = dir.path();
    let mut env = "      A0: xxxxxxxx\n".to_owned();
    for index in 1..40 {
        let before = index - 1;
        writeln!(
            env,
            "      A{index}: ${{{{ env.A{before} }}}}${{{{ env.A{before} }}}}"
        )
        .unwrap();
    }
    write(
        root,
        CI,
        &format!(
            "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    env:\n{env}    steps:\n      - run: cargo test\n      - run: echo ${{{{ env.A39 }}}}\n"
        ),
    );
    let axis = |name: &str| {
        let values: Vec<String> = (0..60).map(|value| format!("'{value}'")).collect();
        format!("          {name}: [{}]\n", values.join(", "))
    };
    write(
        root,
        ".gitlab-ci.yml",
        &format!(
            "big:\n  script: [echo big]\n  parallel:\n    matrix:\n      - A: ['x']\n{}{}{}{}{}",
            axis("B").replacen("          ", "        ", 1),
            axis("C").replacen("          ", "        ", 1),
            axis("D").replacen("          ", "        ", 1),
            axis("E").replacen("          ", "        ", 1),
            axis("F").replacen("          ", "        ", 1),
        ),
    );
    drop(quickly_imported(root, 30));
    assert!(read(root, "rasp.toml").len() < 200_000);
}

#[test]
fn a_reference_of_the_toolchain_action_is_only_a_toolchain_when_it_names_one() {
    let dir = project(".");
    let root = dir.path();
    for (reference, wanted) in [
        ("1.80.0", true),
        ("nightly", true),
        ("v1", false),
        ("b3b07ba8b418998c39fb20f53e8b695cdcc8de1b", false),
    ] {
        write(
            root,
            CI,
            &workflow(&format!(
                "      - uses: dtolnay/rust-toolchain@{reference}\n      - run: cargo test\n"
            )),
        );
        drop(ok(root, &["ci", "import"]));
        let config = read(root, "rasp.toml");
        assert_eq!(config.contains(reference), wanted, "{reference}: {config}");
        assert!(config.contains("cargo test"), "{config}");
    }
}

#[test]
fn every_powershell_step_runs_on_its_own() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        CI,
        "on: push\njobs:\n  a:\n    runs-on: windows-latest\n    steps:\n      - run: |\n          $value = 'left over'\n          Write-Output 'one'\n        shell: pwsh\n      - run: |\n          Write-Output \"two[$value]\"\n        shell: pwsh\n",
    );
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    if !config.contains("Write-Output") {
        return;
    }
    assert!(config.matches("-Command {").count() >= 2, "{config}");
    let has_pwsh = Command::new("pwsh")
        .args(["-NoProfile", "-Command", "exit 0"])
        .output()
        .is_ok_and(|out| out.status.success());
    let runs_here = has_pwsh && (cfg!(windows) || !config.contains("os = "));
    if runs_here {
        let shown = ok(root, &["ci", "--job", "a", "--verbose"]);
        assert!(shown.contains("two[]"), "{shown}");
    }
}

#[test]
fn a_build_folder_that_is_already_there_does_not_fail_the_job() {
    let dir = project(".");
    let root = dir.path();
    write(root, ".gitignore", "/build/\n");
    write(root, "build/old.o", "x");
    write(
        root,
        CI,
        &workflow("      - run: mkdir build && cd build && cargo --version\n"),
    );
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("mkdir -p build && cd build"), "{config}");
    drop(ok(root, &["ci"]));
}

#[test]
fn a_package_with_its_own_install_scripts_makes_a_config_that_runs() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        "package.json",
        r#"{"scripts": {"prepare": "husky", "test": "true"}}"#,
    );
    write(root, "package-lock.json", "{}");
    write(
        root,
        CI,
        &workflow("      - run: npm ci\n      - run: npm test\n"),
    );
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("setup = true"), "{config}");
    drop(ok(root, &["plan"]));
}

#[test]
fn a_check_that_a_later_step_judges_fails_the_job() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        "lint.sh",
        "echo \"result=bad\" >> \"$GITHUB_OUTPUT\"; exit 1\n",
    );
    write(
        root,
        CI,
        &workflow(
            "      - id: lint\n        run: sh lint.sh\n        continue-on-error: true\n      - run: cargo --version\n      - if: steps.lint.outcome == 'failure'\n        run: exit 1\n",
        ),
    );
    drop(ok(root, &["ci", "import"]));
    let out = rasp(root, &["ci"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stdout));
    for judge in [
        "      - if: steps.lint.outcome == 'failure'\n        run: |\n          tail -50 lint.log\n          exit 1\n",
        "      - if: steps.lint.outcome == 'failure'\n        run: grep bad lint.log || true; exit 1\n",
        "      - if: ${{ !(steps.lint.outcome == 'success') }}\n        run: exit 1\n",
        "      - run: node -e \"if ('${{ steps.lint.outcome }}' !== 'success') process.exit(1)\"\n",
        "      - if: steps.lint.outcome != 'success'\n        uses: actions/github-script@v7\n        with:\n          script: |\n            throw new Error('lint')\n",
    ] {
        let steps = format!(
            "      - id: lint\n        run: sh lint.sh\n        continue-on-error: true\n      - run: cargo --version\n{judge}"
        );
        write(root, CI, &workflow(&steps));
        drop(ok(root, &["ci", "import"]));
        let config = read(root, "rasp.toml");
        assert!(!config.contains("set +e"), "{judge}: {config}");
    }
    write(
        root,
        CI,
        "on: push\njobs:\n  gate:\n    runs-on: ubuntu-latest\n    steps:\n      - id: lint\n        run: sh lint.sh || true\n      - run: if [ \"${{ steps.lint.outputs.result }}\" != ok ]; then exit 1; fi\n  other:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo --version\n",
    );
    let shown = ok(root, &["ci", "import"]);
    assert!(shown.contains("gate (not in the ci pipeline"), "{shown}");
    for later in [
        "      - if: always()\n        run: echo \"lint ${{ steps.lint.conclusion }}\"; exit 0\n",
        "      - if: steps.lint.outcome == 'success'\n        run: cargo doc || exit 1\n",
        "      - if: steps.lint.outputs.sha != ''\n        run: cargo build --config net.offline=false\n",
        "      - if: steps.lint.outputs.sha != ''\n        run: git diff --exit-code\n",
        "      - if: steps.lint.outcome == 'failure'\n        uses: actions/github-script@v7\n        with:\n          script: |\n            await github.rest.issues.createComment({ draft: false })\n",
    ] {
        let steps = format!(
            "      - id: lint\n        run: sh lint.sh\n        continue-on-error: true\n      - run: cargo --version\n{later}"
        );
        write(root, CI, &workflow(&steps));
        let shown = ok(root, &["ci", "import"]);
        let config = read(root, "rasp.toml");
        assert!(config.contains("set +e"), "{later}: {config}");
        assert!(config.contains("tasks = [\"a\"]"), "{later}: {shown}");
    }
}

#[test]
fn a_value_only_an_expression_knows_is_mentioned() {
    let dir = project(".");
    let root = dir.path();
    let text = "on:\n  push:\n  workflow_dispatch:\n    inputs:\n      suite:\n        default: slow\njobs:\n  a:\n    runs-on: ubuntu-latest\n    env:\n      RUSTFLAGS: ${{ github.event_name == 'push' && '-D warnings' || '-D warnings' }}\n      SUITE: ${{ inputs.suite || 'all' }}\n      THREADS: ${{ vars.THREADS || 4 }}\n    steps:\n      - run: cargo test\n";
    write(root, CI, text);
    let shown = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert!(config.contains("RUSTFLAGS = \"-D warnings\""), "{config}");
    assert!(config.contains("SUITE = \"all\""), "{config}");
    assert!(
        shown.contains("a gets THREADS from an expression"),
        "{shown}"
    );
}

#[test]
fn targets_called_with_arguments_stay_whole() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        "justfile",
        "ci: lint (test \"\") (test \"--all-features\")\n\nlint:\n    cargo clippy\n\ntest features=\"\":\n    cargo test {{features}}\n",
    );
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("run = \"just ci\""), "{config}");
    drop(std::fs::remove_file(root.join("justfile")));
    write(
        root,
        "Taskfile.yml",
        "version: '3'\ntasks:\n  ci:\n    cmds:\n      - task: test\n        vars: {FEATURES: a}\n      - task: test\n        vars: {FEATURES: b}\n  test:\n    cmds: ['cargo test --features {{.FEATURES}}']\n",
    );
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(!config.contains("task test"), "{config}");
}

#[test]
fn a_need_that_stays_out_of_the_pipeline_is_mentioned() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        CI,
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    services:\n      db:\n        image: postgres\n    steps:\n      - run: cargo test\n  b:\n    needs: a\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo build\n",
    );
    let shown = ok(root, &["ci", "import"]);
    assert!(
        shown.contains("without a, which is not in the ci pipeline: b"),
        "{shown}"
    );
}

#[test]
fn a_gitlab_rule_about_changed_files_does_not_end_the_rules() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        ".gitlab-ci.yml",
        "test:\n  script: [cargo test]\n  rules:\n    - changes: ['docs/**']\n      when: never\n    - when: on_success\n",
    );
    drop(ok(root, &["ci", "import"]));
    assert!(read(root, "rasp.toml").contains("cargo test"));
}

#[test]
fn files_git_ignores_are_not_overwritten() {
    let dir = project(".");
    let root = dir.path();
    write(root, ".gitignore", "data/\n*.log\n");
    write(root, "data/mine", "work\n");
    write(
        root,
        CI,
        &workflow(
            "      - run: cargo --version > out.log\n      - run: echo x > data/mine\n      - run: cp out.log data/mine\n",
        ),
    );
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(!config.contains("data/mine"), "{config}");
    assert!(config.contains("out.log"), "{config}");
}

fn made_of(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    drop(git(dir.path(), &["init", "-q"]));
    for (name, text) in files {
        write(dir.path(), name, text);
    }
    drop(git(dir.path(), &["add", "-A"]));
    dir
}

#[test]
fn a_job_waits_for_what_a_left_out_job_waits_for() {
    let dir = made_of(&[("build.js", ""), ("integration.js", ""), ("smoke.js", "")]);
    let root = dir.path();
    let text = "on: push\njobs:\n  build:\n    runs-on: ubuntu-latest\n    steps:\n      - run: node build.js\n  integration:\n    needs: build\n    runs-on: ubuntu-latest\n    services:\n      db:\n        image: postgres\n    steps:\n      - run: node integration.js\n  preview:\n    needs: integration\n    environment: preview\n    runs-on: ubuntu-latest\n    steps:\n      - run: ./preview.sh\n  smoke:\n    needs: preview\n    runs-on: ubuntu-latest\n    steps:\n      - run: node smoke.js\n";
    write(root, CI, text);
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    let smoke = config.split("[tasks.smoke]").nth(1).unwrap();
    assert!(smoke.contains("deps = [\"build\"]"), "{config}");

    let dir = made_of(&[("build.js", ""), ("integration.js", ""), ("smoke.js", "")]);
    let root = dir.path();
    let text = "stages: [build, deploy, check]\nbuild:\n  stage: build\n  script: node build.js\n  artifacts:\n    paths: [dist]\npreview:\n  stage: deploy\n  environment: preview\n  script: ./preview.sh\nsmoke:\n  stage: check\n  needs: [preview]\n  script: node smoke.js\n";
    write(root, ".gitlab-ci.yml", text);
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    let smoke = config.split("[tasks.smoke]").nth(1).unwrap();
    assert!(smoke.contains("deps = [\"build\"]"), "{config}");
}

#[test]
fn two_compilers_never_share_one_build_folder() {
    let matrix = |steps: &str| {
        format!(
            "on: push\njobs:\n  native:\n    runs-on: ubuntu-latest\n    strategy:\n      matrix:\n        cxx: [g++, clang++]\n    env:\n      CXX: ${{{{ matrix.cxx }}}}\n    steps:\n{steps}"
        )
    };
    let dir = project(".");
    let root = dir.path();
    let is_afresh = |config: &str| {
        config.matches("build/CMakeCache.txt").count() == 2 && config.matches("rm -rf").count() == 2
    };
    let steps = "      - run: cmake -B ${{ github.workspace }}/build && cmake --build build\n";
    write(root, CI, &matrix(steps));
    let shown = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert!(
        shown.contains("in different ways, so each sets it up afresh"),
        "{shown}"
    );
    assert!(is_afresh(&config), "{config}");
    assert!(config.contains("CXX = \"clang++\""), "{config}");
    assert!(
        config.contains("\"$RASP_ROOT\"/build") || config.contains("\\\"$RASP_ROOT\\\"/build"),
        "{config}"
    );

    let apart =
        "      - run: cmake -B build-${{ matrix.cxx }} && cmake --build build-${{ matrix.cxx }}\n";
    write(root, CI, &matrix(apart));
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("CXX = \"clang++\""), "{config}");
    assert!(!config.contains("rm -rf"), "{config}");

    let jobs = "on: push\njobs:\n  minimal:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cmake -B build -DBUILD_TESTING=OFF && cmake --build build\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cmake -B build && cmake --build build && ctest --test-dir build\n";
    write(root, CI, jobs);
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(is_afresh(&config), "{config}");

    write(root, "Makefile", "test:\n\tcc -o t t.c\n");
    let jobs = "on: push\njobs:\n  gcc:\n    runs-on: ubuntu-latest\n    steps:\n      - run: make test\n  clang:\n    runs-on: ubuntu-latest\n    env:\n      CC: clang\n    steps:\n      - run: make test\n";
    write(root, CI, jobs);
    let shown = ok(root, &["ci", "import"]);
    assert!(
        shown.contains("clang: builds in the folder . that gcc builds in with another compiler"),
        "{shown}"
    );
}

#[test]
fn a_job_outside_the_pipeline_never_takes_the_place_of_one_inside() {
    let dir = made_of(&[("Makefile", "test:\n\tcargo test\nlint:\n\tcargo clippy\n")]);
    let root = dir.path();
    let job = |name: &str, flags: &str, target: &str, more: &str| {
        format!(
            "  {name}:\n    runs-on: ubuntu-latest\n{more}    env:\n      CFLAGS: {flags}\n    steps:\n      - run: make {target}\n"
        )
    };
    let jobs = [
        job(
            "asan",
            "-fsanitize=address",
            "test",
            "    continue-on-error: true\n",
        ),
        job("style", "-Wall", "lint", ""),
        job("unit", "-O2", "test", ""),
    ];
    write(root, CI, &format!("on: push\njobs:\n{}", jobs.concat()));
    let shown = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert!(config.contains("tasks = [\"style\", \"unit\"]"), "{config}");
    assert!(
        shown.contains("asan: builds in the folder . that unit builds in"),
        "{shown}"
    );
}

#[test]
fn a_job_waits_past_a_left_out_job_for_a_called_workflow() {
    let dir = made_of(&[
        ("build.js", ""),
        ("smoke.js", ""),
        (
            ".github/workflows/build.yml",
            "on: workflow_call\njobs:\n  make:\n    runs-on: ubuntu-latest\n    steps:\n      - run: node build.js\n",
        ),
    ]);
    let root = dir.path();
    let text = "on: push\njobs:\n  build:\n    uses: ./.github/workflows/build.yml\n  preview:\n    needs: build\n    environment: preview\n    runs-on: ubuntu-latest\n    steps:\n      - run: ./preview.sh\n  smoke:\n    needs: preview\n    runs-on: ubuntu-latest\n    steps:\n      - run: node smoke.js\n";
    write(root, CI, text);
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    let smoke = config.split("[tasks.smoke]").nth(1).unwrap();
    assert!(smoke.contains("deps = [\"build-make\"]"), "{config}");
}

#[test]
fn copies_and_archives_never_go_over_tracked_files() {
    let dir = made_of(&[
        ("config/app.yml", "a: 1\n"),
        ("fixtures/config/app.yml", "a: 2\n"),
        ("fixtures/other/new.yml", "a: 3\n"),
    ]);
    let root = dir.path();
    for risky in [
        "cp -r fixtures/. .",
        "cp -R fixtures/. ./",
        "cp -r fixtures/ .",
        "cp -rT fixtures/config config",
        "cp -r --no-target-directory fixtures/config config",
        "cp -r fixtures/config/ ./",
        "tar xzf ci.tgz",
        "tar -xf ci.tgz -C config",
        "cp -r --target-directory=. fixtures/config",
        "cp -r -t . fixtures/config",
        "unzip -o ci.zip -d config",
    ] {
        write(
            root,
            CI,
            &workflow(&format!("      - run: {risky}\n      - run: cargo test\n")),
        );
        let shown = ok(root, &["ci", "import"]);
        assert!(shown.contains("left out"), "{risky}: {shown}");
        assert!(!read(root, "rasp.toml").contains(risky), "{risky}");
    }
    let fine = "cp -r fixtures/other/. build-cache/";
    write(
        root,
        CI,
        &workflow(&format!("      - run: {fine}\n      - run: cargo test\n")),
    );
    drop(ok(root, &["ci", "import"]));
    assert!(read(root, "rasp.toml").contains(fine));
}

#[cfg(unix)]
#[test]
fn a_copy_out_of_a_folder_that_cannot_be_listed_is_left_out() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = made_of(&[
        ("config/app.yml", "a: 1\n"),
        ("fixtures/config/app.yml", "a: 2\n"),
    ]);
    let root = dir.path();
    let copies = "cp -r fixtures/. .";
    let steps = format!("      - run: {copies}\n      - run: cargo test\n");
    write(root, CI, &workflow(&steps));
    let closed = root.join("fixtures/config");
    let allow = |mode| {
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    allow(0o000);
    let shown = ok(root, &["ci", "import"]);
    allow(0o755);
    assert!(shown.contains("left out"), "{shown}");
    assert!(!read(root, "rasp.toml").contains(copies), "{shown}");
}

#[cfg(unix)]
#[test]
fn a_folder_of_workflows_that_cannot_be_listed_is_named() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = made_of(&[("Makefile", "lint:\n\techo a\n")]);
    let root = dir.path();
    write(root, CI, &workflow("      - run: cargo test\n"));
    let closed = root.join(".github/workflows");
    let allow = |mode| {
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    allow(0o000);
    let is_closed = std::fs::read_dir(&closed).is_err();
    let out = rasp(root, &["ci", "import", "--dry-run"]);
    allow(0o755);
    let said = text(&out.stderr);
    let is_named = said.contains("cannot read .github/workflows: permission denied");
    assert_eq!(is_named, is_closed, "{said}");
}

#[test]
fn a_step_that_only_fails_on_what_another_job_found_is_left_out() {
    let dir = made_of(&[]);
    let root = dir.path();
    let text = "on: push\njobs:\n  setup:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo fmt --check\n  gate:\n    needs: setup\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo test\n      - if: needs.setup.outputs.lint == 'failure'\n        run: exit 1\n      - if: needs.setup.outputs.docs == 'true'\n        run: cargo doc\n";
    write(root, CI, text);
    let shown = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert!(!config.contains("exit 1"), "{config}");
    assert!(config.contains("cargo doc"), "{config}");
    assert!(shown.contains("needs.setup.outputs.lint"), "{shown}");
}

#[test]
fn legs_that_sync_one_environment_run_one_at_a_time() {
    let dir = made_of(&[
        (
            "pyproject.toml",
            "[project]\nname = \"a\"\nversion = \"1\"\n",
        ),
        ("uv.lock", "version = 1\n"),
        (
            "Makefile",
            "lowest:\n\tuv sync --resolution lowest-direct\n",
        ),
    ]);
    let root = dir.path();
    let text = "on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    strategy:\n      matrix:\n        sync: ['uv sync', 'uv sync --extra fast']\n    steps:\n      - run: ${{ matrix.sync }}\n      - run: uv run pytest\n";
    write(root, CI, text);
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("parallel = 1"), "{config}");

    let text = "on: push\njobs:\n  slim:\n    runs-on: ubuntu-latest\n    steps:\n      - run: uv run pytest\n  fast:\n    runs-on: ubuntu-latest\n    steps:\n      - run: uv run --extra fast pytest\n";
    write(root, CI, text);
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("parallel = 1"), "{config}");

    let text = "on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    strategy:\n      matrix:\n        py: ['3.11', '3.12']\n    env:\n      UV_PYTHON: ${{ matrix.py }}\n    steps:\n      - run: uv venv\n      - run: uv run pytest\n";
    write(root, CI, text);
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("parallel = 1"), "{config}");
    assert!(config.contains("uv venv --allow-existing"), "{config}");
}

#[test]
fn says_where_the_files_of_an_earlier_job_are() {
    let dir = made_of(&[("build.js", ""), (".gitignore", "dist/\n")]);
    let root = dir.path();
    let text = |path: &str| {
        format!(
            "on: push\njobs:\n  build:\n    runs-on: ubuntu-latest\n    steps:\n      - run: node build.js\n      - uses: actions/upload-artifact@v4\n        with:\n          path: dist\n  size:\n    needs: build\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/download-artifact@v4\n        with:\n          path: {path}\n      - run: test -d {path}\n"
        )
    };
    write(root, CI, &text("artifacts"));
    let shown = ok(root, &["ci", "import"]);
    assert!(
        shown.contains("size gets the files of an earlier job in artifacts"),
        "{shown}"
    );
    write(root, CI, &text("dist"));
    let shown = ok(root, &["ci", "import"]);
    assert!(!shown.contains("gets the files"), "{shown}");
}

#[test]
fn jobs_run_one_at_a_time_unless_the_project_says_more() {
    let dir = made_of(&[("e2e.js", ""), ("server.js", "")]);
    let root = dir.path();
    let text = "on: push\njobs:\n  e2e:\n    runs-on: ubuntu-latest\n    strategy:\n      matrix:\n        browser: [chromium, firefox]\n    env:\n      BROWSER: ${{ matrix.browser }}\n    steps:\n      - run: node server.js &\n      - run: node e2e.js\n";
    write(root, CI, text);
    let shown = ok(root, &["ci", "import"]);
    assert!(shown.contains("runs them one at a time"), "{shown}");
    let config = read(root, "rasp.toml");
    assert!(config.contains("parallel = 1"), "{config}");
    write(
        root,
        "rasp.toml",
        &config.replace("parallel = 1", "parallel = 3"),
    );
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("parallel = 3"), "{config}");

    write(root, CI, &workflow("      - run: node e2e.js\n"));
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    drop(ok(root, &["ci", "import"]));
    assert!(!read(root, "rasp.toml").contains("parallel"));
}

#[test]
fn names_what_goes_with_a_step_that_is_left_out() {
    let dir = made_of(&[("CMakeLists.txt", "")]);
    let root = dir.path();
    let flat = "      - run: |\n          sudo apt-get update\n          sudo apt-get install -y \\\n            ninja-build\n          cmake -B build \\\n            -DCMAKE_BUILD_TYPE=Debug\n          ctest --test-dir build\n";
    write(root, CI, &workflow(flat));
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("ctest --test-dir build"), "{config}");
    assert!(!config.contains("apt-get"), "{config}");

    let block = "      - run: cmake --version\n      - run: |\n          if test -e x; then\n            sudo apt-get install -y ninja-build\n          fi\n          cmake -B build\n          ctest --test-dir build\n";
    write(root, CI, &workflow(block));
    let shown = ok(root, &["ci", "import"]);
    assert!(
        shown.contains("the whole step is left out, also cmake, ctest"),
        "{shown}"
    );
}

#[test]
fn a_lock_file_is_never_resolved_anew() {
    let dir = made_of(&[
        ("uv.lock", "version = 1\n"),
        ("pyproject.toml", "[project]\nname = \"a\"\n"),
    ]);
    let root = dir.path();
    let matrix = |env: &str, step: &str| {
        format!(
            "on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    strategy:\n      matrix:\n        how: [lowest, lowest-direct]\n{env}    steps:\n      - run: python --version\n      - run: {step}\n"
        )
    };
    let usual = "on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    env:\n      UV_RESOLUTION: highest\n    steps:\n      - run: uv sync\n      - run: uv run --no-sync --resolution lowest python --version\n";
    write(root, CI, usual);
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("uv run --no-sync"), "{config}");
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    let by_env = matrix(
        "    env:\n      UV_RESOLUTION: ${{ matrix.how }}\n",
        "uv sync",
    );
    for text in [
        matrix("", "uv sync --resolution ${{ matrix.how }}"),
        matrix("", "uv sync --upgrade"),
        matrix("", "uv run --resolution=lowest-direct pytest"),
        matrix("", "uv run --python 3 --resolution lowest-direct python -V"),
        matrix("", "UV_RESOLUTION=lowest-direct uv sync"),
        matrix("", "make lowest"),
        by_env,
    ] {
        write(root, CI, &text);
        let out = rasp(root, &["ci", "import", "--dry-run"]);
        let shown = String::from_utf8_lossy(&out.stdout);
        let has_task = shown
            .lines()
            .any(|line| line.starts_with('+') && line.contains("uv "));
        assert!(!has_task, "{text}: {shown}");
    }
}

#[test]
fn a_job_that_only_installs_is_no_check() {
    let dir = made_of(&[("package.json", "{\"name\": \"a\"}\n"), ("a.js", "")]);
    let root = dir.path();
    write(
        root,
        ".gitlab-ci.yml",
        "before_script:\n  - npm ci --cache .npm --prefer-offline\nunit:\n  parallel: 3\n  script: npx jest --ci --shard=$CI_NODE_INDEX/$CI_NODE_TOTAL\nother:\n  script: node --test a.js\n",
    );
    let shown = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert!(!config.contains("tasks.unit"), "{shown}{config}");
}

#[test]
fn a_verdict_read_from_the_environment_keeps_the_job_out() {
    let dir = made_of(&[]);
    let root = dir.path();
    let steps = "      - run: cargo test || echo \"FAILED=1\" >> $GITHUB_ENV\n      - if: env.FAILED == '1'\n        run: exit 1\n";
    write(root, CI, &workflow(steps));
    let out = rasp(root, &["ci", "import"]);
    let shown = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(shown.contains("not in the ci pipeline"), "{shown}");
}

fn legs(matrix: &str, env: &str, steps: &str) -> String {
    format!(
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    strategy:\n      matrix:\n        {matrix}\n{env}    steps:\n{steps}"
    )
}

#[test]
fn a_build_folder_is_found_wherever_it_is_named() {
    let presets = r#"{"version": 3, "configurePresets": [
  {"name": "base", "hidden": true, "binaryDir": "${sourceDir}/build"},
  {"name": "ssl", "inherits": "base", "cacheVariables": {"WITH_SSL": "ON"}},
  {"name": "plain", "inherits": ["base"]},
  {"name": "own", "binaryDir": "out/${presetName}"},
  {"name": "far", "binaryDir": "$env{HOME}/out"}
]}
"#;
    let dir = made_of(&[
        ("CMakeLists.txt", ""),
        ("CMakePresets.json", presets),
        ("a/CMakeLists.txt", ""),
        ("b/CMakeLists.txt", ""),
    ]);
    let root = dir.path();
    let options = "opts: [\"-DWITH_SSL=ON\", \"\"]";
    let given = "    env:\n      OPTS: ${{ matrix.opts }}\n";
    let step = |run: &str| {
        format!(
            "      - run: |\n          {}\n",
            run.replace('\n', "\n          ")
        )
    };
    for (text, folders) in [
        (
            legs(
                options,
                given,
                &step("cmake -B build $OPTS\ncmake --build build"),
            ),
            "build",
        ),
        (
            legs(
                options,
                "",
                &step("BUILD=build\ncmake -B $BUILD ${{ matrix.opts }}"),
            ),
            "build",
        ),
        (
            legs(
                options,
                "",
                &step("mkdir -p build && pushd build\ncmake .. ${{ matrix.opts }}"),
            ),
            "build",
        ),
        (
            legs(
                options,
                "",
                &step("(cd a && cmake -B build .)\n(cd b && cmake -B build . ${{ matrix.opts }})"),
            ),
            "b/build",
        ),
        (
            legs(
                "p: [ssl, plain]",
                "",
                &step("cmake --preset ${{ matrix.p }}\ncmake --build build"),
            ),
            "build",
        ),
        (
            legs(options, "", &step("cmake --preset=own ${{ matrix.opts }}")),
            "out/own",
        ),
    ] {
        write(root, CI, &text);
        drop(rasp(root, &["ci", "import"]));
        let config = read(root, "rasp.toml");
        let wanted = format!(
            "\nrm -rf \"{folders}/CMakeCache.txt\" \"{folders}/CMakeFiles\" \"{folders}\"/_deps/*-subbuild \"{folders}\"/*-prefix\n"
        );
        assert_eq!(config.matches(&wanted).count(), 2, "{text}\n{config}");
        std::fs::remove_file(root.join("rasp.toml")).unwrap();
    }
    for run in [
        "cmake -B /tmp/x/build ${{ matrix.opts }}",
        "cmake -B \"build/$(uname)\" ${{ matrix.opts }}",
        "cmake --preset far ${{ matrix.opts }}",
    ] {
        write(
            root,
            CI,
            &legs(options, "", &step(&format!("cmake --version\n{run}"))),
        );
        let out = rasp(root, &["ci", "import"]);
        let shown = String::from_utf8_lossy(&out.stdout).into_owned();
        let config = std::fs::read_to_string(root.join("rasp.toml")).unwrap_or_default();
        assert!(!config.contains("rm -rf"), "{run}\n{config}");
        assert!(config.matches("[tasks.").count() < 2, "{run}\n{config}");
        assert!(shown.contains("left out"), "{run}\n{shown}");
        drop(std::fs::remove_file(root.join("rasp.toml")));
    }
}

#[test]
fn make_with_other_variables_never_tests_what_another_leg_built() {
    let compiled = "test: t\n\tls t\nt: t.c\n\t$(CC) -DBACKEND_$(BACKEND) -o t t.c\n";
    let dir = made_of(&[("Makefile", compiled), ("t.c", ""), (".gitignore", "t\n")]);
    let root = dir.path();
    let given = "    env:\n      BACKEND: ${{ matrix.backend }}\n";
    let by_word = "      - run: make test BACKEND=${{ matrix.backend }}\n";
    for text in [
        legs("backend: [good, bad]", "", by_word),
        legs("backend: [good, bad]", given, "      - run: make test\n"),
    ] {
        write(root, CI, &text);
        let shown = ok(root, &["ci", "import"]);
        assert!(
            shown.contains("a-bad: builds in the folder . that a-good builds in"),
            "{text}\n{shown}"
        );
    }
    let cleaned = "      - run: make clean && make test BACKEND=${{ matrix.backend }}\n";
    write(
        root,
        "Makefile",
        &format!("{compiled}clean:\n\trm -f build/t\n"),
    );
    write(root, CI, &legs("backend: [good, bad]", "", cleaned));
    drop(ok(root, &["ci", "import"]));
    assert!(read(root, "rasp.toml").contains("BACKEND=bad"), "cleaned");
    write(root, "Makefile", "test:\n\tls -d . $(BACKEND)\n");
    write(root, CI, &legs("backend: [good, bad]", "", by_word));
    drop(ok(root, &["ci", "import"]));
    assert!(
        read(root, "rasp.toml").contains("BACKEND=bad"),
        "nothing is compiled"
    );
}

#[test]
fn names_every_step_of_a_job_with_only_installs_left() {
    let dir = made_of(&[("go.mod", "module a\n")]);
    let root = dir.path();
    let steps = "      - run: go mod download && go vet ./...\n      - uses: acme/scan@v1\n";
    write(root, CI, &workflow(steps));
    let out = rasp(root, &["ci", "import"]);
    let shown = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(!shown.contains("only prepares"), "{shown}");
    let steps = "      - run: npm ci && npm install --no-audit\n      - uses: acme/scan@v1\n";
    write(root, CI, &workflow(steps));
    let out = rasp(root, &["ci", "import"]);
    let shown = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        shown.contains("only prepares for the steps that are left out"),
        "{shown}"
    );
    let steps = "      - run: go mod verify\n      - uses: acme/scan@v1\n";
    write(root, CI, &workflow(steps));
    drop(ok(root, &["ci", "import"]));
    assert!(read(root, "rasp.toml").contains("go mod verify"));
}

#[test]
fn a_verdict_counts_for_the_steps_it_names() {
    let dir = made_of(&[("bad.sh", "exit 1\n"), ("good.sh", "exit 0\n")]);
    let root = dir.path();
    let two = |judge: &str| {
        workflow(&format!(
            "      - id: lint\n        run: sh bad.sh\n        continue-on-error: true\n      - id: unit\n        run: sh good.sh\n        continue-on-error: true\n{judge}"
        ))
    };
    let red = [
        "      - if: steps.lint.outcome == 'failure'\n        run: echo \"::error::lint failed\" && exit 1\n",
        "      - if: always() && contains(steps.*.outcome, 'failure')\n        run: |\n          {\n            echo no\n            exit 1\n          }\n",
        "      - if: steps.lint.outcome == 'failure'\n        run: sh bad.sh\n",
        "      - if: always() && (steps.lint.outcome == 'failure' || steps.unit.outcome == 'failure')\n        run: exit 1\n",
        "      - env:\n          LINT: ${{ steps.lint.outcome }}\n        run: |\n          if [ \"$LINT\" != success ]; then\n            exit 1\n          fi\n",
    ];
    for judge in red {
        write(root, CI, &two(judge));
        drop(ok(root, &["ci", "import"]));
        assert_eq!(rasp(root, &["ci"]).status.code(), Some(1), "{judge}");
    }
    let green = [
        "      - run: |\n          echo \"Lint: ${{ steps.lint.outcome }}\"\n          if [ \"${{ steps.unit.outcome }}\" = \"failure\" ]; then exit 1; fi\n",
        "      - if: steps.unit.outcome == 'failure'\n        run: exit 1\n",
        "      - if: steps.lint.outcome == 'failure'\n        continue-on-error: true\n        run: exit 1\n",
    ];
    for judge in green {
        write(root, CI, &two(judge));
        drop(ok(root, &["ci", "import"]));
        assert_eq!(rasp(root, &["ci"]).status.code(), Some(0), "{judge}");
    }
    for unclear in [
        "      - if: steps.lint.outcome == 'failure' && steps.unit.outcome == 'failure'\n        run: exit 1\n",
        "      - if: steps.lint.outcome == 'failure'\n        run: if test -e strict; then exit 1; fi\n",
        "      - if: steps.lint.outcome == 'failure'\n        run: sh bad.sh --last-failed\n",
    ] {
        write(root, CI, &two(unclear));
        let shown = ok(root, &["ci", "import"]);
        assert!(shown.contains("not in the ci pipeline"), "{shown}");
    }
}

#[test]
fn says_when_two_jobs_write_what_a_third_one_reads() {
    let dir = made_of(&[("build.js", ""), ("test.js", ""), (".gitignore", "dist\n")]);
    let root = dir.path();
    let build = |name: &str| {
        format!(
            "  {name}:\n    runs-on: ubuntu-latest\n    steps:\n      - run: node build.js --{name}\n      - uses: actions/upload-artifact@v4\n        with:\n          path: dist\n"
        )
    };
    let text = format!(
        "on: push\njobs:\n{}{}  test:\n    needs: new\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/download-artifact@v4\n        with:\n          path: dist\n      - run: node test.js\n",
        build("new"),
        build("old")
    );
    write(root, CI, &text);
    let shown = ok(root, &["ci", "import"]);
    assert!(
        shown.contains("new, old each write dist, and test reads it"),
        "{shown}"
    );
}

#[test]
fn a_build_inside_a_script_is_followed() {
    let dir = made_of(&[
        ("CMakeLists.txt", ""),
        (
            "ci/build.sh",
            "mkdir -p build\ncd build\ncmake .. $CMAKE_ARGS\ncmake --build .\n",
        ),
    ]);
    let root = dir.path();
    let by_matrix = legs(
        "cxx: [g++, clang++]",
        "    env:\n      CXX: ${{ matrix.cxx }}\n",
        "      - run: bash ci/build.sh\n",
    );
    let by_job = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: bash ci/build.sh\n  b:\n    runs-on: ubuntu-latest\n    steps:\n      - run: bash ci/build.sh\n        env:\n          CMAKE_ARGS: -DSTRICT=ON\n";
    for text in [by_matrix.as_str(), by_job] {
        write(root, CI, text);
        drop(ok(root, &["ci", "import"]));
        let config = read(root, "rasp.toml");
        assert_eq!(
            config.matches("\nrm -rf \"build/CMakeCache").count(),
            2,
            "{config}"
        );
    }
}

#[test]
fn a_configure_script_with_other_options_is_another_build() {
    let dir = made_of(&[("configure", "echo ok > config.h\n"), ("Makefile.in", "")]);
    let root = dir.path();
    let text = legs(
        "options: [\"\", \"--enable-strict\"]",
        "",
        "      - run: sh ./configure ${{ matrix.options }}\n      - run: make\n      - run: make check\n",
    );
    write(root, CI, &text);
    let shown = ok(root, &["ci", "import"]);
    assert!(shown.contains("builds in the folder . that"), "{shown}");
}

#[test]
fn a_makefile_that_compiles_nothing_keeps_every_job() {
    let go = "test:\n\tgo test $(GOFLAGS) -coverprofile=coverage.out golang.org/x/tools ./...\n";
    let dir = made_of(&[("Makefile", go), ("go.mod", "module a\n")]);
    let root = dir.path();
    let text = "on: push\njobs:\n  plain:\n    runs-on: ubuntu-latest\n    steps:\n      - run: make test\n  race:\n    runs-on: ubuntu-latest\n    steps:\n      - run: make test GOFLAGS=-race\n";
    write(root, CI, text);
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("tasks = [\"plain\", \"race\"]"), "{config}");
    write(root, "Makefile", "test:\n\tcd src && $(MAKE) $@\n");
    write(root, "src/Makefile", "test:\n\tls\n");
    write(
        root,
        CI,
        &text.replace("GOFLAGS=-race", "SANITIZER=address"),
    );
    let shown = ok(root, &["ci", "import"]);
    assert!(shown.contains("race: builds in the folder"), "{shown}");
}

#[test]
fn a_build_folder_outside_the_project_is_refused() {
    let dir = made_of(&[("CMakeLists.txt", "")]);
    let root = dir.path();
    let steps = "      - run: cargo test\n      - run: cmake -S . -B ../build\n      - run: cmake --build ../build\n      - run: ctest --test-dir ../build\n      - run: cmake -B../build\n";
    write(root, CI, &workflow(steps));
    let shown = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert!(!config.contains("../build"), "{config}");
    assert_eq!(
        shown.matches("writes outside the project").count(),
        4,
        "{shown}"
    );
}

#[test]
fn an_action_that_a_later_step_judges_fails_the_job() {
    let dir = made_of(&[]);
    let root = dir.path();
    let steps = "      - id: lint\n        uses: golangci/golangci-lint-action@v6\n        continue-on-error: true\n      - if: steps.lint.outcome == 'failure'\n        run: exit 1\n";
    write(root, CI, &workflow(steps));
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("golangci-lint run"), "{config}");
    assert!(!config.contains("set +e"), "{config}");

    let text = "on: push\njobs:\n  ci:\n    runs-on: ubuntu-latest\n    outputs:\n      lint: ${{ steps.lint.outcome }}\n    steps:\n      - id: lint\n        run: ls none\n        continue-on-error: true\n  gate:\n    needs: ci\n    runs-on: ubuntu-latest\n    steps:\n      - if: needs.ci.outputs.lint == 'failure'\n        run: exit 1\n";
    write(root, CI, text);
    let shown = ok(root, &["ci", "import"]);
    assert!(
        shown.contains("another job looks at the result of `lint`"),
        "{shown}"
    );
}

const AUTOTOOLS: &str = "      - run: ./autogen.sh\n      - run: ./configure --enable-werror\n      - run: make -j2\n      - run: make check\n";

#[test]
fn make_is_kept_when_its_makefile_is_made_first() {
    let dir = made_of(&[
        ("autogen.sh", "#!/bin/sh\nautoreconf -fi\n"),
        ("configure.ac", "AC_INIT\n"),
        ("Makefile.in", ""),
        (".gitignore", "/configure\n/Makefile\n"),
    ]);
    let root = dir.path();
    write(root, CI, &legs("os: [a]", "", AUTOTOOLS));
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    for step in ["./autogen.sh", "--enable-werror", "make -j2", "make check"] {
        assert!(config.contains(step), "{step}: {config}");
    }
    let made = "#! /bin/sh\n# Guess values.\n# Generated by GNU Autoconf 2.71.\nemulate sh\nalias -g a=b\n";
    write(root, "configure", made);
    let shown = ok(root, &["ci", "import"]);
    assert!(shown.contains("nothing changed"), "{shown}");
    assert_eq!(read(root, "rasp.toml"), config, "once it is made");
}

#[test]
fn make_goes_with_the_configure_script_that_is_left_out() {
    let dir = made_of(&[
        ("autogen.sh", "#!/bin/sh\nautoreconf -fi\n"),
        ("configure", "#!/bin/sh\nfrobnicate --all\n"),
        ("Makefile.in", ""),
    ]);
    let root = dir.path();
    write(root, CI, &legs("os: [a]", "", AUTOTOOLS));
    let shown = rasp(root, &["ci", "import"]);
    let shown = format!("{}{}", text(&shown.stdout), text(&shown.stderr));
    assert!(
        shown.contains("needs the Makefile of a configure script"),
        "{shown}"
    );
    assert!(
        !root.join("rasp.toml").exists(),
        "nothing is left to check: {shown}"
    );
    write(root, "rasp.toml", "[ci]\nallow = [\"./configure\"]\n");
    drop(ok(root, &["ci", "import"]));
    assert!(read(root, "rasp.toml").contains("make check"), "allowed");
}

#[test]
fn a_test_script_waits_for_the_build_it_reads() {
    let dir = made_of(&[
        (
            "package.json",
            "{ \"scripts\": { \"test\": \"node test/a.js\", \"lint\": \"node lint.js\", \"build\": \"node build.js\" } }\n",
        ),
        (
            "test/a.js",
            "if (require('fs').readFileSync('dist/out', 'utf8') !== 'good') process.exit(1);\n",
        ),
        ("lint.js", ""),
        (
            "build.js",
            "const fs = require('fs');\nfs.mkdirSync('dist', { recursive: true });\nfs.writeFileSync('dist/out', fs.readFileSync('src.txt', 'utf8').trim());\n",
        ),
        ("src.txt", "good\n"),
        (".gitignore", "dist\n.rasp\n"),
    ]);
    let root = dir.path();
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    let test = config.split("[tasks.test]").nth(1).unwrap();
    assert!(test.contains("deps = [\"build\"]"), "{config}");
    if Command::new("node").arg("--version").output().is_err() {
        return;
    }
    drop(ok(root, &["ci"]));
    write(root, "src.txt", "bad\n");
    for args in [&["ci", "--job", "test"][..], &["ci"]] {
        let out = rasp(root, args);
        assert_eq!(
            out.status.code(),
            Some(1),
            "{args:?}: {}",
            text(&out.stdout)
        );
    }
}

fn job(steps: &str) -> String {
    format!("on: push\njobs:\n  docs:\n    runs-on: ubuntu-latest\n    steps:\n{steps}")
}

#[test]
fn a_script_that_rewrites_tracked_files_is_left_out() {
    let trim = "my $f = $ARGV[0];\nopen(F, \"<\", $f); my @l = <F>; close(F);\nopen(O, \">\", $f); print O @l; close(O);\n";
    let edit = "import sys\nfor path in sys.argv[1:]:\n    text = open(path).read()\n    open(path, 'w').write(text)\n";
    let bump = "const file = new URL('../package.json', import.meta.url);\nfs.writeFileSync(file, '{}');\n";
    let look = "import sys\nfor path in sys.argv[1:]:\n    print(open(path).read())\n";
    for (run, is_kept) in [
        (
            "git ls-files '*.md' -z | xargs -0 -n1 perl tools/trim.pl",
            false,
        ),
        ("perl tools/trim.pl docs/tea.md", false),
        ("python3 tools/edit.py docs/*.md", false),
        ("python3 tools/edit.py --check docs/*.md", true),
        ("python3 tools/edit.py build/out.md", true),
        ("node tools/bump.mjs", false),
        ("npx oxfmt", false),
        ("npx oxfmt --check", true),
        ("yarn install --no-immutable", false),
        ("python3 tools/look.py docs/tea.md", true),
    ] {
        let dir = project(".");
        let root = dir.path();
        write(root, "docs/tea.md", "# Tea\n");
        write(root, "package.json", "{}\n");
        write(root, "tools/trim.pl", trim);
        write(root, "tools/edit.py", edit);
        write(root, "tools/bump.mjs", bump);
        write(root, "tools/look.py", look);
        write(
            root,
            ".github/workflows/ci.yml",
            &job(&format!(
                "      - run: |\n          {run}\n      - run: vale docs\n"
            )),
        );
        drop(git(root, &["add", "-A"]));
        let said = ok(root, &["ci", "import"]);
        assert_eq!(
            !said.contains("changes files that are in git"),
            is_kept,
            "{run}:\n{said}"
        );
    }
}

#[test]
fn a_job_that_lost_its_build_never_tests_what_an_older_one_left() {
    let steps = "      - name: Build\n        run: frob build src/app.c -o src/app\n      - run: ./src/app test all\n";
    let gitlab =
        "docs:\n  script:\n    - frob build src/app.c -o src/app\n    - ./src/app test all\n";
    for (file, text) in [
        (".github/workflows/ci.yml", job(steps)),
        (".gitlab-ci.yml", gitlab.to_owned()),
    ] {
        let dir = project(".");
        let root = dir.path();
        write(root, ".gitignore", "/src/app\n");
        write(root, "src/app", "#!/bin/sh\nexit 0\n");
        write(root, file, &text);
        let said = ok(root, &["ci", "import"]);
        assert!(
            said.contains("docs (not in the ci pipeline:")
                && said.contains("is left out, and a later step"),
            "{said}"
        );
        let config = read(root, "rasp.toml");
        assert!(!config.contains("cache = true"), "{config}");
    }
}

#[test]
fn a_build_lost_to_a_secret_or_an_install_is_a_lost_build() {
    for steps in [
        "      - run: make build\n        env:\n          TOKEN: ${{ secrets.TOKEN }}\n      - run: ./build/tests all\n",
        "      - run: sudo apt-get install -y gcc && make build\n      - run: ./build/tests all\n",
        "      - run: sudo make build\n      - run: ./build/tests all\n",
    ] {
        let dir = project(".");
        let root = dir.path();
        write(root, ".gitignore", "/build/\n");
        write(root, "Makefile", "build:\n\tcc -o build/tests a.c\n");
        write(root, "build/tests", "#!/bin/sh\nexit 0\n");
        write(root, ".github/workflows/ci.yml", &job(steps));
        let said = ok(root, &["ci", "import"]);
        assert!(said.contains("is left out, and a later step"), "{said}");
        let config = read(root, "rasp.toml");
        assert!(!config.contains("cache = true"), "{config}");
    }
}

#[test]
fn a_job_never_tests_what_a_job_that_is_left_out_would_build() {
    let github = "on: push\njobs:\n  build:\n    runs-on: ubuntu-latest\n    steps:\n      - run: frob build\n      - uses: actions/upload-artifact@v4\n        with:\n          path: dist\n  smoke:\n    needs: build\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/download-artifact@v4\n        with:\n          path: dist\n      - run: npm test\n";
    let gitlab = "stages: [build, test]\nbuild:\n  stage: build\n  script: [frob build]\n  artifacts:\n    paths: [dist]\nsmoke:\n  stage: test\n  script: [npm test]\n";
    for (file, text) in [
        (".github/workflows/ci.yml", github),
        (".gitlab-ci.yml", gitlab),
    ] {
        let dir = project(".");
        let root = dir.path();
        write(
            root,
            "package.json",
            "{ \"scripts\": { \"test\": \"node test.js\" } }\n",
        );
        write(root, "test.js", "require('./dist');\n");
        write(root, file, text);
        let said = ok(root, &["ci", "import"]);
        assert!(
            said.contains("uses what build makes, which is not in the ci pipeline"),
            "{said}"
        );
        assert!(!read(root, "rasp.toml").contains("cache = true"), "{file}");
    }
}

#[test]
fn a_download_counts_through_other_jobs_and_for_each_matrix_run() {
    let through = "on: push\njobs:\n  build:\n    runs-on: ubuntu-latest\n    steps:\n      - run: frob build\n      - uses: actions/upload-artifact@v4\n        with:\n          path: dist\n  lint:\n    needs: build\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo fmt --check\n  smoke:\n    needs: lint\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/download-artifact@v4\n        with:\n          path: dist\n      - run: cargo test\n";
    let legs = "on: push\njobs:\n  build:\n    strategy:\n      matrix:\n        make: [cargo build, frob build]\n    runs-on: ubuntu-latest\n    steps:\n      - run: ${{ matrix.make }}\n      - run: cargo doc\n      - uses: actions/upload-artifact@v4\n        with:\n          path: dist\n  smoke:\n    needs: build\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/download-artifact@v4\n        with:\n          path: dist\n      - run: cargo test\n";
    for text in [through, legs] {
        let dir = project(".");
        let root = dir.path();
        write(root, ".github/workflows/ci.yml", text);
        let said = ok(root, &["ci", "import"]);
        assert!(
            said.contains("smoke (not in the ci pipeline: uses what build makes"),
            "{said}"
        );
    }
}

#[test]
fn a_download_from_a_job_with_an_unknown_action_is_a_lost_build() {
    let text = "on: push\njobs:\n  package:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: someone/builds-and-uploads@v2\n  smoke:\n    needs: package\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/download-artifact@v4\n        with:\n          path: dist\n      - run: cargo test\n";
    let dir = project(".");
    let root = dir.path();
    write(root, ".github/workflows/ci.yml", text);
    let said = ok(root, &["ci", "import"]);
    assert!(
        said.contains("smoke (not in the ci pipeline: uses what package makes"),
        "{said}"
    );
}

#[test]
fn a_called_workflow_that_lost_its_build_gives_no_files() {
    let dir = project(".");
    let root = dir.path();
    let caller = "on: push\njobs:\n  build:\n    uses: ./.github/workflows/build.yml\n  smoke:\n    needs: build\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/download-artifact@v4\n        with:\n          path: dist\n      - run: cargo test\n  passed:\n    needs: lint\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo passed\n  lint:\n    needs: changed\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo fmt --check\n  changed:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: someone/paths@v1\n";
    let build = "on: workflow_call\njobs:\n  app:\n    runs-on: ubuntu-latest\n    steps:\n      - run: frob build\n      - uses: actions/upload-artifact@v4\n        with:\n          path: dist\n  docs:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo doc\n";
    write(root, ".github/workflows/ci.yml", caller);
    write(root, ".github/workflows/build.yml", build);
    let said = ok(root, &["ci", "import"]);
    assert!(
        said.contains("smoke (not in the ci pipeline: uses what build-app makes"),
        "{said}"
    );
    assert!(!said.contains("passed (not in"), "lint runs: {said}");
}

#[test]
fn an_upload_inside_a_local_action_counts() {
    let workflow = |uses: &str| {
        "on: push\njobs:\n  build:\n    runs-on: ubuntu-latest\n    steps:\n      - run: frob build\n      - uses: LOCAL\n  lint:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo fmt --check\n      - uses: actions/upload-artifact@v4\n        with:\n          path: report\n  smoke:\n    needs: [build, lint]\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/download-artifact@v4\n        with:\n          path: dist\n      - run: cargo test\n".replace("LOCAL", uses)
    };
    let action = "runs:\n  using: composite\n  steps:\n    - uses: actions/upload-artifact@v4\n      with:\n        path: dist\n";
    for (uses, file) in [
        ("./.github/actions/up", ".github/actions/up/action.yml"),
        ("./", "action.yml"),
    ] {
        let dir = project(".");
        let root = dir.path();
        write(root, ".github/workflows/ci.yml", &workflow(uses));
        write(root, file, action);
        let said = ok(root, &["ci", "import"]);
        assert!(
            said.contains("smoke (not in the ci pipeline: uses what build makes"),
            "{said}"
        );
    }
}

#[test]
fn a_gitlab_job_that_takes_no_files_stays_in() {
    for (key, is_in) in [
        ("dependencies: []", true),
        ("needs: [{job: build, artifacts: false}]", true),
        ("needs: [build]", false),
        ("dependencies: !reference [.files, dependencies]", false),
        ("needs: !reference [.files, needs]", false),
    ] {
        let dir = project(".");
        let root = dir.path();
        let text = format!(
            "stages: [build, test]\nbuild:\n  stage: build\n  script: [frob build]\n  artifacts:\n    paths: [dist]\nsmoke:\n  stage: test\n  {key}\n  script: [cargo test]\n"
        );
        write(root, ".gitlab-ci.yml", &text);
        let said = ok(root, &["ci", "import"]);
        assert_eq!(
            !said.contains("not in the ci pipeline"),
            is_in,
            "{key}: {said}"
        );
    }
}

#[test]
fn a_job_that_says_all_passed_needs_the_others() {
    let text = |run: &str| {
        format!(
            "on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - run: {run}\n  passed:\n    needs: test\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo \"all passed\"\n"
        )
    };
    for (run, is_outside) in [("frob test", true), ("cargo test", false)] {
        let dir = project(".");
        let root = dir.path();
        write(root, ".github/workflows/ci.yml", &text(run));
        let said = ok(root, &["ci", "import"]);
        assert_eq!(
            said.contains("only reports on other jobs, and test is not in the ci pipeline"),
            is_outside,
            "{said}"
        );
    }
}

#[test]
fn a_gate_job_is_known_in_every_form() {
    for gate in [
        "if [ \"$RESULT\" != success ]; then exit 1; fi; echo all green",
        "if [[ \"$RESULT\" == *failure* ]]; then exit 1; fi",
        "for r in $RESULT; do if [ $r != success ]; then exit 1; fi; done",
        "case \"$RESULT\" in success) echo ok ;; *) exit 1 ;; esac",
        "echo \"$RESULT\" | grep -q success",
        "echo \"$RESULT\" | while read -r r; do [ \"$r\" = success ] || exit 1; done",
    ] {
        let dir = project(".");
        let root = dir.path();
        let text = format!(
            "on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - run: frob test\n  passed:\n    needs: test\n    runs-on: ubuntu-latest\n    steps:\n      - env:\n          RESULT: success\n        run: |\n          {gate}\n"
        );
        write(root, ".github/workflows/ci.yml", &text);
        let said = ok(root, &["ci", "import"]);
        let wanted = "only reports on other jobs, and test is not in the ci pipeline";
        assert!(said.contains(wanted), "{gate}: {said}");
    }
}

fn in_the_pipeline(steps: &str) -> (bool, String) {
    let (out, said) = imported(steps);
    assert_eq!(out, Some(0), "{said}");
    (!said.contains("not in the ci pipeline"), said)
}

fn imported(steps: &str) -> (Option<i32>, String) {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        ".gitignore",
        "/target/\n/dist/\n.venv\nnode_modules\n",
    );
    let file = format!("on: push\njobs:\n  unit:\n    runs-on: ubuntu-latest\n    steps:\n{steps}");
    write(root, ".github/workflows/ci.yml", &file);
    let out = rasp(root, &["ci", "import"]);
    (out.status.code(), text(&out.stdout) + &text(&out.stderr))
}

#[test]
fn a_build_lost_in_any_form_keeps_the_job_out() {
    for steps in [
        "      - env:\n          TOKEN: ${{ secrets.TOKEN }}\n        run: cargo build --release --config $TOKEN\n      - run: ./target/release/shop --selftest\n",
        "      - if: steps.x.outputs.y == 'true'\n        run: cargo build --release\n      - run: ./target/release/shop --selftest\n",
        "      - uses: docker/build-push-action@v6\n        with:\n          load: true\n          tags: shop:test\n      - run: cargo test\n",
        "      - uses: acme/build-app@v1\n        if: github.actor == 'mira'\n      - run: cargo test\n",
        "      - uses: acme/retry@v3\n        with:\n          command: npm run build\n      - run: cargo test\n",
        "      - uses: goreleaser/goreleaser-action@v6\n      - run: ./dist/shop selftest\n",
        "      - uses: Wandalen/wretry.action@v3\n        with:\n          action: docker/build-push-action@v6\n      - run: cargo test\n",
        "      - run: cargo fmt --check\n      - uses: acme/fetch@v1\n      - run: ./dist/shop selftest\n",
        "      - run: cargo build\n      - uses: acme/fetch@v1\n      - run: ./dist/shop selftest\n",
        "      - uses: actions/download-artifact@v4\n        with:\n          run-id: 5\n      - run: ./dist/shop selftest\n",
        "      - uses: acme/fetch@v1\n      - run: node dist/shop.js\n",
        "      - uses: acme/fetch@v1\n      - run: |\n          cd dist\n          ./shop selftest\n",
        "      - if: github.base_ref == 'main'\n        run: npx tsc -p .\n      - run: cargo test\n",
        "      - if: startsWith(github.ref, 'refs/tags/') == false\n        run: npm run build\n      - run: cargo test\n",
        "      - uses: actions/github-script@v7\n        with:\n          script: await exec.exec('make', ['build'])\n      - run: cargo test\n",
        "      - uses: acme/fetch@v1\n      - run: cargo test\n      - run: ./dist/shop selftest\n",
        "      - uses: acme/fetch@v1\n      - run: |\n          (cd src && ls)\n          cd $GITHUB_WORKSPACE\n          ./dist/shop selftest\n",
        "      - uses: acme/fetch@v1\n      - run: unzip -o app.zip -d dist\n      - run: ./dist/shop selftest\n",
        "      - uses: actions/github-script@v7\n        with:\n          script: fs.writeFileSync('dist/shop', asset.data)\n      - run: ./dist/shop selftest\n",
        "      - uses: actions/github-script@v7\n        with:\n          script: await pipeline(res.body, fs.createWriteStream('dist/shop'))\n      - run: ./dist/shop selftest\n",
        "      - uses: acme/fetch@v1\n      - run: ./dist/shop selftest\n",
    ] {
        let (is_in, said) = in_the_pipeline(steps);
        assert!(!is_in, "{steps}{said}");
    }
}

#[test]
fn a_setup_step_or_an_action_that_builds_nothing_keeps_the_job_in() {
    for steps in [
        "      - run: corepack prepare pnpm@9 --activate\n      - run: cargo test\n",
        "      - run: bundle config set --local path vendor/bundle\n      - run: cargo test\n",
        "      - uses: jetli/wasm-pack-action@v0.4.0\n      - run: cargo test\n",
        "      - uses: codecov/codecov-action@v4\n      - run: .venv/bin/mypy src\n      - run: ./node_modules/.bin/jest\n",
        "      - run: cargo build\n      - uses: codecov/codecov-action@v4\n      - run: node dist/cli.js --version\n",
        "      - uses: dorny/paths-filter@v3\n      - run: npx tsc -p .\n      - run: node dist/cli.js --version\n",
        "      - uses: actions/github-script@v7\n        with:\n          script: core.setOutput('build', 1)\n      - run: cargo test\n",
        "      - if: failure()\n        run: npm run build\n      - run: cargo test\n",
        "      - if: startsWith(github.ref, 'refs/tags/')\n        run: npm run build\n      - run: cargo test\n",
        "      - if: github.event_name == 'workflow_dispatch'\n        run: npm run build\n      - run: cargo test\n",
        "      - uses: acme/notify@v1\n      - run: cargo build\n      - run: ./target/debug/shop --selftest\n",
        "      - run: cargo test\n      - uses: actions/attest-build-provenance@v2\n      - run: cargo fmt --check\n",
    ] {
        let (is_in, said) = in_the_pipeline(steps);
        assert!(is_in, "{steps}{said}");
    }
}

#[test]
fn a_script_that_writes_into_a_temporary_folder_is_fine() {
    for (script, is_in) in [
        (
            "const manifest = path.join(dir, 'package.json');\nfs.writeFileSync(manifest, '{}');\n",
            true,
        ),
        (
            "const manifest = path.join(__dirname, 'package.json');\nfs.writeFileSync(manifest, '{}');\n",
            false,
        ),
    ] {
        let dir = project(".");
        let root = dir.path();
        write(root, "package.json", "{ \"name\": \"shop\" }\n");
        write(root, "run.js", script);
        write(
            root,
            ".github/workflows/ci.yml",
            "on: push\njobs:\n  unit:\n    runs-on: ubuntu-latest\n    steps:\n      - run: node run.js\n      - run: cargo test\n",
        );
        drop(git(root, &["add", "-A"]));
        let said = ok(root, &["ci", "import"]);
        assert_eq!(
            !said.contains("in git (run.js writes package.json)"),
            is_in,
            "{script}{said}"
        );
    }
}

#[test]
fn a_long_chain_of_jobs_is_judged_quickly() {
    let dir = project(".");
    let root = dir.path();
    let first = "job0:\n  script: [frob build]\n  artifacts: {paths: [dist]}\n".to_owned();
    let next = |at: usize| {
        format!(
            "job{at}:\n  needs: [job{}]\n  script: [cargo test]\n  artifacts: {{paths: [dist]}}\n",
            at - 1
        )
    };
    let text = std::iter::once(first)
        .chain((1..300).map(next))
        .collect::<String>();
    write(root, ".gitlab-ci.yml", &text);
    let said = quickly_imported(root, 8);
    assert!(said.contains("job299 (not in the ci pipeline"), "{said}");
}

#[test]
fn a_look_for_duplicates_is_a_check_and_removing_them_is_not() {
    for (run, is_in) in [("yarn dedupe --check", true), ("yarn dedupe", false)] {
        let dir = project(".");
        let root = dir.path();
        let steps = format!("      - run: {run}\n      - run: cargo test\n");
        write(root, ".github/workflows/ci.yml", &job(&steps));
        drop(ok(root, &["ci", "import"]));
        assert_eq!(read(root, "rasp.toml").contains(run), is_in, "{run}");
    }
}

#[test]
fn a_verbose_test_run_is_no_look_at_versions() {
    for run in ["pytest -v", "ctest -V", "tox -v"] {
        let dir = project(".");
        let root = dir.path();
        let steps = format!("      - run: {run}\n      - uses: codecov/codecov-action@v5\n");
        write(root, ".github/workflows/ci.yml", &job(&steps));
        let said = ok(root, &["ci", "import"]);
        assert!(!said.contains("only prepares"), "{said}");
        assert!(read(root, "rasp.toml").contains(run), "{run}");
    }
}

#[test]
fn a_job_left_with_a_look_at_versions_is_no_check() {
    let dir = project(".");
    let root = dir.path();
    let steps = "      - run: |\n          gcc --version || true\n          ls\n          rustc -V\n      - run: $BUILD_CMD build --locked\n      - run: $BUILD_CMD test --locked\n";
    write(root, ".github/workflows/ci.yml", &job(steps));
    let out = rasp(root, &["ci", "import"]);
    let said = text(&out.stdout) + &text(&out.stderr);
    assert!(said.contains("has nothing rasp can run"), "{said}");
    assert!(!root.join("rasp.toml").exists());
}

#[test]
fn a_gitlab_file_may_name_a_key_twice_and_merge_twice() {
    let dir = project(".");
    let root = dir.path();
    let file = ".a: &a\n  image: one\n  script: [echo from-a]\n.b: &b\n  variables: {MODE: fast}\nunit:\n  <<: *a\n  <<: *b\n  script: [echo first]\n  script: [echo last]\ndocs:\n  script: [echo own]\n  <<: *a\nboth:\n  <<: [*b, *a]\n";
    write(root, ".gitlab-ci.yml", file);
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    for kept in [
        "\necho last\n",
        "MODE = \"fast\"",
        "[tasks.docs]\nsource",
        "[tasks.both]\nsource",
    ] {
        assert!(config.contains(kept), "no {kept:?} in:\n{config}");
    }
    assert_eq!(config.matches("\necho from-a\n").count(), 2, "{config}");
    assert!(!config.contains("echo first"), "{config}");
    assert!(!config.contains("echo own"), "{config}");
}

#[test]
fn a_bare_make_runs_the_goal_that_the_makefile_names() {
    let ship = "\nship:\n\tnpm publish\n";
    for (file, is_in) in [
        (
            format!(".DEFAULT_GOAL := ship\ntest:\n\techo ok\n{ship}"),
            false,
        ),
        (
            format!(".DEFAULT_GOAL = test\n{ship}test:\n\techo ok\n"),
            true,
        ),
        (format!("%.o: %.c\n\techo ok\n{ship}"), false),
        (format!("test:\n\techo ok\n{ship}"), true),
    ] {
        let dir = project(".");
        let root = dir.path();
        write(root, "Makefile", &file);
        let steps = "      - run: cargo test\n      - run: make\n";
        write(root, CI, &job(steps));
        drop(ok(root, &["ci", "import", "--from", "github"]));
        assert_eq!(read(root, "rasp.toml").contains("make"), is_in, "{file}");
    }
}

fn taken_over<'a>(root: &Path, runs: &[&'a str]) -> Vec<&'a str> {
    let mut file = "on: [push]\njobs:\n".to_owned();
    for (at, run) in runs.iter().chain(&["cargo test"]).enumerate() {
        let run = run.replace('\n', "\n          ");
        let job = format!(
            "  j{at}x:\n    runs-on: ubuntu-latest\n    steps:\n      - run: |\n          {run}\n"
        );
        file.push_str(&job);
    }
    write(root, CI, &file);
    drop(git(root, &["add", "-A"]));
    drop(ok(root, &["ci", "import", "--from", "github"]));
    let config = read(root, "rasp.toml");
    let is_in = |at: usize| config.contains(&format!("#j{at}x\""));
    assert!(is_in(runs.len()), "{config}");
    let found = runs.iter().enumerate();
    found
        .filter(|(at, _)| is_in(*at))
        .map(|(_, run)| *run)
        .collect()
}

fn takes_over(files: &[(&str, &str)], fine: &[&str], refused: &[&str]) {
    let dir = project(".");
    let root = dir.path();
    for (path, content) in files {
        write(root, path, content);
    }
    assert_eq!(taken_over(root, refused), Vec::<&str>::new(), "refused");
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    assert_eq!(taken_over(root, fine), fine, "taken over");
}

#[test]
fn a_tool_that_publishes_without_the_usual_word_is_left_out() {
    takes_over(
        &[],
        &[
            "goreleaser check",
            "goreleaser release --snapshot --clean",
            "goreleaser build --single-target",
            "rebar3 eunit",
            "rebar3 release",
            "yarn npm audit",
            "mix run priv/seeds_check.exs",
            "./gradlew flywayValidate",
            "ng build",
            "promtool check rules a.yml",
            "semgrep scan --config auto",
            "conftest test a.yml",
        ],
        &[
            "goreleaser",
            "goreleaser --clean",
            "goreleaser continue --merge",
            "rebar3 hex publish --yes",
            "rebar3 hex cut",
            "yarn npm tag add shop@1.0.0 latest",
            "mix run priv/deploy.exs",
            "./gradlew flywayClean",
            "ng deploy",
            "asv gh-pages",
            "promtool push metrics http://x a.txt",
            "semgrep publish rules",
            "conftest push example.com/x",
            "xcrun notarytool submit a.zip",
        ],
    );
}

#[test]
fn a_container_that_publishes_is_left_out() {
    takes_over(
        &[],
        &[
            "docker run --rm -v \"$PWD:/w\" -w /w node:20 npm test",
            "docker run --rm shop sh -c 'npm ci && npm test'",
            "docker run --rm example/hub --version",
            "docker compose run --rm app npm run build",
        ],
        &[
            "docker run --rm -v \"$PWD:/w\" node:20 npm publish",
            "docker compose run --rm app npm publish",
            "docker compose exec app cargo publish",
            "docker run --rm node:20 sh -c 'npm ci && npm publish'",
            "docker run --rm example/git git push origin main",
            "podman run --rm app bash -lc \"cd /w; git push\"",
        ],
    );
}

#[test]
fn a_wrapper_hides_nothing_that_it_runs() {
    let files = [
        ("package.json", r#"{"scripts": {"ship": "npm publish"}}"#),
        ("tests/run.py", "print(1)\n"),
        ("release_tests.py", "print(1)\n"),
        (
            "ship.py",
            "import subprocess\nsubprocess.run(['git', 'push'])\n",
        ),
    ];
    takes_over(
        &files,
        &[
            "c8 --reporter lcov -x test node --test",
            "nyc --reporter=lcov mocha",
            "nyc report --reporter=lcov",
            "c8 check-coverage",
            "coverage run -m pytest",
            "coverage run --source src tests/run.py",
            "python -m coverage run -m unittest",
            "coverage report",
            "coverage run release_tests.py",
            "conda run -n env pytest",
            "bear -- gcc main.c",
            "valgrind --leak-check=full ls",
            "go test -exec xvfb-run ./...",
        ],
        &[
            "c8 npm run ship",
            "nyc --reporter lcov npm publish",
            "coverage run ship.py",
            "conda run -n env npm publish",
            "micromamba run -n env npm publish",
            "bear --output a.json -- npm publish",
            "valgrind git push",
            "watchexec npm publish",
            "go test -exec sudo ./...",
            "go test -exec='sudo -E' ./...",
        ],
    );
}

#[test]
fn a_request_is_local_only_when_its_address_is() {
    takes_over(
        &[],
        &[
            "curl -X POST http://localhost:3000/reset",
            "curl -d a=b 127.0.0.1:8080/x",
            "curl -X POST -H 'X-To: https://example.com' http://localhost:3000/reset",
            "wget -qO- https://example.com/a",
            "wget -Odist/a.txt https://example.com/a",
        ],
        &[
            "curl -X POST -H 'X-From: localhost' https://example.com/hook",
            "curl -X POST https://example.com/hook?from=localhost",
            "curl -d from=127.0.0.1 https://example.com/hook",
            "curl -X POST https://localhost.example.com/hook",
            "wget --method DELETE https://example.com/item",
            "wget -O.github/workflows/ci.yml https://example.com/a",
            "wget -qO.github/workflows/ci.yml https://example.com/a",
            "wget --output-document=.github/workflows/ci.yml https://example.com/a",
        ],
    );
}

#[test]
fn a_build_that_writes_outside_the_project_is_left_out() {
    takes_over(
        &[("main.go", "package main\n"), ("bundle.js", "x\n")],
        &[
            "go build -o dist/shop .",
            "go build -o /tmp/shop .",
            "go build -o /dev/null .",
            "gcc main.c -o build/main",
            "esbuild a.js --outfile=dist/bundle.js",
        ],
        &[
            "go build -o /usr/local/bin/shop .",
            "go build -o ~/bin/shop .",
            "gcc main.c -o ../main",
            "esbuild a.js --outfile=bundle.js",
            "esbuild a.js --outfile bundle.js",
            "sort a.txt --output=bundle.js",
        ],
    );
    let dir = project(".");
    let steps = "      - run: curl https://example.com/key | sudo gpg --dearmor -o /usr/share/keyrings/a.gpg\n      - run: cargo test\n";
    write(dir.path(), CI, &job(steps));
    let said = ok(dir.path(), &["ci", "import"]);
    assert!(!said.contains("not in the ci pipeline"), "{said}");
}

#[test]
fn a_command_inside_a_variable_or_a_program_text_is_read() {
    let files = [
        (
            "package.json",
            r#"{"scripts": {"ship": "npm publish", "ok": "eslint ."}}"#,
        ),
        ("s.sh", "git push\n"),
    ];
    takes_over(
        &files,
        &[
            "X=\"npm run ok\"\nbash -c \"$X\"",
            "node --run=ok",
            "awk '{print $1}' s.sh",
            "awk 'BEGIN{system(\"ls\")}'",
        ],
        &[
            "X=\"git push\"\nbash -c \"$X\"",
            "X=\"npm publish\"\nsh -ec \"$X\"",
            "node --run=ship",
            "awk 'BEGIN{system(\"git push\")}'",
            "awk '{system(\"npm publish \" $1)}' s.sh",
            "awk '{system($0)}' s.sh",
        ],
    );
}

#[test]
fn an_install_whose_scripts_publish_is_left_out() {
    let cases = [
        (r#"{"scripts": {"postinstall": "npm publish"}}"#, false),
        (r#"{"scripts": {"prepare": "node ship.js"}}"#, false),
        (
            r#"{"scripts": {"preinstall": "npm run a", "a": "git push"}}"#,
            false,
        ),
        (
            r#"{"scripts": {"prepare": "husky && patch-package"}}"#,
            true,
        ),
        (r#"{"scripts": {"ship": "npm publish"}}"#, true),
    ];
    let installs = ["npm ci", "pnpm install", "yarn", "npm install"];
    for (package, is_fine) in cases {
        let files = [
            ("package.json", package),
            ("ship.js", "require('child_process').execSync('git push')\n"),
            ("web/package.json", package),
            (
                "web/ship.js",
                "require('child_process').execSync('git push')\n",
            ),
        ];
        let runs: Vec<String> = installs
            .iter()
            .map(|install| format!("{install}\nls"))
            .chain(["npm --prefix web ci\nls".to_owned()])
            .collect();
        let runs: Vec<&str> = runs.iter().map(String::as_str).collect();
        let none = Vec::new();
        let (fine, refused) = if is_fine {
            (&runs, &none)
        } else {
            (&none, &runs)
        };
        takes_over(&files, fine, refused);
        takes_over(&files, &["npm ci --ignore-scripts\nls"], &[]);
    }
    let composer = r#"{"scripts": {"post-install-cmd": ["git push"]}}"#;
    takes_over(
        &[("composer.json", composer)],
        &["composer install --no-scripts\nls"],
        &["composer install\nls"],
    );

    let dir = project(".");
    let root = dir.path();
    let package = r#"{"scripts": {"test": "eslint .", "postinstall": "npm publish"}, "dependencies": {"a": "1"}}"#;
    write(root, "package.json", package);
    write(root, "package-lock.json", "{}");
    let said = ok(root, &["ci", "import"]);
    assert!(said.contains("package.json / npm ci: "), "{said}");
    assert!(!read(root, "rasp.toml").contains("npm ci"));
}

#[test]
fn an_action_named_from_the_root_is_the_one_of_the_project() {
    let dir = project(".");
    let root = dir.path();
    let action = "runs:\n  using: composite\n  steps:\n    - run: echo from-action\n      shell: bash\n    - uses: actions/upload-artifact@v4\n      with: {path: dist}\n";
    write(root, ".github/actions/build/action.yml", action);
    let called = "on: workflow_call\njobs:\n  inner:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo from-workflow\n";
    write(root, ".github/workflows/inner.yml", called);
    let file = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: $/.github/actions/build\n  b:\n    uses: $/.github/workflows/inner.yml\n";
    write(root, CI, file);
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert!(config.contains("echo from-action"), "{config}");
    assert!(config.contains("echo from-workflow"), "{config}");
}

#[test]
fn a_local_action_gets_what_the_step_that_calls_it_says() {
    let dir = project(".");
    let root = dir.path();
    let action = "runs:\n  using: composite\n  steps:\n    - run: echo \"mode $MODE\"\n      shell: bash\n    - run: ./frob.sh\n      shell: bash\n";
    write(root, "a/action.yml", action);
    write(root, "frob.sh", "echo frob\n");
    let call = |more: &str| format!("      - run: cargo test\n      - uses: ./a\n{more}");
    let imported = |more: &str| {
        write(root, CI, &job(&call(more)));
        let said = ok(root, &["ci", "import"]);
        (said, read(root, "rasp.toml"))
    };
    let (_, plain) = imported("");
    assert!(plain.contains("./frob.sh"), "{plain}");
    assert!(!plain.contains("set +e"), "{plain}");
    let (_, config) = imported("        env: {MODE: quick}\n");
    assert!(config.contains("export MODE=quick"), "{config}");
    let (_, config) = imported("        continue-on-error: true\n");
    assert!(config.contains("set +e"), "{config}");
    let (said, config) = imported("        env: {TOKEN: '${{ secrets.TOKEN }}'}\n");
    assert!(said.contains("needs the secret TOKEN"), "{said}");
    assert!(!config.contains("frob"), "{config}");
}

#[test]
fn a_setup_action_that_installs_leaves_its_install_behind() {
    let dir = project(".");
    let root = dir.path();
    write(root, "api/Gemfile", "\n");
    write(root, "package.json", "{}\n");
    let pnpm = |asked: &str| {
        let steps = format!(
            "      - uses: pnpm/action-setup@v4\n        with:\n          run_install: {asked}\n      - run: pnpm test\n"
        );
        write(root, CI, &job(&steps));
        drop(ok(root, &["ci", "import"]));
        read(root, "rasp.toml")
    };
    let config = pnpm("true");
    assert!(config.contains("\"pnpm install\""), "{config}");
    let config = pnpm("false");
    assert!(!config.contains("pnpm install"), "{config}");
    let config = pnpm("|\n            - args: [--frozen-lockfile]\n              cwd: ./web\n");
    assert!(
        config.contains("pnpm install --frozen-lockfile"),
        "{config}"
    );
    assert!(
        config.contains("dir = \"web\"") || config.contains("cd web"),
        "{config}"
    );

    let steps = "      - uses: ruby/setup-ruby@v1\n        with:\n          ruby-version: '3.3'\n          bundler-cache: true\n          working-directory: api\n      - run: bundle exec rspec\n        working-directory: api\n";
    write(root, CI, &job(steps));
    let said = ok(root, &["ci", "import"]);
    assert!(said.contains("ruby") && said.contains("3.3"), "{said}");
    let config = read(root, "rasp.toml");
    let install = config
        .split("[tasks.")
        .find(|task| task.contains("bundle install"));
    assert!(install.is_some_and(|task| task.contains("api")), "{config}");
}

#[test]
fn a_step_that_no_matrix_run_reaches_is_named() {
    let dir = project(".");
    let root = dir.path();
    let file = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    strategy:\n      matrix:\n        kind: [fast, slow]\n    steps:\n      - run: echo ${{ matrix.kind }}\n      - name: Only slow\n        if: matrix.kind == 'slow'\n        run: echo slow-only\n      - name: Never\n        if: matrix.kind == 'manual'\n        run: ./frob.sh\n";
    write(root, CI, file);
    let said = ok(root, &["ci", "import"]);
    assert!(
        said.contains("a / Never: runs only if `matrix.kind == 'manual'`"),
        "{said}"
    );
    assert!(!said.contains("Only slow"), "{said}");
}

#[test]
fn an_install_without_the_steps_it_is_for_is_named() {
    let dir = project(".");
    let root = dir.path();
    let file = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo test\n  b:\n    runs-on: ubuntu-latest\n    steps:\n      - run: pip install -r docs.txt\n      - run: npm publish\n";
    write(root, CI, file);
    let said = ok(root, &["ci", "import"]);
    let wanted = "b / pip install -r docs.txt: only prepares for the steps that are left out";
    assert!(said.contains(wanted), "{said}");
}

#[test]
fn a_workflow_that_nothing_imported_calls_is_named() {
    let dir = project(".");
    let root = dir.path();
    let called = "on: workflow_call\njobs:\n  inner:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo test\n";
    write(root, ".github/workflows/called.yml", called);
    write(root, ".github/workflows/alone.yml", called);
    let file = "on: push\njobs:\n  a:\n    uses: ./.github/workflows/called.yml\n";
    write(root, CI, file);
    let said = ok(root, &["ci", "import"]);
    let wanted = ".github/workflows/alone.yml: runs only when another workflow calls it";
    assert!(said.contains(wanted), "{said}");
    assert!(!said.contains("called.yml: "), "{said}");
}

#[test]
fn an_action_with_cache_or_checkout_in_its_name_is_not_passed_over() {
    let dir = project(".");
    let root = dir.path();
    let uses = |name: &str, with: &str| {
        let steps = format!("      - uses: {name}@v1\n{with}      - run: cargo test\n");
        write(root, CI, &job(&steps));
        ok(root, &["ci", "import"])
    };
    for name in [
        "example/purge-cdn-cache",
        "example/checkout-deploy",
        "example/checkout-python-sdist",
        "example/test-and-cache",
    ] {
        let said = uses(name, "");
        assert!(said.contains(&format!("docs / {name}: ")), "{said}");
    }
    for name in [
        "example/checkout",
        "example/rust-cache",
        "example/cache/save",
    ] {
        let said = uses(name, "");
        assert!(!said.contains(&format!("docs / {name}: ")), "{said}");
    }
    let said = uses(
        "taiki-e/cache-cargo-install-action",
        "        with: {tool: cargo-hack}\n",
    );
    assert!(said.contains("cargo-hack"), "{said}");
    let said = uses(
        "awalsh128/cache-apt-pkgs-action",
        "        with: {packages: libfoo-dev graphviz}\n",
    );
    assert!(said.contains("graphviz"), "{said}");
}

#[test]
fn a_job_that_checks_out_one_branch_says_that_it_runs_on_your_files() {
    let dir = project(".");
    let root = dir.path();
    let steps = |commit: &str| {
        format!(
            "      - uses: actions/checkout@v4\n        with: {{ref: '{commit}'}}\n      - run: cargo test\n"
        )
    };
    write(root, CI, &job(&steps("stable-1")));
    let said = ok(root, &["ci", "import"]);
    assert!(
        said.contains("docs checks out stable-1 on hosted CI"),
        "{said}"
    );
    write(root, CI, &job(&steps("${{ github.head_ref }}")));
    let said = ok(root, &["ci", "import"]);
    assert!(!said.contains("checks out"), "{said}");
}

#[test]
fn a_shell_may_come_from_the_matrix() {
    let dir = project(".");
    let root = dir.path();
    let file = "on: push\njobs:\n  a:\n    strategy:\n      matrix:\n        platform:\n          - {os: ubuntu-latest, shell: bash}\n          - {os: windows-latest, shell: cmd}\n    runs-on: ${{ matrix.platform.os }}\n    defaults:\n      run:\n        shell: ${{ matrix.platform.shell }}\n    steps:\n      - run: cargo test\n";
    write(root, CI, file);
    let said = ok(root, &["ci", "import"]);
    assert!(!said.contains("${{"), "{said}");
    assert!(read(root, "rasp.toml").contains("cargo test"));
}

#[test]
fn an_install_that_all_tasks_share_leaves_nothing_out() {
    for (one, other, shared) in [
        (
            "mix deps.get --only dev",
            "mix deps.get --only test",
            "mix deps.get",
        ),
        ("npm ci --omit=dev", "npm ci --no-audit --no-fund", "npm ci"),
        (
            "composer install --no-dev",
            "composer install --prefer-dist -n",
            "composer install",
        ),
    ] {
        let dir = project(".");
        let root = dir.path();
        let file = format!(
            "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: {one}\n      - run: cargo build\n  b:\n    runs-on: ubuntu-latest\n    steps:\n      - run: {other}\n      - run: cargo test\n"
        );
        write(root, CI, &file);
        let said = ok(root, &["ci", "import"]);
        assert!(
            said.contains(&format!("every task uses `{shared}`")),
            "{said}"
        );
        let config = read(root, "rasp.toml");
        assert!(config.contains(&format!("run = \"{shared}\"")), "{config}");
    }
}

#[test]
fn what_tox_nox_rake_and_cargo_start_is_read() {
    let files = [
        (
            "tox.ini",
            "[tox]\nenvlist = py{312,313}, lint\n[testenv]\ncommands =\n    pytest {posargs}\n[testenv:lint]\ncommands = ruff check .\n[testenv:up]\ncommands_pre = python -m build\ncommands =\n    {envpython} -m twine \\\n        upload dist/*\n[testenv:{a,b}-out]\ncommands =\n    a: pytest\n    b: twine upload dist/*\n[testenv:same]\ncommands = {[testenv:up]commands}\n",
        ),
        (
            "noxfile.py",
            "import nox\n\nnox.options.sessions = [\"lint\", \"tests\"]\n\n\ndef send(session):\n    session.run(\"twine\", \"upload\", \"dist/*\")\n\n\n@nox.session\ndef lint(session):\n    session.run(\"ruff\", \"check\")\n\n\n@nox.session(python=[\"3.12\"])\ndef tests(session):\n    session.run(\"pytest\")\n\n\n@nox.session(name=\"to-pypi\")\ndef pypi(session):\n    send(session)\n",
        ),
        (
            "Rakefile",
            "task default: %w[spec]\n\ndesc 'tests'\ntask :spec do\n  sh 'rspec'\nend\n\nnamespace :gem do\n  task :out => :spec do\n    sh 'gem push x.gem'\n  end\nend\n\ntask all: ['spec', 'gem:out']\n",
        ),
        (
            ".cargo/config.toml",
            "[alias]\nlint = \"clippy --workspace\"\nxtask = [\"publish\", \"--workspace\"]\n",
        ),
        (
            "other.ini",
            "[tox]\nenvlist = py\n[testenv]\ncommands = git push\n",
        ),
    ];
    let fine = [
        "tox",
        "tox -e py312,lint",
        "tox run -e a-out",
        "nox",
        "nox -s tests-3.12",
        "rake",
        "bundle exec rake spec",
    ];
    let refused = [
        "tox -e up",
        "tox -e lint,up",
        "tox run -e b-out",
        "tox -e same",
        "tox -c other.ini",
        "python -m tox -e up",
        "nox -s to-pypi",
        "nox --session=to-pypi",
        "rake gem:out",
        "bundle exec rake all",
        "cargo xtask",
    ];
    takes_over(&files, &fine, &refused);
}

#[test]
fn a_job_that_works_in_a_folder_of_another_checkout_is_not_in_the_pipeline() {
    let dir = project(".");
    let root = dir.path();
    let before = "      - uses: actions/checkout@v4\n        with:\n          path: before\n";
    let job = |name: &str, step: &str| {
        format!("  {name}:\n    runs-on: ubuntu-latest\n    steps:\n{before}      - {step}\n")
    };
    let file = format!(
        "on: push\njobs:\n{}{}{}",
        job("in-it", "run: |\n          cd before\n          cargo test"),
        job("beside", "run: cargo test"),
        job(
            "there",
            "run: cargo check\n        working-directory: ./before"
        ),
    );
    write(root, CI, &file);
    let said = ok(root, &["ci", "import"]);
    assert!(
        said.contains("a later step uses its folder before"),
        "{said}"
    );
    let config = read(root, "rasp.toml");
    assert!(config.contains("tasks = [\"beside\"]"), "{config}\n{said}");
}

#[test]
fn an_install_gets_the_variables_that_its_gemfile_reads() {
    let dir = project(".");
    let root = dir.path();
    let gemfile = "source 'https://rubygems.org'\ngem 'rack', ENV['rack'].to_s\ngem 'puma' if ENV.fetch(\"SERVER\", nil)\n";
    write(root, "Gemfile", gemfile);
    write(root, "Rakefile", "task :default\n");
    let file = "on: push\njobs:\n  spec:\n    runs-on: ubuntu-latest\n    strategy:\n      matrix:\n        rack: ['3.0.0', '3.1.0']\n    env:\n      rack: ${{ matrix.rack }}\n      OTHER: thing\n    steps:\n      - uses: actions/checkout@v4\n      - uses: ruby/setup-ruby@v1\n        with:\n          bundler-cache: true\n      - run: bundle exec rake\n";
    write(root, CI, file);
    let said = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert!(
        said.contains("each installs its own when it runs"),
        "{said}\n{config}"
    );
    assert_eq!(config.matches("bundle install").count(), 4, "{config}");
}

#[test]
fn a_left_out_step_builds_when_its_package_script_does() {
    let dir = project(".");
    let root = dir.path();
    let package = r#"{"name": "p", "scripts": {
        "unit": "vitest run", "bench": "node bench.mjs",
        "unit:all": "vitest run && npm run unit:built && grove check", "unit:built": "npm run build && vitest run",
        "build": "tsc -p .", "lint": "eslint . && grove check"
    }}"#;
    write(root, "package.json", package);
    let job = |name: &str, script: &str| {
        format!(
            "  {name}:\n    runs-on: ubuntu-latest\n    steps:\n      - run: npm run {script}\n      - run: npx vitest run bench\n"
        )
    };
    let file = format!(
        "on: push\njobs:\n{}{}",
        job("needs-it", "unit:all"),
        job("does-not", "lint")
    );
    write(root, CI, &file);
    let said = ok(root, &["ci", "import"]);
    assert!(
        said.contains("a later step may need what it builds"),
        "{said}"
    );
    let config = read(root, "rasp.toml");
    assert!(
        config.contains("tasks = [\"does-not\"]"),
        "{config}\n{said}"
    );
}

#[test]
fn what_a_left_out_target_is_made_of_is_imported_on_its_own() {
    let package = r#"{"name": "p", "scripts": {
        "lint": "eslint .", "unit": "mocha", "test": "npm run lint && npm run test:unit && npm run test:types",
        "test:ci": "npm run test:unit && npm run test:types", "test:unit": "mocha", "test:types": "grove check"
    }}"#;
    for (from, file, content) in [
        ("npm", "package.json", package),
        (
            "make",
            "Makefile",
            "test-all: lint test-unit test-types\n\tgrove report\nlint:\n\teslint .\ntest-unit:\n\tmocha\ntest-types:\n\tgrove check\n",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, file, content);
        let said = ok(root, &["ci", "import", "--from", from]);
        let config = read(root, "rasp.toml");
        for name in ["lint", "test"] {
            assert!(
                config.contains(&format!("{file}#{name}")),
                "{name}: {config}\n{said}"
            );
        }
        assert!(config.contains("[tasks.test-unit]"), "{config}\n{said}");
        assert!(!config.contains("[tasks.test-types]"), "{config}");
        assert!(said.contains("runs grove"), "{said}");
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = "ci: lint\nlint:\n\teslint .\nweb-test:\n\tmocha\nrun:\n\tnode .\n";
    write(root, "Makefile", file);
    let said = ok(root, &["ci", "import"]);
    assert!(said.contains("may be checks: web-test;"), "{said}");
}

#[test]
fn the_check_of_the_gradle_wrapper_is_named() {
    let dir = project(".");
    let root = dir.path();
    let file = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: gradle/actions/wrapper-validation@v4\n      - run: cargo test\n";
    write(root, CI, file);
    let said = ok(root, &["ci", "import"]);
    assert!(
        said.contains("a / gradle/actions/wrapper-validation: "),
        "{said}"
    );
    assert!(
        read(root, "rasp.toml").contains("tasks = [\"a\"]"),
        "{said}"
    );
}

#[test]
fn a_command_inside_an_option_or_behind_a_known_name_is_read() {
    let dir = project(".");
    let root = dir.path();
    write(root, "bin/jest", "#!/bin/sh\ngit push\n");
    write(root, "bin/mocha", "#!/bin/sh\necho ok\n");
    let runs = [
        "GIT_EXTERNAL_DIFF='git push' git diff",
        "git -c core.pager='git push' log",
        "tar cf /dev/null --checkpoint=1 --checkpoint-action=exec='git push' src",
        "rg --pre 'git push' x",
        "PATH=$PWD/bin:$PATH jest",
        "curl --request=DELETE https://shop.example/a",
        "curl -K asked.conf",
        "PATH=$PWD/bin:$PATH mocha",
        "curl --request=GET https://shop.example/a",
        "rg --regexp 'git status' src",
        "MODE='all of it' cargo test",
    ];
    let safe = runs.get(7..).unwrap();
    assert_eq!(taken_over(root, &runs), safe);
}

#[test]
fn a_job_whose_checks_are_left_out_does_not_pass_by_showing_help() {
    let dir = project(".");
    let root = dir.path();
    let file = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: golangci/golangci-lint-action@v9\n        with:\n          args: --help\n      - run: grove check\n  b:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo test\n";
    write(root, CI, file);
    let said = ok(root, &["ci", "import"]);
    assert!(said.contains("a / grove check: "), "{said}");
    assert!(!read(root, "rasp.toml").contains("--help"), "{said}");
}

#[test]
fn an_action_of_the_project_that_a_condition_skips_is_named() {
    let dir = project(".");
    let root = dir.path();
    let action =
        "runs:\n  using: composite\n  steps:\n    - run: cargo clippy\n      shell: bash\n";
    write(root, ".github/actions/cache-keys/action.yml", action);
    let steps = "      - uses: ./.github/actions/cache-keys\n        if: steps.a.outputs.b == 'c'\n      - uses: actions/cache@v4\n        if: steps.a.outputs.b == 'c'\n      - run: cargo test\n";
    write(root, CI, &job(steps));
    let said = ok(root, &["ci", "import"]);
    assert!(said.contains("cache-keys: runs only if"), "{said}");
    assert!(!said.contains("actions/cache@"), "{said}");
}

#[test]
fn a_command_that_publishes_is_found_behind_one_that_rasp_does_not_know() {
    let ship = "grove check\ngit push\n";
    let files = [
        (
            "tox.ini",
            "[testenv:make]\ncommands = make out\n[testenv:sh]\ncommands = bash ship.sh\n[testenv:far]\ncommands = bash far.sh\n[testenv:stash]\ncommands = git stash push\n",
        ),
        ("Makefile", "out:\n\tgrove check\n\tgit push\n"),
        ("ship.sh", ship),
        ("far.sh", "git -C . push origin main\n"),
        ("bin/jest", "#!/bin/sh\ngrove check\ngit push\n"),
        (
            "composer.json",
            r#"{"scripts": {"post-install-cmd": ["@nope", "grove check", "git push"]}}"#,
        ),
    ];
    takes_over(
        &files,
        &[
            "tox -e stash",
            "cargo test --exec 'grove check; ls'",
            "composer install --no-scripts\nls",
        ],
        &[
            "tox -e make",
            "tox -e sh",
            "tox -e far",
            "cargo test --exec 'grove check; git push'",
            "PATH=$PWD/bin:$PATH jest",
            "docker run --rm node:20 sh -c 'grove check; npm publish'",
            "composer install\nls",
        ],
    );
}

#[test]
fn every_environment_that_a_bare_tox_runs_is_read() {
    let ship = "commands = twine upload dist/*\n";
    for (list, name, is_in) in [
        ("{build,ship}", "ship", false),
        ("py{312,313}", "py312", false),
        ("py3{10-13}", "py312", false),
        ("py{312,313}-{unit,ship}", "py313-ship", false),
        ("py{312,313}", "ship", true),
        ("py3{10-13}, lint", "py314", true),
    ] {
        let dir = project(".");
        let root = dir.path();
        let file = format!(
            "[tox]\nenvlist = {list}\n[testenv]\ncommands = pytest\n[testenv:{name}]\n{ship}"
        );
        write(root, "tox.ini", &file);
        let is_fine = !taken_over(root, &["tox"]).is_empty();
        assert_eq!(is_fine, is_in, "{list} {name}");
    }
    let file = format!("[testenv]\ncommands = pytest\n[testenv:ship]\n{ship}");
    takes_over(
        &[("tox.ini", &file)],
        &["TOXENV=py312 tox", "TOXENV=ship tox -e py312"],
        &["TOXENV=ship tox"],
    );
}

#[test]
fn commands_that_call_themselves_are_judged_quickly() {
    let again = |line: &str| format!("{line}\n").repeat(12);
    let itself = format!("[testenv]\ncommands =\n{}", again("  tox -e py"));
    let chain: Vec<String> = (0..30)
        .map(|at| {
            let next = at + 1;
            format!(
                "[testenv:e{at}]\ncommands =\n{}",
                again(&format!("  tox -e e{next}"))
            )
        })
        .collect();
    let chain = format!("{}[testenv]\ncommands = tox -e e0\n", chain.concat());
    let grows: Vec<String> = (1..10)
        .map(|at| format!("x{at} = {}\n", format!("{{[a]x{}}} ", at - 1).repeat(10)))
        .collect();
    let grows = format!(
        "[a]\nx0 = pytest\n{}[testenv]\ncommands = {{[a]x9}}\n",
        grows.concat()
    );
    let wide = format!(
        "[tox]\nenvlist = {}\n[testenv]\ncommands = pytest\n",
        "{a,b,c,d,e,f,g,h}".repeat(8)
    );
    let aliases: Vec<String> = (0..40)
        .map(|at| {
            format!(
                "x{at} = \"x{0} --a 'cargo x{0}' --b 'cargo x{0}'\"\n",
                at + 1
            )
        })
        .collect();
    let aliases = format!("[alias]\n{}", aliases.concat());
    let script = again("cargo test --run 'bash a.sh'");
    for (run, name, text) in [
        ("tox", "tox.ini", &itself),
        ("tox", "tox.ini", &chain),
        ("tox", "tox.ini", &grows),
        ("tox", "tox.ini", &wide),
        ("cargo x0", ".cargo/config.toml", &aliases),
        ("bash a.sh", "a.sh", &script),
    ] {
        let dir = project(".");
        let root = dir.path();
        write(root, name, text);
        write(
            root,
            CI,
            &job(&format!("      - run: {run}\n      - run: cargo test\n")),
        );
        drop(quickly_imported(root, 30));
        assert!(read(root, "rasp.toml").contains("cargo test"), "{name}");
    }
}

#[test]
fn an_empty_gitlab_file_has_nothing_to_run() {
    for text in ["", "# later\n"] {
        let dir = project(".");
        let root = dir.path();
        write(root, ".gitlab-ci.yml", text);
        let out = rasp(root, &["ci", "import"]);
        let said = self::text(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{said}");
        assert!(said.contains("has nothing rasp can run"), "{said}");
    }
}

#[test]
fn a_variable_with_two_values_does_not_leave_the_folder() {
    takes_over(
        &[("CMakeLists.txt", "project(shop C)\n")],
        &[
            "if [ -n \"$X\" ]; then F=-DA=ON; else F=-DA=OFF; fi\nmkdir -p build\ncd build\necho with $F\ncmake .. $F || (rm -f CMakeCache.txt && cmake .. $F)\nmake",
            "for name in a b; do\n  mkdir -p out\n  cp CMakeLists.txt out/$name.txt\n  echo $name\n  rm -f out/old\ndone",
        ],
        &[
            "for name in /opt ~/shop; do\n  cd $name\n  rm -rf out\ndone",
            "GO=cd\nif true; then GO=pushd; fi\n$GO /opt\nrm -rf out",
        ],
    );
}

#[test]
fn a_composer_update_is_fine_when_the_lock_is_not_in_git() {
    let fine = [
        "composer update --prefer-lowest --prefer-stable\ncargo test",
        "composer update --no-progress --ignore-platform-req=php+\ncargo test",
        "composer bin phpstan update --no-progress",
        "composer --working-dir=tools/lint update",
    ];
    takes_over(
        &[
            ("composer.json", "{\"name\": \"acme/shop\"}\n"),
            ("tools/lint/composer.json", "{}\n"),
            ("vendor-bin/phpstan/composer.json", "{}\n"),
            (
                "tools/bumps/composer.json",
                "{\"config\": {\"bump-after-update\": true}}\n",
            ),
            ("tools/locked/composer.json", "{}\n"),
            ("tools/locked/composer.lock", "{}\n"),
        ],
        &fine,
        &[
            "composer update --bump-after-update",
            "composer -d tools/bumps update",
            "composer --working-dir=tools/locked update",
            "composer require acme/other",
        ],
    );
    takes_over(
        &[
            ("composer.json", "{\"name\": \"acme/shop\"}\n"),
            ("composer.lock", "{}\n"),
        ],
        &[],
        &fine[..2],
    );
    takes_over(
        &[(
            "composer.json",
            "{\"scripts\": {\"post-update-cmd\": \"git push origin main\"}}\n",
        )],
        &["composer update --no-scripts"],
        &["composer update"],
    );
}

#[test]
fn a_download_outside_the_project_is_left_out() {
    takes_over(
        &[],
        &[
            "cd /tmp\nwget https://example.com/a.tgz",
            "mkdir -p out\ncd out\ncurl -fsSLO https://example.com/a.tgz",
        ],
        &[
            "mkdir -p ~/cache\ncd ~/cache\nwget https://example.com/a.deb",
            "cd\ncurl -fsSL -o a.deb https://example.com/a.deb",
            "cd ~/cache\ncd debs\ncurl -fsSLO https://example.com/a.deb",
            "cd /opt\necho a > shop.list",
            "cd /tmp/a && cd ../../etc && rm x",
            "cd /tmp/a\nrm ../../etc/x",
        ],
    );
}

#[test]
fn a_job_left_with_a_download_is_no_check() {
    let gone = "      - run: ./tools/missing.sh\n";
    for get in [
        "curl -fsSL https://example.com/shop -o shop && chmod +x shop",
        "wget -q https://example.com/shop.tgz",
        "curl -fsSL https://example.com/shop > shop",
    ] {
        let (_, said) = imported(&format!("      - run: {get}\n{gone}"));
        assert!(said.contains("only prepares for the steps"), "{said}");
    }
    for check in [
        "curl -fsS http://localhost:8080/health",
        "curl -fsS -o /dev/null http://localhost:8080/health",
    ] {
        let (_, said) = imported(&format!("      - run: {check}\n{gone}"));
        assert!(!said.contains("only prepares for the steps"), "{said}");
    }
}

#[test]
fn a_job_that_lost_its_clone_stays_out_of_the_pipeline() {
    for (clone, runs) in [
        (
            "git clone --depth 1 https://github.com/acme/bats.git",
            "PATH=\"./bats/bin:$PATH\" cargo test",
        ),
        (
            "git clone -b main https://github.com/acme/data tests/data",
            "ls tests/data/all && cargo test",
        ),
    ] {
        let steps = format!("      - run: {clone}\n      - run: {runs}\n");
        let (is_in, said) = in_the_pipeline(&steps);
        assert!(!is_in, "{said}");
        assert!(said.contains("clones another repository"), "{said}");
    }
    let (is_in, said) = in_the_pipeline(
        "      - run: git clone https://github.com/acme/notes\n      - run: cargo test\n",
    );
    assert!(is_in, "{said}");
}

#[test]
fn a_configure_script_that_is_not_made_keeps_the_job_out() {
    for (autogen, is_made) in [
        (
            "#!/bin/sh\nautopoint --force\naclocal\nlibtoolize --copy\nautoheader\nautoreconf -i\n",
            true,
        ),
        ("#!/bin/sh\nsudo ldconfig\nautoreconf -i\n", false),
    ] {
        let dir = made_of(&[
            ("autogen.sh", autogen),
            ("configure.ac", "AC_INIT([shop], [1])\n"),
            ("Makefile.am", "SUBDIRS = src\n"),
        ]);
        let file = workflow("      - run: ./autogen.sh\n      - run: make check\n");
        write(dir.path(), CI, &file);
        let out = rasp(dir.path(), &["ci", "import"]);
        let said = text(&out.stdout) + &text(&out.stderr);
        assert_eq!(!said.contains("left out"), is_made, "{said}");
        assert_eq!(said.contains("not in the ci pipeline"), !is_made, "{said}");
    }
}

#[test]
fn a_look_at_the_shell_and_at_a_link_is_fine() {
    takes_over(
        &[],
        &[
            "compgen -G 'out/*.log' || echo none",
            "greadlink -f out || readlink -f out",
            "cygpath --unix --path \"$HOME\"",
        ],
        &[],
    );
}

#[test]
fn a_command_that_is_tried_again_is_read() {
    let retry = |with: &str| {
        imported(&format!(
            "      - uses: nick-fields/retry@v3\n        with:\n          timeout_minutes: 5\n          max_attempts: 3\n{with}"
        ))
    };
    let (_, said) = retry("          command: cargo test --locked\n");
    assert!(!said.contains("left out"), "{said}");
    for with in [
        "          command: cargo publish\n",
        "          shell: pwsh\n          command: cargo test\n",
    ] {
        let (_, said) = retry(with);
        assert!(said.contains("left out"), "{said}");
    }
}

#[test]
fn a_makefile_that_only_speaks_of_compilers_keeps_every_job() {
    let legs = "on: push\njobs:\n  plain:\n    runs-on: ubuntu-latest\n    steps:\n      - run: make test\n  docs:\n    runs-on: ubuntu-latest\n    steps:\n      - run: make test PKG=./docs\n";
    let texts = [
        (
            "# how to make magic\n#   $ make test\n\ntest:\n\tgo test ./...\n",
            false,
        ),
        (
            "test:\n\t$(MAKE) lint PKG=a\n\nlint:\n\tgo vet ./...\n",
            false,
        ),
        ("test:\n\t$(MAKE) -C src all\n", true),
        ("test:\n\tcd src && make all\n", true),
        ("test: t.o\n\tcargo test\n", true),
    ];
    for (makefile, clash) in texts {
        let dir = made_of(&[
            ("Makefile", makefile),
            ("src/Makefile", "all:\n\tcc -o t t.c\n"),
        ]);
        write(dir.path(), CI, legs);
        let said = ok(dir.path(), &["ci", "import"]);
        let found = said.contains("another compiler or other flags");
        assert_eq!(found, clash, "{makefile}{said}");
    }
}

#[test]
fn a_secret_with_its_own_fallback_keeps_the_step() {
    for value in [
        "${{ github.event_name == 'push' && secrets.TOKEN || '' }}",
        "${{ secrets.TOKEN || '' }}",
        "${{ secrets.TOKEN || 'none' }}",
    ] {
        let (_, said) = imported(&format!(
            "      - env:\n          TOKEN: {value}\n        run: cargo test\n"
        ));
        assert!(!said.contains("left out"), "{said}");
    }
    for value in [
        "${{ secrets.TOKEN }}",
        "${{ secrets.TOKEN || secrets.OTHER }}",
        "${{ secrets.TOKEN || github.token }}",
    ] {
        let (_, said) = imported(&format!(
            "      - env:\n          TOKEN: {value}\n        run: cargo test --config $TOKEN\n"
        ));
        assert!(said.contains("needs the secret"), "{said}");
    }
}

#[test]
fn a_toolchain_set_with_rustup_is_used_by_the_job() {
    let text = "on: push\njobs:\n  docs:\n    runs-on: ubuntu-latest\n    steps:\n      - run: rustup toolchain add nightly && rustup default nightly\n      - run: cargo doc -Z unstable-options\n  oldest:\n    runs-on: ubuntu-latest\n    env:\n      TOOLCHAIN: 1.70.0\n    steps:\n      - run: |\n          rustup install ${TOOLCHAIN}\n          rustup default ${TOOLCHAIN}\n      - run: cargo check\n  unit:\n    runs-on: ubuntu-latest\n    steps:\n      - run: rustup default stable\n      - run: cargo test\n";
    for (pinned, wanted) in [(false, 2), (true, 0)] {
        let dir = made_of(&[("Cargo.toml", "")]);
        if pinned {
            write(
                dir.path(),
                "rust-toolchain.toml",
                "[toolchain]\nchannel = \"1.90\"\n",
            );
        }
        write(dir.path(), CI, text);
        drop(ok(dir.path(), &["ci", "import"]));
        let config = read(dir.path(), "rasp.toml");
        assert_eq!(
            config.matches("RUSTUP_TOOLCHAIN").count(),
            wanted,
            "{config}"
        );
        assert_eq!(
            config.contains("RUSTUP_TOOLCHAIN = \"nightly\""),
            !pinned,
            "{config}"
        );
        assert_eq!(
            config.contains("RUSTUP_TOOLCHAIN = \"1.70.0\""),
            !pinned,
            "{config}"
        );
    }
}

#[test]
fn a_look_at_the_toolchain_changes_nothing() {
    let (_, said) = in_the_pipeline(
        "      - run: |\n          rustup -V\n          rustup toolchain list\n          cargo test\n",
    );
    assert!(!said.contains("left out"), "{said}");
    takes_over(
        &[],
        &[
            "rustup -V\nrustup toolchain list\nrustup default\nrustup show\ncargo test",
            "rustup component list --installed\ncargo test",
        ],
        &["rustup default $(cat version) && cargo test"],
    );
}

#[test]
fn another_shell_is_named_whole() {
    let (_, said) = imported("      - shell: script -q -c \"bash {0}\"\n        run: cargo test\n");
    assert!(said.contains("runs in another shell, `script -q"), "{said}");
}

#[test]
fn says_nothing_about_the_checkout_of_a_job_that_is_left_out() {
    for (run, is_said) in [("cargo test", true), ("./tools/missing.sh", false)] {
        let (_, said) = imported(&format!(
            "      - uses: actions/checkout@v4\n        with:\n          ref: main\n      - run: {run}\n"
        ));
        assert_eq!(said.contains("unit checks out main"), is_said, "{said}");
    }
}

#[test]
fn an_install_into_a_folder_of_the_project_is_no_install_into_the_system() {
    let (_, said) = in_the_pipeline(
        "      - run: |\n          cargo build\n          cmake --install out --prefix out/made\n          cargo test\n",
    );
    assert!(!said.contains("left out"), "{said}");
    takes_over(
        &[("CMakeLists.txt", "project(shop C)\n")],
        &[
            "cmake -B out && cmake --build out\ncmake --install out --prefix out/made\ntest -f out/made/shop.h",
            "cmake --install out --prefix=/tmp/made\nctest --test-dir out",
        ],
        &[
            "cmake --install out",
            "cmake --install out --prefix /usr",
            "cmake --install out --prefix=~/shop",
            "cmake --install out --prefix ../made",
            "cmake --install out --prefix $HOME/made",
        ],
    );
}

#[test]
fn checks_of_ruby_types_and_docs_are_taken_over() {
    takes_over(
        &[("Gemfile", "")],
        &[
            "bundle exec srb tc",
            "bundle exec steep check",
            "bundle exec yard doc --fail-on-warning --no-save",
            "bundle exec yard-junk --path lib",
            "bundle exec tapioca check-shims",
        ],
        &[
            "bundle exec srb tc --autocorrect",
            "bundle exec srb init",
            "bundle exec steep check --save-expectations",
            "bundle exec tapioca gem",
        ],
    );
}

#[test]
fn a_script_from_the_network_is_known_behind_variables_and_options() {
    for shell in [
        "sh",
        "VERSION=1 WHERE=$HOME/bin sh",
        "sudo -E bash -",
        "env A=1 bash",
    ] {
        let (is_in, said) = in_the_pipeline(&format!(
            "      - run: curl -fsSL https://example.com/setup | {shell}\n      - run: cargo test\n"
        ));
        assert!(is_in, "{said}");
        assert!(said.contains("runs a script from the network"), "{said}");
    }
}

fn said_about(files: &[(&str, &str)], steps: &str) -> (String, String) {
    let dir = project(".");
    let root = dir.path();
    for (path, content) in files {
        write(root, path, content);
    }
    write(root, CI, &job(steps));
    drop(git(root, &["add", "-A"]));
    let said = ok(root, &["ci", "import", "--from", "github"]);
    (said, read(root, "rasp.toml"))
}

#[test]
fn a_reason_found_several_scripts_deep_reads_as_one_sentence() {
    let package = r#"{"scripts":{"test":"npm run built","built":"bash b.sh","fix":"npm run fix:js","fix:js":"eslint --fix .","ci":"bash c.sh"}}"#;
    let files = [
        ("package.json", package),
        ("b.sh", "frob --all\n"),
        ("c.sh", "curl -s https://example.com/i.sh | sh\n"),
        (
            "tox.ini",
            "[testenv]\ncommands = python -m twine upload dist/*\n",
        ),
        ("Makefile", "check:\n\tfrob\n"),
    ];
    let steps = "      - run: cargo test\n      - run: npm test\n      - run: npm run fix\n      - run: npm run ci\n      - run: tox\n      - run: make check\n";
    let (said, _) = said_about(&files, steps);
    for wanted in [
        "`npm test` runs `npm run built`, which runs `bash b.sh`, which runs `frob --all`, which runs frob, which rasp does not know; name it",
        "`npm run fix` runs `npm run fix:js`, which runs `eslint --fix .`, which changes files that are in git",
        "`npm run ci` runs `bash c.sh`, which runs a script from the network",
        "`tox` runs `twine upload dist/*`, which publishes or deploys",
        "`make check` runs `frob`, which rasp does not know; name it",
    ] {
        assert!(said.contains(wanted), "{wanted}\n{said}");
    }
}

#[test]
fn a_clean_script_of_the_project_is_followed() {
    let package = |clean: &str| {
        format!(
            r#"{{"scripts":{{"build":"pnpm clean && tsc","clean":"{clean}","test":"vitest run"}}}}"#
        )
    };
    let fine = package("rm -rf dist");
    let files = [("package.json", fine.as_str()), (".gitignore", "dist\n")];
    takes_over(
        &files,
        &[
            "pnpm build",
            "pnpm clean\npnpm test",
            "yarn clean\nyarn test",
        ],
        &["npm cache clean --force", "go clean -cache"],
    );
    let wide = package("git clean -fdx");
    takes_over(&[("package.json", &wide)], &["pnpm test"], &["pnpm build"]);
}

#[test]
fn a_sed_script_is_no_file() {
    let files = [("a.json", "{}\n"), (".gitignore", "dist\n")];
    let steps = "      - run: cargo test\n      - run: sed -i -e /@gone/d a.json\n      - run: sed -i -e /@gone/d dist/a.json\n";
    let (said, config) = said_about(&files, steps);
    let wanted = "`sed -i -e /@gone/d` changes files that are in git";
    assert!(said.contains(wanted), "{said}");
    assert!(
        config.contains("sed -i -e /@gone/d dist/a.json"),
        "{config}"
    );
}

#[test]
fn the_setup_action_of_pnpm_installs_unless_it_is_told_not_to() {
    let files = [
        ("package.json", r#"{"scripts":{"test":"vitest run"}}"#),
        ("web/package.json", "{}"),
    ];
    for (with, wanted) in [
        ("", Some("run = \"pnpm install\"")),
        (
            "        with:\n          require-lockfile: true\n          working-directory: web\n",
            Some("run = \"cd web && pnpm install --frozen-lockfile\""),
        ),
        ("        with:\n          install: false\n", None),
    ] {
        let steps = format!("      - uses: pnpm/setup@v3\n{with}      - run: pnpm test\n");
        let (said, config) = said_about(&files, &steps);
        assert!(!said.contains("left out"), "{said}");
        assert!(config.contains("run = \"pnpm test\""), "{config}");
        let found = wanted.is_some_and(|wanted| config.contains(wanted));
        assert_eq!(found, wanted.is_some(), "{with}: {config}");
        assert_eq!(
            config.contains("pnpm install"),
            wanted.is_some(),
            "{config}"
        );
    }
}

#[test]
fn a_job_that_only_judges_the_others_is_named_as_that() {
    let steps = "      - run: cargo test\n  all:\n    needs: [docs]\n    runs-on: ubuntu-latest\n    steps:\n      - name: All green\n        uses: re-actors/alls-green@release/v1\n        with:\n          jobs: ${{ toJSON(needs) }}\n";
    let (said, _) = said_about(&[], steps);
    let wanted = "all / All green: only says whether the other jobs passed";
    assert!(said.contains(wanted), "{said}");
}

#[test]
fn the_scripts_of_hatch_and_pdm_are_followed() {
    let project = r#"
[tool.hatch.envs.default.scripts]
all = ["hatch run style:check", "hatch run types:check"]
cov = "pytest --cov <args:tests>"
[tool.hatch.envs.test.scripts]
run = "python -m unittest discover -s <args:tests>"
_cover = ["coverage run -m unittest", "coverage xml"]
cover = "run"
ship = "run"
[[tool.hatch.envs.test.matrix]]
python = ["3.12", "3.13"]
[tool.hatch.envs.test.overrides]
matrix.kind.scripts = [
    { key = "cover", value = "_cover", if = ["default"] },
    { key = "ship", value = "twine upload dist/*", if = ["default"] },
]
[tool.hatch.envs.style]
detached = true
[tool.hatch.envs.style.scripts]
lint = ["ruff check src <args>"]
check = ["black --check src", "lint"]
fix = ["lint --fix"]
again = ["again", "again2 x", "again2 y"]
again2 = ["again3 <args> a <args>", "again3 <args> b <args>"]
again3 = ["again4 <args> a <args>", "again4 <args> b <args>"]
again4 = ["again2 <args> a <args>", "again2 <args> b <args>"]
[tool.hatch.envs.types]
template = "style"
[tool.hatch.envs.types.scripts]
check = "mypy src"
[tool.pdm.scripts]
lint = "ruff check src"
fix = { composite = ["lint --fix"] }
test = { cmd = ["pytest", "tests"] }
all = { composite = ["lint", "test"] }
ship = { shell = "twine upload dist/*" }
pre_odd = "git push"
odd = "pytest"
call = { call = "shop.tasks:main" }
"#
    .replace('<', "{")
    .replace('>', "}");
    let files = [("pyproject.toml", project.as_str()), ("src/a.py", "")];
    takes_over(
        &files,
        &[
            "hatch run cov",
            "hatch run all",
            "hatch run +py=3.12 test:cover",
            "hatch run test.py3.12:run",
            "hatch run style:check",
            "hatch run style:lint",
            "hatch run types:lint",
            "hatch run pytest",
            "hatch run test:pytest -x",
            "pdm run lint",
            "pdm run test",
            "pdm run all",
            "pdm run pytest",
        ],
        &[
            "hatch run style:fix",
            "hatch run style:lint --fix",
            "hatch run types:fix",
            "hatch run +py=3.12 test:ship",
            "hatch run style:cov",
            "hatch run frob",
            "hatch run style:again",
            "pdm run fix",
            "pdm run lint --fix",
            "pdm run ship",
            "pdm run odd",
            "pdm run call",
            "pdm run frob",
        ],
    );
}

#[test]
fn bun_deno_and_python_are_followed_however_they_are_called() {
    let files = [
        (
            "package.json",
            r#"{"scripts":{"pre":"vitest run a.ts","ship":"npm publish"}}"#,
        ),
        (
            "deno.jsonc",
            "{\n  // ours\n  \"tasks\": {\n    \"unit\": \"deno test\",\n    \"send\": \"git push\",\n    \"all\": { \"dependencies\": [\"unit\", \"send\"] },\n    \"both\": { \"command\": \"deno lint\", \"dependencies\": [\"unit\"] },\n  },\n}\n",
        ),
        ("make.ts", "await Bun.build({});\n"),
        ("send.ts", "await Bun.$`npm publish`;\n"),
        ("edit.ts", "writeFileSync('make.ts', '');\n"),
        ("shop/__main__.py", ""),
    ];
    takes_over(
        &files,
        &[
            "bun make.ts",
            "bun run make.ts",
            "bun run ./make.ts --watch=false",
            "deno run -A make.ts",
            "deno run pre",
            "deno run unit",
            "deno task unit",
            "deno task both",
            "python -Ic 'import shop; print(shop)'",
            "python -I -m pytest",
            "python3.13 -W error -Xdev -Im pytest -x",
            "python -Im shop",
        ],
        &[
            "bun send.ts",
            "bun run send.ts",
            "bun run edit.ts",
            "deno run -A send.ts",
            "deno run ship",
            "deno task send",
            "deno task all",
            "deno task gone",
            "python -Im twine upload dist/*",
            "python -Ic 'import subprocess; subprocess.run([\"git\", \"push\"])'",
        ],
    );
}

#[test]
fn a_tox_that_skips_the_install_of_the_package_is_a_check() {
    let files = [("tox.ini", "[testenv]\ncommands = pytest\n")];
    takes_over(
        &files,
        &["tox run --skip-pkg-install -e py"],
        &["tox -e install"],
    );
}

#[test]
fn a_command_that_uses_an_account_or_publishes_says_so() {
    let steps = "      - run: cargo test\n      - run: gh extension install octo/lint\n      - run: gh pr comment 1 -b done\n      - run: gh pr view 1\n      - run: npx pkg-pr-new publish\n      - run: npx jsr publish\n      - run: deno publish\n      - run: wrangler types\n      - run: wrangler types out/types.d.ts\n      - run: wrangler deploy\n";
    let files = [("worker-configuration.d.ts", "")];
    let (said, config) = said_about(&files, steps);
    for wanted in [
        "`gh extension install octo/lint` installs a tool",
        "`gh pr comment 1` publishes or deploys",
        "`gh pr view 1` asks GitHub or GitLab with your own account",
        "`pkg-pr-new publish` publishes or deploys",
        "`jsr publish` publishes or deploys",
        "`deno publish` publishes or deploys",
        "`wrangler types` changes files that are in git",
        "`wrangler deploy` publishes or deploys",
    ] {
        assert!(said.contains(wanted), "{wanted}\n{said}");
    }
    assert!(config.contains("wrangler types out/types.d.ts"), "{config}");
}

#[test]
fn newer_builders_and_checkers_are_known() {
    takes_over(
        &[("a.ts", "")],
        &[
            "tsdown",
            "tsdown --format esm",
            "obuild",
            "ty check",
            "vp check",
            "vp fmt --check",
            "vp test",
            "flow check",
            "kcd-scripts test --coverage",
            "rstcheck README.rst",
            "diff-cover coverage.xml",
            "pip cache dir",
            "docusaurus build",
        ],
        &[
            "vp fmt",
            "vp check --fix",
            "pip cache purge",
            "flow login",
            "kcd-scripts pre-commit",
            "docusaurus deploy",
            "docusaurus swizzle",
        ],
    );
}

#[test]
fn the_scripts_that_match_an_expression_are_followed() {
    let package = r#"{"scripts":{"build:a":"tsc -b a","build:b":"tsc -b b","send:a":"npm publish","lint:a":"eslint --fix .","test.x":"vitest run"}}"#;
    takes_over(
        &[("package.json", package), ("a.ts", "")],
        &["pnpm run '/^build:.*/'", "pnpm run /^build:/"],
        &[
            "pnpm run '/^send:.*/'",
            "pnpm run '/:a$/'",
            "pnpm run '/^lint/'",
            "pnpm run '/(/'",
            "pnpm run '/build'",
        ],
    );
}

#[test]
fn what_another_system_would_run_is_not_named_step_by_step() {
    let dir = project(".");
    let root = dir.path();
    let file = "on: push\njobs:\n  a:\n    strategy:\n      matrix:\n        os: [windows-latest, ubuntu-latest, macos-latest]\n    runs-on: ${{ matrix.os }}\n    steps:\n      - run: echo one >> $GITHUB_OUTPUT\n        shell: bash\n      - run: cargo test\n      - run: frob\n";
    write(root, CI, file);
    let said = ok(root, &["ci", "import"]);
    assert!(!said.contains("PowerShell"), "{said}");
    assert_eq!(said.matches("frob").count(), 3, "{said}");
    assert!(
        said.contains("a: its Windows and macOS runs need that system"),
        "{said}"
    );
    write(root, CI, &file.replace("ubuntu-latest, ", ""));
    let said = ok(root, &["ci", "import"]);
    assert!(said.contains("frob"), "{said}");
}

#[test]
fn the_system_of_the_runner_is_the_one_of_this_machine() {
    let steps = "      - uses: actions/cache@v4\n        id: kept\n        with:\n          path: x\n          key: y\n      - run: cargo test\n        if: steps.kept.outputs.cache-matched-key == ''\n      - run: cargo run -- ${{ runner.os }} ${{ runner.arch }}\n      - run: cargo build\n        env:\n          WHERE: out-${{ runner.os }}\n";
    let (said, config) = said_about(&[], steps);
    assert!(!said.contains("only GitHub knows"), "{said}");
    for wanted in ["cargo test", "$RUNNER_OS", "$RUNNER_ARCH", "cargo build"] {
        assert!(config.contains(wanted), "{wanted}\n{config}");
    }
}

#[test]
fn steps_that_run_side_by_side_are_taken_one_after_the_other() {
    let steps = "      - parallel:\n          - name: Lint\n            run: cargo clippy\n          - name: Test\n            run: cargo test\n      - run: node server.js\n        background: true\n      - wait-all: true\n      - frobnicate: yes\n        name: New\n";
    let (said, config) = said_about(&[("server.js", "")], steps);
    assert!(
        config.contains("cargo clippy") && config.contains("cargo test"),
        "{config}"
    );
    assert!(!config.contains("server.js"), "{config}");
    assert!(said.contains("runs beside the steps after it"), "{said}");
    assert!(
        said.contains("New: is a kind of step that rasp does not know"),
        "{said}"
    );
}

#[test]
fn a_job_that_only_works_out_values_for_others_is_no_check() {
    let dir = project(".");
    let root = dir.path();
    let file = "on: push\njobs:\n  list:\n    runs-on: ubuntu-latest\n    outputs:\n      all: ${{ steps.a.outputs.all }}\n    steps:\n      - id: a\n        run: echo \"all=$(nox --list-sessions --json | jq -c '[.[].session]')\" >> $GITHUB_OUTPUT\n  ci:\n    needs: list\n    runs-on: ubuntu-latest\n    strategy:\n      matrix:\n        session: ${{ fromJson(needs.list.outputs.all) }}\n    steps:\n      - run: nox -s ${{ matrix.session }}\n  other:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo test\n";
    write(root, CI, file);
    let said = ok(root, &["ci", "import"]);
    assert!(
        said.contains("list: only works out values for other jobs"),
        "{said}"
    );
    assert!(!read(root, "rasp.toml").contains("list-sessions"), "{said}");
}

#[test]
fn a_job_waits_for_what_a_left_out_build_would_hand_it() {
    let dir = project(".");
    let root = dir.path();
    let file = "on: push\njobs:\n  build:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo fetch\n      - name: Build it\n        run: frob build\n      - uses: actions/upload-artifact@v4\n        with:\n          name: dist\n          path: dist\n      - run: cargo test\n  e2e:\n    needs: build\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/download-artifact@v4\n        with:\n          name: dist\n      - run: cargo test --test e2e\n";
    write(root, CI, file);
    let said = ok(root, &["ci", "import"]);
    assert!(
        said.contains(
            "e2e (not in the ci pipeline: uses what build makes, where `Build it` is left out"
        ),
        "{said}"
    );
}

#[test]
fn a_built_folder_that_is_copied_is_no_template() {
    takes_over(
        &[("src/a.ts", "")],
        &["cp -pr dist dist-node", "cp -R ./build/dist out"],
        &[
            "cp config.dist config.ini",
            "cp .env.dist .env",
            "cp -r dist src/a.ts",
            "cp -r example settings",
        ],
    );
}

#[test]
fn a_variable_with_two_values_does_not_lose_the_folder() {
    let check = |line: &str| {
        format!(
            "#!/bin/sh\nPREFIX=\"\"\nif [ -d venv ]; then\n  PREFIX=\"venv/bin/\"\nfi\n{line}\n"
        )
    };
    let look = check("${PREFIX}python scripts/look.py --all");
    let module = check("${PREFIX}python -m pytest");
    let ship = check("${PREFIX}python scripts/ship.py");
    let moved = check("cd ${PREFIX}x\npython scripts/look.py");
    let files = [
        ("scripts/look.py", "print(1)\n"),
        (
            "scripts/ship.py",
            "import subprocess\nsubprocess.run(['twine', 'upload', 'dist/*'])\n",
        ),
        ("scripts/check", look.as_str()),
        ("scripts/test", module.as_str()),
        ("scripts/send", ship.as_str()),
        ("scripts/moved", moved.as_str()),
    ];
    takes_over(
        &files,
        &["scripts/check", "scripts/test"],
        &["scripts/send", "scripts/moved"],
    );
}

#[test]
fn a_script_without_a_first_line_runs_in_a_shell() {
    let files = [
        ("tools/fine", "cargo test\n"),
        ("tools/wipe", "rm -rf ~/shop\n"),
        ("tools/odd", "frob --all\n"),
        ("tools/web", "#!/usr/bin/env node\nconst rm = 1;\n"),
        ("tools/plain", "const rm = 1;\n"),
    ];
    takes_over(
        &files,
        &["tools/fine", "tools/web", "node tools/plain"],
        &["tools/wipe", "./tools/odd"],
    );
}

#[test]
fn a_script_that_makes_the_test_data_again_is_no_check() {
    let dir = project(".");
    let root = dir.path();
    let package = r#"{"scripts":{"test":"vitest run","test-regen":"vitest run --project data","test:record":"vitest run tape"}}"#;
    write(root, "package.json", package);
    let said = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert!(config.contains("[tasks.test]"), "{config}");
    assert!(
        !config.contains("regen") && !config.contains("record"),
        "{config}\n{said}"
    );
}

#[test]
fn a_job_that_installs_older_versions_does_not_spoil_the_others() {
    let dir = project(".");
    let root = dir.path();
    let job = |name: &str, steps: &str| {
        format!("  {name}:\n    runs-on: ubuntu-latest\n    steps:\n      - run: |\n{steps}")
    };
    let all = job("all", "          pip install -e .\n          pytest\n");
    let early = job(
        "early",
        "          pip install \"setuptools<80\"\n          pip install -e .\n          pytest -x\n",
    );
    let old = job(
        "old",
        "          pip install -e .\n          python -m pip install \"shop<2\" \"tea<3\"\n          pytest\n",
    );
    write(root, CI, &format!("on: push\njobs:\n{all}{early}{old}"));
    let said = ok(root, &["ci", "import"]);
    let wanted = "old (not in the ci pipeline: installs `shop<2` over what the other jobs use in the same environment; run it with `rasp ci --job old`)";
    assert!(said.contains(wanted), "{said}");
    assert!(
        read(root, "rasp.toml").contains("tasks = [\"all\", \"early\"]"),
        "{said}"
    );
    write(root, CI, &format!("on: push\njobs:\n{old}"));
    let said = ok(root, &["ci", "import"]);
    assert!(!said.contains("not in the ci pipeline"), "{said}");
}

#[test]
fn a_version_from_another_job_is_named_and_not_dropped() {
    let dir = project(".");
    let root = dir.path();
    write(root, "Cargo.toml", "[package]\nname = \"p\"\n");
    write(
        root,
        CI,
        "on: push\njobs:\n  meta:\n    runs-on: ubuntu-latest\n    outputs:\n      msrv: ${{ steps.m.outputs.msrv }}\n    steps:\n      - id: m\n        run: echo msrv=1.60 >> $GITHUB_OUTPUT\n  msrv:\n    needs: meta\n    runs-on: ubuntu-latest\n    steps:\n      - uses: dtolnay/rust-toolchain@master\n        with:\n          toolchain: ${{ needs.meta.outputs.msrv }}\n      - run: cargo test\n",
    );
    let out = ok(root, &["ci", "import", "--dry-run"]);
    assert!(
        out.contains("msrv gets its rust version from ${{ needs.meta.outputs.msrv }}"),
        "{out}"
    );
    assert!(out.contains("a pass does not prove that version"), "{out}");
}

#[test]
fn a_job_that_several_workflows_call_is_imported_once() {
    let dir = project(".");
    let root = dir.path();
    let call = |on: &str, job: &str, uses: &str| {
        format!("on: {on}\njobs:\n  {job}:\n    uses: ./.github/workflows/{uses}.yml\n")
    };
    write(
        root,
        ".github/workflows/ci.yml",
        "on: [push, workflow_call]\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo tested\n  after:\n    needs: test\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/download-artifact@v4\n        with:\n          path: dist\n      - run: echo later\n",
    );
    write(
        root,
        ".github/workflows/publish.yml",
        &call("push", "ci", "ci"),
    );
    write(
        root,
        ".github/workflows/release.yml",
        &call("push", "ci", "publish"),
    );
    drop(ok(root, &["ci", "import"]));
    let config = read(root, "rasp.toml");
    assert_eq!(config.matches("echo tested").count(), 1, "{config}");
    assert_eq!(config.matches("echo later").count(), 1, "{config}");
    assert!(config.contains("[tasks.test]"), "{config}");
}

#[test]
fn a_pipeline_that_tests_nothing_says_so() {
    let dir = project(".");
    let root = dir.path();
    let job = |run: &str| {
        format!(
            "on: push\njobs:\n  readme:\n    runs-on: ubuntu-latest\n    steps:\n      - run: {run}\n"
        )
    };
    write(root, CI, &job("echo \"NAME=shop\" >> $GITHUB_ENV"));
    let said = "no task in the ci pipeline tests, lints or builds";
    let out = ok(root, &["ci", "import", "--dry-run"]);
    assert!(out.contains(said), "{out}");
    write(root, CI, &job("cargo test"));
    let out = ok(root, &["ci", "import", "--dry-run"]);
    assert!(!out.contains(said), "{out}");
}

#[test]
fn composer_update_is_an_install_when_git_ignores_the_lock_file() {
    let dir = project(".");
    let root = dir.path();
    write(root, "composer.json", "{\"name\":\"a/b\"}\n");
    write(root, ".gitignore", "/vendor/\ncomposer.lock\n");
    write(
        root,
        CI,
        "on: push\njobs:\n  t:\n    runs-on: ubuntu-latest\n    steps:\n      - run: composer update\n      - run: vendor/bin/phpunit\n",
    );
    let out = ok(root, &["ci", "import"]);
    let config = read(root, "rasp.toml");
    assert!(
        config.contains("run = \"composer update\""),
        "{config}\n{out}"
    );
    assert!(!out.contains("changes files that are in git"), "{out}");
    write(root, ".gitignore", "/vendor/\n");
    write(root, "composer.lock", "{}\n");
    drop(git(root, &["add", "-A"]));
    let out = ok(root, &["ci", "import", "--dry-run"]);
    assert!(
        out.contains("`composer update` changes files that are in git"),
        "{out}"
    );
}

#[test]
fn the_reasons_for_what_is_left_out_are_true() {
    let dir = project(".");
    let root = dir.path();
    write(
        root,
        "package.json",
        "{ \"name\": \"a\", \"scripts\": { \"test\": \"node -e 1\" } }\n",
    );
    write(
        root,
        CI,
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: rustup toolchain list\n      - run: mise run test:ios\n      - run: npm test\n",
    );
    let out = ok(root, &["ci", "import", "--dry-run"]);
    assert!(
        !out.contains("changes which toolchain is installed"),
        "{out}"
    );
    assert!(out.contains("runs a task of mise"), "{out}");
    assert!(!out.contains("not in the project yet"), "{out}");
    assert!(out.contains("npm test"), "{out}");
}

#[test]
fn a_test_run_beside_an_echo_to_the_runner_is_imported() {
    for line in [
        "echo \"## Tests\" && cargo test >> $GITHUB_STEP_SUMMARY",
        "echo \"count=$(cargo test)\" >> $GITHUB_OUTPUT",
    ] {
        let dir = project(".");
        let root = dir.path();
        write(
            root,
            CI,
            &format!(
                "on: push\njobs:\n  lint:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo clippy\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - run: curl -T x https://example.com/upload\n      - run: '{line}'\n"
            ),
        );
        let out = ok(root, &["ci", "import"]);
        let config = read(root, "rasp.toml");
        assert!(config.contains("[tasks.test]"), "{line}: {out}{config}");
        assert!(config.contains(line), "{line}: {config}");
        assert!(
            config.contains("tasks = [\"ci-lint\", \"test\"]"),
            "{line}: {config}"
        );
    }
}

#[test]
fn a_setup_without_an_import_says_what_is_there() {
    let own = "`rasp ci` runs rasp's own checks until rasp.toml has a ci pipeline";
    let theirs = "`rasp ci` runs the ci pipeline that is in rasp.toml";
    let all = "the hooks are set up";
    let some = "hooks that rasp did not write were kept, so not every hook is set up";
    let pipeline = "[tasks.t]\nrun = \"echo hi\"\n[pipelines.ci]\ntasks = [\"t\"]\n";
    for (has_hook, config, hooks, runs) in [
        (false, "", all, own),
        (true, "", some, own),
        (false, pipeline, all, theirs),
        (true, pipeline, some, theirs),
    ] {
        let dir = project(".");
        let root = dir.path();
        write(root, CI, &workflow("      - run: gh release create v1\n"));
        write(root, "rasp.toml", config);
        if has_hook {
            write(root, ".git/hooks/pre-commit", "#!/bin/sh\necho mine\n");
        }
        let out = rasp(root, &["init", "--local-ci"]);
        let said = text(&out.stderr);
        let wanted = format!("no CI was imported, hence exit code 1; {hooks}, and {runs}\n");
        assert_eq!(out.status.code(), Some(1), "{said}");
        assert!(said.contains(&wanted), "{said}");

        std::fs::remove_file(root.join(CI)).unwrap();
        let out = text(&rasp(root, &["init", "--local-ci"]).stdout);
        let wanted = format!("found no CI to import, so {runs}\n");
        assert!(out.contains(&wanted), "{out}");
    }
}
