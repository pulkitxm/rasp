use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn path_with_rasp() -> std::ffi::OsString {
    let bin = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let dirs = std::iter::once(bin.parent().unwrap().to_path_buf());
    let known = std::env::var_os("PATH").unwrap_or_default();
    std::env::join_paths(dirs.chain(std::env::split_paths(&known))).unwrap()
}

fn start(program: &str, dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    Command::new(program)
        .args(args)
        .current_dir(dir)
        .stdin(std::process::Stdio::null())
        .env("PATH", path_with_rasp())
        .env("NO_COLOR", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join("no-global-config"))
        .env_remove("RASP_SKIP_HOOKS")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RASP_CACHE_DIR")
        .env_remove("RASP_GITHUB_TOKEN")
        .env_remove("GITHUB_TOKEN")
        .env_remove("GH_TOKEN")
        .envs(env.iter().copied())
        .output()
        .unwrap()
}

fn shown(out: &Output) -> String {
    format!("{}{}", text(&out.stdout), text(&out.stderr))
}

fn rasp(dir: &Path, args: &[&str]) -> String {
    let out = start(env!("CARGO_BIN_EXE_rasp"), dir, args, &[]);
    assert!(out.status.success(), "rasp {args:?}: {}", shown(&out));
    shown(&out)
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = start("git", dir, args, &[]);
    assert!(out.status.success(), "git {args:?}: {}", shown(&out));
    shown(&out)
}

fn refused(dir: &Path, args: &[&str]) -> String {
    let out = start("git", dir, args, &[]);
    assert!(!out.status.success(), "git {args:?}: {}", shown(&out));
    shown(&out)
}

fn write(dir: &Path, path: &str, content: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap()
}

const CONFIG: &str = "# tea shop\n[tasks.unit]\nrun = \"echo ran >> ran.log && ! grep -q cold tea.txt\"\ncache = true\n\n[pipelines.ci]\ntasks = [\"unit\"]\n";

fn shop(config: &str) -> tempfile::TempDir {
    let dir = tempfile::Builder::new()
        .prefix("ci hooks ")
        .tempdir()
        .unwrap();
    let top = dir.path();
    drop(git(top, &["init", "-q", "--bare", "remote.git"]));
    drop(git(top, &["init", "-q", "-b", "main", "shop"]));
    let root = top.join("shop");
    for (name, value) in [
        ("user.email", "dev@example.com"),
        ("user.name", "Dev"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
        ("core.hooksPath", ".git/hooks"),
    ] {
        drop(git(&root, &["config", name, value]));
    }
    drop(git(&root, &["remote", "add", "origin", "../remote.git"]));
    write(&root, "rasp.toml", config);
    write(&root, "tea.txt", "hot\n");
    write(&root, ".gitignore", "*.log\n");
    dir
}

fn commit(root: &Path, message: &str) {
    drop(git(root, &["add", "-A"]));
    drop(git(root, &["commit", "-q", "-m", message]));
}

fn runs(root: &Path) -> usize {
    std::fs::read_to_string(root.join("ran.log")).map_or(0, |text| text.lines().count())
}

#[test]
fn installs_and_uninstalls_without_a_trace() {
    for config in [
        CONFIG.to_owned(),
        CONFIG.replace('\n', "\r\n"),
        format!("\u{feff}{CONFIG}"),
        format!(
            "{CONFIG}\n[hooks.pre-commit]\nparallel = true\n\n[[hooks.pre-commit.commands]]\nrun = \"echo own\" # mine\n"
        ),
        "hooks.pre-push.commands = [{ run = \"echo own\" }]\n".to_owned(),
        "# only notes\n# \u{1f375} tea\n".to_owned(),
        format!("{CONFIG}\n# [tasks.later]\n# run = \"echo later\"\n"),
        format!("{CONFIG}\n# [tasks.later]\n# run = \"echo later\"\n").replace('\n', "\r\n"),
        format!("{CONFIG}\n[hooks]\n"),
    ] {
        let dir = shop(&config);
        let root = dir.path().join("shop");
        drop(rasp(&root, &["hooks", "install", "--local-ci"]));
        let installed = read(&root, "rasp.toml");
        for run in [
            "rasp fmt --check --staged",
            "rasp lint --staged",
            "rasp ci --push",
        ] {
            assert!(installed.contains(run), "{run}:\n{installed}");
        }
        assert!(root.join(".git/hooks/pre-push").is_file(), "pre-push");
        drop(rasp(&root, &["hooks", "install", "--local-ci"]));
        assert_eq!(read(&root, "rasp.toml"), installed, "a second install");
        drop(rasp(&root, &["hooks", "uninstall", "--local-ci"]));
        assert_eq!(read(&root, "rasp.toml"), config, "after uninstall");
        assert_eq!(
            root.join(".git/hooks/pre-push").is_file(),
            config.contains("pre-push"),
            "pre-push after uninstall:\n{config}"
        );
        assert_eq!(
            root.join(".git/hooks/pre-commit").is_file(),
            config.contains("pre-commit"),
            "pre-commit after uninstall:\n{config}"
        );
    }
}

#[test]
fn a_config_made_for_the_hooks_goes_with_them() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    assert!(root.join("rasp.toml").is_file(), "made");
    drop(rasp(&root, &["hooks", "uninstall", "--local-ci"]));
    assert!(!root.join("rasp.toml").exists(), "gone");
}

