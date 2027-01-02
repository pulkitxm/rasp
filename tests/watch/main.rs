#[cfg(unix)]
mod first_look;
#[cfg(unix)]
mod late_events;
mod random;
#[cfg(unix)]
#[path = "../support/running.rs"]
mod running;
#[cfg(unix)]
#[path = "../support/signals.rs"]
mod signals;
#[cfg(unix)]
mod unix;
#[cfg(unix)]
mod unseen_states;
mod wake_ups;
mod watching;

use std::time::Duration;

use watching::Project;

const CHECK: &[&str] = &["--only", "check"];
const SILENCE: Duration = Duration::from_secs(2);

fn ready(project: &Project, args: &[&str]) -> watching::Watch {
    let mut watch = project.watch(args);
    drop(watch.next());
    watch
}

#[test]
fn every_kind_of_change_gets_its_summary() {
    let project = Project::new(&[("a.js", "export const a = 1;\n"), ("b.js", "debugger;\n")]);
    let mut watch = project.watch(CHECK);
    let first = watch.next();
    assert!(first.has("! 1 remaining"), "{first:?}");
    assert!(first.names("b.js:1:1 warn"), "{first:?}");

    project.write("a.js", "export const a = 1;\ndebugger;\n");
    let edited = watch.next();
    assert!(edited.has("1 new, 0 fixed, 2 remaining"), "{edited:?}");
    assert!(edited.new.iter().any(|new| new.starts_with("a.js:2:1")));

    project.write("a.js", "const moved = 0;\n\ndebugger;\nexport { moved };\n");
    let moved = watch.next();
    assert!(moved.has("0 new, 0 fixed, 2 remaining"), "{moved:?}");
    assert!(moved.names("a.js:3:1"), "{moved:?}");

    project.write("a.js", "export const a = 1;\n");
    let fixed = watch.next();
    assert!(fixed.has("0 new, 1 fixed, 1 remaining"), "{fixed:?}");

    project.write("deep/er/né w.js", "debugger;\r\n");
    let created = watch.next();
    assert!(created.has("1 new, 0 fixed, 2 remaining"), "{created:?}");
    assert!(created.names("deep/er/né w.js:1:1"), "{created:?}");

    project.write("deep/er/second.js", "debugger;\n");
    let second = watch.next();
    assert!(second.has("1 new, 0 fixed, 3 remaining"), "{second:?}");
    project.remove("deep/er/second.js");
    let gone = watch.next();
    assert!(gone.has("0 new, 1 fixed, 2 remaining"), "{gone:?}");

    project.rename("b.js", "c.js");
    let renamed = watch.next();
    assert!(renamed.has("0 new, 0 fixed, 2 remaining"), "{renamed:?}");
    assert!(renamed.names("c.js:1:1"), "{renamed:?}");
    assert!(!renamed.names("b.js:1:1"), "{renamed:?}");

    project.rename("deep", "moved");
    let folder =
        watch.until(|summary| summary.has(" 2 remaining") && summary.names("moved/er/né w.js"));
    assert!(!folder.names("deep/er"), "{folder:?}");

    std::fs::remove_dir_all(project.path("moved")).unwrap();
    let gone = watch.until(|summary| summary.has(" 1 remaining"));
    assert!(gone.has("0 new, 1 fixed"), "{gone:?}");
}

#[test]
fn a_changed_config_checks_every_file_it_governs() {
    let project = Project::new(&[("a.js", "debugger;\n"), ("in/b.js", "debugger;\n")]);
    let mut watch = ready(&project, CHECK);

    project.write("rasp.toml", "[rules]\ndebug-leftovers = \"off\"\n");
    let off = watch.until(|summary| summary.has(" 0 remaining"));
    assert_eq!(off.fixed.len(), 2, "{off:?}");

    project.write("rasp.toml", "[rules]\ndebug-leftovers = \"error\"\n");
    let on = watch.until(|summary| summary.has(" 2 remaining"));
    assert!(on.has("(2 errors and 0 warnings)"), "{on:?}");

    project.write("rasp.toml", "[rules\n");
    let broken = watch.until(|summary| summary.has("not finished"));
    assert!(!broken.errors.is_empty(), "{broken:?}");
    assert!(broken.has("0 fixed, 2 remaining"), "{broken:?}");
    let still = watch.quiet(SILENCE);
    assert!(
        still
            .iter()
            .all(|summary| summary.has("0 fixed, 2 remaining")),
        "{still:?}"
    );
    assert!(broken.line.starts_with('✗'), "{broken:?}");

    project.write("rasp.toml", "[files]\nexclude = [\"in/**\"]\n");
    let excluded =
        watch.until(|summary| !summary.has("not finished") && summary.has(" 1 remaining"));
    assert!(!excluded.names("in/b.js"), "{excluded:?}");

    project.remove("rasp.toml");
    let back = watch.until(|summary| summary.has(" 2 remaining"));
    assert!(back.names("in/b.js"), "{back:?}");
}

#[test]
fn a_changed_linter_config_checks_the_files_it_governs() {
    let project = Project::new(&[
        ("a.py", "import os\n"),
        ("sub/b.py", "import os\n"),
        ("c.js", "export const c = 1;\n"),
    ]);
    let mut watch = project.watch(&["--only", "lint"]);
    let first = watch.next();
    assert!(first.has("2 remaining"), "{first:?}");

    project.write("sub/ruff.toml", "lint.ignore = [\"F401\"]\n");
    let off = watch.until(|summary| summary.has(" 1 remaining"));
    assert_eq!(off.fixed.len(), 1, "{off:?}");
    assert!(off.names("a.py"), "{off:?}");

    project.remove("sub/ruff.toml");
    let on = watch.until(|summary| summary.has(" 2 remaining"));
    assert_eq!(on.new.len(), 1, "{on:?}");
}

