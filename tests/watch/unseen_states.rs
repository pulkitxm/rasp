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
        ("main.c", "int a;\n"),
        (".gitignore", "noise*\n"),
    ]);
    let step = steps::Step::new(&project, "");
    let mut watch = step.watch(&["--fix", "--only", "lint,deadcode"]);
    assert!(watch.whole_project().names("new/d.js:1:1"));
    step.begin();
    project.write("main.c", "int b;\n");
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

    pub(crate) const PROBE: &str = r#"for part in lib.h sub/lib.h late.h late/lib.h; do [ -e $part ] && echo ". $part" >&2; done
grep -qs found $(ls lib.h .clang-tidy sub/lib.h late.h late/lib.h ../.clang-tidy 2> /dev/null) /dev/null && echo "$PWD/main.c:1:1: warning: probe [bugprone-probe]""#;

    pub(crate) struct Step<'a> {
        project: &'a Project,
        tool: PathBuf,
    }

    impl<'a> Step<'a> {
        pub(crate) fn new(project: &'a Project, answer: &str) -> Self {
            let tool = project.outside().join("clang-tidy");
            let body = format!(
                "#!/bin/sh\ncase \"$*\" in *--version*) exit;; esac\nprintf ' \"-fdebug-compilation-dir=%s\"\\n' \"$PWD\" >&2\nprintf '#include <...> search starts here:\\nEnd of search list.\\n' >&2\ncase \"$*\" in *main.c*) ;; *) exit;; esac\nif [ -e \"$0.held\" ]; then\necho $$ > \"$0.started\"\nwhile [ -e \"$0.held\" ]; do sleep 0.01; done\nfi\nanswer=$({answer})\n: > \"$0.ended\"\nwhile [ -e \"$0.kept\" ]; do sleep 0.01; done\n[ -z \"$answer\" ] || echo \"$answer\"\n"
            );
            std::fs::write(&tool, body).unwrap();
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
            Self { project, tool }
        }

        pub(crate) fn watch(&self, args: &[&str]) -> Watch {
            self.project.watch_with(
                args,
                &[
                    ("RASP_CLANG_TIDY", &self.tool),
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
        "main.c",
        "#include \"lib.h\"\n#include \"sub/lib.h\"\n#include \"late.h\"\n#include \"late/lib.h\"\n",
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
        let text = project.read("main.c");
        project.write("main.c", &format!("{text}int a;\n"));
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
    project.write("main.c", "#include \"lib.h\"\nint c;\n");
    drop(watch.until(|summary| summary.has(&format!(" {before} remaining"))));
}

#[test]
fn a_file_that_a_linter_read_while_it_held_another_text() {
    let files = [("lib.h", "// found\n")];
    while_nobody_looks(&files, 1, "echo > lib.h", "echo '// found' > lib.h");
    let files = [("lib.h", "// quiet\n")];
    while_nobody_looks(
        &files,
        0,
        "echo '// found' > lib.h",
        "echo '// quiet' > lib.h",
    );
}

#[test]
fn a_file_that_was_gone_while_a_linter_read_it() {
    let files = [("lib.h", "// found\n")];
    while_nobody_looks(&files, 1, "rm lib.h", "echo '// found' > lib.h");
    while_nobody_looks(&files, 1, "mv lib.h ../x", "mv ../x lib.h");
}

#[test]
fn a_config_that_held_another_text_while_a_linter_read_it() {
    let files = [(".clang-tidy", "# found\n")];
    while_nobody_looks(
        &files,
        1,
        "echo > .clang-tidy",
        "echo '# found' > .clang-tidy",
    );
    let files = [
        (".clang-tidy", "# found\n"),
        (".gitignore", ".clang-tidy\n"),
    ];
    for_some_rounds(
        2,
        &files,
        1,
        "rm .clang-tidy",
        "echo '# found' > .clang-tidy",
    );
}

#[test]
fn a_config_that_was_only_there_while_a_linter_read_it() {
    while_nobody_looks(&[], 0, "echo '# found' > .clang-tidy", "rm .clang-tidy");
}

#[cfg(target_os = "linux")]
#[test]
fn a_config_above_the_project_that_held_another_text_while_a_linter_read_it() {
    let files = [("../.clang-tidy", "# found\n")];
    while_nobody_looks(
        &files,
        1,
        "echo > ../.clang-tidy",
        "echo '# found' > ../.clang-tidy",
    );
}

#[test]
fn a_file_that_came_and_went_while_the_whole_project_was_linted() {
    let project = Project::new(&[("main.c", "#include \"late.h\"\n")]);
    let step = steps::Step::new(&project, steps::PROBE);
    step.begin();
    step.keep_the_answer();
    let mut watch = step.watch(&["--only", "check,lint"]);
    step.started();
    drop(watch.next());
    project.write("late.h", "// found\n");
    drop(watch.until(|summary| summary.has("checked 1 file") || summary.has("checked 2 files")));
    step.go_on();
    step.ended();
    project.remove("late.h");
    drop(watch.until(|summary| summary.has("removed 1 file")));
    step.tell_the_answer();
    let last = watch.whole_project();
    let last = watch.quiet(SILENCE).pop().unwrap_or(last);
    assert!(last.has(" 0 remaining"), "{}", watch.seen.join("\n"));
}

#[test]
fn a_file_that_was_only_there_while_a_linter_read_it() {
    while_nobody_looks(&[], 0, "echo '// found' > late.h", "rm late.h");
}

#[test]
fn a_folder_that_was_away_while_a_linter_read_it() {
    let files = [("sub/lib.h", "// found\n")];
    while_nobody_looks(&files, 1, "mv sub ../sub", "mv ../sub sub");
}

#[test]
fn a_folder_that_was_only_there_while_a_linter_read_it() {
    let away = "mkdir late; echo '// found' > late/lib.h";
    while_nobody_looks(&[], 0, away, "rm -r late");
}

#[cfg(target_os = "linux")]
#[test]
fn a_folder_that_was_away_while_events_were_lost() {
    let files = [("sub/lib.h", "// found\n"), (".gitignore", "noise*\n")];
    let away = "for i in $(seq 9000); do echo > noise1; echo > noise2; done; mv sub ../sub";
    while_nobody_looks(&files, 1, away, "mv ../sub sub");
}

#[test]
fn a_finding_that_a_slow_linter_finds_on_another_line_is_shown_there() {
    let project = Project::new(&[("main.c", "int found;\n")]);
    let answer = "echo \"$PWD/main.c:$(grep -n found main.c | cut -d: -f1):1: warning: probe [bugprone-probe]\"";
    let step = steps::Step::new(&project, answer);
    let mut watch = step.watch(&["--only", "check,lint"]);
    assert!(watch.whole_project().names("main.c:1:1"));
    drop(watch.quiet(Duration::from_millis(500)));
    step.begin();
    project.write("main.c", "\n\nint found;\n");
    drop(watch.until(|summary| summary.has("still linting")));
    step.go_on();
    let last = watch.next();
    assert!(last.has("0 new, 0 fixed, 1 remaining"), "{last:?}");
    assert!(last.names("main.c:3:1"), "{last:?}");
}
