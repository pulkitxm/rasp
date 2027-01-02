#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR")
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

fn project(script: &str, outputs: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a"), "one").unwrap();
    std::fs::write(
        dir.path().join("rasp.toml"),
        format!("[tasks.make]\nrun = '{script}'\ninputs = [\"a\"]\noutputs = [\"{outputs}\"]\n"),
    )
    .unwrap();
    dir
}

fn cached_after(dir: &Path, change: impl FnOnce()) {
    let first = run(dir, &["run", "make"]);
    assert!(!first.contains("make cached"), "{first}");
    change();
    let second = run(dir, &["run", "make"]);
    assert!(second.contains("make cached"), "{second}");
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn a_program_from_the_cache_can_still_be_run() {
    let dir = project(
        "mkdir -p dist && echo hi > dist/cli && chmod 755 dist/cli",
        "dist/**",
    );
    let cli = dir.path().join("dist/cli");
    cached_after(dir.path(), || {
        std::fs::remove_dir_all(dir.path().join("dist")).unwrap();
    });
    assert_eq!(mode(&cli), 0o755, "written anew");
    std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o644)).unwrap();
    let again = run(dir.path(), &["run", "make"]);
    assert!(again.contains("make cached"), "{again}");
    assert_eq!(mode(&cli), 0o755, "with the same content");
}

#[test]
fn links_and_empty_folders_come_back_as_they_were() {
    let dir = project(
        "mkdir -p dist/real dist/empty && echo hi > dist/real/a && ln -s real dist/folder && ln -s real/a dist/file && ln -s gone dist/dangling",
        "dist/**",
    );
    let dist = dir.path().join("dist");
    cached_after(dir.path(), || std::fs::remove_dir_all(&dist).unwrap());
    let leads_to = |name: &str| std::fs::read_link(dist.join(name)).unwrap();
    assert_eq!(leads_to("folder"), Path::new("real"), "folder");
    assert_eq!(leads_to("file"), Path::new("real/a"), "file");
    assert_eq!(leads_to("dangling"), Path::new("gone"), "dangling");
    assert_eq!(
        std::fs::read_to_string(dist.join("folder/a")).unwrap(),
        "hi\n",
        "through the link"
    );
    assert!(dist.join("empty").is_dir(), "an empty folder");
}

#[test]
fn an_output_named_with_a_slash_or_a_star_comes_back() {
    for outputs in ["dist", "dist/", "./dist/", "d*t", "**/deep"] {
        let dir = project("mkdir -p dist/deep && echo hi > dist/deep/a", outputs);
        cached_after(dir.path(), || {
            std::fs::remove_dir_all(dir.path().join("dist")).unwrap();
        });
        assert!(dir.path().join("dist/deep/a").is_file(), "{outputs}");
    }
}

fn runs_again_after(dir: &Path, name: &str, target: &str) {
    let first = run(dir, &["run", "make"]);
    assert!(!first.contains("make cached"), "{first}");
    let path = dir.join(name);
    if path.is_dir() {
        std::fs::remove_dir_all(&path).unwrap();
    } else {
        std::fs::remove_file(&path).unwrap();
    }
    std::os::unix::fs::symlink(target, &path).unwrap();
    let second = run(dir, &["run", "make"]);
    assert!(!second.contains("make cached"), "{second}");
    let reason = format!("{name} is a link now, so the stored result is not put back");
    assert!(second.contains(&reason), "{second}");
}

