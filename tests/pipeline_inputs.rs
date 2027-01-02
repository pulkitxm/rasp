use std::path::Path;
use std::process::Command;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn run_env(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    let _ = command
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_DAEMON", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR");
    for (key, value) in env {
        let _ = command.env(key, value);
    }
    let out = command.output().unwrap();
    text(&out.stdout) + &text(&out.stderr)
}

fn run(dir: &Path, args: &[&str]) -> String {
    run_env(dir, args, &[])
}

fn write(dir: &Path, path: &str, content: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args([
            "-c",
            "user.email=dev@example.com",
            "-c",
            "user.name=Dev",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", text(&out.stderr));
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    dir
}

fn line_for<'a>(stdout: &'a str, id: &str) -> &'a str {
    stdout
        .lines()
        .find(|line| line.split_whitespace().nth(1) == Some(id))
        .unwrap_or_else(|| panic!("no line for {id} in:\n{stdout}"))
}

fn is_cached(stdout: &str, id: &str) -> bool {
    line_for(stdout, id).ends_with("cached")
}

fn runs_again(dir: &Path, id: &str, change: impl FnOnce()) {
    let task = id.split('#').next().unwrap();
    let first = run(dir, &["run", task]);
    assert!(!is_cached(&first, id), "{first}");
    let second = run(dir, &["run", task]);
    assert!(is_cached(&second, id), "{second}");
    change();
    let third = run(dir, &["run", task]);
    assert!(!is_cached(&third, id), "{third}");
}

#[test]
fn an_input_that_names_a_folder_covers_what_is_in_it() {
    for input in [
        "src",
        "./src",
        "src/",
        "./src/",
        ".",
        "s*c",
        "src/*/deep",
        "src/x/../a/deep",
    ] {
        let dir = repo();
        let root = dir.path();
        write(
            root,
            "rasp.toml",
            &format!("[tasks.show]\nrun = \"cat src/a/deep/b\"\ninputs = [\"{input}\"]\n"),
        );
        write(root, "src/a/deep/b", "one");
        runs_again(root, "show", || write(root, "src/a/deep/b", "two"));
    }
}

#[test]
fn an_excluded_folder_may_end_with_a_slash() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.show]\nrun = \"cat src/a\"\ninputs = [\"**\", \"!drafts/\"]\n",
    );
    write(root, "src/a", "one");
    write(root, "drafts/a", "one");
    drop(run(root, &["run", "show"]));
    write(root, "drafts/a", "two");
    let after = run(root, &["run", "show"]);
    assert!(is_cached(&after, "show"), "{after}");
}

#[test]
fn inputs_may_lie_above_the_folder_of_the_task() {
    let dir = repo();
    let root = dir.path();
    let elsewhere = tempfile::tempdir().unwrap();
    let absolute = elsewhere.path().join("a").to_string_lossy().into_owned();
    let folder = elsewhere.path().to_string_lossy();
    let with_slashes = folder.replace(std::path::MAIN_SEPARATOR, "/") + "/*";
    write(root, "shared/deep/a", "one");
    write(root, "app/b", "one");
    write(elsewhere.path(), "a", "one");
    for (input, folder) in [
        ("../shared/**", root),
        ("../shared", root),
        ("../shared/deep/a", root),
        ("../sha*/**/a", root),
        ("..", root),
        (&absolute, elsewhere.path()),
        (&with_slashes, elsewhere.path()),
    ] {
        let changed = if folder == root { "shared/deep/a" } else { "a" };
        write(folder, changed, "one");
        write(
            root,
            "rasp.toml",
            &format!("[tasks.show]\nrun = \"cat b\"\ncwd = \"app\"\ninputs = ['{input}']\n"),
        );
        runs_again(root, "show", || write(folder, changed, "two"));
    }
}

#[test]
fn an_ignored_file_that_is_named_in_full_is_an_input() {
    for input in [".env", "gen", "gen/deep/", "gen/deep/a"] {
        let dir = repo();
        let root = dir.path();
        write(root, ".gitignore", ".env\ngen/**\n");
        write(
            root,
            "rasp.toml",
            &format!("[tasks.show]\nrun = \"cat .env\"\ninputs = [\"{input}\"]\n"),
        );
        write(root, ".env", "one");
        write(root, "gen/deep/a", "one");
        runs_again(root, "show", || {
            write(root, ".env", "two");
            write(root, "gen/deep/a", "two");
        });
    }
}

#[test]
fn an_ignored_file_below_a_glob_is_still_left_out() {
    let dir = repo();
    let root = dir.path();
    write(root, ".gitignore", "*.log\n");
    write(
        root,
        "rasp.toml",
        "[tasks.show]\nrun = \"cat src/a\"\ninputs = [\"src\"]\n",
    );
    write(root, "src/a", "one");
    write(root, "src/a.log", "one");
    drop(run(root, &["run", "show"]));
    write(root, "src/a.log", "two");
    let after = run(root, &["run", "show"]);
    assert!(is_cached(&after, "show"), "{after}");
}

#[test]
fn a_task_runs_again_when_a_lockfile_that_git_ignores_changes() {
    for (manifest, lock) in [
        ("Cargo.toml", "Cargo.lock"),
        ("fuzz/Cargo.toml", "fuzz/Cargo.lock"),
        ("package.json", "package-lock.json"),
        ("package.json", "node_modules/.package-lock.json"),
    ] {
        let dir = repo();
        let dir = dir.path();
        write(dir, ".gitignore", "*lock*\nnode_modules\n");
        write(dir, manifest, "{}\n");
        write(dir, lock, "one\n");
        write(
            dir,
            "rasp.toml",
            "[tasks.unit]\nrun = \"true\"\ncache = true\n",
        );
        runs_again(dir, "unit", || write(dir, lock, "two\n"));
    }
}

#[cfg(unix)]
#[test]
fn files_behind_a_linked_folder_are_inputs() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.show]\nrun = \"cat src/link/a\"\ninputs = [\"src/**\"]\n",
    );
    write(root, "shared/a", "one");
    write(root, "src/b", "one");
    std::os::unix::fs::symlink("../shared", root.join("src/link")).unwrap();
    std::os::unix::fs::symlink("..", root.join("src/up")).unwrap();
    runs_again(root, "show", || write(root, "shared/a", "two"));
}

#[test]
fn a_passed_variable_that_is_empty_is_not_one_that_is_missing() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.show]\nrun = \"echo ${RASPBERRY-missing}\"\ninputs = [\"a\"]\npass_env = \"RASPBERRY\"\n",
    );
    write(root, "a", "one");
    drop(run(root, &["run", "show"]));
    let empty = run_env(root, &["run", "show"], &[("RASPBERRY", "")]);
    assert!(!is_cached(&empty, "show"), "{empty}");
    let again = run_env(root, &["run", "show"], &[("RASPBERRY", "")]);
    assert!(is_cached(&again, "show"), "{again}");
}

#[test]
fn a_task_whose_result_cannot_be_known_or_kept_says_so_and_runs() {
    for (line, said) in [
        ("outputs = [\"../dist/**\"]", "`../dist/**` is outside"),
        ("pass_env = [\"PUBLIC_*\"]", "`PUBLIC_*` in `pass_env`"),
    ] {
        let dir = repo();
        let root = dir.path();
        write(root, "app/a", "one");
        write(
            root,
            "rasp.toml",
            &format!("[tasks.show]\nrun = \"cat a\"\ncwd = \"app\"\ninputs = [\"a\"]\n{line}\n"),
        );
        drop(run(root, &["run", "show"]));
        let again = run(root, &["run", "show"]);
        assert!(!is_cached(&again, "show"), "{again}");
        assert!(again.contains("show is not cached: "), "{again}");
        assert!(again.contains(said), "{again}");
        let plan = run(root, &["plan", "show"]);
        assert!(plan.contains("show  uncached"), "{plan}");
    }
}

#[test]
fn a_config_above_the_project_is_part_of_the_key() {
    let dir = repo();
    let root = dir.path();
    let app = root.join("app");
    write(root, "rasp.toml", "[rules]\ndebug-leftovers = \"off\"\n");
    write(root, "app/rasp.toml", "[tasks.look]\nstep = \"check\"\n");
    write(root, "app/a.js", "debugger;\n");
    runs_again(&app, "look", || {
        write(root, "rasp.toml", "[rules]\ndebug-leftovers = \"warn\"\n");
    });
}

#[test]
fn a_task_in_a_folder_runs_again_when_a_config_above_it_changes() {
    for (run, more) in [
        ("true mypy .", "cache = true\n"),
        ("true mypy .", "inputs = [\"*.py\"]\n"),
    ] {
        let dir = repo();
        let root = dir.path();
        write(root, "api/tea/app.py", "x = 1\n");
        write(
            root,
            "rasp.toml",
            &format!("[tasks.types]\nrun = \"{run}\"\ncwd = \"api/tea\"\n{more}"),
        );
        for name in [
            "mypy.ini",
            "pyproject.toml",
            "api/setup.cfg",
            "pyrightconfig.json",
            "tsconfig.base.json",
            "gradle.properties",
        ] {
            for text in ["{}", "{ }"] {
                write(root, name, text);
                let said = self::run(root, &["run", "types"]);
                assert!(!is_cached(&said, "types"), "{name}: {said}");
                let said = self::run(root, &["run", "types"]);
                assert!(is_cached(&said, "types"), "{name}: {said}");
            }
            std::fs::remove_file(root.join(name)).unwrap();
        }
        drop(self::run(root, &["run", "types"]));
        write(root, "README.md", "Tea\n");
        write(root, "web/app.js", "export const a = 1;\n");
        let said = self::run(root, &["run", "types"]);
        assert!(is_cached(&said, "types"), "{said}");
    }
}

fn workspace(config: &str) -> tempfile::TempDir {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "package.json",
        r#"{"name": "shop", "private": true, "workspaces": ["packages/*", "apps/*"]}"#,
    );
    write(root, "package-lock.json", "{}");
    for (path, manifest) in [
        ("packages/utils", r#"{"name": "utils"}"#),
        (
            "packages/ui",
            r#"{"name": "ui", "dependencies": {"utils": "*"}}"#,
        ),
        (
            "apps/web",
            r#"{"name": "web", "dependencies": {"ui": "*"}}"#,
        ),
    ] {
        write(root, &format!("{path}/package.json"), manifest);
        write(root, &format!("{path}/src/a.js"), "export const a = 1;\n");
    }
    write(root, "rasp.toml", config);
    dir
}

#[test]
fn a_task_of_a_package_runs_again_when_the_lockfile_changes() {
    let dir = workspace(
        "[tasks.build]\nrun = \"cat src/a.js\"\nworkspaces = true\ninputs = [\"src/**\"]\n",
    );
    let root = dir.path();
    runs_again(root, "build#ui", || {
        write(root, "package-lock.json", "{\"lockfileVersion\": 3}");
    });
}

#[test]
fn a_task_of_a_package_runs_again_when_the_package_moves() {
    let dir = workspace("[tasks.build]\nrun = \"pwd\"\nworkspaces = true\ninputs = [\"src/**\"]\n");
    let root = dir.path();
    runs_again(root, "build#ui", || {
        std::fs::rename(root.join("packages/ui"), root.join("apps/ui")).unwrap();
    });
}

const SHOP: &str = "[tasks.look]\nstep = \"lint\"\nworkspaces = true\n";

#[test]
fn a_step_of_a_package_runs_again_when_a_config_above_it_changes() {
    let dir = workspace(SHOP);
    let root = dir.path();
    write(root, "packages/ui/a.py", "import os\n");
    write(root, "ruff.toml", "[lint]\nselect = []\n");
    runs_again(root, "look#ui", || {
        write(root, "ruff.toml", "[lint]\nselect = [\"F401\"]\n");
    });
}

#[test]
fn a_step_below_the_repository_runs_again_when_a_config_above_the_project_changes() {
    let dir = repo();
    let root = dir.path();
    write(root, "ruff.toml", "[lint]\nselect = []\n");
    write(root, "app/rasp.toml", "[tasks.look]\nstep = \"lint\"\n");
    write(root, "app/a.py", "import os\n");
    runs_again(&root.join("app"), "look", || {
        write(root, "ruff.toml", "[lint]\nselect = [\"F401\"]\n");
    });
}

#[test]
fn a_step_runs_again_when_a_file_its_arguments_name_changes() {
    for (step, arg, file) in [
        ("spell", "gen/a.md", "gen/a.md"),
        ("spell", "gen", "gen/a.md"),
        ("spell", "../notes/a.md", "../notes/a.md"),
    ] {
        let dir = repo();
        let root = dir.path().join("app");
        write(&root, ".gitignore", "gen\n");
        write(
            &root,
            "rasp.toml",
            &format!("[tasks.look]\nstep = \"{step}\"\nargs = [\"{arg}\"]\n"),
        );
        write(&root, file, "the\n");
        runs_again(&root, "look", || write(&root, file, "teh recieve\n"));
    }
}

