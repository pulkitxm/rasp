use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::unseen_states::steps;
use crate::watching::{Project, Watch};

const NEEDLESS: &str = "pub fn one() -> i32 {\n    return 1;\n}\n";
const FINE: &str = "pub fn one() -> i32 {\n    1\n}\n";

fn crate_of_two(first: &str, second: &str) -> Project {
    Project::new(&[
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("src/lib.rs", "pub mod a;\npub mod b;\n"),
        ("src/a.rs", first),
        ("src/b.rs", second),
    ])
}

struct Held {
    cargo: PathBuf,
}

impl Held {
    fn new(project: &Project) -> Self {
        let cargo = project.outside().join("held-cargo");
        let body = "#!/bin/sh\ncase \"$*\" in *clippy*) ;; *) exec cargo \"$@\";; esac\nout=$(mktemp \"$0.XXXXXX\")\ncargo \"$@\" > \"$out\"\ncode=$?\n: > \"$0.answered\"\nwhile [ -e \"$0.held\" ]; do sleep 0.01; done\ncat \"$out\"\nexit $code\n";
        std::fs::write(&cargo, body).unwrap();
        std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
        let held = Self { cargo };
        std::fs::write(held.mark("held"), "").unwrap();
        held
    }

    fn mark(&self, name: &str) -> PathBuf {
        self.cargo.with_extension(name)
    }

    fn watch(&self, project: &Project) -> Watch {
        let env = [
            ("RASP_CARGO", self.cargo.as_path()),
            ("RASP_NO_CACHE", Path::new("1")),
        ];
        let watch = project.watch_with(&["--only", "lint"], &env);
        let end = Instant::now() + Duration::from_secs(60);
        while !self.mark("answered").exists() {
            assert!(Instant::now() < end, "clippy never answered");
            std::thread::sleep(Duration::from_millis(5));
        }
        watch
    }

    fn go_on(&self) {
        std::fs::remove_file(self.mark("held")).unwrap();
    }
}

fn until_the_events_are_read(project: &Project, watch: &mut Watch) {
    project.write("notes.md", "# read\n");
    drop(watch.next());
}

#[test]
fn a_folder_that_is_told_late_does_not_hide_what_the_first_look_found() {
    let project = crate_of_two(NEEDLESS, NEEDLESS);
    let held = Held::new(&project);
    let mut watch = held.watch(&project);
    project.rename("src", "moved");
    project.rename("moved", "src");
    until_the_events_are_read(&project, &mut watch);
    held.go_on();
    let first = watch.whole_project();
    let said = watch.seen.join("\n");
    assert!(first.has(" 2 remaining"), "{first:?}\n{said}");
}

#[test]
fn a_file_that_is_saved_during_the_first_look_is_checked_before_it_ends() {
    let project = crate_of_two(FINE, NEEDLESS);
    let held = Held::new(&project);
    let mut watch = held.watch(&project);
    project.write("src/a.rs", NEEDLESS);
    drop(watch.next());
    held.go_on();
    let known = cfg!(target_os = "linux").then(|| watch.next());
    let first = watch.whole_project();
    let said = watch.seen.join("\n");
    if let Some(known) = known {
        assert!(known.names("src/b.rs:2:5"), "{known:?}\n{said}");
        assert!(known.has(" 1 remaining"), "{known:?}\n{said}");
        assert!(known.has("still linting"), "{known:?}\n{said}");
    }
    assert!(first.has(" 2 remaining"), "{first:?}\n{said}");
}

#[test]
fn a_header_that_is_saved_while_the_first_look_waits_is_checked_before_it_ends() {
    let project = Project::new(&[("main.c", "#include \"lib.h\"\n"), ("lib.h", "// quiet\n")]);
    let step = steps::Step::new(&project, steps::PROBE);
    step.begin();
    step.keep_the_answer();
    let mut watch = step.watch(&["--only", "check,lint"]);
    step.started();
    drop(watch.next());
    step.go_on();
    step.ended();
    project.write("lib.h", "// found\n");
    drop(watch.next());
    step.tell_the_answer();
    let first = watch.whole_project();
    let said = watch.seen.join("\n");
    assert!(first.has(" 1 remaining"), "{first:?}\n{said}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_file_that_is_made_just_before_the_first_look_is_not_left_out_of_it() {
    use std::io::{BufRead as _, BufReader, Write as _};

    let project = Project::new(&[("a.js", "export const a = 1;\n")]);
    let (lines, mut full) = std::io::pipe().unwrap();
    let out = full.try_clone().unwrap();
    let filler = std::thread::spawn(move || full.write_all("\n".repeat(1 << 17).as_bytes()));
    let mut watch = project
        .rasp(&["watch", "--only", "check"])
        .stdin(std::process::Stdio::null())
        .stdout(out)
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(1));
    project.write("new.js", "debugger;\n");
    std::thread::sleep(Duration::from_millis(100));
    let first = BufReader::new(lines)
        .lines()
        .map_while(Result::ok)
        .find(|line| {
            line.contains("remaining \u{b7} checked") || line.contains(") \u{b7} checked")
        });
    watch.kill().unwrap();
    drop(watch.wait());
    drop(filler.join().unwrap());
    let first = first.unwrap();
    assert!(first.contains(" 1 remaining"), "{first}");
}