#[test]
fn a_result_from_the_cache_is_never_written_through_a_link() {
    for (name, target) in [
        ("dist/app", "../src/app"),
        ("dist/lib", "../src"),
        ("dist/empty", "../src"),
        ("dist/links", "../src"),
        ("dist", "src"),
    ] {
        let dir = project(
            "rm -rf dist && mkdir -p dist/lib dist/empty dist/links && echo new > dist/app && echo new > dist/lib/app && ln -s ../app dist/links/to",
            "dist/**",
        );
        let (src, dist) = (dir.path().join("src"), dir.path().join("dist"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("app"), "old\n").unwrap();
        std::fs::set_permissions(src.join("app"), std::fs::Permissions::from_mode(0o600)).unwrap();
        runs_again_after(dir.path(), name, target);
        let found: Vec<_> = std::fs::read_dir(&src)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(found, ["app"], "{name}");
        let kept = std::fs::read_to_string(src.join("app")).unwrap();
        assert_eq!(kept, "old\n", "{name}");
        assert_eq!(mode(&src.join("app")), 0o600, "{name}");
        for file in ["app", "lib/app", "links/to"] {
            let made = std::fs::read_to_string(dist.join(file)).unwrap();
            assert_eq!(made, "new\n", "{name}: {file}");
        }
        let third = run(dir.path(), &["run", "make"]);
        assert!(third.contains("make cached"), "{name}: {third}");
    }
}

#[test]
fn a_link_made_on_purpose_stays_where_it_is() {
    let dir = project("mkdir -p dist && echo new > dist/app", "dist/**");
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("kept"), "mine").unwrap();
    runs_again_after(dir.path(), "dist", other.path().to_str().unwrap());
    let leads_to = std::fs::read_link(dir.path().join("dist")).unwrap();
    assert_eq!(leads_to, other.path());
    for (name, text) in [("kept", "mine"), ("app", "new\n")] {
        let found = std::fs::read_to_string(other.path().join(name)).unwrap();
        assert_eq!(found, text, "{name}");
    }
    let third = run(dir.path(), &["run", "make"]);
    assert!(!third.contains("make cached"), "{third}");
    assert!(
        third.contains("dist is a link, and rasp does not store"),
        "{third}"
    );
    std::fs::remove_file(dir.path().join("dist")).unwrap();
    cached_after(dir.path(), || {
        std::fs::remove_dir_all(dir.path().join("dist")).unwrap();
    });
    let app = std::fs::read_to_string(dir.path().join("dist/app")).unwrap();
    assert_eq!(app, "new\n");
}

#[test]
fn a_changed_file_that_git_sees_is_not_overwritten() {
    let dir = project("cp a src/made", "src/**");
    let (hand, made) = (dir.path().join("src/hand"), dir.path().join("src/made"));
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(&hand, "first").unwrap();
    cached_after(dir.path(), || std::fs::remove_file(&made).unwrap());
    assert_eq!(std::fs::read_to_string(&made).unwrap(), "one");
    std::fs::write(&hand, "edited").unwrap();
    let after = run(dir.path(), &["run", "make"]);
    assert!(!after.contains("make cached"), "{after}");
    assert!(
        after.contains("src/hand has changed and git does not ignore it"),
        "{after}"
    );
    assert_eq!(std::fs::read_to_string(&hand).unwrap(), "edited");
    let again = run(dir.path(), &["run", "make"]);
    assert!(again.contains("make cached"), "{again}");
    assert_eq!(std::fs::read_to_string(&hand).unwrap(), "edited");
}

#[test]
fn an_older_result_still_comes_back_over_files_that_git_ignores() {
    let dir = project("mkdir -p dist && cp a dist/app", "dist/**");
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join(".gitignore"), "dist/\n").unwrap();
    for (text, is_cached) in [("one", false), ("two", false), ("one", true), ("two", true)] {
        std::fs::write(dir.path().join("a"), text).unwrap();
        let shown = run(dir.path(), &["run", "make"]);
        assert_eq!(shown.contains("make cached"), is_cached, "{shown}");
        let app = std::fs::read_to_string(dir.path().join("dist/app")).unwrap();
        assert_eq!(app, text, "{shown}");
    }
}

#[test]
fn new_files_stay_when_a_result_comes_back() {
    let dir = project("mkdir -p src && cp a src/made", "src/**");
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let new = dir.path().join("src/deep/new");
    cached_after(dir.path(), || {
        std::fs::remove_file(dir.path().join("src/made")).unwrap();
        std::fs::create_dir_all(dir.path().join("src/deep")).unwrap();
        std::fs::write(&new, "mine").unwrap();
    });
    assert!(dir.path().join("src/made").is_file());
    assert_eq!(std::fs::read_to_string(&new).unwrap(), "mine");
}

#[test]
fn another_branch_with_its_generated_files_is_still_cached() {
    let dir = project("mkdir -p src && cp a src/made", "src/**");
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (text, is_cached) in [("one", false), ("two", false), ("one", true), ("two", true)] {
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        for name in ["a", "src/made"] {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        let shown = run(dir.path(), &["run", "make"]);
        assert_eq!(shown.contains("make cached"), is_cached, "{shown}");
    }
}

fn with_git(dir: &Path, ignored: &str) {
    let out = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir)
        .output();
    assert!(out.unwrap().status.success());
    std::fs::write(dir.join(".gitignore"), ignored).unwrap();
}