#[test]
fn checks_only_staged_files_before_a_commit() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    commit(&root, "start");
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    write(&root, "loose.json", "{\"a\":1}\n");
    write(&root, "good.json", "{ \"a\": 1 }\n");
    drop(git(&root, &["add", "good.json", "rasp.toml"]));
    drop(git(&root, &["commit", "-q", "-m", "good"]));
    drop(git(&root, &["add", "loose.json"]));
    let out = refused(&root, &["commit", "-q", "-m", "bad"]);
    assert!(out.contains("loose.json"), "{out}");
    write(&root, "loose.json", "{ \"a\": 1 }\n");
    let out = refused(&root, &["commit", "-q", "-m", "still bad"]);
    assert!(
        out.contains("loose.json"),
        "the staged version counts: {out}"
    );
}

#[test]
fn a_second_push_of_the_same_files_comes_from_the_cache() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    commit(&root, "start");
    let out = git(&root, &["push", "-q", "-u", "origin", "main"]);
    assert!(out.contains("1 passed (0 cached)"), "{out}");
    assert_eq!(runs(&root), 1, "first push");
    let out = git(&root, &["push", "-q", "origin", "main:copy"]);
    assert!(out.contains("1 passed (1 cached)"), "{out}");
    drop(git(
        &root,
        &["commit", "-q", "--allow-empty", "-m", "same files"],
    ));
    drop(git(&root, &["push", "-q"]));
    assert_eq!(runs(&root), 1, "nothing new to run");

    write(&root, "tea.txt", "cold\n");
    commit(&root, "bad tea");
    let out = refused(&root, &["push", "-q"]);
    assert!(out.contains("the push is stopped"), "{out}");
    let out = start(
        "git",
        &root,
        &["push", "-q"],
        &[("RASP_SKIP_HOOKS", "pre-push")],
    );
    assert!(out.status.success(), "skipped: {}", shown(&out));
}

#[test]
fn a_tag_runs_the_release_pipeline_and_a_deletion_runs_nothing() {
    let release = format!(
        "{CONFIG}\n[tasks.notes]\nrun = \"echo notes >> notes.log\"\n\n[pipelines.release]\ntasks = [\"notes\"]\n"
    );
    let dir = shop(&release);
    let root = dir.path().join("shop");
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    commit(&root, "start");
    drop(git(&root, &["push", "-q", "origin", "main"]));
    assert!(!root.join("notes.log").exists(), "a branch is no release");
    drop(git(&root, &["tag", "v1"]));
    drop(git(&root, &["push", "-q", "origin", "v1"]));
    assert!(root.join("notes.log").exists(), "the release pipeline ran");
    let before = runs(&root);
    let out = git(&root, &["push", "-q", "origin", ":v1"]);
    assert!(out.contains("only deletes"), "{out}");
    assert_eq!(runs(&root), before, "nothing ran");
}

#[test]
fn commits_that_are_not_checked_out_are_named_and_not_called_passed() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    commit(&root, "start");
    drop(git(&root, &["branch", "other"]));
    write(&root, "tea.txt", "warm\n");
    commit(&root, "warm");
    let out = git(&root, &["push", "-q", "origin", "other"]);
    assert!(out.contains("refs/heads/other is not checked out"), "{out}");
    assert!(!out.contains("1 passed"), "{out}");
}

#[test]
fn init_says_what_holds_when_no_job_can_run_here() {
    let dir = shop("");
    let root = dir.path().join("shop");
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    let workflow = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: someone/thing@v1\n";
    write(&root, ".github/workflows/a.yml", workflow);
    write(&root, ".github/workflows/b.yml", workflow);
    let args = ["init", "--local-ci"];
    let out = start(env!("CARGO_BIN_EXE_rasp"), &root, &args, &[]);
    let said = shown(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains("b.yml have nothing rasp can run"), "{said}");
    assert!(
        said.contains("no CI was imported, hence exit code 1"),
        "{said}"
    );
    assert!(read(&root, "rasp.toml").contains("rasp ci --push"));
}

#[test]
fn init_sets_up_the_import_and_the_hooks() {
    let dir = shop("");
    let root = dir.path().join("shop");
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    write(
        &root,
        ".github/workflows/ci.yml",
        "on: push\njobs:\n  unit:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo unit\n",
    );
    drop(rasp(&root, &["init", "--local-ci"]));
    let config = read(&root, "rasp.toml");
    assert!(config.contains("[tasks.unit]"), "{config}");
    assert!(config.contains("rasp ci --push"), "{config}");
    commit(&root, "start");
    let out = git(&root, &["push", "-q", "origin", "main"]);
    assert!(out.contains("unit"), "{out}");
}