#[test]
#[cfg(feature = "sql")]
fn sql_is_linted_again_when_the_project_changes_its_dialect() {
    let schema = |provider: &str| format!("datasource db {{\n  provider = \"{provider}\"\n}}\n");
    let project = Project::new(&[
        ("prisma/schema.prisma", &schema("mysql")),
        (
            "prisma/migrations/one/migration.sql",
            "ALTER TABLE `t` MODIFY COLUMN `a` int NOT NULL;\n",
        ),
    ]);
    let mut watch = project.watch(&["--only", "lint"]);
    let first = watch.whole_project();
    assert!(first.has(" 0 remaining"), "{first:?}");

    project.write("prisma/schema.prisma", &schema("postgresql"));
    let unread = watch.until(|summary| summary.has("not finished"));
    let is_named = |error: &String| error.contains("parsed as postgres");
    assert!(unread.errors.iter().any(is_named), "{unread:?}");

    project.write("prisma/schema.prisma", &schema("mysql"));
    let read =
        |summary: &watching::Summary| summary.has("depend on it") && !summary.has("not finished");
    drop(watch.until(read));
}

#[test]
fn a_changed_module_looks_for_unused_code_again() {
    let project = Project::new(&[
        ("package.json", "{ \"name\": \"p\", \"main\": \"a.js\" }\n"),
        ("a.js", "import { b } from './b.js';\nconsole.log(b);\n"),
        ("b.js", "export const b = 1;\n"),
    ]);
    let mut watch = project.watch(&["--only", "deadcode"]);
    let first = watch.next();
    assert!(first.has("✓ 0 remaining"), "{first:?}");

    project.write("a.js", "console.log(1);\n");
    let unused = watch.until(|summary| summary.has("1 new"));
    assert!(unused.names("b.js"), "{unused:?}");

    project.write("a.js", "import { b } from './b.js';\nconsole.log(b);\n");
    let used = watch.until(|summary| summary.has("1 fixed"));
    assert!(used.has(" 0 remaining"), "{used:?}");
}

#[test]
fn ignored_files_are_never_checked() {
    let project = Project::new(&[
        ("a.js", "export const a = 1;\n"),
        (".gitignore", "out/\n*.gen.js\n"),
        ("out/old.js", "debugger;\n"),
        ("late.js", "debugger;\n"),
    ]);
    let mut watch = project.watch(CHECK);
    let first = watch.next();
    assert!(first.has("1 remaining"), "{first:?}");

    project.write("out/new.js", "debugger;\n");
    project.write("b.gen.js", "debugger;\n");
    project.write("node_modules/x/index.js", "debugger;\n");
    project.write(".git/hook.js", "debugger;\n");
    let nothing = watch.quiet(SILENCE);
    assert!(nothing.is_empty(), "{nothing:?}");

    project.write(".gitignore", "out/\nlate.js\n");
    let summary = watch.until(|summary| !summary.names("late.js"));
    assert!(summary.names("b.gen.js"), "{summary:?}");
    assert!(summary.has(" 1 remaining"), "{summary:?}");

    project.write(".git/info/exclude", "b.gen.js\n");
    let summary = watch.until(|summary| summary.has(" 0 remaining"));
    assert!(summary.has("1 fixed"), "{summary:?}");
}

#[test]
fn only_the_named_paths_are_watched() {
    let project = Project::new(&[("in/a.js", "debugger;\n"), ("out/b.js", "debugger;\n")]);
    let mut watch = project.watch(&["in", "--only", "check,lint"]);
    let first = watch.next();
    assert!(first.names("in/a.js"), "{first:?}");
    assert!(!first.names("out/b.js"), "{first:?}");
    drop(watch.whole_project());
    project.write("out/c.js", "debugger;\n");
    let nothing = watch.quiet(SILENCE);
    assert!(nothing.is_empty(), "{nothing:?}");
    project.write("in/a.js", "export const a = 1;\n");
    let fixed = watch.until(|summary| summary.has(" 0 remaining"));
    assert!(fixed.has("0 new"), "{fixed:?}");
}

#[test]
fn a_save_that_changes_nothing_is_not_a_run() {
    let project = Project::new(&[("a.js", "debugger;\n")]);
    let mut watch = ready(&project, CHECK);
    project.write("a.js", "\ndebugger;\n");
    drop(watch.next());
    project.write("a.js", "\ndebugger;\n");
    let nothing = watch.quiet(SILENCE);
    assert!(nothing.is_empty(), "{nothing:?}");
    project.write("b.js", "debugger;\n");
    let next = watch.next();
    assert!(next.names("b.js:1:1"), "{next:?}");
    assert!(next.has("1 new, 0 fixed, 2 remaining"), "{next:?}");
}