#[test]
fn a_step_that_compares_with_a_branch_runs_again_when_the_branch_moves() {
    for compared in ["base", "base..HEAD"] {
        let dir = repo();
        let root = dir.path();
        write(
            root,
            "rasp.toml",
            &format!("[tasks.look]\nstep = \"spell\"\nargs = [\"--changed\", \"{compared}\"]\n"),
        );
        git(root, &["add", "-A"]);
        git(root, &["commit", "-qm", "one"]);
        write(root, "a.md", "teh recieve\n");
        git(root, &["add", "-A"]);
        git(root, &["commit", "-qm", "two"]);
        git(root, &["branch", "base"]);
        runs_again(root, "look", || {
            git(root, &["branch", "-f", "base", "HEAD~1"]);
        });
    }
}

#[test]
fn a_step_runs_again_when_a_variable_of_its_tools_changes() {
    let dir = repo();
    let root = dir.path();
    write(root, "a.py", "import json\n\nprint(json)\n");
    drop(run(root, &["run", "lint"]));
    let again = run(root, &["run", "lint"]);
    assert!(is_cached(&again, "lint"), "{again}");
    let other = run_env(root, &["run", "lint"], &[("SHELLCHECK_OPTS", "-e SC2086")]);
    assert!(!is_cached(&other, "lint"), "{other}");
}

#[test]
fn the_env_step_runs_again_when_an_ignored_env_file_changes() {
    for (config, file) in [
        ("", ".env"),
        ("[env]\nfiles = [\"apps/*/.env\"]\n", "apps/web/.env"),
    ] {
        let dir = repo();
        let root = dir.path();
        write(root, ".gitignore", ".env\n");
        write(root, ".env.example", "A=\nB=\n");
        write(root, "rasp.toml", config);
        write(root, file, "A=1\nB=2\n");
        runs_again(root, "env", || write(root, file, "A=1\n"));
    }
}

#[test]
fn the_audit_step_looks_at_the_built_site_every_time() {
    let dir = repo();
    let root = dir.path();
    let page = "<!doctype html>\n<html lang=\"en\"><head><meta name=\"viewport\" content=\"width=device-width\"><title>Shop</title></head></html>\n";
    write(root, ".gitignore", "dist\n");
    write(
        root,
        "rasp.toml",
        "[audit.web]\ndir = \"dist\"\n\n[tasks.site]\nstep = \"audit\"\nargs = [\"--static-only\"]\n",
    );
    write(root, "dist/index.html", page);
    let first = run(root, &["run", "site"]);
    assert!(first.contains("0 static error(s)"), "{first}");
    write(root, "dist/index.html", &page.replace(" lang=\"en\"", ""));
    let second = run(root, &["run", "site"]);
    assert!(second.contains("1 static error(s)"), "{second}");
}

#[test]
fn an_upstream_task_is_found_behind_a_package_without_it() {
    let dir = workspace(
        "[tasks.build]\nrun = \"cat src/a.js\"\ndeps = [\"^build\"]\nworkspaces = [\"web\", \"utils\"]\ninputs = [\"src/**\"]\n",
    );
    let root = dir.path();
    let plan = run(root, &["plan", "build"]);
    assert!(plan.contains("<- build#utils"), "{plan}");
    runs_again(root, "build#web", || {
        write(root, "packages/utils/src/a.js", "export const a = 2;\n");
    });
}

#[cfg(unix)]
#[test]
fn a_pipe_among_the_files_does_not_stop_a_run() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.show]\nrun = \"cat a\"\ncache = true\n",
    );
    write(root, "a", "one");
    let made = Command::new("mkfifo").arg(root.join("pipe")).status();
    assert!(made.unwrap().success());
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["run", "show"])
        .current_dir(root)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let started = std::time::Instant::now();
    let ended = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status.success();
        }
        if started.elapsed() > std::time::Duration::from_secs(60) {
            child.kill().unwrap();
            _ = child.wait().unwrap();
            break false;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert!(ended, "the run waits for the pipe");
    let again = run(root, &["run", "show"]);
    assert!(is_cached(&again, "show"), "{again}");
}

#[test]
fn a_list_of_packages_that_picks_nothing_is_an_error() {
    for (workspaces, said) in [
        ("[\"app/*\"]", "`app/*`"),
        ("[\"apps/[web\"]", "bad glob `apps/[web`"),
        ("[\"*\", \"!web\"]", "`!web` in `workspaces`"),
    ] {
        let dir = workspace(&format!(
            "[tasks.build]\nrun = \"exit 1\"\nworkspaces = {workspaces}\n"
        ));
        let shown = run(dir.path(), &["run", "build"]);
        assert!(shown.contains(said), "{shown}");
        assert!(!shown.contains("passed"), "{shown}");
    }
}