fn text(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn an_edit_stays_when_another_input_goes_back() {
    let dir = project("cp a src/made", "src/**");
    let dir = dir.path();
    write(dir, "src/hand", "first");
    for (input, hand) in [("one", "first"), ("two", "second"), ("one", "second")] {
        write(dir, "a", input);
        write(dir, "src/hand", hand);
        let shown = run(dir, &["run", "make"]);
        assert!(!shown.contains("make cached"), "{shown}");
        assert_eq!(text(dir, "src/hand"), hand, "{shown}");
        assert_eq!(text(dir, "src/made"), input, "{shown}");
    }
}

#[test]
fn an_edit_during_the_run_is_not_taken_for_a_result() {
    let dir = project("sh make.sh", "src/**");
    let dir = dir.path();
    write(
        dir,
        "make.sh",
        "cp a src/made\nif [ -e edit ]; then cp edit src/hand; rm edit; fi\n",
    );
    write(dir, "src/hand", "first");
    drop(run(dir, &["run", "make"]));
    write(dir, "edit", "second");
    write(dir, "a", "two");
    drop(run(dir, &["run", "make"]));
    assert_eq!(text(dir, "src/hand"), "second");
    write(dir, "a", "one");
    let shown = run(dir, &["run", "make"]);
    assert!(!shown.contains("make cached"), "{shown}");
    assert!(shown.contains("src/hand has changed"), "{shown}");
    assert_eq!(text(dir, "src/hand"), "second", "{shown}");
}

fn two_tasks_on_one_file(outputs_of_the_second: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let config = format!(
        "[tasks.gen]\nrun = \"mkdir -p src/gen && cp a src/gen/x\"\ninputs = [\"a\"]\noutputs = [\"src/gen/**\"]\n\n[tasks.fmt]\nrun = \"tr a-z A-Z < src/gen/x > new && mv new src/gen/x\"\ndeps = [\"gen\"]\ninputs = [\"rasp.toml\"]\n{outputs_of_the_second}\n"
    );
    write(dir.path(), "rasp.toml", &config);
    write(dir.path(), "a", "one");
    dir
}

#[test]
fn a_file_that_two_tasks_write_is_cached_for_both() {
    for is_checked_in in [false, true] {
        let dir = two_tasks_on_one_file("outputs = [\"src/gen/**\"]");
        let dir = dir.path();
        if is_checked_in {
            with_git(dir, "");
            write(dir, "src/gen/x", "ONE");
        }
        drop(run(dir, &["run", "fmt"]));
        if is_checked_in {
            drop(run(dir, &["run", "fmt"]));
        }
        for _ in 0..3 {
            let shown = run(dir, &["run", "fmt"]);
            assert!(shown.contains("gen cached"), "{is_checked_in}: {shown}");
            assert!(shown.contains("fmt cached"), "{is_checked_in}: {shown}");
            assert_eq!(text(dir, "src/gen/x"), "ONE", "{shown}");
        }
    }
}

#[test]
fn a_task_that_writes_over_a_result_without_saying_so_makes_it_run_again_only_once() {
    let dir = two_tasks_on_one_file("cache = false");
    let dir = dir.path();
    drop(run(dir, &["run", "fmt"]));
    let second = run(dir, &["run", "fmt"]);
    assert!(second.contains("src/gen/x has changed"), "{second}");
    for _ in 0..3 {
        let shown = run(dir, &["run", "fmt"]);
        assert!(shown.contains("gen cached"), "{shown}");
        assert_eq!(text(dir, "src/gen/x"), "ONE", "{shown}");
    }
}

#[test]
fn a_generated_file_that_is_checked_in_is_cached_after_each_switch() {
    let dir = project("mkdir -p src/gen && cp a src/gen/made", "src/gen/**");
    let dir = dir.path();
    with_git(dir, ".rasp/\n");
    let switch = |to: &str| {
        for name in ["a", "src/gen/made"] {
            write(dir, name, to);
        }
    };
    for to in ["one", "two"] {
        switch(to);
        let shown = run(dir, &["run", "make"]);
        assert!(!shown.contains("make cached"), "{shown}");
    }
    for to in ["one", "two", "one", "two"] {
        switch(to);
        let shown = run(dir, &["run", "make"]);
        assert!(shown.contains("make cached"), "{to}: {shown}");
        write(dir, "a", if to == "one" { "two" } else { "one" });
        let shown = run(dir, &["run", "make"]);
        assert!(
            shown.contains("make cached"),
            "only the input, {to}: {shown}"
        );
    }
}

#[test]
fn a_real_file_in_the_place_of_a_stored_link_stays() {
    for ignored in ["", "dist/\n"] {
        let dir = project(
            "mkdir -p dist && cp a dist/app && ln -sf app dist/to",
            "dist/**",
        );
        let dir = dir.path();
        with_git(dir, ignored);
        write(dir, "make.sh", "");
        drop(run(dir, &["run", "make"]));
        std::fs::remove_file(dir.join("dist/to")).unwrap();
        write(dir, "dist/to", "mine");
        let plan = run(dir, &["plan", "make"]);
        assert!(plan.contains("0 cached"), "{plan}");
        assert!(plan.contains("dist/to has changed"), "{plan}");
        assert_eq!(text(dir, "dist/to"), "mine", "{plan}");
        let shown = run(dir, &["run", "make"]);
        assert!(!shown.contains("make cached"), "{shown}");
        assert!(shown.contains("dist/to has changed"), "{shown}");
    }
}

#[test]
fn a_link_that_a_task_made_gives_way_to_the_link_of_another_result() {
    let dir = project(
        "mkdir -p dist && rm -f dist/to && ln -s $(cat a) dist/to",
        "dist/**",
    );
    let dir = dir.path();
    for (input, is_cached) in [("one", false), ("two", false), ("one", true), ("two", true)] {
        write(dir, "a", input);
        let shown = run(dir, &["run", "make"]);
        assert_eq!(shown.contains("make cached"), is_cached, "{shown}");
        let leads_to = std::fs::read_link(dir.join("dist/to")).unwrap();
        assert_eq!(leads_to, Path::new(input), "{shown}");
    }
}

#[test]
fn a_file_that_a_person_made_a_program_stays_one() {
    let dir = project("cp a src/made", "src/**");
    let dir = dir.path();
    with_git(dir, "");
    write(dir, "src/hand", "#!/bin/sh\n");
    drop(run(dir, &["run", "make"]));
    for name in ["src/hand", "src/made"] {
        let path = dir.join(name);
        for mode_now in [0o755, 0o644] {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode_now)).unwrap();
            let shown = run(dir, &["run", "make"]);
            if mode_now == 0o755 || name == "src/hand" {
                assert!(!shown.contains("make cached"), "{name}: {shown}");
                assert!(shown.contains(&format!("{name} has changed")), "{shown}");
                assert_eq!(mode(&path), mode_now, "{name}: {shown}");
            }
            let again = run(dir, &["run", "make"]);
            assert!(again.contains("make cached"), "{name}: {again}");
        }
    }
}