#[test]
fn fixes_and_formatting_do_not_start_another_run() {
    let project = Project::new(&[
        ("a.js", "export const a = 1;\n"),
        ("untouched.js", "export   const b=1\n"),
        ("b.py", "x = 1\n"),
    ]);
    let mut watch = project.watch(&["--fix", "--fmt"]);
    drop(watch.whole_project());

    project.write("a.js", "var a   = 'x'  \r\nexport {a}   \n\n\n\n");
    project.write("b.py", "import os\nx   =  1   \n");
    let formatted = "var a = \"x\";\nexport { a };\n";
    let files = [("a.js", formatted), ("b.py", "x = 1\n")];
    for (name, wanted) in files {
        until_it_reads(&project, &mut watch, name, wanted);
    }
    watch.pass_over_what_came();
    let already_at_work = ["a run", "a job"].len();
    let caused_by_the_last_writes = files.len() * ["a run", "a job"].len();
    let most = already_at_work + caused_by_the_last_writes;
    let is_over = watch.is_quiet_after(most, SILENCE * 2);
    assert!(is_over, "{}", watch.seen.join("\n"));
    let last = watch.seen.last().unwrap();
    assert!(
        last.contains(" 0 new") && last.contains(" 1 remaining"),
        "{last}"
    );
    assert_eq!(project.read("a.js"), formatted);
    assert_eq!(project.read("b.py"), "x = 1\n");
    assert_eq!(project.read("untouched.js"), "export   const b=1\n");
    assert!(
        project
            .rasp(&["fmt", "--check", "a.js", "b.py"])
            .status()
            .unwrap()
            .success()
    );

    let nothing = watch.quiet(SILENCE);
    assert!(nothing.is_empty(), "{nothing:?}");

    project.write("b.py", "import os\nx = 1\n");
    let again = watch.next();
    assert!(again.has("checked 1 file"), "{again:?}");
    until_it_reads(&project, &mut watch, "b.py", "x = 1\n");
    drop(watch.quiet(SILENCE));
    assert_eq!(project.read("b.py"), "x = 1\n");
}

#[test]
fn files_that_a_config_above_excludes_are_not_rewritten() {
    let project = Project::new(&[
        ("ruff.toml", "extend-exclude = [\"kept\"]\n"),
        ("kept/ruff.toml", "line-length = 80\n"),
        ("kept/a.py", "x = 1\n"),
        ("b.py", "x = 1\n"),
    ]);
    let mut watch = project.watch(&["--fix", "--fmt", "--only", "check,lint"]);
    drop(watch.whole_project());
    let messy = "import os\nx   =  1\n";
    project.write("kept/a.py", messy);
    project.write("b.py", messy);
    let summaries = after_it_reads(&project, &mut watch, &[("b.py", "x = 1\n")]);
    assert!(!summaries.is_empty());
    assert!(!watch.seen.concat().contains("kept/a.py"), "{summaries:?}");
    assert_eq!(project.read("b.py"), "x = 1\n");
    assert_eq!(project.read("kept/a.py"), messy);
}

#[test]
fn a_file_that_cannot_be_formatted_is_left_alone_and_named() {
    let project = Project::new(&[("a.js", "export const a = 1;\n")]);
    let mut watch = project.watch(&["--fix", "--fmt", "--only", "check"]);
    drop(watch.next());
    let broken = "export const = ;;; (\n";
    project.write("a.js", broken);
    drop(watch.until(|summary| summary.errors.iter().any(|error| error.contains("a.js"))));
    assert_eq!(project.read("a.js"), broken);
    let nothing = watch.quiet(SILENCE);
    assert!(nothing.is_empty(), "{nothing:?}");
}

#[test]
fn a_file_that_a_fix_must_leave_alone_is_not_rewritten() {
    let sums = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08  kept.js\n";
    let project = Project::new(&[
        ("SHA256SUMS", sums),
        ("kept.js", "export const a = 1;\n"),
        ("free.js", "export const b = 1;\n"),
    ]);
    let mut watch = project.watch(&["--fix", "--fmt", "--only", "check,lint"]);
    drop(watch.whole_project());
    let messy = "export   const a=1  \n\n\n";
    project.write("kept.js", messy);
    project.write("free.js", messy);
    let free = [("free.js", "export const a = 1;\n")];
    let summaries = after_it_reads(&project, &mut watch, &free);
    watch.until_said("not changed");
    assert_eq!(project.read("kept.js"), messy, "{summaries:?}");
    assert_eq!(project.read("free.js"), "export const a = 1;\n");
    let seen = watch.seen.concat();
    assert!(
        seen.contains("not changed") && seen.contains("kept.js"),
        "{seen}"
    );
}

#[test]
fn java_and_kotlin_are_fixed_and_checked_after_every_save() {
    let sums = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08  kept.kt\n";
    let project = Project::new(&[
        ("SHA256SUMS", sums),
        ("kept.kt", "val a = 1\n"),
        ("free.kt", "val b = 1\n"),
        ("Free.java", "class Free {}\n"),
    ]);
    let mut watch = project.watch(&["--fix", "--fmt", "--only", "check,lint"]);
    drop(watch.whole_project());
    let messy = "val c=1\n";
    project.write("kept.kt", messy);
    project.write("free.kt", messy);
    project.write("Free.java", "class Free {int a=1;}\n");
    until_it_reads(&project, &mut watch, "free.kt", "val c = 1\n");
    let formatted = "class Free {\n  int a = 1;\n}\n";
    until_it_reads(&project, &mut watch, "Free.java", formatted);
    watch.until_said("ktlint/standard/op-spacing");
    let summaries = watch.quiet(SILENCE);
    assert_eq!(project.read("kept.kt"), messy, "{summaries:?}");
    assert_eq!(project.read("free.kt"), "val c = 1\n", "{summaries:?}");
    assert_eq!(project.read("Free.java"), formatted);
    let seen = watch.seen.concat();
    assert!(
        seen.contains("ktlint/standard/op-spacing") && seen.contains("kept.kt"),
        "{seen}"
    );
}