#[test]
fn an_input_whose_name_holds_brackets_is_read() {
    let repo = repo();
    let dir = repo.path();
    let task = |name: &str, inputs: &str| {
        format!("[tasks.{name}]\nrun = \"echo {name}\"\ncache = true\ninputs = [{inputs}]\n")
    };
    let config = [
        task("page", r#""app/[id]/page.tsx""#),
        task("folder", r#""app/[id]""#),
        task("below", r#""app/[id]/**""#),
        task("rest", r#""app/[[...rest]]/*.tsx""#),
        task("ignored", r#""app/[id]/made.txt""#),
        task("class", r#""lib/[ab].ts""#),
        task("without", r#""app/**", "!app/[id]""#),
    ]
    .concat();
    write(dir, "rasp.toml", &config);
    write(dir, ".gitignore", "made.txt\n");
    let page = "app/[id]/page.tsx";
    for id in ["page", "folder", "below"] {
        write(dir, page, "1");
        runs_again(dir, id, || write(dir, page, "2"));
    }
    write(dir, "app/[[...rest]]/page.tsx", "1");
    runs_again(dir, "rest", || {
        write(dir, "app/[[...rest]]/page.tsx", "2");
    });
    write(dir, "app/[id]/made.txt", "1");
    runs_again(dir, "ignored", || write(dir, "app/[id]/made.txt", "2"));
    write(dir, "lib/a.ts", "1");
    runs_again(dir, "class", || write(dir, "lib/a.ts", "2"));
    drop(run(dir, &["run", "without"]));
    write(dir, page, "3");
    assert!(is_cached(&run(dir, &["run", "without"]), "without"));
}

#[cfg(unix)]
fn is_closed(folder: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o000)).unwrap();
    std::fs::read_dir(folder).is_err()
}

#[cfg(unix)]
fn open(folder: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
#[test]
fn an_input_in_a_closed_folder_is_named_and_nothing_is_kept() {
    let dir = repo();
    let root = dir.path().join("project");
    write(dir.path(), "shut/a.txt", "one\n");
    write(
        &root,
        "rasp.toml",
        "[tasks.t]\nrun = \"echo ran\"\ncache = true\ninputs = [\"../shut/a.txt\"]\n",
    );
    drop(run(&root, &["run", "t"]));
    let kept = run(&root, &["run", "t"]);
    assert!(is_cached(&kept, "t"), "{kept}");
    let shut = dir.path().join("shut");
    let runs = is_closed(&shut).then(|| [(); 2].map(|()| run(&root, &["run", "t"])));
    open(&shut);
    for shown in runs.iter().flatten() {
        assert!(shown.contains("t is not cached: cannot read"), "{shown}");
        assert!(!is_cached(shown, "t"), "{shown}");
    }
}

#[cfg(unix)]
#[test]
fn an_output_folder_that_cannot_be_listed_is_named_and_nothing_is_kept() {
    let dir = repo();
    let root = dir.path();
    let shut = root.join("probe");
    std::fs::create_dir_all(&shut).unwrap();
    let is_checked = is_closed(&shut);
    open(&shut);
    write(
        root,
        "rasp.toml",
        "[tasks.t]\nrun = \"mkdir -p out/shut && echo a > out/shut/a.txt && chmod 0 out/shut\"\ncache = true\ninputs = [\"x.txt\"]\noutputs = [\"out/**\"]\n",
    );
    write(root, "x.txt", "x\n");
    for _ in 0..2 {
        let shown = run(root, &["run", "t"]);
        open(&root.join("out/shut"));
        std::fs::remove_dir_all(root.join("out")).unwrap();
        if is_checked {
            assert!(
                shown.contains("cannot cache t: cannot read output"),
                "{shown}"
            );
            assert!(!is_cached(&shown, "t"), "{shown}");
        }
    }
}

#[test]
fn a_task_runs_again_when_a_variable_that_its_files_read_changes() {
    for (file, text) in [
        ("app.js", "module.exports = process.env.TEA_HOUSE;\n"),
        (
            "app.py",
            "import os\nhouse = os.environ.get(\"TEA_HOUSE\")\n",
        ),
        (
            "app.go",
            "package app\n\nvar house = os.Getenv(\"TEA_HOUSE\")\n",
        ),
        ("app.rb", "HOUSE = ENV.fetch('TEA_HOUSE', nil)\n"),
        (
            "app.rs",
            "const HOUSE: Option<&str> = option_env!(\"TEA_HOUSE\");\n",
        ),
        ("Makefile", "all:\n\t@echo $(TEA_HOUSE)\n"),
        ("run.sh", "echo \"${TEA_HOUSE:-none}\"\n"),
    ] {
        let dir = repo();
        write(dir.path(), file, text);
        write(
            dir.path(),
            "rasp.toml",
            "[tasks.unit]\nrun = \"true\"\ncache = true\n",
        );
        let args = ["run", "unit"];
        let green = [("TEA_HOUSE", "green"), ("TEA_OTHER", "one")];
        assert!(!is_cached(&run(dir.path(), &args), "unit"), "{file}");
        assert!(is_cached(&run(dir.path(), &args), "unit"), "{file}");
        let first = run_env(dir.path(), &args, &green);
        assert!(!is_cached(&first, "unit"), "{file}: {first}");
        let other = [("TEA_HOUSE", "green"), ("TEA_OTHER", "two")];
        let same = run_env(dir.path(), &args, &other);
        assert!(is_cached(&same, "unit"), "{file}: {same}");
        let black = run_env(dir.path(), &args, &[("TEA_HOUSE", "black")]);
        assert!(!is_cached(&black, "unit"), "{file}: {black}");
    }
}

#[test]
fn a_task_runs_again_when_a_file_that_the_pyright_config_extends_changes() {
    let dir = repo();
    let root = dir.path();
    write(root, "api/app.py", "x = 1\n");
    write(
        root,
        "api/pyrightconfig.json",
        "{\"extends\": \"../settings/strict.json\"}\n",
    );
    write(
        root,
        "settings/strict.json",
        "{\"extends\": \"all.json\"}\n",
    );
    write(
        root,
        "rasp.toml",
        "[tasks.types]\nrun = \"true pyright\"\ncwd = \"api\"\ncache = true\n",
    );
    for (name, text) in [
        ("settings/all.json", "{\"strict\": [\"api\"]}\n"),
        ("settings/all.json", "{\"strict\": []}\n"),
        ("settings/strict.json", "{}\n"),
    ] {
        write(root, name, text);
        for expected in [false, true] {
            let said = run(root, &["run", "types"]);
            assert_eq!(is_cached(&said, "types"), expected, "{name}: {said}");
        }
    }
}

#[test]
fn a_task_runs_again_when_a_variable_that_a_compiler_reads_changes() {
    let dir = repo();
    let root = dir.path();
    write(root, "src/Tea.java", "class Tea {}\n");
    write(
        root,
        "rasp.toml",
        "[tasks.types]\nrun = \"true javac src/Tea.java\"\ncache = true\n",
    );
    let args = ["run", "types"];
    for name in [
        "CLASSPATH",
        "GRADLE_USER_HOME",
        "JAVA_OPTS",
        "JDK_JAVAC_OPTIONS",
        "MAVEN_ARGS",
        "MYPYPATH",
        "ORG_GRADLE_PROJECT_tea",
        "PYRIGHT_PYTHON_FORCE_VERSION",
        "SDKROOT",
        "_JAVA_OPTIONS",
    ] {
        for value in ["green", "black"] {
            let env = [(name, value)];
            let said = run_env(root, &args, &env);
            assert!(!is_cached(&said, "types"), "{name}: {said}");
            let said = run_env(root, &args, &env);
            assert!(is_cached(&said, "types"), "{name}: {said}");
        }
    }
}

#[test]
fn a_dependent_task_runs_again_when_a_variable_changes_what_it_needs() {
    let dir = repo();
    write(dir.path(), "build.sh", "echo \"$TEA_HOUSE\" > out.txt\n");
    write(dir.path(), "check.txt", "green\n");
    write(
        dir.path(),
        "rasp.toml",
        "[tasks.build]\nrun = \"sh build.sh\"\ninputs = [\"build.sh\"]\noutputs = [\"out.txt\"]\n\n[tasks.unit]\nrun = \"cmp out.txt check.txt\"\ninputs = [\"check.txt\"]\ndeps = [\"build\"]\n",
    );
    let args = ["run", "unit"];
    let green = run_env(dir.path(), &args, &[("TEA_HOUSE", "green")]);
    assert!(green.contains("2 passed"), "{green}");
    let black = run_env(dir.path(), &args, &[("TEA_HOUSE", "black")]);
    assert!(black.contains("1 failed"), "{black}");
}

#[cfg(unix)]
fn program(dir: &Path, name: &str, text: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    let path = dir.join(name);
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
fn with_first_on_path(dir: &Path) -> String {
    let rest = std::env::var("PATH").unwrap();
    format!("{}:{rest}", dir.display())
}

#[cfg(unix)]
#[test]
fn a_task_runs_again_with_another_version_of_a_program() {
    for (name, command) in [("node", "sh test.sh"), ("teapot", "teapot test")] {
        let dir = repo();
        let homes = tempfile::tempdir().unwrap();
        write(dir.path(), "test.sh", "node --version\n");
        write(
            dir.path(),
            "rasp.toml",
            &format!("[tasks.unit]\nrun = \"{command}\"\ncache = true\n"),
        );
        let old = homes.path().join("old");
        let new = homes.path().join("new");
        program(&old, name, "#!/bin/sh\necho 1.0\n");
        program(&new, name, "#!/bin/sh\necho 2.0\nexit 3\n");
        let args = ["run", "unit"];
        let with = |folder: &Path| {
            let path = with_first_on_path(folder);
            run_env(dir.path(), &args, &[("PATH", path.as_str())])
        };
        assert!(!is_cached(&with(&old), "unit"), "{name}");
        assert!(is_cached(&with(&old), "unit"), "{name}");
        let said = with(&new);
        assert!(said.contains("1 failed"), "{name}: {said}");
        program(&old, name, "#!/bin/sh\necho 1.0.1\nexit 4\n");
        let said = with(&old);
        assert!(said.contains("1 failed"), "{name}: {said}");
    }
}

#[cfg(unix)]
#[test]
fn a_task_runs_again_with_another_version_of_an_installed_package() {
    let dir = repo();
    let home = tempfile::tempdir().unwrap();
    let packages = home.path().join("lib/python3.12/site-packages");
    std::fs::create_dir_all(packages.join("tea-1.0.dist-info")).unwrap();
    write(
        dir.path(),
        "rasp.toml",
        "[tasks.unit]\nrun = \"true\"\ncache = true\n",
    );
    let args = ["run", "unit"];
    let env = [("VIRTUAL_ENV", home.path().to_str().unwrap())];
    assert!(!is_cached(&run_env(dir.path(), &args, &env), "unit"));
    std::fs::create_dir_all(packages.join("__pycache__")).unwrap();
    assert!(is_cached(&run_env(dir.path(), &args, &env), "unit"));
    std::fs::rename(
        packages.join("tea-1.0.dist-info"),
        packages.join("tea-2.0.dist-info"),
    )
    .unwrap();
    assert!(!is_cached(&run_env(dir.path(), &args, &env), "unit"));
}

fn installed(environment: &Path, version: &str) {
    let packages = environment.join("lib/python3.12/site-packages");
    drop(std::fs::remove_dir_all(&packages));
    write(environment, "pyvenv.cfg", "version = 3.12.1\n");
    let about = format!("tea-{version}.dist-info/METADATA");
    write(&packages, &about, "Name: tea\n");
}

#[test]
fn a_task_runs_again_with_another_package_in_an_environment_that_is_not_on_the_path() {
    for (environment, tasks) in [
        (
            ".venv",
            &[
                ("true .venv/bin/mypy .", "inputs = [\"go.mod\"]"),
                ("true .venv/bin/python -m mypy .", "cache = true"),
                ("true . .venv/bin/activate", "inputs = [\"go.mod\"]"),
                ("true uv run mypy .", "inputs = [\"go.mod\"]"),
                ("true pyright", "inputs = [\"go.mod\"]"),
                ("true make check", "inputs = [\"src/**\"]"),
                ("true mypy .", "cwd = \"src\"\ncache = true"),
            ][..],
        ),
        ("env", &[("true mypy .", "inputs = [\"go.mod\"]")]),
        (
            "src/.venv",
            &[("true cd src && true mypy .", "cache = true")],
        ),
        ("api/.venv", &[("true make check", "cache = true")]),
        (
            "tools/venv",
            &[(
                "true check",
                "env = { TOOLS = \"tools/venv/bin\" }\ninputs = [\"go.mod\"]",
            )],
        ),
    ] {
        let dir = repo();
        let root = dir.path();
        write(root, ".gitignore", ".venv/\nvenv/\nenv/\n");
        write(root, "go.mod", "module tea\n");
        write(root, "src/app.py", "x = 1\n");
        write(root, "api/pyproject.toml", "[project]\n");
        let names: Vec<String> = (0..tasks.len()).map(|at| format!("types{at}")).collect();
        let each = tasks.iter().zip(&names);
        let mut config: Vec<String> = each
            .map(|((run, more), name)| format!("[tasks.{name}]\nrun = \"{run}\"\n{more}\n"))
            .collect();
        config.push(format!("[pipelines.all]\ntasks = {names:?}\n"));
        write(root, "rasp.toml", &config.join("\n"));
        let environment = root.join(environment);
        installed(&environment, "1.0");
        let counts = |change: &dyn Fn()| {
            change();
            for expected in [false, true] {
                let said = run(root, &["run", "all"]);
                for (name, (run, _)) in names.iter().zip(tasks) {
                    assert_eq!(is_cached(&said, name), expected, "{run}: {said}");
                }
            }
        };
        counts(&|| ());
        counts(&|| installed(&environment, "2.0"));
        counts(&|| write(&environment, "pyvenv.cfg", "version = 3.12.2\n"));
        counts(&|| std::fs::remove_dir_all(&environment).unwrap());
    }
}

#[test]
fn the_environment_that_a_variable_chooses_for_uv_counts() {
    let dir = repo();
    let root = dir.path();
    let environment = tempfile::tempdir().unwrap();
    write(root, "app.py", "x = 1\n");
    write(
        root,
        "rasp.toml",
        "[tasks.types]\nrun = \"true uv run mypy .\"\ncache = true\n",
    );
    let chosen = environment.path().to_str().unwrap();
    for version in ["1.0", "2.0"] {
        installed(environment.path(), version);
        for expected in [false, true] {
            let env = [("UV_PROJECT_ENVIRONMENT", chosen)];
            let said = run_env(root, &["run", "types"], &env);
            assert_eq!(is_cached(&said, "types"), expected, "{version}: {said}");
        }
    }
}

#[test]
fn an_environment_changes_nothing_for_a_task_without_python() {
    let dir = repo();
    let root = dir.path();
    write(root, ".gitignore", ".venv/\n");
    write(root, "a.js", "export const a = 1;\n");
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nrun = \"true a.js\"\ninputs = [\"a.js\"]\n",
    );
    installed(&root.join(".venv"), "1.0");
    let args = ["run", "unit"];
    assert!(!is_cached(&run(root, &args), "unit"));
    installed(&root.join(".venv"), "2.0");
    assert!(is_cached(&run(root, &args), "unit"));
}

#[test]
fn a_package_that_was_built_again_with_the_same_version_counts() {
    let dir = repo();
    let root = dir.path();
    write(root, ".gitignore", ".venv/\n");
    write(
        root,
        "rasp.toml",
        "[tasks.types]\nrun = \"true mypy\"\ncache = true\n",
    );
    let environment = root.join(".venv");
    installed(&environment, "1.0");
    let about = environment.join("lib/python3.12/site-packages/tea-1.0.dist-info");
    let record = |code: &str, link: &str| {
        write(
            &about,
            "RECORD",
            &format!(
                "tea.pth,sha256={link},1\ntea/a.py,sha256={code},1\ntea-1.0.dist-info/METADATA,sha256={link},1\n"
            ),
        );
    };
    write(&about, "direct_url.json", "{\"url\": \"file:///tea\"}\n");
    record("one", "here");
    let args = ["run", "types"];
    assert!(!is_cached(&run(root, &args), "types"));
    record("one", "there");
    assert!(is_cached(&run(root, &args), "types"));
    record("two", "there");
    assert!(!is_cached(&run(root, &args), "types"));
}

#[cfg(unix)]
fn copied(from: &Path, to: &Path, name: &str) {
    std::fs::create_dir_all(to).unwrap();
    let copy = to.join(name);
    let _ = std::fs::copy(from.join(name), &copy).unwrap();
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_hours(48);
    std::fs::File::open(copy)
        .unwrap()
        .set_modified(long_ago)
        .unwrap();
}

#[cfg(unix)]
#[test]
fn the_same_tool_in_another_place_gives_the_same_key_and_another_content_does_not() {
    let dir = repo();
    let root = dir.path();
    let homes = tempfile::tempdir().unwrap();
    let [one, same, other] = ["one", "same", "other"].map(|name| homes.path().join(name));
    write(root, "a.js", "console.log(1);\n");
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nrun = \"node a.js\"\ncache = true\n\n[tasks.all]\ndeps = [\"unit\", \"lint\", \"check\", \"schema\"]\n",
    );
    program(&one, "node", "#!/bin/sh\necho 1\n");
    copied(&one, &same, "node");
    program(&other, "node", "#!/bin/sh\necho 2\n");
    let with = |folder: &Path| {
        let path = with_first_on_path(folder);
        run_env(root, &["run", "all"], &[("PATH", path.as_str())])
    };
    let said = with(&one);
    assert!(said.contains("5 passed"), "{said}");
    let said = with(&same);
    for id in ["unit", "lint", "check", "schema"] {
        assert!(is_cached(&said, id), "{id}: {said}");
    }
    let said = with(&other);
    assert!(!is_cached(&said, "unit"), "{said}");
    for id in ["check", "schema"] {
        assert!(is_cached(&said, id), "{id}: {said}");
    }
}

#[cfg(unix)]
#[test]
fn a_program_counts_only_for_the_tasks_that_can_start_it() {
    let dir = repo();
    let root = dir.path();
    let homes = tempfile::tempdir().unwrap();
    let [one, other] = ["one", "other"].map(|name| homes.path().join(name));
    write(root, "brew.sh", "# php is not needed\nnode --version\n");
    write(root, "serve.sh", "php --version\n");
    write(root, "README.md", "Serve it with php.\n");
    write(root, "src/a.js", "export const a = 1;\n");
    write(
        root,
        "rasp.toml",
        "[tasks.brew]\nrun = \"sh brew.sh\"\ninputs = [\"brew.sh\", \"README.md\"]\n\n[tasks.serve]\nrun = \"sh serve.sh\"\ninputs = [\"serve.sh\"]\n\n[tasks.lint]\nstep = \"lint\"\ncwd = \"src\"\n\n[tasks.all]\ndeps = [\"brew\", \"serve\", \"lint\", \"check\"]\n",
    );
    for (folder, version) in [(&one, "1"), (&other, "2")] {
        program(folder, "php", &format!("#!/bin/sh\necho {version}\n"));
        program(folder, "node", "#!/bin/sh\necho 1\n");
    }
    let with = |folder: &Path| {
        let path = with_first_on_path(folder);
        run_env(root, &["run", "all"], &[("PATH", path.as_str())])
    };
    let first = with(&one);
    assert!(first.contains("5 passed"), "{first}");
    let said = with(&other);
    assert!(!is_cached(&said, "serve"), "{said}");
    for id in ["brew", "lint", "check"] {
        assert!(is_cached(&said, id), "{id}: {said}");
    }
}

#[cfg(unix)]
#[test]
fn a_tool_whose_start_file_stays_the_same_counts_with_its_version() {
    let dir = repo();
    let root = dir.path();
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("npm/bin");
    program(&bin, "npm", "#!/bin/sh\necho npm\n");
    write(home.path(), "npm/package.json", "{\"version\": 1}\n");
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nrun = \"npm test\"\ncache = true\n",
    );
    let path = with_first_on_path(&bin);
    let with = || run_env(root, &["run", "unit"], &[("PATH", path.as_str())]);
    assert!(!is_cached(&with(), "unit"));
    assert!(is_cached(&with(), "unit"));
    write(home.path(), "npm/package.json", "{\"version\": 2}\n");
    assert!(!is_cached(&with(), "unit"));
}

#[cfg(unix)]
#[test]
fn a_type_checker_counts_with_its_version_and_its_settings_at_home() {
    for (run, program_name, changed) in [
        ("true make check", "mypy", "bin/mypy"),
        ("true make check", "pyright", "bin/pyright"),
        ("true make check", "kotlinc", "build.txt"),
        ("true kotlinc src", "kotlinc", "build.txt"),
        ("true mypy .", "mypy", ".mypy.ini"),
        ("true mypy .", "mypy", ".config/mypy/config"),
        ("true ./gradlew check", "java", ".gradle/gradle.properties"),
        ("true mvn compile", "mvn", ".m2/settings.xml"),
    ] {
        let dir = repo();
        let root = dir.path();
        let home = tempfile::tempdir().unwrap();
        program(
            &home.path().join("bin"),
            program_name,
            "#!/bin/sh\necho 1\n",
        );
        write(root, "Makefile", &format!("check:\n\t{program_name} src\n"));
        write(
            root,
            "rasp.toml",
            &format!("[tasks.types]\nrun = \"{run}\"\ninputs = [\"Makefile\"]\n"),
        );
        let path = with_first_on_path(&home.path().join("bin"));
        let env = [
            ("PATH", path.as_str()),
            ("HOME", home.path().to_str().unwrap()),
        ];
        let with = || run_env(root, &["run", "types"], &env);
        assert!(!is_cached(&with(), "types"), "{run} {changed}");
        assert!(is_cached(&with(), "types"), "{run} {changed}");
        write(home.path(), changed, "#!/bin/sh\necho 2\n");
        let said = with();
        assert!(!is_cached(&said, "types"), "{run} {changed}: {said}");
    }
}

#[cfg(unix)]
#[test]
fn a_variable_of_one_run_counts_as_set_unless_the_task_names_it() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        ".github/workflows/tea.yml",
        "on: push\njobs:\n  tea:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo \"$GITHUB_REF\" >> \"$GITHUB_STEP_SUMMARY\"\n",
    );
    write(
        root,
        "brew.sh",
        "echo \"$GITHUB_RUN_ID $GITHUB_EVENT_NAME\"\n",
    );
    write(
        root,
        "rasp.toml",
        "[tasks.brew]\nrun = \"sh brew.sh\"\ncache = true\n\n[tasks.named]\nrun = \"echo $GITHUB_RUN_ID\"\ninputs = [\"package.json\"]\n\n[tasks.given]\nrun = \"sh brew.sh\"\npass_env = [\"GITHUB_RUN_ID\"]\ncache = true\n\n[tasks.all]\ndeps = [\"brew\", \"named\", \"given\"]\n",
    );
    let with = |run_id: &str, name: &str, branch: &str| {
        let env = [
            ("GITHUB_RUN_ID", run_id),
            ("GITHUB_EVENT_NAME", name),
            ("GITHUB_REF", branch),
            ("GITHUB_STEP_SUMMARY", run_id),
        ];
        run_env(root, &["run", "all"], &env)
    };
    let first = with("1", "push", "main");
    assert!(first.contains("4 passed"), "{first}");
    let other_run = with("2", "push", "tea");
    assert!(is_cached(&other_run, "brew"), "{other_run}");
    assert!(!is_cached(&other_run, "named"), "{other_run}");
    assert!(!is_cached(&other_run, "given"), "{other_run}");
    let other_event = with("2", "schedule", "tea");
    assert!(!is_cached(&other_event, "brew"), "{other_event}");
    assert!(is_cached(&other_event, "named"), "{other_event}");
}

#[cfg(unix)]
#[test]
fn a_task_that_names_the_file_it_writes_is_cached_after_its_first_run() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.text]\nrun = \"echo 'node a.js' > ./made.sh\"\ninputs = [\"rasp.toml\"]\noutputs = [\"made.sh\"]\n\n[tasks.binary]\nrun = \"printf 'node\\\\000' > made\"\ninputs = [\"rasp.toml\"]\n\n[tasks.all]\ndeps = [\"text\", \"binary\"]\n",
    );
    let first = run(root, &["run", "all"]);
    assert!(!first.contains("is not cached"), "{first}");
    let second = run(root, &["run", "all"]);
    assert!(is_cached(&second, "text"), "{second}");
    assert!(is_cached(&second, "binary"), "{second}");
}