#[test]
fn a_hook_that_runs_something_else_does_not_count_as_the_check() {
    let config = format!(
        "{CONFIG}\n[[hooks.pre-push.commands]]\nrun = \"rasp ci --job unit\"\n\n[[hooks.pre-commit.commands]]\nrun = \"rasp lint docs\"\n\n[[hooks.pre-commit.commands]]\nrun = \"rasp fmt --staged\"\n\n[[hooks.pre-commit.commands]]\nrun = \"rasp spell --staged\"\nskip = true\n"
    );
    let dir = shop(&config);
    let root = dir.path().join("shop");
    let said = rasp(&root, &["hooks", "install", "--local-ci"]);
    assert!(said.contains("pre-push runs: rasp ci --push"), "{said}");
    assert!(said.contains("pre-commit runs: rasp spell"), "{said}");
    assert!(said.contains("pre-commit runs: rasp lint"), "{said}");
    assert!(said.contains("already covers: format"), "{said}");
}

#[test]
fn hooks_of_a_project_in_a_subfolder_run_its_pipeline() {
    let dir = shop("");
    let root = dir.path().join("shop");
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    let inner = root.join("apps/tea shop");
    write(&inner, "rasp.toml", CONFIG);
    write(&inner, "tea.txt", "hot\n");
    let said = rasp(&inner, &["hooks", "install", "--local-ci"]);
    assert!(said.contains("in apps/tea shop"), "{said}");
    commit(&root, "start");
    let out = git(&root, &["push", "-q", "-u", "origin", "main"]);
    assert!(out.contains("1 passed (0 cached)"), "{out}");
    assert_eq!(runs(&inner), 1, "in the folder of the project");
    write(&root, "lib/shared.txt", "one\n");
    commit(&root, "shared");
    let out = git(&root, &["push", "-q"]);
    assert!(out.contains("1 passed"), "a file it may read: {out}");
    write(&inner, "tea.txt", "cold\n");
    commit(&root, "bad tea");
    let out = refused(&root, &["push", "-q"]);
    assert!(out.contains("the push is stopped"), "{out}");
    drop(rasp(&inner, &["hooks", "uninstall", "--local-ci"]));
    assert!(!root.join("rasp.toml").exists(), "made for the hooks");
    assert!(!root.join(".git/hooks/pre-push").exists(), "gone");
}

#[test]
fn a_change_outside_the_packages_runs_every_package() {
    let config = "[ci]\nrecord = true\n\n[tasks.test]\nrun = \"echo ran >> ../../ran.log\"\nworkspaces = [\"packages/*\"]\n\n[pipelines.ci]\ntasks = [\"test\"]\n";
    let dir = shop(config);
    let root = dir.path().join("shop");
    write(
        &root,
        "package.json",
        "{ \"name\": \"shop\", \"private\": true, \"workspaces\": [\"packages/*\"] }\n",
    );
    for name in ["tea", "cups"] {
        write(
            &root,
            &format!("packages/{name}/package.json"),
            &format!("{{ \"name\": \"{name}\", \"version\": \"1.0.0\" }}\n"),
        );
    }
    write(&root, "package-lock.json", "{}\n");
    drop(rasp(&root, &["fmt"]));
    commit(&root, "start");
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    commit(&root, "hooks");
    let out = git(&root, &["push", "-q", "-u", "origin", "main"]);
    assert!(out.contains("not recorded: set RASP_GITHUB_TOKEN"), "{out}");
    let mut before = runs(&root);
    assert_eq!(before, 2, "both packages");
    for (path, more) in [
        ("packages/tea/index.js", 1),
        ("jest.config.js", 2),
        ("tools/setup.js", 2),
        ("README.md", 0),
        ("requirements.txt", 2),
    ] {
        write(&root, path, "// one\n");
        commit(&root, path);
        let out = git(&root, &["push", "-q"]);
        assert_eq!(runs(&root) - before, more, "{path}: {out}");
        before = runs(&root);
    }
}

#[test]
fn a_change_beside_a_workspace_in_a_subfolder_runs_it_all() {
    let config = "[tasks.test]\nrun = \"echo ran >> ../../ran.log\"\nworkspaces = [\"packages/*\"]\n\n[pipelines.ci]\ntasks = [\"test\"]\n";
    let dir = shop("");
    let root = dir.path().join("shop");
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    let web = root.join("web");
    write(&web, "rasp.toml", config);
    write(
        &web,
        "package.json",
        "{ \"name\": \"web\", \"private\": true, \"workspaces\": [\"packages/*\"] }\n",
    );
    write(&web, "package-lock.json", "{}\n");
    write(
        &web,
        "packages/tea/package.json",
        "{ \"name\": \"tea\", \"version\": \"1.0.0\" }\n",
    );
    commit(&root, "start");
    drop(git(&root, &["push", "-q", "-u", "origin", "main"]));
    drop(rasp(&web, &["ci", "--push"]));
    assert_eq!(runs(&web), 0, "nothing changed");
    write(&root, "shared/cups.js", "// one\n");
    commit(&root, "shared");
    let out = rasp(&web, &["ci", "--push"]);
    assert_eq!(runs(&web), 1, "{out}");
}

