use crate::stage::Stage;

const CHECK: [&str; 2] = ["fmt", "--check"];
const UNTIDY: &str = "1 file needs formatting";

const VERSION: &str = "*-version*)";
const FORMATTER: &str = r#"above="$LOG/../../above"
tidy() {
  if grep -qs found "$above/.editorconfig" "$above/project/.editorconfig"; then
    echo "${1% //*} // tidy"
  else
    echo "$1"
  fi
}
for arg; do
  case "$arg" in
    --stdin) tidy "$(cat)" ;;
    --reporter=*) echo '[]' > "${arg#*output=}" ;;
    *.kt) [ ! -e "$arg" ] || { text=$(tidy "$(cat "$arg")") && echo "$text" > "$arg"; } ;;
  esac
done"#;

fn kotlin(files: &[(&str, &str)]) -> Stage {
    Stage::new(files)
        .tool("RASP_KTLINT", VERSION, FORMATTER)
        .tool("RASP_JAVA", VERSION, FORMATTER)
}

fn is_checked_again(files: &[(&str, &str)], change: &str, back: &str) {
    let stage = kotlin(files);
    let during = stage.while_it_runs(&CHECK, change, back);
    assert!(during.contains("main.kt"), "{change}: {during}");
    assert!(stage.runs() > 0);
    for expected in [1, 0] {
        let after = stage.run(&CHECK);
        assert!(!after.contains("main.kt"), "{change}: {after}");
        assert_eq!(stage.runs(), expected, "{change}");
    }
}

#[test]
fn a_config_that_was_there_only_during_the_run_is_forgotten() {
    let main = ("main.kt", "val a = 1\n");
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
    let files = [("main.kt", "val a = 1\n"), (".editorconfig", "# quiet\n")];
    let stage = kotlin(&files);
    let during = stage.while_it_runs(&CHECK, "echo '# found' > .editorconfig", "true");
    assert!(during.contains("main.kt"), "{during}");
    stage.sh("echo '# quiet' > .editorconfig");
    let after = stage.run(&CHECK);
    assert!(!after.contains("main.kt"), "{after}");
}

#[test]
fn what_an_ordinary_run_found_is_taken_from_the_cache() {
    let stage = kotlin(&[("main.kt", "val a = 1\n"), (".editorconfig", "# found\n")]);
    for expected in [UNTIDY, "main.kt"] {
        let said = stage.run(&CHECK);
        assert!(said.contains(expected), "{said}");
    }
    assert!(stage.runs() > 0);
    drop(stage.run(&CHECK));
    assert_eq!(stage.runs(), 0);
    let written = stage.run(&["fmt"]);
    assert_eq!(stage.read("main.kt"), "val a = 1 // tidy\n", "{written}");
    drop(stage.run(&CHECK));
    assert_eq!(stage.runs(), 0);
}

#[test]
fn text_on_stdin_is_formatted_again_after_a_config_was_there_only_during_the_run() {
    let stage = kotlin(&[("main.kt", "val a = 1\n")]);
    let stdin = ["fmt", "--stdin-filepath", "main.kt"];
    std::fs::write(stage.outside("stdin"), "val a = 1\n").unwrap();
    let during = stage.while_it_runs(&stdin, "echo found > .editorconfig", "rm .editorconfig");
    assert!(during.contains("// tidy"), "{during}");
    let after = stage.run(&stdin);
    assert!(!after.contains("// tidy"), "{after}");
}