#[cfg(unix)]
#[test]
fn a_package_and_a_subcommand_count_with_their_version() {
    let dir = repo();
    let root = dir.path();
    let homes = tempfile::tempdir().unwrap();
    let [one, same, other] = ["one", "same", "other"].map(|name| homes.path().join(name));
    write(
        root,
        "rasp.toml",
        "[tasks.py]\nrun = \"pytest\"\ninputs = [\"rasp.toml\"]\n\n[tasks.rb]\nrun = \"rake\"\ninputs = [\"rasp.toml\"]\n\n[tasks.rs]\nrun = \"cargo nextest run\"\ninputs = [\"rasp.toml\"]\n\n[tasks.all]\ndeps = [\"py\", \"rb\", \"rs\"]\n",
    );
    for (home, version) in [(&one, "1"), (&same, "1"), (&other, "2")] {
        for name in ["pytest", "python3", "rake", "ruby", "cargo"] {
            program(&home.join("bin"), name, "#!/bin/sh\necho 1\n");
        }
        let nextest = format!("#!/bin/sh\necho {version}\n");
        program(&home.join("bin"), "cargo-nextest", &nextest);
        let package = format!("lib/python3.12/site-packages/pytest-{version}.dist-info/METADATA");
        write(home, &package, "");
        let gem = format!("lib/ruby/gems/3.4.0/specifications/rake-{version}.gemspec");
        write(home, &gem, "");
    }
    let with = |home: &Path| {
        let path = with_first_on_path(&home.join("bin"));
        run_env(root, &["run", "all"], &[("PATH", path.as_str())])
    };
    let first = with(&one);
    assert!(first.contains("4 passed"), "{first}");
    let said = with(&same);
    for id in ["py", "rb", "rs"] {
        assert!(is_cached(&said, id), "{id}: {said}");
    }
    let said = with(&other);
    for id in ["py", "rb", "rs"] {
        assert!(!is_cached(&said, id), "{id}: {said}");
    }
}

#[cfg(unix)]
#[test]
fn a_linter_that_a_variable_names_without_a_folder_counts_by_its_contents() {
    let dir = repo();
    let root = dir.path();
    let homes = tempfile::tempdir().unwrap();
    let [one, other] = ["one", "other"].map(|name| homes.path().join(name));
    write(root, "a.js", "export const a = 1;\n");
    program(&one, "tidy", "#!/bin/sh\necho 1\n");
    program(&other, "tidy", "#!/bin/sh\necho 2\n");
    write(root, "rasp.toml", "[tasks.all]\ndeps = [\"lint\"]\n");
    let with = |folder: &Path| {
        let path = with_first_on_path(folder);
        let env = [("PATH", path.as_str()), ("RASP_CLANG_TIDY", "tidy")];
        run_env(root, &["run", "all"], &env)
    };
    assert!(with(&one).contains("2 passed"));
    assert!(is_cached(&with(&one), "lint"));
    assert!(!is_cached(&with(&other), "lint"));
}

fn saying(dir: &Path, name: &str, said: &str) {
    std::fs::create_dir_all(dir).unwrap();
    if cfg!(windows) {
        std::fs::write(dir.join(format!("{name}.cmd")), format!("@echo {said}\r\n")).unwrap();
    }
    started_by_a_shell(&dir.join(name), &format!("#!/bin/sh\necho {said}\n"));
}