#[test]
fn a_changed_list_of_checksums_checks_the_files_it_names() {
    let digest = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    let project = Project::new(&[
        ("SHA256SUMS", &format!("{digest}  other.txt\n")),
        ("a.txt", "trailing  \n"),
    ]);
    let mut watch = ready(&project, CHECK);
    project.write("SHA256SUMS", &format!("{digest}  a.txt\n"));
    watch.until_said("not fixed: a file listed in a checksum file");
}

#[test]
fn a_burst_of_writes_is_one_or_two_runs() {
    let project = Project::new(&[("a.js", "export const a = 1;\n")]);
    let mut watch = ready(&project, CHECK);
    for index in 0..500 {
        project.write_in_place(&format!("gen/{}/f{index}.js", index % 7), "debugger;\n");
    }
    let last = watch.until(|summary| summary.has(" 500 remaining"));
    let runs = 1 + watch
        .seen
        .iter()
        .filter(|line| line.contains(" new, "))
        .count();
    assert!(runs <= 3, "{} runs, {last:?}", runs - 1);
    let nothing = watch.quiet(SILENCE);
    assert!(nothing.is_empty(), "{nothing:?}");
}

#[test]
fn a_steady_stream_of_writes_is_a_few_runs() {
    let project = Project::new(&[("a.js", "export const a = 1;\n")]);
    let mut watch = ready(&project, CHECK);
    for index in 0..100 {
        project.write(&format!("gen/f{index}.js"), "debugger;\n");
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(watch.until(|summary| summary.has(" 100 remaining")));
    let runs = watch
        .seen
        .iter()
        .filter(|line| line.contains(" new, "))
        .count();
    assert!(runs <= 25, "{runs} runs");
}

#[test]
fn a_config_repaired_after_the_start_is_checked_again() {
    let project = Project::new(&[
        ("a.py", "import os\n"),
        ("b.js", "export const b = 1;\n"),
        ("ruff.toml", "lint.select = [\n"),
    ]);
    let mut watch = project.watch(&["--only", "lint"]);
    let broken = watch.whole_project();
    assert!(broken.has("not finished"), "{broken:?}");
    project.write("ruff.toml", "lint.select = [\"F\"]\n");
    let whole = watch.until(|summary| !summary.has("not finished"));
    assert!(whole.names("ruff/F401"), "{whole:?}");
}

#[test]
fn a_bad_pattern_in_the_config_is_reported_and_survived() {
    let project = Project::new(&[("a.js", "debugger;\n")]);
    let mut watch = ready(&project, CHECK);
    project.write("rasp.toml", "[files]\nexclude = [\"[\"]\n");
    let broken = watch.until(|summary| summary.has("not finished"));
    assert!(broken.has(" 1 remaining"), "{broken:?}");
    project.write("rasp.toml", "[files]\nexclude = [\"a.js\"]\n");
    drop(watch.until(|summary| summary.has(" 0 remaining") && !summary.has("not finished")));
}

#[test]
fn a_file_that_strict_mode_could_not_check_is_named_and_hides_nothing() {
    let project = Project::new(&[
        ("a.js", "debugger;\n"),
        ("rasp.toml", "[check]\nstrict = true\n"),
    ]);
    std::fs::write(project.path("b.js"), b"let a = \"\0\";\n").unwrap();
    let mut watch = project.watch(CHECK);
    let first = watch.next();
    assert!(
        first
            .errors
            .iter()
            .any(|error| error.contains("1 file not checked: b.js")),
        "{first:?}"
    );
    assert!(first.has("1 check not finished"), "{first:?}");
    project.write(
        "rasp.toml",
        "[check]\nstrict = true\n[rules]\ndebug-leftovers = \"off\"\n",
    );
    let fixed = watch.until(|summary| summary.has(" 0 remaining"));
    assert!(fixed.has("1 check not finished"), "{fixed:?}");
    std::fs::write(project.path("b.js"), "let a = 1;\n").unwrap();
    drop(watch.until(|summary| !summary.has("not finished")));
}

#[test]
fn findings_in_a_crate_that_stops_compiling_are_not_called_fixed() {
    let broken = "pub fn two() -> i32 {\n    \"two\"\n}\n";
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("src/lib.rs", "pub mod a;\npub mod b;\n"),
        ("src/a.rs", "pub fn one() -> i32 {\n    return 1;\n}\n"),
        ("src/b.rs", "pub fn two() -> i32 {\n    return 2;\n}\n"),
    ]);
    let mut watch = project.watch(&["--only", "lint"]);
    let first = watch.whole_project();
    let said = watch.seen.join("\n");
    assert!(first.has(" 2 remaining"), "{first:?}\n{said}");
    project.write("src/b.rs", broken);
    let stopped = watch.until(|summary| summary.names("rustc/E0308"));
    assert!(stopped.has("1 new, 1 fixed, 2 remaining"), "{stopped:?}");
    watch.until_said("not checked: src/a.rs");
    project.write("src/a.rs", "pub fn one() -> i32 {\n    1\n}\n");
    let proven = watch.until(|summary| summary.has(" 1 fixed"));
    assert!(proven.has("0 new, 1 fixed, 1 remaining"), "{proven:?}");
    project.write("src/b.rs", "pub fn two() -> i32 {\n    2\n}\n");
    let again = watch.until(|summary| summary.has(" 0 remaining"));
    assert!(again.has("0 new, 1 fixed"), "{again:?}");
}

#[test]
fn an_ignored_lockfile_is_not_checked_with_its_manifest() {
    let project = Project::new(&[
        (".gitignore", "yarn.lock\n"),
        ("package.json", "{ \"name\": \"p\" }\n"),
        ("package-lock.json", "{}\n"),
        ("yarn.lock", "\n"),
    ]);
    let mut watch = ready(&project, CHECK);
    project.write("package.json", "{ \"name\": \"q\" }\n");
    let summary = watch.next();
    assert!(!summary.names("lockfile-conflict"), "{summary:?}");
}