#[test]
fn a_tag_without_a_local_name_is_a_tag() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    write(
        &root,
        "rasp.toml",
        &(read(&root, "rasp.toml")
            + "\n[tasks.notes]\nrun = \"echo notes >> notes.log\"\n\n[pipelines.release]\ntasks = [\"notes\"]\n"),
    );
    commit(&root, "start");
    drop(git(&root, &["push", "-q", "-u", "origin", "main"]));
    drop(git(&root, &["push", "-q", "origin", "HEAD:refs/tags/v1"]));
    assert!(root.join("notes.log").is_file(), "the release pipeline");
}

#[test]
fn a_force_push_that_takes_commits_away_checks_what_comes_back() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    write(
        &root,
        "rasp.toml",
        &(read(&root, "rasp.toml") + "\n[tasks.solo]\nrun = \"true\"\n"),
    );
    write(&root, "tea.txt", "cold\n");
    commit(&root, "bad");
    write(&root, "tea.txt", "hot\n");
    commit(&root, "good again");
    let out = git(&root, &["push", "-u", "origin", "main"]);
    assert!(out.contains("1 passed"), "{out}");
    drop(git(&root, &["reset", "-q", "--hard", "HEAD^"]));
    let out = refused(&root, &["push", "--force", "origin", "main"]);
    assert!(!out.contains("affected since"), "{out}");
    assert!(out.contains("the push is stopped"), "{out}");
}

fn monorepo(lib: &str, web: &str) -> tempfile::TempDir {
    let config = "[tasks.test]\nrun = \"echo ran >> ../../ran.log && ! grep -q cold state && ! grep -q cold ../lib/state\"\nworkspaces = true\n\n[pipelines.ci]\ntasks = [\"test\"]\n";
    let dir = shop(config);
    let root = dir.path().join("shop");
    write(
        &root,
        "package.json",
        "{ \"name\": \"shop\", \"private\": true, \"workspaces\": [\"packages/*\"] }\n",
    );
    write(&root, "package-lock.json", "{}\n");
    write(&root, "packages/lib/package.json", lib);
    write(&root, "packages/web/package.json", web);
    write(
        &root,
        "packages/solo/package.json",
        "{ \"name\": \"solo\" }\n",
    );
    for name in ["lib", "web", "solo"] {
        write(&root, &format!("packages/{name}/state"), "hot\n");
    }
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    drop(rasp(&root, &["fmt"]));
    commit(&root, "start");
    drop(git(&root, &["push", "-q", "-u", "origin", "main"]));
    dir
}

const LIB: &str = "{ \"name\": \"lib\" }\n";
const WEB: &str = "{ \"name\": \"web\", \"dependencies\": { \"lib\": \"*\" } }\n";

#[test]
fn a_new_branch_from_a_commit_nobody_checked_runs_it_all() {
    let dir = monorepo(LIB, WEB);
    let root = dir.path().join("shop");
    drop(git(&root, &["checkout", "-q", "-b", "feat"]));
    write(&root, "packages/lib/state", "cold\n");
    commit(&root, "wip");
    write(&root, "packages/lib/state", "hot\n");
    commit(&root, "fix");
    drop(git(&root, &["push", "-q", "origin", "feat"]));
    drop(git(&root, &["checkout", "-q", "-b", "other", "HEAD~1"]));
    let out = refused(&root, &["push", "origin", "other"]);
    assert!(out.contains("the push is stopped"), "nothing new: {out}");
    write(&root, "packages/solo/state", "warm\n");
    commit(&root, "solo");
    let out = refused(&root, &["push", "origin", "other"]);
    assert!(out.contains("the push is stopped"), "one commit: {out}");
}

#[test]
fn a_package_with_a_new_name_still_reaches_those_that_use_it() {
    let dir = monorepo(LIB, WEB);
    let root = dir.path().join("shop");
    let before = runs(&root);
    write(
        &root,
        "packages/lib/package.json",
        "{ \"name\": \"lib2\" }\n",
    );
    drop(rasp(&root, &["fmt"]));
    commit(&root, "rename");
    drop(git(&root, &["push", "-q", "origin", "main"]));
    assert_eq!(runs(&root) - before, 3, "every package");
}