fn started_by_a_shell(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn path_with(first: &Path) -> String {
    let rest = std::env::var_os("PATH").unwrap();
    let folders = std::iter::once(first.to_path_buf()).chain(std::env::split_paths(&rest));
    std::env::join_paths(folders)
        .unwrap()
        .into_string()
        .unwrap()
}

fn with_an_input(file: &str, text: &str) -> tempfile::TempDir {
    let dir = repo();
    write(dir.path(), file, text);
    write(
        dir.path(),
        "rasp.toml",
        &format!("[tasks.unit]\nrun = \"git --version\"\ninputs = [\"{file}\"]\n"),
    );
    dir
}

const WITH_THE_INSTALLED_CHROME: &str = "import { chromium } from \"playwright\";\n\nconst browser = await chromium.launch({ channel: \"chrome\" });\nawait browser.close();\n";

#[test]
fn a_task_runs_again_with_another_program_that_only_a_script_starts() {
    for (program, file, text) in [
        ("google-chrome", "film.mjs", WITH_THE_INSTALLED_CHROME),
        ("microsoft-edge", "film.mjs", WITH_THE_INSTALLED_CHROME),
        ("firefox", "film.py", "from selenium import webdriver\n"),
        ("chromedriver", "film.rb", "require \"capybara/rspec\"\n"),
        (
            "ffprobe",
            "probe.js",
            "require(\"node:child_process\").execFileSync(\"ffprobe\", [\"a.mp4\"]);\n",
        ),
        ("ffmpeg", "cut.sh", "ffmpeg -i a.mp4 b.mp4\n"),
        (
            "magick",
            "draw.py",
            "subprocess.run([\"magick\", \"a.png\", \"b.webp\"])\n",
        ),
        ("convert", "draw.sh", "convert a.png b.webp\n"),
        ("psql", "fill.sh", "cat a.sql | psql tea\n"),
        ("sqlite3", "fill.sh", "sqlite3 tea.db < a.sql\n"),
        ("docker", "pack.sh", "docker build .\n"),
    ] {
        let dir = with_an_input(file, text);
        let homes = tempfile::tempdir().unwrap();
        let [one, same, other] = ["one", "same", "other"].map(|name| homes.path().join(name));
        for (folder, version) in [(&one, "1"), (&same, "1"), (&other, "2")] {
            saying(folder, program, version);
        }
        let with = |folder: &Path| {
            let path = path_with(folder);
            run_env(dir.path(), &["run", "unit"], &[("PATH", path.as_str())])
        };
        let said = with(&one);
        assert!(said.contains("1 passed"), "{program}: {said}");
        assert!(is_cached(&with(&same), "unit"), "{program}");
        let said = with(&other);
        assert!(!is_cached(&said, "unit"), "{program}: {said}");
    }
}

#[test]
fn a_task_runs_again_with_another_program_behind_the_same_start_script() {
    let dir = with_an_input("film.mjs", WITH_THE_INSTALLED_CHROME);
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("bin");
    let behind = home.path().join("lib");
    std::fs::create_dir_all(&bin).unwrap();
    if cfg!(windows) {
        let start = "@\"%~dp0..\\lib\\kettle.cmd\" %*\r\n";
        std::fs::write(bin.join("google-chrome.cmd"), start).unwrap();
    } else {
        started_by_a_shell(
            &bin.join("google-chrome"),
            "#!/bin/bash\nHERE=\"`dirname \"$0\"`\"\nexec -a \"$0\" \"$HERE/../lib/kettle\" \"$@\"\n",
        );
    }
    let path = path_with(&bin);
    let with = |version: &str| {
        saying(&behind, "kettle", version);
        run_env(dir.path(), &["run", "unit"], &[("PATH", path.as_str())])
    };
    assert!(!is_cached(&with("1"), "unit"));
    assert!(is_cached(&with("1"), "unit"));
    let said = with("2");
    assert!(!is_cached(&said, "unit"), "{said}");
}

#[test]
fn a_browser_that_a_variable_chooses_counts() {
    let dir = with_an_input("film.mjs", WITH_THE_INSTALLED_CHROME);
    let browser = dir.path().join(".git/kettle");
    let value = browser.to_str().unwrap();
    for variable in ["CHROME_PATH", "PUPPETEER_EXECUTABLE_PATH"] {
        let with = |version: &str| {
            std::fs::write(&browser, format!("\0{variable} {version}")).unwrap();
            run_env(dir.path(), &["run", "unit"], &[(variable, value)])
        };
        assert!(!is_cached(&with("1"), "unit"), "{variable}");
        assert!(is_cached(&with("1"), "unit"), "{variable}");
        let said = with("2");
        assert!(!is_cached(&said, "unit"), "{variable}: {said}");
    }
}

#[test]
fn a_browser_that_keeps_its_version_in_a_file_beside_it_counts_with_that_file() {
    let dir = with_an_input("film.py", "from selenium import webdriver\n");
    let home = tempfile::tempdir().unwrap();
    write(home.path(), "firefox", "\0");
    let browser = home.path().join("firefox");
    let with = |version: &str| {
        write(
            home.path(),
            "application.ini",
            &format!("BuildID={version}\n"),
        );
        let env = [("FIREFOX_BIN", browser.to_str().unwrap())];
        run_env(dir.path(), &["run", "unit"], &env)
    };
    assert!(!is_cached(&with("20261201"), "unit"));
    assert!(is_cached(&with("20261201"), "unit"));
    let said = with("20261215");
    assert!(!is_cached(&said, "unit"), "{said}");
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn a_browser_in_its_usual_place_counts_with_its_version() {
    let dir = with_an_input("film.mjs", WITH_THE_INSTALLED_CHROME);
    let home = tempfile::tempdir().unwrap();
    let (variable, program) = if cfg!(windows) {
        ("LOCALAPPDATA", "Google/Chrome/Application/chrome.exe")
    } else {
        ("HOME", "Applications/Chromium.app/Contents/MacOS/Chromium")
    };
    write(home.path(), program, "\0");
    let with = |old: &str, version: &str| {
        if cfg!(windows) {
            let folder = home.path().join("Google/Chrome/Application");
            drop(std::fs::remove_dir(folder.join(old)));
            std::fs::create_dir_all(folder.join(version)).unwrap();
        } else {
            let about = "Applications/Chromium.app/Contents/Info.plist";
            write(home.path(), about, version);
        }
        let value = home.path().to_str().unwrap();
        run_env(dir.path(), &["run", "unit"], &[(variable, value)])
    };
    assert!(!is_cached(&with("", "159.0.1"), "unit"));
    assert!(is_cached(&with("", "159.0.1"), "unit"));
    let said = with("159.0.1", "159.0.2");
    assert!(!is_cached(&said, "unit"), "{said}");
}

#[test]
fn a_browser_counts_through_the_script_that_a_task_runs_and_the_installed_package() {
    let dir = repo();
    let root = dir.path();
    let homes = tempfile::tempdir().unwrap();
    let [one, other] = ["one", "other"].map(|name| homes.path().join(name));
    for (folder, version) in [(&one, "1"), (&other, "2")] {
        saying(folder, "npm", "npm");
        saying(folder, "google-chrome", version);
    }
    write(root, ".gitignore", "node_modules/\n");
    write(
        root,
        "package.json",
        "{\"scripts\": {\"test\": \"playwright test\"}}\n",
    );
    write(root, "a.js", "export const a = 1;\n");
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nrun = \"npm test\"\ninputs = [\"a.js\"]\n",
    );
    let with = |folder: &Path, version: &str| {
        let about = format!("{{\"version\": \"{version}\"}}\n");
        write(root, "node_modules/playwright/package.json", &about);
        let path = path_with(folder);
        run_env(root, &["run", "unit"], &[("PATH", path.as_str())])
    };
    let said = with(&one, "1.60.0");
    assert!(said.contains("1 passed (0 cached)"), "{said}");
    let said = with(&one, "1.60.0");
    assert!(is_cached(&said, "unit"), "{said}");
    let said = with(&other, "1.60.0");
    assert!(!is_cached(&said, "unit"), "{said}");
    let said = with(&other, "1.61.0");
    assert!(!is_cached(&said, "unit"), "{said}");
}

#[cfg(windows)]
#[test]
fn a_program_counts_as_a_shell_and_as_windows_finds_it() {
    let dir = with_an_input("film.sh", "ffprobe a.mp4\n");
    let homes = tempfile::tempdir().unwrap();
    let [batch, script] = ["batch", "script"].map(|name| homes.path().join(name));
    for folder in [&batch, &script] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let path = path_with(&script);
    let path = format!("{};{path}", batch.display());
    let with = || run_env(dir.path(), &["run", "unit"], &[("PATH", path.as_str())]);
    write(&batch, "ffprobe.cmd", "@echo 1\r\n");
    write(&script, "ffprobe", "#!/bin/sh\necho 1\n");
    assert!(!is_cached(&with(), "unit"));
    let said = with();
    assert!(is_cached(&said, "unit"), "{said}");
    write(&script, "ffprobe", "#!/bin/sh\necho 2\n");
    let said = with();
    assert!(!is_cached(&said, "unit"), "{said}");
    write(&batch, "ffprobe.cmd", "@echo 2\r\n");
    let said = with();
    assert!(!is_cached(&said, "unit"), "{said}");
}

#[test]
fn another_browser_changes_nothing_for_a_task_that_starts_none() {
    let dir = with_an_input("a.js", "// playwright is not needed\nexport const a = 1;\n");
    let homes = tempfile::tempdir().unwrap();
    let [one, other] = ["one", "other"].map(|name| homes.path().join(name));
    for (folder, version) in [(&one, "1"), (&other, "2")] {
        for program in ["google-chrome", "ffprobe", "psql", "php"] {
            saying(folder, program, version);
        }
    }
    let with = |folder: &Path| {
        let path = path_with(folder);
        run_env(dir.path(), &["run", "unit"], &[("PATH", path.as_str())])
    };
    assert!(!is_cached(&with(&one), "unit"));
    let said = with(&other);
    assert!(is_cached(&said, "unit"), "{said}");
}

#[cfg(unix)]
#[test]
fn a_program_that_a_setup_task_installs_counts_as_it_is_then() {
    let dir = repo();
    let root = dir.path();
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    program(home.path(), "kettle", "#!/bin/sh\necho 1\n");
    write(
        root,
        "install.sh",
        "cp \"$KETTLE/kettle\" \"$KETTLE/bin/$NAME\"\n",
    );
    write(root, "probe.sh", "ffprobe a.mp4\n");
    write(
        root,
        "rasp.toml",
        "[tasks.install]\nrun = \"sh install.sh\"\nsetup = true\ninputs = [\"install.sh\"]\n\n[tasks.early]\nrun = \"sh probe.sh || true\"\ninputs = [\"probe.sh\", \"install.sh\"]\n\n[tasks.unit]\nrun = \"sh probe.sh\"\ninputs = [\"probe.sh\"]\ndeps = [\"install\"]\n",
    );
    let path = with_first_on_path(&bin);
    let env = [
        ("PATH", path.as_str()),
        ("KETTLE", home.path().to_str().unwrap()),
        ("NAME", "ffprobe"),
    ];
    let with = || run_env(root, &["run", "unit"], &env);
    let early = run_env(root, &["run", "early"], &env);
    assert!(early.contains("1 passed"), "{early}");
    let first = with();
    assert!(first.contains("2 passed (0 cached)"), "{first}");
    let second = with();
    assert!(is_cached(&second, "unit"), "{second}");
    let early = run_env(root, &["run", "early"], &env);
    assert!(!is_cached(&early, "early"), "{early}");
    program(&bin, "ffprobe", "#!/bin/sh\necho 2\n");
    let third = with();
    assert!(
        third.contains("✓ install") && !third.contains("not needed"),
        "{third}"
    );
}

#[cfg(unix)]
#[test]
fn a_script_without_an_extension_counts_the_programs_of_its_language() {
    let dir = repo();
    let root = dir.path();
    let homes = tempfile::tempdir().unwrap();
    let [one, other] = ["one", "other"].map(|name| homes.path().join(name));
    let script = "#!/usr/bin/env ruby\n# frozen_string_literal: true\n\nputs 1\n";
    program(&root.join("bin"), "brew", script);
    program(&one, "ruby", "#!/bin/sh\necho 1\n");
    program(&other, "ruby", "#!/bin/sh\necho 2\n");
    write(root, "rasp.toml", "[tasks.tidy]\nstep = \"lint\"\n");
    let with = |folder: &Path| {
        let path = with_first_on_path(folder);
        run_env(root, &["run", "tidy"], &[("PATH", path.as_str())])
    };
    let first = with(&one);
    assert!(first.contains("1 passed"), "{first}");
    assert!(is_cached(&with(&one), "tidy"));
    assert!(!is_cached(&with(&other), "tidy"));
}

fn with_node(config: &str) -> (tempfile::TempDir, impl Fn(&str) -> bool + use<>) {
    with_tool("node", config)
}

fn with_tool(tool: &str, config: &str) -> (tempfile::TempDir, impl Fn(&str) -> bool + use<>) {
    let dir = repo();
    let root = dir.path().to_path_buf();
    write(&root, ".gitignore", "node_modules\ntools\nvendor\n");
    write(&root, "src/a.ts", "export const a = 1;\n");
    write(&root, "rasp.toml", config);
    saying(&root.join("tools"), tool, "checked");
    let path = path_with(&root.join("tools"));
    let cached = move |id: &str| {
        let task = id.split('#').next().unwrap();
        let said = run_env(&root, &["run", task], &[("PATH", path.as_str())]);
        assert!(said.contains("0 failed"), "{said}");
        is_cached(&said, id) || line_for(&said, id).ends_with("up to date")
    };
    (dir, cached)
}

const INSTALLED: [(&str, &str, &str, &str); 4] = [
    (
        "package-lock.json",
        "{\"packages\": {\"\": {\"name\": \"shop\"}, \"node_modules/tea\": {\"version\": \"VERSION\"}, \"node_modules/for-another-system\": {\"version\": \"1.0.0\", \"optional\": true}}}",
        "node_modules/.package-lock.json",
        "{\"packages\": {\"node_modules/tea\": {\"version\": \"VERSION\"}}}",
    ),
    (
        "pnpm-lock.yaml",
        "packages:\n  tea@VERSION: {}\n",
        "node_modules/.pnpm/lock.yaml",
        "packages:\n  tea@VERSION: {}\n",
    ),
    (
        "yarn.lock",
        "tea@*:\n  version \"VERSION\"\n  resolved \"https://example.com/tea-VERSION.tgz\"\n",
        "node_modules/.yarn-integrity",
        "{\"lockfileEntries\": {\"tea@*\": \"https://example.com/tea-VERSION.tgz\"}}",
    ),
    (
        "yarn.lock",
        "\"tea@npm:*\":\n  version: VERSION\n  resolution: \"tea@npm:VERSION\"\n\n\"far@npm:*\":\n  version: 1.0.0\n  resolution: \"far@npm:1.0.0\"\n  conditions: os=far\n",
        "node_modules/.yarn-state.yml",
        "\"tea@virtual:0123456789abcdef#npm:VERSION\":\n  locations:\n    - \"node_modules/tea\"\n",
    ),
];

#[test]
fn a_task_that_starts_node_runs_again_when_other_packages_are_installed() {
    for inputs in ["cache = true", "inputs = [\"src/**\"]"] {
        for (lock, locked, state, installed) in INSTALLED {
            let config = format!("[tasks.types]\nrun = \"node types.js\"\n{inputs}\n");
            let (dir, cached) = with_node(&config);
            let root = dir.path();
            let set = |path: &str, text: &str, version: &str| {
                write(root, path, &text.replace("VERSION", version));
            };
            set(lock, locked, "1.0.0");
            set(state, installed, "1.0.0");
            assert!(!cached("types"), "{state}");
            assert!(cached("types"), "{state}");

            set(lock, locked, "2.0.0");
            assert!(!cached("types"), "{state}: pulled and not installed");
            set(state, installed, "2.0.0");
            assert!(!cached("types"), "{state}: installed after a run");
            assert!(cached("types"), "{state}");

            std::fs::remove_dir_all(root.join("node_modules")).unwrap();
            assert!(cached("types"), "{state}: a fresh checkout");

            set(state, installed, "3.0.0");
            assert!(!cached("types"), "{state}: not what the lockfile says");
        }
    }
}

#[test]
fn a_task_without_a_lockfile_runs_again_when_other_packages_are_installed() {
    let (dir, cached) = with_node("[tasks.types]\nrun = \"node types.js\"\ncache = true\n");
    let (_, _, state, installed) = INSTALLED[0];
    write(dir.path(), state, &installed.replace("VERSION", "1.0.0"));
    assert!(!cached("types"));
    assert!(cached("types"));
    write(dir.path(), state, &installed.replace("VERSION", "2.0.0"));
    assert!(!cached("types"));
}

#[test]
fn a_task_that_installs_packages_is_cached_after_its_first_run() {
    for task in [
        "setup = true\ncreates = [\"node_modules\"]\ninputs = [\"package-lock.json\"]",
        "outputs = [\"node_modules/**\"]\ninputs = [\"package-lock.json\"]",
    ] {
        let (dir, cached) = with_node(&format!("[tasks.install]\nrun = \"node in.js\"\n{task}\n"));
        let (lock, locked, state, installed) = INSTALLED[0];
        write(dir.path(), lock, &locked.replace("VERSION", "2.0.0"));
        write(dir.path(), state, &installed.replace("VERSION", "1.0.0"));
        assert!(!cached("install"), "{task}");
        write(dir.path(), state, &installed.replace("VERSION", "3.0.0"));
        assert!(cached("install"), "{task}");
    }
}

#[test]
fn a_task_that_starts_node_runs_again_when_a_tsconfig_that_its_own_reads_changes() {
    for (task, id) in [
        ("workspaces = true\ncache = true", "types#web"),
        ("workspaces = true\ninputs = [\"src/**\"]", "types#web"),
        ("cwd = \"apps/web\"\ncache = true", "types"),
        ("cwd = \"apps/web\"\ninputs = [\"src/**\"]", "types"),
    ] {
        let (dir, cached) = with_node(&format!("[tasks.types]\nrun = \"node types.js\"\n{task}\n"));
        let root = dir.path();
        let is_seen = |path: &str, text: &str| {
            write(root, path, text);
            let first = cached(id);
            assert!(cached(id), "{task}: {path}");
            !first
        };
        write(
            root,
            "package.json",
            "{\"name\": \"shop\", \"private\": true, \"workspaces\": [\"apps/*\"]}",
        );
        write(root, "apps/web/package.json", "{\"name\": \"web\"}");
        write(root, "apps/web/src/a.ts", "export const a = 1;\n");
        write(root, "settings/strict.json", "{\"compilerOptions\": {}}");
        write(
            root,
            "tsconfig.options.json",
            "{\n  // shared\n  \"extends\": [\"./settings/strict\"],\n}\n",
        );
        write(root, "libs/tea/src/tea.ts", "export const tea = 1;\n");
        assert!(is_seen(
            "apps/web/tsconfig.json",
            "{\"extends\": \"../../tsconfig.options.json\", \"references\": [{\"path\": \"../../libs/tea\"}]}",
        ));
        assert!(
            is_seen(
                "settings/strict.json",
                "{\"compilerOptions\": {\"strict\": true}}"
            ),
            "{task}"
        );
        assert!(
            is_seen(
                "tsconfig.options.json",
                "{\"extends\": \"./settings/strict.json\", \"compilerOptions\": {\"noEmit\": true}}"
            ),
            "{task}"
        );
        assert_eq!(
            is_seen("libs/tea/tsconfig.json", "{\"include\": [\"src\"]}"),
            !task.contains("inputs"),
            "{task}"
        );
        assert!(
            is_seen("libs/tea/src/tea.ts", "export const tea = \"2\";\n"),
            "{task}"
        );
        assert!(
            !is_seen("libs/pot/src/pot.ts", "export const pot = 1;\n"),
            "{task}"
        );
    }
}

#[test]
fn a_task_that_starts_php_runs_again_when_other_packages_are_installed() {
    let lock = "{\"packages\": [{\"name\": \"tea/cup\", \"version\": \"VERSION\", \"dist\": {\"reference\": \"VERSION\"}}], \"packages-dev\": [{\"name\": \"tea/pot\", \"version\": \"1.0.0\"}]}";
    let state = "{\"packages\": [{\"name\": \"tea/pot\", \"version\": \"1.0.0\", \"install-path\": \"../tea/pot\"}, {\"name\": \"tea/cup\", \"version\": \"VERSION\", \"dist\": {\"reference\": \"VERSION\", \"type\": \"zip\"}}], \"dev\": true}";
    for inputs in ["cache = true", "inputs = [\"src/**\"]"] {
        let config = format!("[tasks.types]\nrun = \"php types.php\"\n{inputs}\n");
        let (dir, cached) = with_tool("php", &config);
        let root = dir.path();
        let pulled = |version: &str| {
            write(root, "composer.lock", &lock.replace("VERSION", version));
        };
        let installed = |version: &str| {
            let name = "vendor/composer/installed.json";
            write(root, name, &state.replace("VERSION", version));
        };
        pulled("1.0.0");
        installed("1.0.0");
        assert!(!cached("types"), "{inputs}");
        assert!(cached("types"), "{inputs}");
        pulled("2.0.0");
        assert!(!cached("types"), "{inputs}: pulled and not installed");
        installed("2.0.0");
        assert!(!cached("types"), "{inputs}: installed after a run");
        assert!(cached("types"), "{inputs}");
        std::fs::remove_dir_all(root.join("vendor")).unwrap();
        assert!(cached("types"), "{inputs}: a fresh checkout");
    }
}

#[test]
fn an_optional_package_that_this_machine_can_use_counts_as_soon_as_it_is_installed() {
    let root_of_the_lock = "\"\": {\"devDependencies\": {\"near\": \"1\", \"far\": \"1\"}}";
    let far = "\"node_modules/far\": {\"version\": \"1.0.0\", \"devOptional\": true, \"os\": [\"far\"], \"dependencies\": {\"of-far\": \"1\"}}, \"node_modules/of-far\": {\"version\": \"1.0.0\", \"optional\": true}";
    let near = "\"node_modules/near\": {\"version\": \"1.0.0\", \"devOptional\": true, \"os\": [\"!far\"]}";
    let (dir, cached) = with_node("[tasks.types]\nrun = \"node types.js\"\ncache = true\n");
    let root = dir.path();
    let set = |path: &str, packages: &[&str]| {
        let text = format!("{{\"packages\": {{{}}}}}", packages.join(", "));
        write(root, path, &text);
    };
    set("package-lock.json", &[root_of_the_lock, far, near]);
    set("node_modules/.package-lock.json", &[]);
    assert!(!cached("types"));
    assert!(cached("types"));
    set("node_modules/.package-lock.json", &[near]);
    assert!(!cached("types"), "installed after a run");
    assert!(cached("types"));
    std::fs::remove_dir_all(root.join("node_modules")).unwrap();
    assert!(
        cached("types"),
        "packages for another system are not missing"
    );
}

#[test]
fn packages_for_another_libc_or_below_a_missing_one_do_not_keep_an_install_from_being_whole() {
    let packages = [
        "\"\": {\"devDependencies\": {\"tool\": \"1\"}}",
        "\"node_modules/tool\": {\"version\": \"1.0.0\", \"optionalDependencies\": {\"@tool/linux-x64-gnu\": \"1\", \"@tool/linux-x64-musl\": \"1\", \"@tool/wasm\": \"1\"}, \"dependencies\": {\"helper\": \"1\"}}",
        "\"node_modules/helper\": {\"version\": \"1.0.0\"}",
        "\"node_modules/@tool/linux-x64-gnu\": {\"version\": \"1.0.0\", \"optional\": true}",
        "\"node_modules/@tool/linux-x64-musl\": {\"version\": \"1.0.0\", \"optional\": true}",
        "\"node_modules/@tool/wasm\": {\"version\": \"1.0.0\", \"optional\": true, \"cpu\": [\"far\"]}",
        "\"node_modules/@tool/wasm/node_modules/helper\": {\"version\": \"1.0.0\", \"optional\": true, \"inBundle\": true}",
    ];
    for missing in ["gnu", "musl"] {
        let (dir, cached) = with_node("[tasks.types]\nrun = \"node types.js\"\ncache = true\n");
        let root = dir.path();
        let set = |path: &str, packages: &[&str]| {
            let text = format!("{{\"packages\": {{{}}}}}", packages.join(", "));
            write(root, path, &text);
        };
        set("package-lock.json", &packages);
        let installed: Vec<&str> = packages[1..5]
            .iter()
            .filter(|package| !package.contains(&format!("{missing}\": {{")))
            .copied()
            .collect();
        assert_eq!(installed.len(), 3);
        set("node_modules/.package-lock.json", &installed);
        assert!(!cached("types"), "{missing}");
        assert!(cached("types"), "{missing}");
        std::fs::remove_dir_all(root.join("node_modules")).unwrap();
        assert!(cached("types"), "{missing}: a fresh checkout");
    }
}

#[test]
fn a_task_runs_again_when_yarn_maps_other_packages() {
    let (dir, cached) = with_node("[tasks.types]\nrun = \"node types.js\"\ncache = true\n");
    let root = dir.path();
    write(root, ".gitignore", "tools\n.pnp.*\n");
    for version in ["1.0.0", "2.0.0"] {
        write(
            root,
            ".pnp.cjs",
            &format!("module.exports = '{version}';\n"),
        );
        assert!(!cached("types"), "{version}");
        assert!(cached("types"), "{version}");
    }
}

#[test]
fn the_place_of_the_cache_of_yarn_does_not_count() {
    let (dir, cached) = with_node("[tasks.types]\nrun = \"node types.js\"\ncache = true\n");
    let root = dir.path();
    write(root, ".gitignore", "tools\n.pnp.*\n");
    let map = |home: &str, version: &str| {
        let text = format!(
            "const DATA = '{{\"packageLocation\": \"{home}/.yarn/berry/cache/tea-npm-{version}-0a1b2c.zip/node_modules/tea/\"}}';\n"
        );
        write(root, ".pnp.cjs", &text);
    };
    map("../../..", "1.0.0");
    assert!(!cached("types"));
    assert!(cached("types"));
    map("../../../../home/tea", "1.0.0");
    assert!(cached("types"), "the same package from another home");
    map("../../..", "2.0.0");
    assert!(!cached("types"), "another package");
}

#[test]
fn a_task_runs_again_when_ignored_types_that_its_settings_name_are_generated() {
    for (settings, files) in [
        (
            "{\"include\": [\"**/*.ts\", \"next-env.d.ts\", \".next/types/**/*.ts\"]}",
            &[".next/types/app/page.ts"][..],
        ),
        (
            "{\n  // made by the sync\n  \"extends\": \"./.svelte-kit/tsconfig.json\",\n}",
            &[".svelte-kit/tsconfig.json", ".svelte-kit/types/a.d.ts"],
        ),
        (
            "{\"include\": [\"src\"], \"exclude\": [\"src/**/*.test.ts\"]}",
            &["src/made/client.ts"],
        ),
    ] {
        for place in ["", "apps/web/"] {
            let cwd = if place.is_empty() { "." } else { "apps/web" };
            let (dir, cached) = with_node(&format!(
                "[tasks.types]\nrun = \"node types.js\"\ncwd = \"{cwd}\"\ncache = true\n"
            ));
            let root = dir.path();
            write(
                root,
                ".gitignore",
                "node_modules\ntools\n.next\n.svelte-kit\nmade\nnext-env.d.ts\n",
            );
            write(root, &format!("{place}tsconfig.json"), settings);
            write(root, &format!("{place}src/b.ts"), "export const b = 1;\n");
            assert!(!cached("types"), "{settings}");
            assert!(cached("types"), "{settings}");
            for file in files {
                for text in ["{\"include\": [\"types\"]}", "{ \"include\": [\"types\"] }"] {
                    write(root, &format!("{place}{file}"), text);
                    assert!(!cached("types"), "{file}");
                    assert!(cached("types"), "{file}");
                }
            }
            write(root, &format!("{place}node_modules/tea/a.ts"), "1\n");
            assert!(cached("types"), "{settings}");
        }
    }
}

#[test]
fn ignored_types_count_however_the_settings_lead_to_them() {
    for (settings, files) in [
        (
            "{\"files\": [], \"references\": [{\"path\": \"./.nuxt/tsconfig.app.json\"}]}",
            &[
                (
                    ".nuxt/tsconfig.app.json",
                    "{\"include\": [\"./nuxt.d.ts\", \"../app/**/*\"]}",
                ),
                (
                    ".nuxt/nuxt.d.ts",
                    "/// <reference types=\"vue\" />\n/// <reference path=\"types/imports.d.ts\" />\n",
                ),
                (".nuxt/types/imports.d.ts", "export {};\n"),
            ][..],
        ),
        (
            "{\"include\": [\".astro/types.d.ts\", \"**/*\"]}",
            &[
                (
                    ".astro/types.d.ts",
                    "/// <reference path=\"content.d.ts\" />\n",
                ),
                (".astro/content.d.ts", "export {};\n"),
            ],
        ),
        (
            "{\"extends\": \"tea/tsconfigs/strict\"}",
            &[
                (
                    ".astro/types.d.ts",
                    "/// <reference path=\"content.d.ts\" />\n",
                ),
                (".astro/content.d.ts", "export {};\n"),
            ],
        ),
        (
            "{\"include\": [\"next-env.d.ts\", \"src\"]}",
            &[(".next/types/routes.d.ts", "export {};\n")],
        ),
        (
            "{\"compilerOptions\": {\"checkJs\": true}, \"include\": [\"src\"]}",
            &[("src/made/messages.js", "export {};\n")],
        ),
        (
            "{\"compilerOptions\": {\"baseUrl\": \".\", \"paths\": {\"@made/*\": [\"made/*\"], \"@/*\": [\"./*\"]}}, \"include\": [\"src\"]}",
            &[("made/client.ts", "export {};\n")],
        ),
    ] {
        let (dir, cached) = with_node("[tasks.types]\nrun = \"node types.js\"\ncache = true\n");
        let root = dir.path();
        write(
            root,
            ".gitignore",
            "tools\n.nuxt\n.astro\n.next\nmade\ncoverage\nnext-env.d.ts\n",
        );
        write(root, "tsconfig.json", settings);
        write(root, "src/b.ts", "export const b = 1;\n");
        write(
            root,
            "src/env.d.ts",
            "/// <reference path=\"../.astro/types.d.ts\" />\n",
        );
        write(
            root,
            "next-env.d.ts",
            "/// <reference types=\"next\" />\nimport \"./.next/types/routes.d.ts\";\n",
        );
        for (file, text) in files {
            write(root, file, text);
        }
        assert!(!cached("types"), "{settings}");
        assert!(cached("types"), "{settings}");
        for (file, text) in files {
            write(root, file, &format!("{text}\n"));
            assert!(!cached("types"), "{file}");
            assert!(cached("types"), "{file}");
        }
        write(root, "coverage/block.js", "1;\n");
        write(root, "coverage/block.ts", "1;\n");
        assert!(cached("types"), "{settings}");
    }
}

#[test]
fn a_pattern_for_every_file_brings_in_no_ignored_ones_from_wherever_the_task_runs() {
    let (dir, cached) = with_node("[tasks.types]\nrun = \"node types.js\"\ncache = true\n");
    let root = dir.path();
    write(root, ".gitignore", "tools\ndist\n");
    for folder in ["", "web/"] {
        let settings = "{\"include\": [\"**/*.ts\"]}";
        write(root, &format!("{folder}tsconfig.json"), settings);
        write(root, &format!("{folder}src/b.ts"), "export const b = 1;\n");
    }
    assert!(!cached("types"));
    for file in ["dist/a.d.ts", "web/dist/a.d.ts"] {
        write(root, file, "export {};\n");
        assert!(cached("types"), "{file}");
    }
}

#[test]
fn a_build_of_next_is_cached_after_its_first_run_and_in_a_fresh_checkout() {
    let writes = "mkdir -p .next/types && echo made > .next/types/routes.d.ts && echo made > next-env.d.ts && node build.js";
    let config =
        format!("[tasks.build]\nrun = \"{writes}\"\noutputs = [\".next/**\"]\ncache = true\n");
    let (dir, cached) = with_node(&config);
    let root = dir.path();
    write(root, ".gitignore", "tools\n.next\nnext-env.d.ts\n");
    write(
        root,
        "tsconfig.json",
        "{\"include\": [\"next-env.d.ts\", \"**/*.ts\", \".next/types/**/*.ts\"]}",
    );
    assert!(!cached("build"));
    assert!(cached("build"));
    std::fs::remove_dir_all(root.join(".next")).unwrap();
    std::fs::remove_file(root.join("next-env.d.ts")).unwrap();
    assert!(cached("build"), "a fresh checkout");
}

#[test]
fn paths_of_a_tsconfig_bring_in_no_packages_and_only_the_folders_they_name() {
    let (dir, cached) = with_node("[tasks.types]\nrun = \"node types.js\"\ncache = true\n");
    let root = dir.path();
    write(root, ".gitignore", "node_modules\ntools\ndist\nmade\n");
    write(
        root,
        "apps/web/tsconfig.json",
        "{\"compilerOptions\": {\"paths\": {\"*\": [\"../../node_modules/*\"], \"@shop/*\": [\"../../packages/*/src\"]}}}",
    );
    write(root, "packages/tea/src/made/a.ts", "export {};\n");
    write(root, "node_modules/tea/a.ts", "export {};\n");
    assert!(!cached("types"));
    for file in ["node_modules/tea/a.ts", "packages/tea/dist/a.d.ts"] {
        write(root, file, "export const a = 1;\n");
        assert!(cached("types"), "{file}");
    }
    let named = "packages/tea/src/made/a.ts";
    write(root, named, "export const a = 1;\n");
    assert!(!cached("types"), "{named}");
}

#[test]
fn what_a_task_or_its_settings_write_themselves_is_no_generated_type() {
    let (dir, cached) = with_node(
        "[tasks.build]\nrun = \"node build.js\"\noutputs = [\"src/out/**\"]\ncache = true\n",
    );
    let root = dir.path();
    write(root, ".gitignore", "tools\nout\ndist\nold\n");
    write(
        root,
        "tsconfig.json",
        "{\"compilerOptions\": {\"outDir\": \"./src/dist\"}, \"include\": [\"src\"], \"exclude\": [\"src/old/**\"]}",
    );
    assert!(!cached("build"));
    for file in ["src/out/a.d.ts", "src/dist/a.d.ts", "src/old/a.ts"] {
        write(root, file, "export {};\n");
        assert!(cached("build"), "{file}");
    }
}

#[test]
fn a_task_runs_again_when_prisma_has_made_another_client() {
    let (dir, cached) = with_node("[tasks.types]\nrun = \"node types.js\"\ncache = true\n");
    let root = dir.path();
    write(root, "node_modules/@prisma/client/package.json", "{}");
    let made = "node_modules/.prisma/client/index.d.ts";
    for text in ["export type Tea = 1;\n", "export type Tea = 2;\n"] {
        write(root, made, text);
        assert!(!cached("types"), "{text}");
        assert!(cached("types"), "{text}");
    }
}

#[test]
fn a_task_that_makes_the_client_of_prisma_is_cached_after_its_first_run() {
    for (command, task) in [
        (
            "node generate.js",
            "cache = true\noutputs = [\"node_modules/.prisma/**\"]",
        ),
        ("node prisma generate", "cache = true"),
    ] {
        let made = "node_modules/.prisma/client/index.d.ts";
        let config = format!("[tasks.client]\nrun = \"echo new > {made} && {command}\"\n{task}\n");
        let (dir, cached) = with_node(&config);
        let root = dir.path();
        write(root, "node_modules/@prisma/client/package.json", "{}");
        write(root, made, "export type Tea = 1;\n");
        assert!(!cached("client"), "{task}");
        assert!(cached("client"), "{task}");
    }
}

#[test]
fn an_environment_that_only_the_settings_of_a_type_checker_name_counts() {
    for (run_as, file, settings) in [
        (
            "mypy",
            "mypy.ini",
            "[mypy]\npython_executable = envs/tea/bin/python\n",
        ),
        (
            "mypy",
            "pyproject.toml",
            "[tool.mypy]\npython_executable = \"envs/tea/bin/python\" # shared\n",
        ),
        (
            "pyright",
            "pyrightconfig.json",
            "{\n  // shared\n  \"venvPath\": \"envs\",\n  \"venv\": \"tea\",\n}\n",
        ),
        (
            "pyright",
            "pyproject.toml",
            "[tool.pyright]\nvenvPath = \"./envs\"\nvenv = \"tea\"\n",
        ),
        (
            "pyright",
            "pyproject.toml",
            "[tool.other]\nvenv = \"none\"\n\n[tool.pyright]\nvenvPath = \"./envs\"\nvenv = \"tea\"\n",
        ),
    ] {
        let dir = repo();
        let root = dir.path();
        write(root, ".gitignore", "envs/\n");
        write(root, "app.py", "x = 1\n");
        write(root, file, settings);
        write(
            root,
            "rasp.toml",
            &format!("[tasks.types]\nrun = \"true {run_as}\"\ncache = true\n"),
        );
        for version in ["1.0", "2.0"] {
            installed(&root.join("envs/tea"), version);
            for expected in [false, true] {
                let said = run(root, &["run", "types"]);
                assert_eq!(is_cached(&said, "types"), expected, "{file}: {said}");
            }
        }
    }
}

fn composer(list: &str, version: &str) -> String {
    format!(
        "{{\"{list}\": [{{\"name\": \"tea/pot\", \"version\": \"{version}\", \"dist\": {{\"type\": \"zip\", \"url\": \"https://example.com/{version}.zip\", \"reference\": \"{version}\", \"shasum\": \"\"}}}}], \"packages-dev\": []}}"
    )
}

#[test]
fn every_way_to_start_php_counts_the_packages_of_composer() {
    for (run_line, more, settings, installed) in [
        (
            "true vendor/bin/phpstan",
            "cache = true",
            "{}",
            "vendor/composer/installed.json",
        ),
        (
            "true composer stan",
            "inputs = [\"src/**\"]",
            "{}",
            "vendor/composer/installed.json",
        ),
        (
            "true make stan",
            "inputs = [\"Makefile\"]",
            "{}",
            "vendor/composer/installed.json",
        ),
        (
            "true php stan.php",
            "cwd = \"src\"\ncache = true",
            "{\"config\": {\"vendor-dir\": \"lib/php\"}}",
            "lib/php/composer/installed.json",
        ),
    ] {
        let dir = repo();
        let root = dir.path();
        write(root, ".gitignore", "/vendor/\n/lib/\n");
        write(root, "composer.json", settings);
        write(root, "Makefile", "stan:\n\tvendor/bin/phpstan analyse\n");
        write(root, "src/a.php", "<?php\n");
        write(
            root,
            "rasp.toml",
            &format!("[tasks.stan]\nrun = \"{run_line}\"\n{more}\n"),
        );
        let lock = |version: &str| write(root, "composer.lock", &composer("packages", version));
        let install = |version: &str| write(root, installed, &composer("packages", version));
        let cached = || is_cached(&run(root, &["run", "stan"]), "stan");
        lock("1.0.0");
        install("1.0.0");
        assert!(!cached(), "{run_line}");
        assert!(cached(), "{run_line}");

        lock("2.0.0");
        assert!(!cached(), "{run_line}: pulled and not installed");
        install("2.0.0");
        assert!(!cached(), "{run_line}: installed after a run");
        assert!(cached(), "{run_line}");

        std::fs::remove_file(root.join(installed)).unwrap();
        assert!(cached(), "{run_line}: a fresh checkout");
        install("3.0.0");
        assert!(!cached(), "{run_line}: not what the lockfile says");
    }
}

#[test]
fn packages_of_composer_count_only_for_php_and_not_for_the_task_that_installs_them() {
    for (run_line, more) in [
        ("true a.js", "inputs = [\"composer.lock\"]"),
        (
            "true composer install",
            "inputs = [\"composer.lock\"]\noutputs = [\"vendor/**\"]",
        ),
    ] {
        let dir = repo();
        let root = dir.path();
        write(
            root,
            "rasp.toml",
            &format!("[tasks.install]\nrun = \"{run_line}\"\n{more}\n"),
        );
        let installed = "vendor/composer/installed.json";
        write(root, "composer.lock", &composer("packages", "2.0.0"));
        write(root, installed, &composer("packages", "1.0.0"));
        let cached = || is_cached(&run(root, &["run", "install"]), "install");
        assert!(!cached(), "{run_line}");
        write(root, installed, &composer("packages", "3.0.0"));
        assert!(cached(), "{run_line}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn an_optional_package_for_the_c_library_of_this_machine_is_missed_until_it_is_installed() {
    let both = "\"os\": [\"linux\"], \"libc\": [\"glibc\", \"musl\"]";
    let far = "\"os\": [\"linux\"], \"libc\": [\"far\"]";
    let unsaid = "\"os\": [\"linux\"]";
    let cases = [
        ("mug", both, true),
        ("mug", far, false),
        ("mug-linuxmusl-x64", unsaid, cfg!(target_env = "musl")),
        ("mug-linux-x64-gnu", unsaid, cfg!(target_env = "gnu")),
    ];
    for (name, system, is_wanted) in cases {
        let (dir, cached) = with_node("[tasks.types]\nrun = \"node types.js\"\ncache = true\n");
        let root = dir.path();
        let state = "node_modules/.package-lock.json";
        let package = format!("\"node_modules/{name}\": {{\"version\": \"1.0.0\"");
        write(
            root,
            "package-lock.json",
            &format!(
                "{{\"packages\": {{\"\": {{\"optionalDependencies\": {{\"{name}\": \"1\"}}}}, {package}, \"optional\": true, {system}}}}}}}"
            ),
        );
        write(root, state, "{\"packages\": {}}");
        assert!(!cached("types"), "{name} {system}");
        assert!(cached("types"), "{name} {system}");
        if is_wanted {
            write(root, state, &format!("{{\"packages\": {{{package}}}}}}}"));
            assert!(!cached("types"), "installed after a run: {name} {system}");
        }
        std::fs::remove_dir_all(root.join("node_modules")).unwrap();
        assert!(cached("types"), "a fresh checkout: {name} {system}");
    }
}

#[test]
fn an_optional_package_that_fits_this_machine_is_missed_until_it_is_installed() {
    let system = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    };
    let of_npm = |more: &str| {
        let lock = format!(
            "{{\"packages\": {{\"\": {{\"optionalDependencies\": {{\"mug\": \"1\"}}}}, \"node_modules/mug\": {{\"version\": \"1.0.0\", \"optionalDependencies\": {{\"cup\": \"1\"}}, {more}}}, \"node_modules/cup\": {{\"version\": \"1.0.0\", \"optional\": true}}}}}}"
        );
        let state = "{\"packages\": {\"node_modules/mug\": {\"version\": \"1.0.0\"}, \"node_modules/cup\": {\"version\": \"1.0.0\"}}}";
        (lock, state.to_owned())
    };
    let of_yarn = |conditions: &str| {
        let lock = format!(
            "\"mug@npm:*\":\n  version: 1.0.0\n  resolution: \"mug@npm:1.0.0\"\n  conditions: {conditions}\n"
        );
        let state = "\"mug@npm:1.0.0\":\n  locations:\n    - \"node_modules/mug\"\n";
        (lock, state.to_owned())
    };
    for ((lock, state), is_wanted) in [
        (of_npm("\"optional\": true"), true),
        (of_npm("\"devOptional\": true"), true),
        (
            of_npm(&format!("\"optional\": true, \"os\": [\"{system}\"]")),
            true,
        ),
        (
            of_npm("\"optional\": true, \"os\": [\"!far\"], \"cpu\": [\"any\"]"),
            true,
        ),
        (of_npm("\"optional\": true, \"os\": [\"far\"]"), false),
        (
            of_npm(&format!("\"devOptional\": true, \"os\": [\"!{system}\"]")),
            false,
        ),
        (of_npm("\"optional\": true, \"cpu\": [\"far\"]"), false),
        (of_yarn(&format!("os={system}")), true),
        (of_yarn(&format!("(os=far | os={system}) & !cpu=far")), true),
        (of_yarn("os=far & cpu=x64"), false),
    ] {
        let (names, nothing) = if lock.starts_with('{') {
            (
                ("package-lock.json", "node_modules/.package-lock.json"),
                "{\"packages\": {}}",
            )
        } else {
            (("yarn.lock", "node_modules/.yarn-state.yml"), "")
        };
        let (dir, cached) = with_node("[tasks.types]\nrun = \"node types.js\"\ncache = true\n");
        let root = dir.path();
        write(root, names.0, &lock);
        write(root, names.1, nothing);
        assert!(!cached("types"), "{lock}");
        assert!(cached("types"), "{lock}");
        if is_wanted {
            write(root, names.1, &state);
            assert!(!cached("types"), "installed after a run: {lock}");
            assert!(cached("types"), "{lock}");
        }
        std::fs::remove_dir_all(root.join("node_modules")).unwrap();
        assert!(cached("types"), "a fresh checkout: {lock}");
    }
}

#[test]
fn an_installation_of_yarn_one_without_the_packages_for_development_counts() {
    let (dir, cached) = with_node("[tasks.types]\nrun = \"node types.js\"\ncache = true\n");
    let root = dir.path();
    let (lock, locked, state, installed) = INSTALLED[2];
    write(root, lock, &locked.replace("VERSION", "1.0.0"));
    let installed = installed.replace("VERSION", "1.0.0");
    let flags = |flags: &str| installed.replacen('{', &format!("{{\"flags\": [{flags}], "), 1);
    write(root, state, &flags("\"production\""));
    assert!(!cached("types"));
    write(root, state, &flags(""));
    assert!(!cached("types"));
    std::fs::remove_dir_all(root.join("node_modules")).unwrap();
    assert!(cached("types"), "a fresh checkout");
}

#[test]
fn the_packages_of_yarn_without_a_folder_for_them_count() {
    let registry = "{\"packageRegistryData\": [[null, [[null, {}]]], [\"tea\", [[\"virtual:0123#npm:VERSION\", {\"packageLocation\": \"it's\"}]]]]}";
    let in_code = format!(
        "const RAW_RUNTIME_STATE =\n'{}';\n\nfunction a() {{ return 'b'; }}\n",
        registry
            .replace('\'', "\\'")
            .replace(", [\"tea\"", ",\\\n [\"tea\"")
    );
    for (state, installed) in [(".pnp.cjs", in_code.as_str()), (".pnp.data.json", registry)] {
        let (dir, cached) = with_node(
            "[tasks.types]\nrun = \"node types.js\"\ncwd = \"src\"\ninputs = [\"a.ts\"]\n",
        );
        let root = dir.path();
        write(root, "node_modules/.cache/a", "");
        let lock = |version: &str| {
            let text = "\"tea@npm:*\":\n  version: VERSION\n  resolution: \"tea@npm:VERSION\"\n";
            write(root, "yarn.lock", &text.replace("VERSION", version));
        };
        let install = |version: &str| write(root, state, &installed.replace("VERSION", version));
        lock("1.0.0");
        install("1.0.0");
        assert!(!cached("types"), "{state}");
        assert!(cached("types"), "{state}");
        lock("2.0.0");
        assert!(!cached("types"), "{state}: pulled and not installed");
        install("2.0.0");
        assert!(!cached("types"), "{state}: installed after a run");
        std::fs::remove_file(root.join(state)).unwrap();
        assert!(cached("types"), "{state}: a fresh checkout");
    }
}

#[test]
fn the_installed_versions_that_a_manifest_names_count_with_bun() {
    for lock in ["bun.lock", "bun.lockb"] {
        let (dir, cached) = with_node(
            "[tasks.types]\nrun = \"node types.js\"\ncwd = \"app\"\ninputs = [\"a.ts\"]\n",
        );
        let root = dir.path();
        write(root, "app/a.ts", "export const a = 1;\n");
        write(
            root,
            "app/package.json",
            "{\"devDependencies\": {\"tea\": \"*\"}}",
        );
        let pull = |version: &str| {
            let text = format!(
                "{{\n  \"packages\": {{\n    \"tea\": [\"tea@{version}\", \"\", {{}}, \"sha512-a\"],\n  }},\n}}\n"
            );
            write(root, lock, &text);
        };
        let install = |version: &str| {
            let text = format!("{{\"name\": \"tea\", \"version\": \"{version}\"}}");
            write(root, "node_modules/tea/package.json", &text);
        };
        pull("1.0.0");
        install("1.0.0");
        assert!(!cached("types"), "{lock}");
        assert!(cached("types"), "{lock}");
        pull("2.0.0");
        assert!(!cached("types"), "{lock}: pulled and not installed");
        install("2.0.0");
        assert!(!cached("types"), "{lock}: installed after a run");
        assert!(cached("types"), "{lock}");
        if lock == "bun.lock" {
            std::fs::remove_dir_all(root.join("node_modules")).unwrap();
            assert!(cached("types"), "{lock}: a fresh checkout");
        }
    }
}

#[test]
fn an_environment_that_only_a_config_names_counts() {
    let with_mypy = [
        (
            "mypy.ini",
            "[mypy]\npython_executable = ../PLACE/bin/python\n",
        ),
        (
            "setup.cfg",
            "[metadata]\npython_executable = no\n[mypy]\nPython_Executable: ${MYPY_CONFIG_FILE_DIR}/../PLACE/bin/python\n",
        ),
        (
            ".mypy.ini",
            "[mypy]\npython_executable = $TEA_HOME/PLACE/bin/python\n",
        ),
        (
            "mypy.ini",
            "[mypy]\npython_executable = ~/PLACE/bin/python\n",
        ),
        (
            "pyproject.toml",
            "[tool.mypy]\npython_executable = \"../PLACE/bin/python\"\n",
        ),
        (
            "ci/types.cfg",
            "[mypy]\npython_executable = ../PLACE/bin/python\n",
        ),
        (
            "ci/mypy.ini",
            "[mypy]\npython_executable = ../../PLACE/bin/python\n",
        ),
    ];
    let with_pyright = [
        (
            "pyrightconfig.json",
            "{\"venvPath\": \"../homes\", \"venv\": \"tea\", // here\n}",
        ),
        (
            "pyproject.toml",
            "[tool.pyright]\nvenvPath = \"../homes\"\nvenv = \"tea\"\n",
        ),
        (
            "pyproject.toml",
            "[tool.basedpyright]\nvenvPath = \"../homes\"\nvenv = \"tea\"\n",
        ),
    ];
    let mypy = with_mypy.iter().map(|(config, text)| {
        (
            "true mypy --config-file=ci/types.cfg && cd ci",
            config,
            text,
        )
    });
    let pyright = with_pyright
        .iter()
        .map(|(config, text)| ("true pyright", config, text));
    for (command, config, text) in mypy.chain(pyright) {
        for has_a_sign in [true, false] {
            let home = tempfile::tempdir().unwrap();
            let home = dunce::canonicalize(home.path()).unwrap();
            let root = home.join("tea");
            let environment = home.join("homes/tea");
            write(&root, "go.mod", "module tea\n");
            write(&root, config, &text.replace("PLACE", "homes/tea"));
            write(&root, "ci/a.txt", "");
            write(
                &root,
                "rasp.toml",
                &format!("[tasks.types]\nrun = \"{command}\"\ninputs = [\"go.mod\"]\n"),
            );
            git(&root, &["init", "-q", "-b", "main"]);
            let place = home.to_str().unwrap();
            let env = [("TEA_HOME", place), ("HOME", place), ("USERPROFILE", place)];
            for version in ["1.0", "2.0"] {
                installed(&environment, version);
                write(&environment, "bin/python", "python");
                if !has_a_sign {
                    std::fs::remove_file(environment.join("pyvenv.cfg")).unwrap();
                }
                for expected in [false, true] {
                    let said = run_env(&root, &["run", "types"], &env);
                    assert_eq!(
                        is_cached(&said, "types"),
                        expected,
                        "{config} {has_a_sign} {version}: {text}{said}"
                    );
                }
            }
        }
    }
}

const OF_GENERATORS: &str = "node_modules\ntools\n.next\n.svelte-kit\n.astro\n.nuxt\nmade\n";

#[cfg(unix)]
#[test]
fn a_task_that_generates_types_itself_is_kept_after_its_first_run() {
    let config = "[tasks.types]\nrun = \"sh types.sh\"\ncache = true\n";
    for (settings, made) in [
        (
            "{\"include\": [\".next/types/**/*.ts\"]}",
            ".next/types/a.ts",
        ),
        ("{\"include\": [\"src\"]}", "src/made/a.ts"),
        (
            "{\"extends\": \"./.svelte-kit/tsconfig.json\"}",
            ".svelte-kit/tsconfig.json",
        ),
        ("{}", "node_modules/.prisma/client/index.d.ts"),
    ] {
        let (dir, cached) = with_node(config);
        let root = dir.path();
        write(root, ".gitignore", OF_GENERATORS);
        write(root, "tsconfig.json", settings);
        write(root, "node_modules/@prisma/client/package.json", "{}");
        let folder = Path::new(made).parent().unwrap().display();
        write(
            root,
            "types.sh",
            &format!("mkdir -p {folder}\necho '{{}}' > {made}\nnode\n"),
        );
        let remove = || {
            let first = Path::new(made)
                .components()
                .take(2)
                .collect::<std::path::PathBuf>();
            let first = root.join(first);
            if first.is_dir() {
                std::fs::remove_dir_all(first).unwrap();
            } else {
                std::fs::remove_file(first).unwrap();
            }
        };
        assert!(!cached("types"), "{made}");
        remove();
        assert!(cached("types"), "{made}: a fresh checkout after one run");
        write(root, made, "{}\n");
        _ = cached("types");
        assert!(
            cached("types"),
            "{made}: written again with the same content"
        );
    }
}

#[test]
fn generated_types_that_move_to_another_folder_count() {
    let (dir, cached) = with_node("[tasks.types]\nrun = \"node types.js\"\ncache = true\n");
    let root = dir.path();
    write(root, ".gitignore", OF_GENERATORS);
    write(
        root,
        "tsconfig.json",
        "{\"include\": [\".next/types/**/*.ts\"]}",
    );
    write(root, ".next/types/tea/page.ts", "1\n");
    assert!(!cached("types"));
    assert!(cached("types"));
    std::fs::rename(root.join(".next/types/tea"), root.join(".next/types/pot")).unwrap();
    assert!(!cached("types"));
}

#[test]
fn types_count_when_a_shared_config_names_the_folder_of_the_project() {
    for (base, folder) in [
        ("./settings/next.json", ""),
        ("../../settings/next.json", "apps/left/"),
        ("../../settings/next.json", "apps/right/"),
    ] {
        for inputs in ["cache = true", "inputs = [\"src/**\"]"] {
            let (dir, cached) = with_node(&format!(
                "[tasks.types]\nrun = \"node types.js\"\n{inputs}\n"
            ));
            let root = dir.path();
            write(root, ".gitignore", OF_GENERATORS);
            for folder in ["apps/left/", "apps/right/", folder] {
                let extends = format!("{{\"extends\": \"{base}\"}}");
                write(root, &format!("{folder}tsconfig.json"), &extends);
            }
            write(
                root,
                "settings/next.json",
                "{\"include\": [\"${configDir}/.next/types/**/*.ts\"]}",
            );
            let types = format!("{folder}.next/types/app/page.ts");
            write(root, &types, "export type Tea = 1;\n");
            assert!(!cached("types"), "{types}, {inputs}");
            assert!(cached("types"), "{types}, {inputs}");
            write(root, &types, "export type Tea = 2;\n");
            assert!(!cached("types"), "{types}, {inputs}");
            assert!(cached("types"), "{types}, {inputs}");
        }
    }
}
