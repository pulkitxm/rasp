use std::time::Duration;

use crate::watching::Project;

const SILENCE: Duration = Duration::from_secs(2);

#[cfg(feature = "js")]
#[test]
fn a_file_that_was_gone_while_unused_code_was_looked_for_keeps_its_finding() {
    let unused = "export const d = 1;\n";
    let project = Project::new(&[
        ("package.json", "{ \"name\": \"p\", \"main\": \"a.js\" }\n"),
        ("a.js", "export const a = 1;\n"),
        ("new/d.js", unused),
        ("run.sh", "echo 1\n"),
        (".gitignore", "noise*\n"),
    ]);
    let step = steps::Step::new(&project, "echo '{\"comments\":[]}'");
    let mut watch = step.watch(&["--fix", "--only", "lint,deadcode"]);
    assert!(watch.whole_project().names("new/d.js:1:1"));
    step.begin();
    project.write("run.sh", "echo 2\n");
    step.started();
    std::thread::scope(|scope| {
        let burst = scope.spawn(|| {
            for round in 0..70 {
                for file in 0..5 {
                    project.write_in_place(&format!("noise{file}"), &format!("{round}\n"));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        std::thread::sleep(Duration::from_millis(100));
        project.remove("new/d.js");
        step.go_on();
        std::thread::sleep(Duration::from_millis(500));
        project.write("new/d.js", unused);
        burst.join().unwrap();
    });
    if let Some(last) = watch.quiet(SILENCE).pop() {
        assert!(last.has(" 1 remaining"), "{}", watch.seen.join("\n"));
    }
}

pub(crate) mod steps {
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use crate::running::runs;
    use crate::watching::{Project, Watch};

    pub(crate) const PROBE: &str = "grep -qs found lib.sh .shellcheckrc sub/lib.sh late.sh late/lib.sh ../.shellcheckrc && echo '{\"comments\":[{\"file\":\"main.sh\",\"line\":1,\"endLine\":1,\"column\":1,\"endColumn\":2,\"level\":\"error\",\"code\":1,\"message\":\"probe\",\"fix\":null}]}' || echo '{\"comments\":[]}'";

    pub(crate) struct Step<'a> {
        project: &'a Project,
        tool: PathBuf,
    }

    impl<'a> Step<'a> {
        pub(crate) fn new(project: &'a Project, answer: &str) -> Self {
            let tool = project.outside().join("shellcheck");
            let body = format!(
                "#!/bin/sh\ncase \"$*\" in *--version*) echo 'version: 0.11.0'; exit;; esac\nif [ -e \"$0.held\" ]; then\necho $$ > \"$0.started\"\nwhile [ -e \"$0.held\" ]; do sleep 0.01; done\nfi\nanswer=$({answer})\n: > \"$0.ended\"\nwhile [ -e \"$0.kept\" ]; do sleep 0.01; done\necho \"$answer\"\n"
            );
            std::fs::write(&tool, body).unwrap();
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
            Self { project, tool }
        }

        pub(crate) fn watch(&self, args: &[&str]) -> Watch {
            self.project.watch_with(
                args,
                &[
                    ("RASP_SHELLCHECK", &self.tool),
                    ("RASP_NO_CACHE", Path::new("1")),
                ],
            )
        }

        fn mark(&self, name: &str) -> PathBuf {
            self.tool.with_extension(name)
        }

        fn reached(&self, name: &str) {
            let end = Instant::now() + Duration::from_secs(60);
            while !self.mark(name).exists() {
                assert!(Instant::now() < end, "the linter never {name}");
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        pub(crate) fn begin(&self) {
            drop(std::fs::remove_file(self.mark("started")));
            std::fs::write(self.mark("held"), "").unwrap();
        }

        pub(crate) fn started(&self) {
            self.reached("started");
        }

        fn waiting(&self) -> Option<String> {
            let pid = std::fs::read_to_string(self.mark("started")).ok()?;
            runs(&pid, &[self.tool.to_str()?]).then_some(pid)
        }

        pub(crate) fn stop_while_it_waits(&self, watch: &Watch) {
            let end = Instant::now() + Duration::from_secs(60);
            loop {
                assert!(Instant::now() < end, "no linter went on waiting");
                let waiting = self.waiting();
                std::thread::sleep(Duration::from_millis(400));
                if waiting.is_none() || self.waiting() != waiting {
                    continue;
                }
                watch.signal("STOP");
                std::thread::sleep(Duration::from_millis(50));
                if self.waiting() == waiting {
                    return;
                }
                watch.signal("CONT");
            }
        }

        pub(crate) fn go_on(&self) {
            drop(std::fs::remove_file(self.mark("ended")));
            std::fs::remove_file(self.mark("held")).unwrap();
        }

        pub(crate) fn keep_the_answer(&self) {
            std::fs::write(self.mark("kept"), "").unwrap();
        }

        pub(crate) fn tell_the_answer(&self) {
            std::fs::remove_file(self.mark("kept")).unwrap();
        }

        pub(crate) fn ended(&self) {
            self.reached("ended");
        }
    }
}

fn while_nobody_looks(files: &[(&str, &str)], before: usize, away: &str, back: &str) {
    for_some_rounds(1, files, before, away, back);
}

fn for_some_rounds(rounds: usize, files: &[(&str, &str)], before: usize, away: &str, back: &str) {
    let project = Project::new(files);
    project.write(
        "main.sh",
        ". ./lib.sh ./sub/lib.sh ./late.sh ./late/lib.sh\n",
    );
    let step = steps::Step::new(&project, steps::PROBE);
    let mut watch = step.watch(&["--only", "lint"]);
    let whole = watch.whole_project();
    assert!(whole.has(&format!(" {before} remaining")), "{whole:?}");
    drop(watch.quiet(Duration::from_millis(500)));
    let run = |script: &str| {
        let status = std::process::Command::new("sh")
            .args(["-ec", script])
            .current_dir(&project.root)
            .status()
            .unwrap();
        assert!(status.success(), "{script}");
    };
    for _ in 0..rounds {
        step.begin();
        let text = project.read("main.sh");
        project.write("main.sh", &format!("{text}echo\n"));
        step.started();
        step.stop_while_it_waits(&watch);
        run(away);
        step.go_on();
        step.ended();
        run(back);
        std::thread::sleep(Duration::from_millis(100));
        watch.signal("CONT");
        let last = watch.quiet(Duration::from_secs(3)).pop();
        let shown = watch.seen.join("\n");
        assert!(
            last.is_none_or(|last| last.has(&format!(" {before} remaining"))),
            "{away}\n{shown}"
        );
    }
    project.write("main.sh", "echo 3\n");
    drop(watch.until(|summary| summary.has(&format!(" {before} remaining"))));
}

#[test]
fn a_file_that_a_linter_read_while_it_held_another_text() {
    let files = [("lib.sh", "found\n")];
    while_nobody_looks(&files, 1, "echo > lib.sh", "echo found > lib.sh");
    let files = [("lib.sh", "echo\n")];
    while_nobody_looks(&files, 0, "echo found > lib.sh", "echo echo > lib.sh");
}

#[test]
fn a_file_that_was_gone_while_a_linter_read_it() {
    let files = [("lib.sh", "found\n")];
    while_nobody_looks(&files, 1, "rm lib.sh", "echo found > lib.sh");
    while_nobody_looks(&files, 1, "mv lib.sh ../x", "mv ../x lib.sh");
}

#[test]
fn a_config_that_held_another_text_while_a_linter_read_it() {
    let files = [(".shellcheckrc", "found\n")];
    while_nobody_looks(
        &files,
        1,
        "echo > .shellcheckrc",
        "echo found > .shellcheckrc",
    );
    let files = [
        (".shellcheckrc", "found\n"),
        (".gitignore", ".shellcheckrc\n"),
    ];
    for_some_rounds(
        2,
        &files,
        1,
        "rm .shellcheckrc",
        "echo found > .shellcheckrc",
    );
}

#[test]
fn a_config_that_was_only_there_while_a_linter_read_it() {
    while_nobody_looks(&[], 0, "echo found > .shellcheckrc", "rm .shellcheckrc");
}

#[cfg(target_os = "linux")]
#[test]
fn a_config_above_the_project_that_held_another_text_while_a_linter_read_it() {
    let files = [("../.shellcheckrc", "found\n")];
    while_nobody_looks(
        &files,
        1,
        "echo > ../.shellcheckrc",
        "echo found > ../.shellcheckrc",
    );
}

#[test]
fn a_file_that_came_and_went_while_the_whole_project_was_linted() {
    let project = Project::new(&[("main.sh", ". ./late.sh\n")]);
    let step = steps::Step::new(&project, steps::PROBE);
    step.begin();
    step.keep_the_answer();
    let mut watch = step.watch(&["--only", "check,lint"]);
    step.started();
    drop(watch.next());
    project.write("late.sh", "found\n");
    drop(watch.until(|summary| summary.has("checked 1 file") || summary.has("checked 2 files")));
    step.go_on();
    step.ended();
    project.remove("late.sh");
    drop(watch.until(|summary| summary.has("removed 1 file")));
    step.tell_the_answer();
    let last = watch.whole_project();
    let last = watch.quiet(SILENCE).pop().unwrap_or(last);
    assert!(last.has(" 0 remaining"), "{}", watch.seen.join("\n"));
}

#[test]
fn a_file_that_was_only_there_while_a_linter_read_it() {
    while_nobody_looks(&[], 0, "echo found > late.sh", "rm late.sh");
}

#[test]
fn a_folder_that_was_away_while_a_linter_read_it() {
    let files = [("sub/lib.sh", "found\n")];
    while_nobody_looks(&files, 1, "mv sub ../sub", "mv ../sub sub");
}

#[test]
fn a_folder_that_was_only_there_while_a_linter_read_it() {
    let away = "mkdir late; echo found > late/lib.sh";
    while_nobody_looks(&[], 0, away, "rm -r late");
}

#[cfg(target_os = "linux")]
#[test]
fn a_folder_that_was_away_while_events_were_lost() {
    let files = [("sub/lib.sh", "found\n"), (".gitignore", "noise*\n")];
    let away = "for i in $(seq 9000); do echo > noise1; echo > noise2; done; mv sub ../sub";
    while_nobody_looks(&files, 1, away, "mv ../sub sub");
}

#[test]
fn a_finding_that_a_slow_linter_finds_on_another_line_is_shown_there() {
    let project = Project::new(&[("main.sh", "found\n")]);
    let answer = "line=$(grep -n found main.sh | cut -d: -f1); echo '{\"comments\":[{\"file\":\"main.sh\",\"line\":'$line',\"endLine\":'$line',\"column\":1,\"endColumn\":2,\"level\":\"error\",\"code\":1,\"message\":\"probe\",\"fix\":null}]}'";
    let step = steps::Step::new(&project, answer);
    let mut watch = step.watch(&["--only", "check,lint"]);
    assert!(watch.whole_project().names("main.sh:1:1"));
    drop(watch.quiet(Duration::from_millis(500)));
    step.begin();
    project.write("main.sh", "echo\necho\nfound\n");
    drop(watch.until(|summary| summary.has("still linting")));
    step.go_on();
    let last = watch.next();
    assert!(last.has("0 new, 0 fixed, 1 remaining"), "{last:?}");
    assert!(last.names("main.sh:3:1"), "{last:?}");
}