#[test]
fn files_that_ruff_does_not_include_are_not_linted() {
    let project = Project::new(&[
        ("ruff.toml", "include = [\"src/**/*.py\"]\n"),
        ("src/a.py", "x = 1\n"),
        ("t/b.py", "x = 1\n"),
    ]);
    let mut watch = project.watch(&["--only", "lint"]);
    drop(watch.whole_project());
    project.write("t/b.py", "import os\n");
    project.write("src/a.py", "import os\n");
    let summary = watch.until(|summary| summary.names("src/a.py"));
    assert!(!summary.names("t/b.py"), "{summary:?}");
    assert!(
        !watch
            .quiet(SILENCE)
            .iter()
            .any(|summary| summary.names("t/b.py"))
    );
}

#[test]
fn empty_huge_binary_and_broken_files_are_followed() {
    let project = Project::new(&[("a.js", "export const a = 1;\n")]);
    let mut watch = ready(&project, CHECK);
    project.write("empty.js", "");
    assert!(watch.next().has("0 remaining"));
    std::fs::write(project.path("bom.js"), b"\xef\xbb\xbflet a;\r\n").unwrap();
    assert!(watch.next().has("checked 1 file"));
    std::fs::write(project.path("binary.js"), b"\0\x01\xff\xfe debugger;\0").unwrap();
    assert!(watch.next().has(" 0 fixed, "));
    let huge = format!("{}debugger;\n", "const x = 1;\n".repeat(60_000));
    project.write("huge.js", &huge);
    let huge = watch.until(|summary| summary.names("huge.js"));
    assert!(huge.has("1 new"), "{huge:?}");
}

#[test]
fn a_path_outside_the_project_is_refused() {
    let project = Project::new(&[("a.js", "debugger;\n")]);
    std::fs::write(project.outside().join("x.js"), "debugger;\n").unwrap();
    for path in ["../x.js", "missing.js"] {
        let output = project.rasp(&["watch", path]).output().unwrap();
        assert!(!output.status.success(), "{output:?}");
    }
}

#[test]
fn a_file_that_is_written_slowly_keeps_all_of_its_text() {
    use std::io::Write as _;

    let project = Project::new(&[("b.js", "export const b = 1;\n")]);
    let mut watch = ready(&project, &["--fix", "--fmt", "--only", "check"]);
    let pauses: &[u64] = if cfg!(target_os = "linux") {
        &[5, 40, 120, 900]
    } else {
        &[5, 40]
    };
    for &pause in pauses {
        let mut file = std::fs::File::create(project.path("a.js")).unwrap();
        for part in 0..4 {
            writeln!(file, "export   const p{pause}_{part}={part}").unwrap();
            std::thread::sleep(Duration::from_millis(pause));
        }
        drop(file);
        let wanted = [0, 1, 2, 3].map(|part| format!("export const p{pause}_{part} = {part};\n"));
        until_it_reads(&project, &mut watch, "a.js", &wanted.concat());
        drop(watch.quiet(SILENCE));
    }
}

fn after_it_reads(
    project: &Project,
    watch: &mut watching::Watch,
    files: &[(&str, &str)],
) -> Vec<watching::Summary> {
    for (name, wanted) in files {
        until_it_reads(project, watch, name, wanted);
    }
    watch.next_and_quiet(SILENCE * 2)
}

