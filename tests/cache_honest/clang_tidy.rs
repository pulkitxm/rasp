use crate::stage::Stage;

const LINT: [&str; 1] = ["lint"];
const FINDING: &str = "probe found it";
const TIDY: &str = r#"printf ' "-fdebug-compilation-dir=%s"\n' "$PWD" >&2
printf '#include <...> search starts here:\nEnd of search list.\n' >&2
for part in new.txt part.txt; do [ -e $part ] && echo ". $part" >&2; done
cat main.c new.txt part.txt .clang-tidy ../.clang-tidy 2> /dev/null | grep -q found && echo "$PWD/main.c:1:1: warning: probe found it [bugprone-probe]"
true"#;

fn stage(files: &[(&str, &str)]) -> Stage {
    let main = ("main.c", "#include \"part.txt\"\n");
    let files: Vec<_> = files.iter().copied().chain([main]).collect();
    let stage = Stage::new(&files).tool("RASP_CLANG_TIDY", "*--version*)", TIDY);
    std::thread::sleep(std::time::Duration::from_millis(100));
    stage
}

fn is_told_again(files: &[(&str, &str)], change: &str, back: &str) {
    let stage = stage(files);
    let during = stage.while_it_runs(&LINT, change, back);
    assert!(during.contains(FINDING), "{change}: {during}");
    for _ in 0..2 {
        let after = stage.run(&LINT);
        assert!(!after.contains(FINDING), "{change}: {after}");
    }
}

#[test]
fn a_header_that_held_another_text_during_the_run_is_forgotten() {
    is_told_again(
        &[("part.txt", "// quiet\n")],
        "echo '// found' > part.txt",
        "echo '// quiet' > part.txt",
    );
}

#[test]
fn a_header_that_was_there_only_during_the_run_is_forgotten() {
    is_told_again(
        &[("part.txt", "// quiet\n")],
        "echo '// found' > new.txt",
        "rm new.txt",
    );
}

#[test]
fn a_config_that_was_there_only_during_the_run_is_forgotten() {
    let part = ("part.txt", "// quiet\n");
    is_told_again(&[part], "echo '# found' > .clang-tidy", "rm .clang-tidy");
    is_told_again(
        &[part],
        "echo '# found' > ../.clang-tidy",
        "rm ../.clang-tidy",
    );
}

#[test]
fn a_file_that_held_another_text_during_the_run_is_forgotten() {
    is_told_again(
        &[("part.txt", "// quiet\n")],
        "cp main.c kept; echo '// found' > main.c",
        "mv kept main.c",
    );
}

#[test]
fn what_an_ordinary_run_found_is_taken_from_the_cache() {
    let stage = stage(&[("part.txt", "// found\n")]);
    let first = stage.run(&LINT);
    assert!(first.contains(FINDING), "{first}");
    assert!(stage.runs() > 0);
    let second = stage.run(&LINT);
    assert!(second.contains(FINDING), "{second}");
    assert_eq!(stage.runs(), 0);
}
