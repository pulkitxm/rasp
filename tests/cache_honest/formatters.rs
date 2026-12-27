use crate::stage::Stage;

const CHECK: [&str; 2] = ["fmt", "--check"];
const UNTIDY: &str = "1 file needs formatting";

fn ruby(files: &[(&str, &str)]) -> Stage {
    Stage::new(files).tool(
        "RASP_RUBOCOP",
        "*' --stdin '*) ;; *)",
        "text=$(cat); if grep -qs found .rubocop.yml ../.rubocop.yml; then echo \"${text% \\#*} # tidy\"; else echo \"$text\"; fi; echo ==================== >&2",
    )
}

fn is_checked_again(files: &[(&str, &str)], change: &str, back: &str) {
    let stage = ruby(files);
    let during = stage.while_it_runs(&CHECK, change, back);
    assert!(during.contains("main.rb"), "{change}: {during}");
    assert!(stage.runs() > 0);
    for expected in [1, 0] {
        let after = stage.run(&CHECK);
        assert!(!after.contains("main.rb"), "{change}: {after}");
        assert_eq!(stage.runs(), expected, "{change}");
    }
}

#[test]
fn a_config_that_was_there_only_during_the_run_is_forgotten() {
    let main = ("main.rb", "puts 1\n");
    is_checked_again(&[main], "echo '# found' > .rubocop.yml", "rm .rubocop.yml");
    is_checked_again(
        &[main],
        "echo '# found' > ../.rubocop.yml",
        "rm ../.rubocop.yml",
    );
    is_checked_again(
        &[main, (".rubocop.yml", "# quiet\n")],
        "echo '# found' > .rubocop.yml",
        "echo '# quiet' > .rubocop.yml",
    );
}

#[test]
fn a_config_that_changed_for_good_during_the_run_is_seen_by_the_next_one() {
    let files = [("main.rb", "puts 1\n"), (".rubocop.yml", "# quiet\n")];
    let stage = ruby(&files);
    let during = stage.while_it_runs(&CHECK, "echo '# found' > .rubocop.yml", "true");
    assert!(during.contains("main.rb"), "{during}");
    stage.sh("echo '# quiet' > .rubocop.yml");
    let after = stage.run(&CHECK);
    assert!(!after.contains("main.rb"), "{after}");
}

#[test]
fn what_an_ordinary_run_found_is_taken_from_the_cache() {
    let stage = ruby(&[("main.rb", "puts 1\n"), (".rubocop.yml", "# found\n")]);
    for expected in [UNTIDY, "main.rb"] {
        let said = stage.run(&CHECK);
        assert!(said.contains(expected), "{said}");
    }
    assert!(stage.runs() > 0);
    drop(stage.run(&CHECK));
    assert_eq!(stage.runs(), 0);
    let written = stage.run(&["fmt"]);
    assert_eq!(stage.read("main.rb"), "puts 1 # tidy\n", "{written}");
    drop(stage.run(&CHECK));
    assert_eq!(stage.runs(), 0);
}

#[test]
fn text_on_stdin_is_formatted_again_after_a_config_was_there_only_during_the_run() {
    let stage = ruby(&[("main.rb", "puts 1\n")]);
    let stdin = ["fmt", "--stdin-filepath", "main.rb"];
    std::fs::write(stage.outside("stdin"), "puts 1\n").unwrap();
    let during = stage.while_it_runs(&stdin, "echo '# found' > .rubocop.yml", "rm .rubocop.yml");
    assert!(during.contains("# tidy"), "{during}");
    let after = stage.run(&stdin);
    assert!(!after.contains("# tidy"), "{after}");
}