fn until_it_reads(project: &Project, watch: &mut watching::Watch, name: &str, wanted: &str) {
    let end = std::time::Instant::now() + Duration::from_secs(20);
    while !project.reads(name, wanted) {
        if std::time::Instant::now() > end {
            drop(watch.quiet(SILENCE));
            panic!("{}\n{}", project.read(name), watch.seen.join("\n"));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_file_that_was_renamed_is_never_put_over_its_successor() {
    let project = Project::new(&[("b.js", "export const b = 1;\n")]);
    let mut watch = ready(&project, &["--fix", "--fmt", "--only", "check"]);
    project.write("a.js", "export const a = 1;\n");
    drop(watch.next());
    project.rename("a.js", "c.js");
    let new = "export const important = 1;\n";
    project.write("a.js", new);
    drop(watch.quiet(SILENCE));
    project.write_in_place("c.js", "export  const c = 2;\n");
    until_it_reads(&project, &mut watch, "c.js", "export const c = 2;\n");
    drop(watch.quiet(SILENCE));
    assert_eq!(project.read("a.js"), new);
}

#[test]
fn files_are_checked_and_not_written_while_git_works() {
    let project = Project::new(&[("a.js", "let a;\n"), ("sub/b.js", "let b;\n")]);
    std::fs::remove_dir_all(project.path(".git")).unwrap();
    project.git(&["init", "-q"]);
    std::fs::create_dir_all(project.path("sub/.git")).unwrap();
    let mut watch = ready(&project, &["--fmt", "--only", "check"]);
    for (lock, name) in [(".git", "a.js"), ("sub/.git", "sub/b.js")] {
        let lock = project.path(lock).join("index.lock");
        std::fs::write(&lock, "").unwrap();
        project.write(name, "debugger;\nlet  x;\n");
        let found = format!("{name}:1:1");
        drop(watch.until(|summary| summary.names(&found)));
        drop(watch.quiet(SILENCE));
        assert_eq!(project.read(name), "debugger;\nlet  x;\n");
        std::fs::remove_file(lock).unwrap();
        until_it_reads(&project, &mut watch, name, "debugger;\nlet x;\n");
        drop(watch.quiet(SILENCE));
    }
}

#[test]
fn a_rust_file_that_is_saved_while_git_works_is_fixed_afterwards() {
    let source = |body: &str| format!("pub fn one() -> i32 {{\n    {body}\n}}\n");
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("src/lib.rs", &source("return 1;")),
    ]);
    std::fs::remove_dir_all(project.path(".git")).unwrap();
    project.git(&["init", "-q"]);
    let mut watch = project.watch(&["--fix", "--only", "lint"]);
    drop(watch.whole_project());
    let lock = project.path(".git/index.lock");
    std::fs::write(&lock, "").unwrap();
    project.write("src/lib.rs", &source("return 2;"));
    drop(watch.until(|summary| summary.has("depend on it")));
    assert_eq!(project.read("src/lib.rs"), source("return 2;"));
    std::fs::remove_file(lock).unwrap();
    until_it_reads(&project, &mut watch, "src/lib.rs", &source("2"));
}

#[test]
fn a_file_that_holds_its_own_output_is_not_watched() {
    let project = Project::new(&[("a.js", "debugger;\n")]);
    let mut watch = ready(&project, CHECK);
    let copy = |watch: &watching::Watch| {
        project.write_in_place("out.log", &format!("{}\n", watch.seen.join("\n")));
    };
    for _ in 0..10 {
        copy(&watch);
        drop(watch.quiet(Duration::from_millis(150)));
    }
    watch.until_said("out.log holds");
    let summaries = watch.seen.iter().filter(|line| line.contains(" remaining"));
    assert!(summaries.count() <= 3, "{:#?}", watch.seen);
    project.write("a.js", "export const a = 1;\n");
    drop(watch.until(|summary| summary.has(" 0 remaining")));
    project.write("out.log", "<<<<<<< a\n=======\n>>>>>>> b\n");
    drop(watch.until(|summary| summary.names("out.log:1:1")));
}

#[test]
fn a_config_that_git_ignores_still_counts() {
    let project = Project::new(&[
        (".git/info/exclude", "rasp.toml\nruff.toml\n"),
        ("a.js", "debugger;\n"),
        ("b.py", "import os\n"),
        ("ruff.toml", "lint.select = [\"E9\"]\n"),
    ]);
    let mut watch = project.watch(&["--only", "check,lint"]);
    drop(watch.whole_project());
    project.write("ruff.toml", "lint.select = [\"F\"]\n");
    drop(watch.until(|summary| summary.names("ruff/F401")));
    project.write("rasp.toml", "[rules]\ndebug-leftovers = \"error\"\n");
    drop(watch.until(|summary| summary.names("a.js:1:1 error")));
    project.remove("rasp.toml");
    drop(watch.until(|summary| summary.names("a.js:1:1 warn")));
}

#[test]
fn files_that_git_writes_are_checked_and_not_rewritten() {
    let untidy = "debugger;\nlet  x;\n";
    let project = Project::new(&[("a.js", "let a;\n"), ("b.js", "let b;\n")]);
    std::fs::remove_dir_all(project.path(".git")).unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["add", "."],
        &["commit", "-qm", "one"],
        &["checkout", "-qb", "side"],
    ] {
        project.git(args);
    }
    project.write("a.js", untidy);
    project.git(&["commit", "-qam", "two"]);
    project.git(&["checkout", "-q", "main"]);
    let mut watch = ready(&project, &["--fix", "--fmt", "--only", "check"]);
    project.git(&["checkout", "-q", "side"]);
    drop(watch.until(|summary| summary.names("a.js:1:1")));
    drop(watch.quiet(SILENCE));
    assert_eq!(project.read("a.js"), untidy);
    project.write("a.js", "let  y;\n");
    until_it_reads(&project, &mut watch, "a.js", "let y;\n");
}

#[test]
#[cfg(unix)]
fn a_named_folder_that_goes_away_is_waited_for() {
    let project = Project::new(&[("src/a.js", "let a;\n")]);
    let mut watch = ready(&project, &["--only", "check", "src"]);
    std::fs::remove_dir_all(&project.root).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    std::fs::create_dir_all(project.path(".git")).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    project.write("src/b.js", "debugger;\n");
    drop(watch.until(|summary| summary.names("src/b.js:1:1")));
}

#[test]
fn a_file_that_is_saved_twice_with_the_same_text_is_formatted() {
    let project = Project::new(&[("a.js", "let a;\n")]);
    let mut watch = ready(&project, &["--fix", "--fmt", "--only", "check"]);
    for round in 0..40 {
        let text = format!("let  a{round};\n");
        for _ in 0..2 {
            project.write("a.js", &text);
            std::thread::sleep(Duration::from_millis(15 + round * 4));
        }
        let wanted = format!("let a{round};\n");
        until_it_reads(&project, &mut watch, "a.js", &wanted);
    }
}

#[test]
fn files_that_only_move_are_checked_and_not_rewritten() {
    let untidy = "debugger;\nlet  x;\n";
    let project = Project::new(&[("src/a.js", untidy), ("b.js", untidy)]);
    let old = std::time::SystemTime::now() - Duration::from_secs(3600);
    std::thread::sleep(Duration::from_millis(2100));
    let file = std::fs::File::options()
        .write(true)
        .open(project.path("b.js"));
    file.unwrap().set_modified(old).unwrap();
    let mut watch = project.watch(&["--fix", "--fmt", "--only", "check"]);
    drop(watch.next());
    project.rename("src", "lib");
    project.rename("b.js", "c.js");
    drop(watch.until(|summary| summary.names("lib/a.js:1:1")));
    drop(watch.quiet(SILENCE));
    assert_eq!(project.read("lib/a.js"), untidy);
    assert_eq!(project.read("c.js"), untidy);
}