#[test]
fn a_package_used_under_another_name_reaches_those_that_use_it() {
    for wanted in [
        "file:../lib",
        "../lib",
        "workspace:lib@*",
        "workspace:../lib",
        "workspace:packages/lib",
        "npm:lib@1",
        "npm:lib",
    ] {
        let web =
            format!("{{ \"name\": \"web\", \"dependencies\": {{ \"shelf\": \"{wanted}\" }} }}\n");
        let dir = monorepo(LIB, &web);
        let root = dir.path().join("shop");
        let before = runs(&root);
        write(&root, "packages/lib/state", "warm\n");
        commit(&root, "lib");
        drop(git(&root, &["push", "-q", "origin", "main"]));
        assert_eq!(runs(&root) - before, 2, "lib and web with {wanted}");
    }
}

#[test]
fn a_project_whose_folder_got_a_new_name_is_not_skipped() {
    let dir = shop("");
    let root = dir.path().join("shop");
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    write(&root, "web/rasp.toml", CONFIG);
    write(&root, "web/tea.txt", "hot\n");
    drop(rasp(&root.join("web"), &["hooks", "install", "--local-ci"]));
    commit(&root, "start");
    drop(git(&root, &["push", "-q", "-u", "origin", "main"]));
    drop(git(&root, &["mv", "web", "site"]));
    commit(&root, "rename");
    write(&root, "web/.rasp/cache/left", "over\n");
    let out = refused(&root, &["push", "origin", "main"]);
    assert!(out.contains("there is no project in web"), "{out}");
    drop(rasp(
        &root.join("site"),
        &["hooks", "install", "--local-ci"],
    ));
    let config = read(&root, "rasp.toml");
    assert!(!config.contains("\"web\""), "{config}");
    assert_eq!(config.matches("root = \"site\"").count(), 5, "{config}");
    commit(&root, "hooks");
    let out = git(&root, &["push", "origin", "main"]);
    assert!(out.contains("1 passed"), "{out}");
}

#[test]
fn hooks_of_a_renamed_project_never_go_unnoticed() {
    let dir = shop("");
    let root = dir.path().join("shop");
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    let hooks = |place: &str, verb: &str| rasp(&root.join(place), &["hooks", verb, "--local-ci"]);
    for name in ["web", "api", "docs"] {
        write(&root, &format!("{name}/rasp.toml"), CONFIG);
        write(&root, &format!("{name}/tea.txt"), "hot\n");
    }
    drop(hooks("web", "install"));
    drop(hooks("api", "install"));
    commit(&root, "start");
    drop(git(&root, &["mv", "web", "site"]));
    commit(&root, "rename");
    let count = |place: &str| {
        let config = read(&root, "rasp.toml");
        config.matches(&format!("root = \"{place}\"")).count()
    };
    let mut config = read(&root, "rasp.toml");
    let own = config.rfind("run = \"rasp spell --staged\"").unwrap();
    config.insert_str(own, "glob = [\"*.ts\"]\n");
    write(&root, "rasp.toml", &config);
    let out = hooks("api", "install");
    assert!(out.contains("kept the hooks for web"), "{out}");
    assert_eq!(count("web"), 5, "still stops a push");
    write(
        &root,
        "rasp.toml",
        &config.replace("glob = [\"*.ts\"]\n", ""),
    );
    let out = hooks("api", "uninstall");
    assert!(out.contains("no project in web any more"), "{out}");
    assert_eq!((count("web"), count("api")), (5, 0), "only its own");
    let out = refused(&root, &["push", "origin", "main"]);
    assert!(out.contains("there is no project in web"), "{out}");
    let out = hooks("docs", "install");
    assert!(out.contains("removed the hooks for web"), "{out}");
    assert_eq!((count("web"), count("docs")), (0, 5), "named, then gone");
}

#[test]
fn hooks_someone_wrote_for_a_folder_without_a_project_stay() {
    let own = "[[hooks.pre-commit.commands]]\nname = \"lint\"\nroot = \"ui\"\nrun = \"rasp lint --staged\"\n";
    let dir = shop(&format!("{CONFIG}\n{own}"));
    let root = dir.path().join("shop");
    write(&root, "ui/index.js", "export const tea = 1;\n");
    let out = rasp(&root, &["hooks", "install", "--local-ci"]);
    assert!(!out.contains("no project"), "{out}");
    assert!(read(&root, "rasp.toml").contains(own), "kept");
}

#[test]
fn a_kept_hook_of_a_renamed_project_says_what_to_do() {
    let dir = shop("");
    let root = dir.path().join("shop");
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    write(&root, "web/rasp.toml", CONFIG);
    write(&root, "web/tea.txt", "hot\n");
    drop(rasp(&root.join("web"), &["hooks", "install", "--local-ci"]));
    let config = read(&root, "rasp.toml");
    write(
        &root,
        "rasp.toml",
        &config.replace("always_run = true", "always_run = true # always"),
    );
    commit(&root, "start");
    drop(git(&root, &["mv", "web", "site"]));
    commit(&root, "rename");
    let site = root.join("site");
    let out = rasp(&site, &["hooks", "install", "--local-ci"]);
    assert!(out.contains("kept the hooks for web"), "{out}");
    assert!(out.contains("by hand"), "{out}");
    let out = refused(&root, &["push", "origin", "main"]);
    assert!(out.contains("by hand"), "{out}");
}

