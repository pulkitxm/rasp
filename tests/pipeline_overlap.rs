#![cfg(unix)]

use std::path::Path;
use std::process::Command;

const TYPES: &str = r#"
[tasks.types]
run = "mkdir -p dist/types && cp types.in dist/types/index"
inputs = ["types.in"]
outputs = ["dist/types/**"]
"#;

const BUILD: &str = r#"
[tasks.build]
run = "mkdir -p dist && cp build.in dist/app"
inputs = ["build.in"]
outputs = ["dist/**"]
"#;

fn output(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR")
        .output()
        .unwrap();
    let said =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), said)
}

fn rasp(dir: &Path, args: &[&str]) -> String {
    let (passed, said) = output(dir, args);
    assert!(passed, "rasp {args:?}: {said}");
    said
}

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

fn project(config: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for name in ["types.in", "build.in"] {
        write(dir.path(), name, "one");
    }
    write(dir.path(), "rasp.toml", config);
    dir
}

fn monorepo(packages: &[&str], config: &str) -> tempfile::TempDir {
    let dir = project(config);
    write(
        dir.path(),
        "package.json",
        r#"{"name":"mono","private":true,"workspaces":["packages/**"]}"#,
    );
    for package in packages {
        let name = package.rsplit('/').next().unwrap();
        let manifest = format!(r#"{{"name":"{name}"}}"#);
        write(dir.path(), &format!("{package}/package.json"), &manifest);
    }
    dir
}

fn state(dir: &Path, target: &str, id: &str) -> String {
    let plan = rasp(dir, &["plan", target]);
    let mut lines = plan.lines().map(str::split_whitespace);
    lines
        .find_map(|mut line| (line.next() == Some(id)).then(|| line.next().unwrap().to_owned()))
        .unwrap_or_else(|| panic!("no {id} in {plan}"))
}

#[track_caller]
fn assert_refused(dir: &Path, task: &str, file: &str, other: &str) -> String {
    for _ in 0..2 {
        let said = rasp(dir, &["run", task]);
        let why = format!(
            "! {task} is not cached: its output {file} also matches the `outputs` of {other}; "
        );
        assert_eq!(said.matches(&why).count(), 1, "{why}\n{said}");
        assert!(!said.contains(&format!("{task} cached")), "{said}");
        assert_eq!(state(dir, task, task), "run", "{task}");
    }
    rasp(dir, &["run", task])
}

#[track_caller]
fn assert_cached(dir: &Path, tasks: &[&str]) {
    for task in tasks {
        let said = rasp(dir, &["run", task]);
        assert!(!said.contains("is not cached"), "{said}");
    }
    for task in tasks {
        let said = rasp(dir, &["run", task]);
        assert!(said.contains(&format!("{task} cached")), "{task}: {said}");
        assert!(!said.contains("is not cached"), "{said}");
        assert_eq!(state(dir, task, task), "cached", "{task}");
    }
}

#[test]
fn the_old_files_of_another_task_are_not_put_back() {
    let dir = project(&format!("{TYPES}{BUILD}"));
    let dir = dir.path();
    for task in ["types", "build"] {
        drop(rasp(dir, &["run", task]));
    }
    write(dir, "types.in", "two");
    drop(rasp(dir, &["run", "types"]));
    let said = rasp(dir, &["run", "build"]);
    assert_eq!(read(dir, "dist/types/index"), "two", "{said}");
    assert!(!said.contains("build cached"), "{said}");
}

#[test]
fn both_tasks_say_which_file_and_what_to_do() {
    let dir = project(&format!("{TYPES}{BUILD}"));
    let types = assert_refused(dir.path(), "types", "dist/types/index", "build");
    let build = assert_refused(dir.path(), "build", "dist/types/index", "types");
    for said in [types, build] {
        assert!(
            said.contains("name one of them in the `deps` of the other"),
            "{said}"
        );
    }
}

#[test]
fn an_older_result_for_the_same_files_is_forgotten() {
    let dir = project(&format!("{TYPES}{BUILD}"));
    let dir = dir.path();
    let first = rasp(dir, &["run", "build"]);
    assert!(!first.contains("is not cached"), "{first}");
    assert_eq!(state(dir, "build", "build"), "cached");
    drop(rasp(dir, &["run", "types"]));
    let forced = rasp(dir, &["run", "build", "--force"]);
    assert!(forced.contains("build is not cached"), "{forced}");
    assert_eq!(state(dir, "build", "build"), "run");
    let kept = std::fs::read_dir(dir.join(".rasp/cache/outputs")).unwrap();
    assert_eq!(kept.count(), 0);
}

#[test]
fn a_result_from_before_the_other_task_was_added_is_not_put_back() {
    let dir = project(BUILD);
    let dir = dir.path();
    write(dir, "dist/types/index", "zero");
    drop(rasp(dir, &["run", "build"]));
    assert_eq!(state(dir, "build", "build"), "cached");
    write(dir, "rasp.toml", &format!("{TYPES}{BUILD}"));
    drop(rasp(dir, &["run", "types"]));
    assert_eq!(read(dir, "dist/types/index"), "one");
    assert_eq!(state(dir, "build", "build"), "run");
    let said = rasp(dir, &["run", "build"]);
    assert!(said.contains("build is not cached"), "{said}");
    assert_eq!(read(dir, "dist/types/index"), "one", "{said}");
}

#[test]
fn a_task_that_needs_the_other_is_cached() {
    let direct = format!("{TYPES}{BUILD}deps = [\"types\"]\n");
    let middle = "[tasks.middle]\nrun = \"true\"\ninputs = [\"types.in\"]\ndeps = [\"types\"]\n";
    let through = format!("{TYPES}{BUILD}deps = [\"middle\"]\n{middle}");
    for config in [direct, through] {
        let dir = project(&config);
        assert_cached(dir.path(), &["build", "types"]);
        write(dir.path(), "types.in", "two");
        let said = rasp(dir.path(), &["run", "build"]);
        assert!(!said.contains("build cached"), "{said}");
        assert_eq!(read(dir.path(), "dist/types/index"), "two");
    }
}

#[test]
fn a_task_after_one_that_is_not_cached_runs_as_well() {
    let pack = r#"
[tasks.pack]
run = "cat dist/types/index > packed"
cache = true
deps = ["build"]
outputs = ["packed"]
"#;
    let dir = project(&format!("{TYPES}{BUILD}{pack}"));
    let dir = dir.path();
    for text in ["one", "two"] {
        write(dir, "types.in", text);
        for task in ["types", "pack"] {
            drop(rasp(dir, &["run", task]));
        }
        assert_eq!(read(dir, "packed"), text);
    }
}

#[test]
fn files_that_are_left_out_or_lie_beside_do_not_count() {
    let without = BUILD.replace("\"dist/**\"", "\"dist/**\", \"!dist/types/**\"");
    let beside = BUILD.replace("\"dist/**\"", "\"dist/app*\"");
    for build in [without, beside] {
        let dir = project(&format!("{TYPES}{build}"));
        assert_cached(dir.path(), &["types", "build"]);
    }
}

#[test]
fn a_task_that_cannot_run_or_is_not_cached_breaks_nothing() {
    let broken = r#"
[tasks.nowhere]
run = "true"
workspaces = true
outputs = ["dist/**"]

[tasks.ring]
run = "true"
deps = ["around"]
outputs = ["dist/**"]

[tasks.around]
run = "true"
deps = ["ring"]

[tasks.unknown]
run = "true"
deps = ["nothing"]
outputs = ["dist/**"]
"#;
    let dir = project(&format!("{broken}{TYPES}"));
    assert_cached(dir.path(), &["types"]);
    let dir = project(&format!("{broken}{TYPES}{BUILD}cache = false\n"));
    drop(assert_refused(
        dir.path(),
        "types",
        "dist/types/index",
        "build",
    ));
}

#[test]
fn a_link_and_an_empty_folder_count_as_outputs() {
    for (make, file) in [
        ("ln -s ../types.in dist/types/link", "dist/types/link"),
        ("mkdir -p dist/types/empty", "dist/types/empty"),
    ] {
        let types = TYPES.replace(
            "cp types.in dist/types/index",
            &format!("rm -rf dist/types/* && {make}"),
        );
        let dir = project(&format!("{types}{BUILD}"));
        drop(assert_refused(dir.path(), "types", file, "build"));
    }
}

#[test]
fn a_task_of_the_root_and_one_of_a_package_may_write_the_same_file() {
    let config = r#"
[tasks.all]
run = "mkdir -p packages/web/dist && cp build.in packages/web/dist/all"
inputs = ["build.in"]
outputs = ["packages/*/dist/**"]

[tasks.own]
run = "mkdir -p dist && cp package.json dist/own"
inputs = ["package.json"]
outputs = ["dist/**"]
workspaces = true

[tasks.other]
run = "mkdir -p other && cp package.json other/own"
inputs = ["package.json"]
outputs = ["other/**"]
workspaces = true
"#;
    let dir = monorepo(&["packages/web", "packages/api"], config);
    drop(assert_refused(
        dir.path(),
        "all",
        "packages/web/dist/all",
        "own#web",
    ));
    drop(assert_refused(dir.path(), "own#web", "dist/all", "all"));
    drop(assert_refused(dir.path(), "own#api", "dist/own", "all"));
    assert_cached(dir.path(), &["other#web", "other#api"]);
    let related = config.replace(
        "inputs = [\"build.in\"]",
        "inputs = [\"build.in\"]\ndeps = [\"own\"]",
    );
    write(dir.path(), "rasp.toml", &related);
    assert_cached(dir.path(), &["all", "own#web", "own#api"]);
}

#[test]
fn one_task_in_a_package_inside_another_counts_as_two() {
    let config = r#"
[tasks.make]
run = "mkdir -p dist && cp package.json dist/own"
inputs = ["package.json"]
outputs = ["**/dist/**"]
workspaces = true
"#;
    let dir = monorepo(&["packages/web", "packages/web/inner"], config);
    assert_cached(dir.path(), &["make#web"]);
    let said = assert_refused(dir.path(), "make#inner", "dist/own", "make#web");
    assert!(said.contains("a pattern that starts with `!`"), "{said}");
    write(
        dir.path(),
        "rasp.toml",
        &config.replace("\"**/dist/**\"", "\"**/dist/**\", \"!inner/**\""),
    );
    assert_cached(dir.path(), &["make#web", "make#inner"]);
}

#[test]
fn folders_are_compared_by_where_they_lie() {
    let inside = |cwd: &str| {
        let types = TYPES
            .replace("dist/types", "types")
            .replace("types.in types", "../types.in types");
        format!("{types}cwd = \"{cwd}\"\n{BUILD}").replace("\"types.in\"", "\"../types.in\"")
    };
    for cwd in ["dist", "src/../dist", "link"] {
        let dir = project(&inside(cwd));
        for folder in ["src", "dist"] {
            std::fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        std::os::unix::fs::symlink("dist", dir.path().join("link")).unwrap();
        drop(assert_refused(dir.path(), "types", "types/index", "build"));
        drop(assert_refused(
            dir.path(),
            "build",
            "dist/types/index",
            "types",
        ));
    }
}

#[test]
fn outputs_above_a_folder_or_with_a_full_path_count_too() {
    for (outputs, is_shared) in [
        ("\"../dist/**\"", true),
        ("\"../dist/**\", \"!../dist/types/**\"", false),
        ("\"../other/**\"", false),
        ("\"<root>/dist/**\"", true),
        ("\"<root>/other/**\"", false),
    ] {
        let dir = project("");
        let root = dir.path().canonicalize().unwrap();
        let outputs = outputs.replace("<root>", root.to_str().unwrap());
        let above =
            format!("[tasks.above]\nrun = \"true\"\ncwd = \"src\"\noutputs = [{outputs}]\n");
        write(dir.path(), "src/a", "");
        write(dir.path(), "rasp.toml", &format!("{above}{TYPES}"));
        if is_shared {
            drop(assert_refused(
                dir.path(),
                "types",
                "dist/types/index",
                "above",
            ));
        } else {
            assert_cached(dir.path(), &["types"]);
        }
    }
}