#[test]
fn what_git_ignores_in_any_way_is_put_back_and_nothing_else() {
    for (ignored, cwd, is_cached) in [
        ("dist/\n", "", true),
        ("app/\n", "app", true),
        ("/app/dist/app\n", "app", true),
        ("dist/*\n!dist/app\n", "", false),
        ("other/\n", "app", false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        with_git(root, ignored);
        let config = format!(
            "[tasks.make]\nrun = \"mkdir -p dist && cp a dist/app\"\ncwd = \"./{cwd}\"\ninputs = [\"a\"]\noutputs = [\"dist/**\"]\n"
        );
        write(root, "rasp.toml", &config);
        let folder = root.join(cwd);
        write(&folder, "a", "one");
        drop(run(root, &["run", "make"]));
        write(&folder, "dist/app", "by hand");
        let plan = run(root, &["plan", "make"]);
        let shown = run(root, &["run", "make"]);
        assert_eq!(
            shown.contains("make cached"),
            is_cached,
            "{ignored}: {shown}"
        );
        assert_eq!(plan.contains("1 cached"), is_cached, "{ignored}: {plan}");
        assert_eq!(text(&folder, "dist/app"), "one");
    }
}

#[test]
fn a_tracked_file_in_an_ignored_folder_is_not_overwritten() {
    let dir = project("mkdir -p dist && cp a dist/app", "dist/**");
    let dir = dir.path();
    with_git(dir, "dist/\n");
    write(dir, "dist/hand", "first");
    let added = Command::new("git")
        .args(["add", "-f", "dist/hand"])
        .current_dir(dir)
        .output();
    assert!(added.unwrap().status.success());
    drop(run(dir, &["run", "make"]));
    write(dir, "dist/hand", "second");
    let shown = run(dir, &["run", "make"]);
    assert!(shown.contains("dist/hand has changed"), "{shown}");
    assert_eq!(text(dir, "dist/hand"), "second");
}

#[test]
fn nothing_is_put_back_when_one_file_cannot_be() {
    let dir = project("mkdir -p src && cp a src/made && cp a src/more", "src/**");
    let dir = dir.path();
    with_git(dir, "");
    write(dir, "z", "1");
    write(dir, "src/z", "first");
    drop(run(dir, &["run", "make"]));
    std::fs::remove_file(dir.join("src/made")).unwrap();
    write(dir, "src/z", "second");
    let plan = run(dir, &["plan", "make"]);
    assert!(plan.contains("src/z has changed"), "{plan}");
    assert!(plan.contains("1 would run"), "{plan}");
    assert!(!dir.join("src/made").exists(), "{plan}");
    write(dir, "rasp.toml", &(text(dir, "rasp.toml") + "\n"));
    drop(run(dir, &["run", "make"]));
    std::fs::remove_file(dir.join("src/made")).unwrap();
    std::fs::create_dir_all(dir.join("src/made")).unwrap();
    let shown = run(dir, &["run", "make"]);
    assert!(shown.contains("src/made is in the way"), "{shown}");
}

#[test]
fn a_name_that_cannot_come_back_is_not_stored() {
    let dir = project("sh make.sh", "dist/**");
    let dir = dir.path();
    write(dir, "make.sh", "mkdir -p dist && cp a 'dist/var\\x2dlib'\n");
    for _ in 0..2 {
        let shown = run(dir, &["run", "make"]);
        assert!(
            shown.contains("holds a backslash or is not UTF-8"),
            "{shown}"
        );
        assert!(!shown.contains("make cached"), "{shown}");
    }
    let plan = run(dir, &["plan", "make"]);
    assert!(plan.contains("1 would run"), "{plan}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_name_that_is_not_text_is_not_stored() {
    use std::os::unix::ffi::OsStrExt as _;
    let bad = std::ffi::OsStr::from_bytes(b"caf\xe9");
    for is_link in [false, true] {
        let dir = project("true", "dist/**");
        let dist = dir.path().join("dist");
        std::fs::create_dir_all(&dist).unwrap();
        if is_link {
            std::os::unix::fs::symlink(bad, dist.join("link")).unwrap();
        } else {
            std::fs::write(dist.join(bad), "x").unwrap();
        }
        for _ in 0..2 {
            let shown = run(dir.path(), &["run", "make"]);
            assert!(shown.contains("not UTF-8"), "{shown}");
            assert!(!shown.contains("make cached"), "{shown}");
        }
    }
}

#[test]
fn outputs_behind_a_link_are_not_stored() {
    let script = "mkdir -p elsewhere packages/a && ln -sfn $PWD/elsewhere packages/a/dist && ln -sfn elsewhere dist && echo hi > dist/app";
    for (outputs, is_stored) in [
        ("dist/**", false),
        ("dist", false),
        ("./dist/", false),
        ("dist/app", false),
        ("d*t", false),
        ("packages/*/dist/**", false),
        ("packages/*/dist/*.js", false),
        ("packages/*/dist", false),
        ("**/dist/**", false),
        ("packages/**", true),
        ("dist\", \"elsewhere/**", true),
        ("elsewhere/**", true),
    ] {
        let dir = project(script, outputs);
        let dir = dir.path();
        drop(run(dir, &["run", "make"]));
        let shown = run(dir, &["run", "make"]);
        assert_eq!(
            shown.contains("make cached"),
            is_stored,
            "{outputs}: {shown}"
        );
        let why = "is a link, and rasp does not store what lies behind it";
        assert_eq!(shown.contains(why), !is_stored, "{outputs}: {shown}");
    }
}

#[test]
fn a_file_that_inputs_and_outputs_name_is_pointed_out() {
    for (config, is_named) in [
        ("inputs = [\"a\", \"src/**\"]\noutputs = [\"src/**\"]", true),
        (
            "inputs = [\"a\", \"src/hand\"]\noutputs = [\"src/**\"]",
            true,
        ),
        (
            "inputs = [\"a\", \"src/**\"]\noutputs = [\"src/made\"]",
            false,
        ),
        ("inputs = [\"a\"]\noutputs = [\"src/**\"]", false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        with_git(dir, "");
        write(dir, "a", "one");
        write(dir, "src/hand", "first");
        write(dir, "src/made", "one");
        let config = format!("[tasks.make]\nrun = \"cp a src/made\"\n{config}\n");
        write(dir, "rasp.toml", &config);
        let named = "make: `outputs` covers src/hand, which `inputs` names as well";
        for command in ["run", "plan", "run"] {
            let shown = run(dir, &[command, "make"]);
            assert_eq!(shown.contains(named), is_named, "{config}: {shown}");
            assert_eq!(
                shown.contains("as well; leave"),
                is_named,
                "{config}: {shown}"
            );
        }
    }
}

#[test]
fn a_file_that_inputs_name_counts_below_the_outputs_as_well() {
    for inputs in ["inputs = [\"a\", \"src/**\"]", "cache = true"] {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        with_git(dir, "");
        write(dir, "a", "one");
        write(dir, "src/hand", "first");
        let config = format!(
            "[tasks.make]\nrun = \"cat src/h* > src/made\"\n{inputs}\noutputs = [\"src/**\"]\n"
        );
        write(dir, "rasp.toml", &config);
        let runs_once = |why: &str, made: &str| {
            let plan = run(dir, &["plan", "make"]);
            assert!(plan.contains(why) && plan.contains("1 would run"), "{plan}");
            let shown = run(dir, &["run", "make"]);
            assert!(shown.contains(why), "{shown}");
            assert!(!shown.contains("make cached"), "{shown}");
            assert_eq!(text(dir, "src/made"), made, "{shown}");
            let again = run(dir, &["run", "make"]);
            assert!(again.contains("make cached"), "{again}");
            assert_eq!(text(dir, "src/made"), made, "{again}");
        };
        drop(run(dir, &["run", "make"]));
        write(dir, "src/hand", "second");
        runs_once("src/hand has changed", "second");
        write(dir, "src/hut", "+new");
        runs_once("src/hut is new", "second+new");
        std::fs::remove_file(dir.join("src/hut")).unwrap();
        runs_once("src/hut is gone", "second");
        std::fs::remove_file(dir.join("src/made")).unwrap();
        let back = run(dir, &["run", "make"]);
        assert!(back.contains("make cached"), "{back}");
        assert_eq!(text(dir, "src/made"), "second", "{back}");
    }
}

#[test]
fn a_task_that_follows_runs_again_when_a_file_in_the_result_before_it_changed() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    with_git(dir, "");
    write(dir, "a", "one");
    write(dir, "src/hand", "first");
    write(
        dir,
        "rasp.toml",
        "[tasks.gen]\nrun = \"cp src/hand src/made\"\ninputs = [\"a\"]\noutputs = [\"src/**\"]\n\n[tasks.pack]\nrun = \"mkdir -p dist && cat src/made > dist/pack\"\ndeps = [\"gen\"]\ninputs = [\"a\"]\noutputs = [\"dist/**\"]\n",
    );
    for hand in ["first", "second", "first", "third"] {
        write(dir, "src/hand", hand);
        let plan = run(dir, &["plan", "pack"]);
        assert!(plan.contains("2 would run"), "{hand}: {plan}");
        drop(run(dir, &["run", "pack"]));
        assert_eq!(text(dir, "dist/pack"), hand);
        let again = run(dir, &["run", "pack"]);
        assert!(again.contains("(2 cached)"), "{hand}: {again}");
        let plan = run(dir, &["plan", "pack"]);
        assert!(plan.contains("2 cached"), "{hand}: {plan}");
    }
}