#[test]
fn a_project_outside_a_sparse_checkout_keeps_its_hooks() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    write(&root, "web/rasp.toml", CONFIG);
    write(&root, "web/tea.txt", "hot\n");
    drop(rasp(&root.join("web"), &["hooks", "install", "--local-ci"]));
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    commit(&root, "start");
    drop(git(&root, &["sparse-checkout", "set", "docs"]));
    let out = git(&root, &["push", "-u", "origin", "main"]);
    assert!(out.contains("there is no folder web"), "{out}");
    let before = read(&root, "rasp.toml");
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    assert_eq!(read(&root, "rasp.toml"), before, "web is still a project");
}

#[test]
fn comments_around_a_list_of_commands_stay_where_they_are() {
    for own in [
        "[hooks.pre-push]\n# our gate\ncommands = [] # keep\n",
        "[hooks]\n# ours\npre-push.commands = [] # keep\n",
        "# top\nhooks.pre-push.commands = [] # keep\n",
        "[hooks.pre-push]\ncommands = [\n  # first\n  { run = \"npm audit\" }, # needs the network\n]\n",
        "[hooks.pre-push]\ncommands = [\n  { run = \"npm audit\" } # no comma\n  # last\n]\n",
    ] {
        let dir = shop(own);
        let root = dir.path().join("shop");
        drop(rasp(&root, &["hooks", "install", "--local-ci"]));
        let config = read(&root, "rasp.toml");
        for line in own.lines().filter(|line| line.contains("npm")) {
            let comment = line.split_once('#').unwrap().1;
            let kept = config.lines().find(|line| line.contains("npm")).unwrap();
            assert!(kept.ends_with(comment), "{config}");
        }
        drop(rasp(&root, &["hooks", "uninstall", "--local-ci"]));
        let after = read(&root, "rasp.toml");
        let same = |text: &str| text.replace("},", "}");
        assert_eq!(same(&after), same(own), "from:\n{config}");
        let said = rasp(&root, &["hooks", "uninstall", "--local-ci"]);
        assert!(said.contains("no local CI hooks to remove"), "{said}");
        assert_eq!(read(&root, "rasp.toml"), after, "a second time");
    }
}

#[test]
fn a_new_branch_is_compared_with_the_remote_it_goes_to() {
    let config = "[tasks.test]\nrun = \"echo ran >> ../../ran.log\"\nworkspaces = [\"packages/*\"]\n\n[pipelines.ci]\ntasks = [\"test\"]\n";
    let dir = shop(config);
    let root = dir.path().join("shop");
    write(
        &root,
        "package.json",
        "{ \"name\": \"shop\", \"private\": true, \"workspaces\": [\"packages/*\"] }\n",
    );
    for name in ["tea", "cups"] {
        let text = format!("{{ \"name\": \"{name}\", \"version\": \"1.0.0\" }}\n");
        write(&root, &format!("packages/{name}/package.json"), &text);
    }
    write(&root, "package-lock.json", "{}\n");
    drop(rasp(&root, &["fmt"]));
    commit(&root, "start");
    drop(git(&root, &["push", "-q", "-u", "origin", "main"]));
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    commit(&root, "hooks");
    drop(git(&root, &["push", "-q", "origin", "main"]));
    let before = runs(&root);
    write(&root, "packages/tea/index.js", "one();\n");
    commit(&root, "tea");
    drop(git(dir.path(), &["init", "-q", "--bare", "fork.git"]));
    drop(git(&root, &["remote", "add", "fork", "../fork.git"]));
    drop(git(&root, &["push", "-q", "fork", "main"]));
    assert_eq!(runs(&root) - before, 2, "the fork has nothing yet");
    drop(git(&root, &["push", "-q", "origin", "main:tea"]));
    assert_eq!(runs(&root) - before, 3, "origin has all but one commit");
    drop(git(&root, &["push", "-q", "origin", "main:cups"]));
    assert_eq!(runs(&root) - before, 3, "the tip of tea is checked");
}

#[test]
fn a_push_with_nothing_to_push_runs_nothing() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    commit(&root, "start");
    drop(git(&root, &["push", "-q", "-u", "origin", "main"]));
    let out = git(&root, &["push", "origin", "main"]);
    assert!(out.contains("so there is nothing to run"), "{out}");
}

#[test]
fn a_tag_whose_refs_were_read_before_still_runs_the_release_pipeline() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    write(
        &root,
        "rasp.toml",
        &(read(&root, "rasp.toml")
            + "\n[tasks.notes]\nrun = \"exit 1\"\n\n[pipelines.release]\ntasks = [\"notes\"]\n"),
    );
    commit(&root, "start");
    drop(git(&root, &["push", "-q", "-u", "origin", "main"]));
    let hook = read(&root, ".git/hooks/pre-push");
    let script = hook.replacen('\n', "\ncat > /dev/null\n", 1);
    write(&root, ".git/hooks/pre-push", &script);
    drop(git(&root, &["tag", "v1"]));
    let out = refused(&root, &["push", "origin", "v1"]);
    assert!(out.contains("notes"), "{out}");
}

