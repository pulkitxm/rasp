use crate::stage::Stage;

const LINT: [&str; 1] = ["lint"];
const FINDING: &str = "probe found it";

fn shell(files: &[(&str, &str)]) -> Stage {
    Stage::new(files).tool(
        "RASP_SHELLCHECK",
        "*--version*) echo 'version: 0.11.0';",
        &format!("grep -qs found lib.sh .shellcheckrc ../.shellcheckrc && echo '{{\"comments\":[{{\"file\":\"main.sh\",\"line\":1,\"endLine\":1,\"column\":1,\"endColumn\":2,\"level\":\"error\",\"code\":1,\"message\":\"{FINDING}\",\"fix\":null}}]}}' || echo '{{\"comments\":[]}}'"),
    )
}

fn is_told_again(files: &[(&str, &str)], change: &str, back: &str) {
    let stage = shell(files);
    let during = stage.while_it_runs(&LINT, change, back);
    assert!(during.contains(FINDING), "{change}: {during}");
    assert_eq!(stage.runs(), 1);
    for _ in 0..2 {
        let after = stage.run(&LINT);
        assert!(!after.contains(FINDING), "{change}: {after}");
    }
    assert_eq!(stage.runs(), 1, "{change}");
}

#[test]
fn a_config_that_was_there_only_during_the_run_is_forgotten() {
    let main = ("main.sh", "echo 1\n");
    is_told_again(&[main], "echo found > .shellcheckrc", "rm .shellcheckrc");
    is_told_again(
        &[main],
        "echo found > ../.shellcheckrc",
        "rm ../.shellcheckrc",
    );
}

#[test]
fn a_config_that_held_another_text_during_the_run_is_forgotten() {
    let files = [("main.sh", "echo 1\n"), (".shellcheckrc", "# quiet\n")];
    is_told_again(
        &files,
        "echo '# found' > .shellcheckrc",
        "echo '# quiet' > .shellcheckrc",
    );
    is_told_again(
        &files,
        "mv .shellcheckrc x; echo '# found' > .shellcheckrc",
        "mv x .shellcheckrc",
    );
}

#[test]
fn a_file_that_another_one_reads_was_there_only_during_the_run() {
    let main = ("main.sh", ". ./lib.sh\n");
    is_told_again(&[main], "echo found > lib.sh", "rm lib.sh");
    is_told_again(
        &[main, ("lib.sh", "# quiet\n")],
        "echo '# found' > lib.sh",
        "echo '# quiet' > lib.sh",
    );
}

#[test]
fn what_an_ordinary_run_found_is_taken_from_the_cache() {
    let stage = shell(&[
        ("main.sh", ". ./lib.sh\n"),
        ("lib.sh", "echo 1\n"),
        (".shellcheckrc", "# found\n"),
    ]);
    std::thread::sleep(std::time::Duration::from_millis(200));
    let first = stage.run(&LINT);
    assert!(first.contains(FINDING), "{first}");
    assert!(stage.runs() > 0);
    let second = stage.run(&LINT);
    assert!(second.contains(FINDING), "{second}");
    assert_eq!(stage.runs(), 0, "{first}");
}