#[test]
#[cfg(feature = "python")]
fn a_file_that_is_gone_before_it_was_seen_has_no_findings() {
    let project = Project::new(&[("a.py", "x = 1\n"), ("ruff.toml", "line-length = 90\n")]);
    let mut watch = project.watch(&["--only", "lint"]);
    drop(watch.whole_project());
    for round in 0..15 {
        project.write("ruff.toml", &format!("line-length = {}\n", 100 + round));
        std::thread::sleep(Duration::from_millis(15 + round * 3));
        project.write("p/q/c.py", "import os\n");
        std::thread::sleep(Duration::from_millis(25));
        std::fs::remove_dir_all(project.path("p")).unwrap();
        std::thread::sleep(Duration::from_millis(150));
    }
    project.write("a.py", "import sys\n");
    let is_last =
        |summary: &watching::Summary| summary.names("a.py:1:8") && summary.has(" 1 remaining");
    let last = watch.until(is_last);
    let last = watch.quiet(SILENCE).pop().unwrap_or(last);
    assert!(last.has(" 1 remaining"), "{}", watch.seen.join("\n"));
}

fn runs_of_an_echo(project: &Project, watch: &mut watching::Watch, echo: impl Fn(&str)) -> usize {
    let end = std::time::Instant::now() + Duration::from_secs(6);
    let before = watch.seen.len();
    project.write("out.txt", "0\n");
    while std::time::Instant::now() < end {
        if watch.within(Duration::from_millis(50)).is_some() {
            echo(&format!("{}\n", watch.seen.len()));
        }
    }
    watch.seen.len() - before
}

#[test]
fn output_that_comes_back_changed_does_not_keep_a_processor_busy() {
    let project = Project::new(&[("a.js", "let a;\n")]);
    let mut watch = ready(&project, CHECK);
    let runs = runs_of_an_echo(&project, &mut watch, |text| {
        project.write_in_place("out.txt", text);
    });
    let said = watch.seen.join("\n");
    assert!((1..=40).contains(&runs), "{runs} runs\n{said}");
    project.write("a.js", "debugger;\n");
    drop(watch.until(|summary| summary.names("a.js:1:1")));
    drop(watch.quiet(Duration::from_millis(1200)));
    project.write("out.txt", "<<<<<<< a\n=======\n>>>>>>> b\n");
    drop(watch.until(|summary| summary.names("out.txt:1:1")));
}

#[test]
#[cfg(unix)]
fn a_folder_that_changes_with_a_file_does_not_make_an_echo_faster() {
    for pause in [0, 60] {
        let project = Project::new(&[("a.js", "let a;\n"), ("sub/b.js", "let b;\n")]);
        let mut watch = ready(&project, CHECK);
        let touch = |folder: &str| {
            let folder = std::fs::File::open(project.path(folder)).unwrap();
            folder.set_modified(std::time::SystemTime::now()).unwrap();
        };
        let runs = runs_of_an_echo(&project, &mut watch, |text| {
            project.write_in_place("out.txt", text);
            std::thread::sleep(Duration::from_millis(pause));
            touch("sub");
            touch("");
        });
        let said = watch.seen.join("\n");
        assert!((1..=40).contains(&runs), "{runs} runs\n{said}");
        drop(watch.quiet(Duration::from_secs(3)));
    }
}

#[test]
#[cfg(target_os = "linux")]
fn a_program_that_was_writing_before_rasp_looked_keeps_all_of_its_text() {
    let project = Project::new(&[("a.js", "let a;\n")]);
    let mut watch = ready(&project, &["--fmt", "--only", "check"]);
    let shell = |script: &str| {
        std::process::Command::new("sh")
            .args(["-c", script])
            .current_dir(&project.root)
            .spawn()
            .unwrap()
    };
    let slow = "{ echo 'let  a;'; sleep 0.4; echo 'let  b;'; sleep 0.4; echo 'let  c;'; }";
    let mut into_a_new_folder = shell(&format!("mkdir -p x/y; {slow} > x/y/new.js"));
    let mut under_another_name = shell(&format!(
        "{slow} > old.js & sleep 0.2; mv old.js moved.js; wait"
    ));
    let mut during_a_fix: Vec<_> = (0..12)
        .map(|index| {
            let name = format!("quick{index}.js");
            project.write(&name, "");
            shell(&format!(
                "sleep 0.3; echo 'let  old;' > {name}; sleep 0.0{:02}; {slow} > {name}",
                index * 8
            ))
        })
        .collect();
    let mut later = shell("{ sleep 0.8; echo 'let  b;'; } >> a.js");
    std::thread::sleep(Duration::from_millis(200));
    project.write_in_place("a.js", "let  a;\n");
    for child in [&mut into_a_new_folder, &mut under_another_name, &mut later] {
        assert!(child.wait().unwrap().success());
    }
    for child in &mut during_a_fix {
        assert!(child.wait().unwrap().success());
    }
    for index in 0..during_a_fix.len() {
        let name = format!("quick{index}.js");
        until_it_reads(&project, &mut watch, &name, "let a;\nlet b;\nlet c;\n");
    }
    until_it_reads(
        &project,
        &mut watch,
        "x/y/new.js",
        "let a;\nlet b;\nlet c;\n",
    );
    until_it_reads(&project, &mut watch, "moved.js", "let a;\nlet b;\nlet c;\n");
    until_it_reads(&project, &mut watch, "a.js", "let a;\nlet b;\n");
}