#[test]
fn a_script_that_already_read_the_refs_does_not_let_a_push_through() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    commit(&root, "start");
    drop(git(&root, &["push", "-q", "-u", "origin", "main"]));
    write(&root, "tea.txt", "cold\n");
    commit(&root, "broken");
    let hook = root.join(".git/hooks/pre-push");
    _ = std::fs::copy(&hook, root.join(".git/hooks/pre-push.rasp")).expect("a copy of the hook");
    let command = format!(
        "'{}' hooks run pre-push",
        env!("CARGO_BIN_EXE_rasp").replace('\\', "/")
    );
    for next in [command.as_str(), "sh \"$0.rasp\""] {
        let script = format!("#!/bin/sh\ncat > /dev/null\nexec {next} \"$@\"\n");
        write(&root, ".git/hooks/pre-push", &script);
        let out = refused(&root, &["push", "-q"]);
        assert!(out.contains("the push is stopped"), "{next}: {out}");
    }
}

#[test]
fn a_hooks_folder_of_the_project_may_not_exist_yet() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    drop(git(&root, &["config", "core.hooksPath", ".githooks/tea"]));
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    assert!(root.join(".githooks/tea/pre-push").is_file());
}

#[test]
fn uninstalling_keeps_what_the_user_wrote() {
    let own = "\n[hooks.pre-push]\ncommands = [\n  # first\n  { run = \"make a\" }, # tail a\n  # keep this: the CI takes 5 minutes\n  { name = \"local ci\", run = \"rasp ci --push\" }, # tail ours\n  # last\n  { run = \"make b\" },\n]\n";
    let dir = shop(&format!("{CONFIG}{own}"));
    let root = dir.path().join("shop");
    drop(rasp(&root, &["hooks", "uninstall", "--local-ci"]));
    let config = read(&root, "rasp.toml");
    for line in [
        "# first",
        "}, # tail a",
        "# keep this: the CI",
        "# tail ours",
        "# last",
    ] {
        assert!(config.contains(line), "{line}:\n{config}");
    }
    assert!(!config.contains("rasp ci --push"), "{config}");

    write(&root, "rasp.toml", CONFIG);
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    let mine = read(&root, "rasp.toml")
        .replace(
            "name = \"lint\"\n",
            "name = \"lint\"\nenv = { DEBUG = \"1\" }\n",
        )
        .replace(
            "run = \"rasp spell --staged\"",
            "run = \"rasp spell --staged\" # slow",
        );
    write(&root, "rasp.toml", &mine);
    let said = rasp(&root, &["hooks", "uninstall", "--local-ci"]);
    assert!(said.contains("kept `rasp lint --staged`"), "{said}");
    let config = read(&root, "rasp.toml");
    assert!(config.contains("DEBUG"), "{config}");
    assert!(config.contains("# slow"), "{config}");
    assert!(!config.contains("rasp fmt"), "{config}");

    let own = "[hooks]\npre-push = { commands = [{ run = \"npm test\" }] } # in\n\n[hooks.pre-commit] # mine\nfail_fast = false\n";
    write(&root, "rasp.toml", own);
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    assert!(
        read(&root, "rasp.toml").contains("# in"),
        "after the install"
    );
    drop(rasp(&root, &["hooks", "uninstall", "--local-ci"]));
    let config = read(&root, "rasp.toml");
    for text in [
        "npm test",
        "# in",
        "[hooks.pre-commit] # mine",
        "fail_fast = false",
    ] {
        assert!(config.contains(text), "{text}:\n{config}");
    }
}

#[test]
fn projects_that_share_a_repository_keep_their_own_checks() {
    let dir = shop("");
    let root = dir.path().join("shop");
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    for name in ["web", "api"] {
        write(&root, &format!("{name}/rasp.toml"), CONFIG);
        drop(rasp(&root.join(name), &["hooks", "install", "--local-ci"]));
    }
    write(
        &root,
        "web/rasp.toml",
        &format!("[fmt]\ntab_width = 4\n\n{CONFIG}"),
    );
    write(&root, "web/ok.js", "if (a) {\n    b();\n}\n");
    write(&root, "api/ok.js", "if (a) {\n  b();\n}\n");
    commit(&root, "each with its own settings");
    write(&root, "api/ok.js", "if (a) {\n    b();\n}\n");
    drop(git(&root, &["add", "-A"]));
    let out = refused(&root, &["commit", "-q", "-m", "wide"]);
    assert!(out.contains("ok.js"), "{out}");
    let said = rasp(&root.join("api"), &["hooks", "uninstall", "--local-ci"]);
    assert!(said.contains("belongs to the project in web"), "{said}");
    let config = read(&root, "rasp.toml");
    assert_eq!(config.matches("rasp fmt --check").count(), 1, "{config}");
    assert!(config.contains("root = \"web\""), "{config}");
    assert!(!config.contains("root = \"api\""), "{config}");
    drop(rasp(
        &root.join("web"),
        &["hooks", "uninstall", "--local-ci"],
    ));
    assert!(!root.join("rasp.toml").exists(), "all gone");
}

