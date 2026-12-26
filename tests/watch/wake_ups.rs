use std::io::Write as _;
use std::path::PathBuf;

use crate::until_it_reads;
use crate::watching::Project;

const WRITES: &[&str] = &["--fix", "--fmt", "--only", "check"];

fn lock(project: &Project) -> PathBuf {
    let lock = project.path(".git/index.lock");
    std::fs::write(&lock, "").unwrap();
    lock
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
