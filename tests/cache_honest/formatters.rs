use crate::stage::Stage;

const CHECK: [&str; 2] = ["fmt", "--check"];
const UNTIDY: &str = "1 file needs formatting";

fn shell(files: &[(&str, &str)]) -> Stage {
    Stage::new(files).tool(
        "RASP_SHFMT",
        "*' -w '*|*--version*)",
        "text=$(cat); if grep -qs found .editorconfig ../.editorconfig; then echo \"${text% \\#*} # tidy\"; else echo \"$text\"; fi",
    )
}

fn is_checked_again(files: &[(&str, &str)], change: &str, back: &str) {
    let stage = shell(files);
    let during = stage.while_it_runs(&CHECK, change, back);
    assert!(during.contains("main.sh"), "{change}: {during}");
    assert!(stage.runs() > 0);
    for expected in [1, 0] {
        let after = stage.run(&CHECK);
        assert!(!after.contains("main.sh"), "{change}: {after}");
        assert_eq!(stage.runs(), expected, "{change}");
    }
}

#[test]
fn a_config_that_was_there_only_during_the_run_is_forgotten() {
    let main = ("main.sh", "echo 1\n");
    is_checked_again(&[main], "echo found > .editorconfig", "rm .editorconfig");
    is_checked_again(
        &[main],
        "echo found > ../.editorconfig",
        "rm ../.editorconfig",
    );
    is_checked_again(
        &[main, (".editorconfig", "# quiet\n")],
        "echo '# found' > .editorconfig",
        "echo '# quiet' > .editorconfig",
    );
}

#[test]
fn a_config_that_changed_for_good_during_the_run_is_seen_by_the_next_one() {
    let files = [("main.sh", "echo 1\n"), (".editorconfig", "# quiet\n")];
    let stage = shell(&files);
    let during = stage.while_it_runs(&CHECK, "echo '# found' > .editorconfig", "true");
    assert!(during.contains("main.sh"), "{during}");
    stage.sh("echo '# quiet' > .editorconfig");
    let after = stage.run(&CHECK);
    assert!(!after.contains("main.sh"), "{after}");
}

#[test]
fn what_an_ordinary_run_found_is_taken_from_the_cache() {
    let stage = shell(&[("main.sh", "echo 1\n"), (".editorconfig", "# found\n")]);
    for expected in [UNTIDY, "main.sh"] {
        let said = stage.run(&CHECK);
        assert!(said.contains(expected), "{said}");
    }
    assert!(stage.runs() > 0);
    drop(stage.run(&CHECK));
    assert_eq!(stage.runs(), 0);
    let written = stage.run(&["fmt"]);
    assert_eq!(stage.read("main.sh"), "echo 1 # tidy\n", "{written}");
    drop(stage.run(&CHECK));
    assert_eq!(stage.runs(), 0);
}

#[test]
fn text_on_stdin_is_formatted_again_after_a_config_was_there_only_during_the_run() {
    let stage = shell(&[("main.sh", "echo 1\n")]);
    let stdin = ["fmt", "--stdin-filepath", "main.sh"];
    std::fs::write(stage.outside("stdin"), "echo 1\n").unwrap();
    let during = stage.while_it_runs(&stdin, "echo found > .editorconfig", "rm .editorconfig");
    assert!(during.contains("# tidy"), "{during}");
    let after = stage.run(&stdin);
    assert!(!after.contains("# tidy"), "{after}");
}