#[test]
fn a_noisy_folder_does_not_hold_up_a_file_that_waits() {
    let project = Project::new(&[("a.js", "let a;\n"), (".gitignore", "noise.log\n")]);
    let mut watch = ready(&project, &["--fmt", "--only", "check"]);
    let lock = project.path(".git/index.lock");
    std::fs::write(&lock, "").unwrap();
    project.write("a.js", "let  b;\n");
    watch.until_said("when git removes");
    assert_eq!(project.read("a.js"), "let  b;\n");
    std::fs::remove_file(&lock).unwrap();
    let end = std::time::Instant::now() + Duration::from_secs(10);
    while !project.reads("a.js", "let b;\n") {
        assert!(std::time::Instant::now() < end, "{}", watch.seen.join("\n"));
        project.write_in_place("noise.log", "noise\n");
        std::thread::sleep(Duration::from_millis(3));
    }
}

#[test]
fn a_config_in_a_folder_counts_for_the_files_below_it() {
    let project = Project::new(&[
        ("rasp.toml", ""),
        ("a.js", "let a;\n"),
        ("sub/kept.js", "let b;\n"),
        ("sub/left/c.js", "let c;\n"),
    ]);
    let mut watch = ready(&project, CHECK);
    project.write("sub/rasp.toml", "[files]\nexclude = [\"left/**\"]\n");
    drop(watch.next());
    drop(watch.quiet(SILENCE));
    project.write("sub/left/c.js", "debugger;\n");
    project.write("sub/kept.js", "debugger;\n");
    let seen = watch.until(|summary| summary.names("sub/kept.js:1:1"));
    assert!(!seen.names("sub/left/c.js"));
    drop(watch.quiet(SILENCE));
    assert!(!watch.seen.concat().contains("left/c.js"));
    project.write("sub/rasp.toml", "[files]\nexclude = [\"kept.js\"]\n");
    drop(watch.until(|summary| summary.names("sub/left/c.js:1:1")));
    project.write("sub/rasp.toml", "[files\n");
    drop(watch.until(|summary| summary.has("not finished")));
    project.write("a.js", "let a;\n\n\ndebugger;\n");
    project.write("sub/rasp.toml", "");
    let last = watch.until(|summary| summary.has(" 3 remaining"));
    assert!(last.names("a.js:4:1") && last.names("sub/kept.js:1:1"));
}

#[test]
fn a_page_is_linted_again_when_a_target_changes_that_its_link_spells_another_way() {
    let fresh = "# Fresh\n";
    let project = Project::new(&[
        ("plain.md", "[a](other.md#fresh)\n"),
        ("space.md", "[a](my%20page.md#fresh)\n"),
        ("accent.md", "[a](caf%C3%A9.md#fresh)\n"),
        ("escaped.md", "[a](a&amp;b.md#fresh)\n"),
        ("folder.md", "[a](sub/#fresh)\n"),
        ("short.md", "[a](guide#fresh)\n"),
        ("site.md", "[a](p.html#fresh)\n"),
        ("deep/up.md", "[a](../#fresh)\n"),
        ("sub/here.md", "[a](./#fresh)\n"),
        ("own/here.md", "[a](./#fresh)\n"),
        ("own/start.md", fresh),
        (
            "lychee.toml",
            "fallback_extensions = [\"md\"]\ninclude_fragments = true\nindex_files = [\"README.md\", \"start.md\"]\n",
        ),
        ("other.md", fresh),
        ("my page.md", fresh),
        ("café.md", fresh),
        ("a&b.md", fresh),
        ("sub/README.md", fresh),
        ("guide.md", fresh),
        ("p.html", "<h1 id=\"fresh\">Fresh</h1>\n"),
        ("README.md", fresh),
    ]);
    let mut watch = project.watch(&["--only", "lint"]);
    let first = watch.whole_project();
    assert!(first.has("0 remaining"), "{first:?}");
    for (pages, target) in [
        (&["plain.md"][..], "other.md"),
        (&["space.md"][..], "my page.md"),
        (&["accent.md"][..], "café.md"),
        (&["escaped.md"][..], "a&b.md"),
        (&["folder.md", "sub/here.md"][..], "sub/README.md"),
        (&["short.md"][..], "guide.md"),
        (&["site.md"][..], "p.html"),
        (&["deep/up.md"][..], "README.md"),
        (&["own/here.md"][..], "own/start.md"),
    ] {
        project.write(target, "gone\n");
        drop(watch.until(|summary| {
            pages
                .iter()
                .all(|page| summary.names(&format!("{page}:1:1")))
        }));
    }
}

#[test]
fn a_page_is_linted_again_when_what_decides_about_its_links_changes() {
    let project = Project::new(&[
        (
            "lychee.toml",
            "exclude_file = [\"left out\"]\ninclude_fragments = true\n",
        ),
        ("left out", "gone\\.md\n"),
        ("one.md", "[a](gone.md)\n"),
        ("two.md", "[a](OTHER.MD#fresh)\n"),
        ("OTHER.MD", "# Fresh\n"),
    ]);
    let mut watch = project.watch(&["--only", "lint"]);
    let first = watch.whole_project();
    assert!(first.has("0 remaining"), "{first:?}");
    project.write("left out", "nothing\n");
    drop(watch.until(|summary| summary.names("one.md:1:1")));
    project.write("OTHER.MD", "# Old\n");
    drop(watch.until(|summary| summary.names("two.md:1:1")));
}
