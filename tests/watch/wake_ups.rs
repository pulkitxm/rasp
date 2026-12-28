use std::io::Write as _;
use std::path::PathBuf;

use crate::until_it_reads;
use crate::watching::{Project, Watch};

const WRITES: &[&str] = &["--fix", "--fmt", "--only", "check"];

fn lock(project: &Project) -> PathBuf {
    let lock = project.path(".git/index.lock");
    std::fs::write(&lock, "").unwrap();
    lock
}

fn crate_with(source: &str) -> Project {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("src/lib.rs", source),
    ]);
    std::fs::remove_dir_all(project.path(".git")).unwrap();
    project.git(&["init", "-q"]);
    project
}

#[test]
fn a_file_saved_in_a_folder_that_was_made_again_is_fixed() {
    let project = Project::new(&[("gen/a.js", "let a;\n")]);
    let mut watch = project.watch(WRITES);
    drop(watch.next());
    std::fs::remove_dir_all(project.path("gen")).unwrap();
    std::fs::create_dir_all(project.path("gen")).unwrap();
    project.write_in_place("gen/b.js", "let  b;\n");
    until_it_reads(&project, &mut watch, "gen/b.js", "let b;\n");
}

#[test]
fn a_folder_that_takes_the_place_of_another_brings_its_own_config() {
    let project = Project::new(&[
        ("gen/a.js", "let a;\n"),
        ("gen/rasp.toml", "[files]\nexclude = [\"**\"]\n"),
        ("c.js", "let c;\n"),
    ]);
    let new = project.outside().join("new");
    std::fs::create_dir_all(&new).unwrap();
    std::fs::write(new.join("b.js"), "debugger;\n").unwrap();
    let mut watch = project.watch(&["--only", "check"]);
    drop(watch.next());
    std::fs::rename(project.path("gen"), project.outside().join("old")).unwrap();
    std::fs::rename(new, project.path("gen")).unwrap();
    drop(watch.until(|summary| summary.names("gen/b.js:1:1")));
}

#[test]
fn a_file_that_waits_is_fixed_after_the_project_root_moved() {
    let project = Project::new(&[("sub/a.js", "let a;\n"), ("sub/b.js", "let b;\n")]);
    std::fs::remove_dir_all(project.path(".git")).unwrap();
    project.git(&["init", "-q"]);
    let mut command = project.rasp(&["watch"]);
    _ = command.args(WRITES).current_dir(project.path("sub"));
    let mut watch = Watch::start(command);
    drop(watch.next());
    let lock = lock(&project);
    project.write("sub/a.js", "debugger;\nlet  a;\n");
    drop(watch.until(|summary| summary.names("a.js:1:1")));
    project.write("sub/rasp.toml", "root = true\n");
    drop(watch.until(|summary| summary.left.iter().any(|line| line.starts_with("a.js:1:1"))));
    watch.until_said("the project root is now");
    std::fs::remove_file(lock).unwrap();
    until_it_reads(&project, &mut watch, "sub/a.js", "debugger;\nlet a;\n");
    assert_eq!(project.read("sub/b.js"), "let b;\n");
}

#[test]
fn a_rust_file_is_fixed_by_every_check_once_git_is_done() {
    let source = |body: &str| format!("pub fn one() -> i32 {{\n    {body}\n}}\n");
    let project = crate_with(&source("return 1;"));
    let mut watch = project.watch(&["--fix", "--only", "check,lint"]);
    drop(watch.whole_project());
    let lock = lock(&project);
    project.write("src/lib.rs", &format!("{}\n\n\n", source("return 2;")));
    drop(watch.until(|summary| summary.has("checked 1 file")));
    std::fs::remove_file(lock).unwrap();
    until_it_reads(&project, &mut watch, "src/lib.rs", &source("2"));
}

#[test]
fn a_file_that_stays_open_is_fixed_when_it_is_closed() {
    let project = Project::new(&[("a.js", "let a;\n")]);
    let mut watch = project.watch(WRITES);
    drop(watch.next());
    let mut open = std::fs::File::create(project.path("a.js")).unwrap();
    open.write_all(b"debugger;\nlet  a;\n").unwrap();
    open.flush().unwrap();
    drop(watch.until(|summary| summary.names("a.js:1:1")));
    drop(open);
    until_it_reads(&project, &mut watch, "a.js", "debugger;\nlet a;\n");
}