#[test]
fn a_hooks_folder_other_projects_share_is_left_alone() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    let shared = dir.path().join("all hooks");
    std::fs::create_dir_all(&shared).unwrap();
    drop(git(
        &root,
        &["config", "core.hooksPath", &shared.to_string_lossy()],
    ));
    let out = start(
        env!("CARGO_BIN_EXE_rasp"),
        &root,
        &["hooks", "install", "--local-ci"],
        &[],
    );
    assert!(!out.status.success(), "{}", shown(&out));
    assert!(
        shown(&out).contains("other projects may use"),
        "{}",
        shown(&out)
    );
    assert_eq!(read(&root, "rasp.toml"), CONFIG, "nothing written");
    write(&shared, "pre-push", "#!/bin/sh\n# someone else's\n");
    drop(rasp(&root, &["hooks", "uninstall", "--local-ci"]));
    assert!(shared.join("pre-push").is_file(), "not ours to remove");
}

#[test]
fn staged_data_files_are_checked_however_many_there_are() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    write(
        &root,
        "tea.schema.json",
        "{ \"type\": \"object\", \"properties\": { \"cups\": { \"type\": \"integer\" } } }\n",
    );
    for index in 0..300 {
        write(
            &root,
            &format!("teas/{index}.json"),
            "{ \"$schema\": \"../tea.schema.json\", \"cups\": 1 }\n",
        );
    }
    drop(git(&root, &["add", "-A"]));
    let said = rasp(&root, &["schema", "validate", "--staged"]);
    assert!(said.contains("301 files"), "{said}");
    write(
        &root,
        "teas/7.json",
        "{ \"$schema\": \"../tea.schema.json\", \"cups\": \"one\" }\n",
    );
    drop(git(&root, &["add", "-A"]));
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    let out = refused(&root, &["commit", "-q", "-m", "teas"]);
    assert!(out.contains("7.json"), "{out}");
}

#[test]
fn init_says_so_when_nothing_of_the_ci_can_run_here() {
    let dir = shop("");
    let root = dir.path().join("shop");
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    write(
        &root,
        ".github/workflows/ci.yml",
        "on: push\njobs:\n  ship:\n    runs-on: ubuntu-latest\n    steps:\n      - run: npm publish\n",
    );
    let out = start(
        env!("CARGO_BIN_EXE_rasp"),
        &root,
        &["init", "--local-ci", "--agents", "claude"],
        &[],
    );
    let said = shown(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains("npm publish"), "{said}");
    assert!(!said.contains("found no CI"), "{said}");
    assert!(root.join(".git/hooks/pre-push").is_file(), "hooks");
    assert!(root.join("CLAUDE.md").is_file(), "agents");
}

#[test]
fn a_run_that_takes_the_hooks_of_rasp_away_says_so() {
    const NOTE: &str = "a task replaced the pre-commit and pre-push hook of rasp";
    let dir = shop("");
    let root = dir.path().join("shop");
    let config = "[tasks.husky]\nrun = \"git config core.hooksPath .husky\"\ncache = false\n\n[tasks.plain]\nrun = \"git --version\"\ncache = false\n\n[pipelines.ci]\ntasks = [\"plain\", \"husky\"]\n";
    write(&root, "rasp.toml", config);
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    let said = rasp(&root, &["ci", "--job", "plain"]);
    assert!(!said.contains(NOTE), "{said}");
    let said = rasp(&root, &["ci"]);
    assert!(said.contains(NOTE), "{said}");
    let said = rasp(&root, &["ci"]);
    assert!(!said.contains(NOTE), "{said}");
}

#[test]
fn init_with_a_ci_that_cannot_run_here_says_what_runs_instead() {
    let dir = shop("");
    let root = dir.path().join("shop");
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    for name in ["a", "b"] {
        write(
            &root,
            &format!(".github/workflows/{name}.yml"),
            "on: push\njobs:\n  ship:\n    runs-on: ubuntu-latest\n    steps:\n      - run: shipper --now\n",
        );
    }
    let out = start(
        env!("CARGO_BIN_EXE_rasp"),
        &root,
        &["init", "--local-ci"],
        &[],
    );
    let said = shown(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains(
            ".github/workflows/a.yml, .github/workflows/b.yml have nothing rasp can run on this machine"
        ),
        "{said}"
    );
    assert!(
        said.contains("`rasp ci` runs rasp's own checks until rasp.toml has a ci pipeline"),
        "{said}"
    );
    assert!(
        read(&root, "rasp.toml").contains("rasp ci --push"),
        "{said}"
    );
}
