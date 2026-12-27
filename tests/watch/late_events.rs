use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::watching::{Project, Summary, Watch};

const PAST_THE_DEBOUNCE: Duration = Duration::from_millis(100);
const UNUSED: &str = "import os\n\nx = 1\n";

fn while_it_sleeps(watch: &Watch, happens: impl FnOnce()) {
    watch.signal("STOP");
    happens();
    std::thread::sleep(PAST_THE_DEBOUNCE);
    watch.signal("CONT");
}

fn wait_for(path: &Path) {
    let end = Instant::now() + Duration::from_secs(30);
    while !path.exists() {
        assert!(Instant::now() < end, "{} never came", path.display());
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn saves_removals_and_renames_that_come_all_at_once_end_in_what_is_there() {
    let project = Project::new(&[
        ("a.js", "debugger;\n"),
        ("b.js", "debugger;\n"),
        ("sub/c.js", "debugger;\n"),
        ("sub/d.js", "export const d = 1;\n"),
    ]);
    let mut watch = project.watch(&["--only", "check"]);
    drop(watch.next());
    while_it_sleeps(&watch, || {
        project.rename("sub", "other");
        project.rename("a.js", "z.js");
        project.write("a.js", "export const a = 1;\n");
        project.remove("b.js");
        project.write("b.js", "debugger;\n");
        project.write("sub/c.js", "export const c = 1;\n");
        project.remove("other/d.js");
        project.write("new/e.js", "debugger;\n");
    });
    let there = ["b.js:1:1", "z.js:1:1", "new/e.js:1:1", "other/c.js:1:1"];
    let end = watch.until(|summary| {
        summary.has(" 4 remaining") && there.iter().all(|name| summary.names(name))
    });
    assert!(!end.names("sub/c.js"), "{end:?}");
}

#[test]
fn a_file_that_only_moved_is_never_fixed() {
    let project = Project::new(&[("a.py", UNUSED), ("sub/b.py", UNUSED), ("c.py", "x = 1\n")]);
    let mut watch = project.watch(&["--only", "check,lint", "--fix"]);
    drop(watch.whole_project());
    while_it_sleeps(&watch, || {
        project.rename("a.py", "z.py");
        project.rename("sub", "other");
        project.write("c.py", UNUSED);
    });
    drop(watch.until(|summary| {
        summary.has(" 2 remaining") && summary.names("z.py:1") && summary.names("other/b.py:1")
    }));
    drop(watch.quiet(Duration::from_secs(1)));
    assert_eq!(project.read("c.py"), "\nx = 1\n");
    assert_eq!(project.read("z.py"), UNUSED);
    assert_eq!(project.read("other/b.py"), UNUSED);
}

#[test]
fn a_folder_that_was_away_during_a_run_is_checked_again() {
    let project = Project::new(&[("a.sh", "echo 1\n"), ("sub/b.sh", "echo 2\n")]);
    let tool = project.outside().join("shellcheck");
    let at = |name: &str| project.outside().join(name);
    let finding = r#"{"file":"sub/b.sh","line":1,"endLine":1,"column":1,"endColumn":2,"level":"warning","code":2034,"message":"still there","fix":null}"#;
    let script = format!(
        r#"#!/bin/sh
here="$(dirname "$0")"
if [ -e .shellcheckrc ] && mkdir "$here/began" 2>/dev/null; then
    while [ ! -e "$here/away" ]; do sleep 0.02; done
fi
case "$*" in
*sub/b.sh*) ;;
*)
    echo '{{"comments":[]}}'
    exit 0
    ;;
esac
if [ -e sub/b.sh ]; then
    echo '{{"comments":[{finding}]}}'
    exit 1
fi
echo '{{"comments":[]}}'
echo 'sub/b.sh: openBinaryFile: does not exist' >&2
mkdir "$here/missed" 2>/dev/null
exit 2
"#
    );
    std::fs::write(&tool, script).unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut watch = project.watch_with(&["--only", "lint"], &[("RASP_SHELLCHECK", &tool)]);
    let first = watch.whole_project();
    assert!(first.names("still there"), "{first:?}");
    project.write(".shellcheckrc", "disable=SC2086\n");
    wait_for(&at("began"));
    while_it_sleeps(&watch, || {
        project.rename("sub", "other");
        std::fs::write(at("away"), "").unwrap();
        wait_for(&at("missed"));
        std::thread::sleep(PAST_THE_DEBOUNCE);
        project.rename("other", "sub");
    });
    let is_settled =
        |summary: &Summary| summary.has(" 1 remaining") && !summary.has("not finished");
    let last = watch.quiet(Duration::from_secs(2)).pop().unwrap();
    if !is_settled(&last) {
        drop(watch.until(is_settled));
    }
    project.write("a.sh", "echo 3\n");
    let end = watch.until(|summary| summary.has(" remaining"));
    assert!(end.names("still there"), "{end:?}");
    assert!(!end.has("not finished"), "{end:?}");
}
