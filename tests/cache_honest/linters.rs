use crate::stage::Stage;

const LINT: [&str; 1] = ["lint"];
const LINTING: [&str; 2] = ["linting scripts", "linted scripts"];
const MAIN: (&str, &str) = (
    "main.sh",
    "#!/bin/bash\n# shellcheck disable=SC1091,SC2154\n. ./lib.sh\necho \"$name\"\n",
);
const LIST: &str = "# shellcheck shell=bash disable=SC2034\\nname=(a b)\\n";
const WORD: &str = "# shellcheck shell=bash disable=SC2034\\nname=a\\n";
const BRACES: &str = "enable=require-variable-braces\\n";

fn is_told_again(files: &[(&str, &str)], finding: &str, change: &str, back: &str) {
    let stage = Stage::new(files);
    let during = stage.between(LINTING, &LINT, change, back);
    assert!(during.contains(finding), "{change}: {during}");
    for _ in 0..2 {
        let after = stage.run(&LINT);
        assert!(!after.contains(finding), "{change}: {after}");
    }
    let at = stage.outside("log").join(LINTING[0]);
    std::fs::write(&at, "").unwrap();
    drop(stage.run(&LINT));
    assert!(at.exists(), "{change}: it was linted a third time");
}

#[test]
fn a_config_that_was_there_only_during_the_run_is_forgotten() {
    for config in [".shellcheckrc", "../.shellcheckrc"] {
        is_told_again(
            &[MAIN],
            "SC2250",
            &format!("printf '{BRACES}' > {config}"),
            &format!("rm {config}"),
        );
    }
}

#[test]
fn a_config_that_held_another_text_during_the_run_is_forgotten() {
    let files = [MAIN, (".shellcheckrc", "# quiet\n")];
    for (change, back) in [
        ("", "echo '# quiet' > .shellcheckrc"),
        ("mv .shellcheckrc x; ", "mv x .shellcheckrc"),
    ] {
        let change = format!("{change}printf '{BRACES}' > .shellcheckrc");
        is_told_again(&files, "SC2250", &change, back);
    }
}

#[test]
fn a_file_that_another_one_reads_was_there_only_during_the_run() {
    let change = format!("printf '{LIST}' > lib.sh");
    let follow = (".shellcheckrc", "external-sources=true\n");
    is_told_again(&[MAIN, follow], "SC2128", &change, "rm lib.sh");
    let word = WORD.replace("\\n", "\n");
    is_told_again(
        &[MAIN, ("lib.sh", &word)],
        "SC2128",
        &change,
        &format!("printf '{WORD}' > lib.sh"),
    );
}

#[test]
fn what_an_ordinary_run_found_is_taken_from_the_cache() {
    let list = LIST.replace("\\n", "\n");
    let stage = Stage::new(&[MAIN, ("lib.sh", &list)]);
    std::thread::sleep(std::time::Duration::from_millis(200));
    let first = stage.run(&LINT);
    assert!(first.contains("SC2128"), "{first}");
    let at = stage.outside("log").join(LINTING[0]);
    std::fs::write(&at, "").unwrap();
    let second = stage.run(&LINT);
    assert!(second.contains("SC2128"), "{second}");
    assert!(at.exists(), "{first}");
}

#[test]
fn a_script_inside_of_another_file_is_linted_again_when_what_it_reads_changes() {
    let word = "NAME=abc\n";
    for (path, text) in [
        ("Makefile", "all:\n\t. ./env.sh; echo $$NAME\n"),
        (
            "package.json",
            r#"{"scripts": {"a": ". ./env.sh; echo $NAME"}}"#,
        ),
    ] {
        let follow = (".shellcheckrc", "external-sources=true\n");
        let stage = Stage::new(&[(path, text), follow, ("env.sh", word)]);
        for _ in 0..2 {
            let found = stage.run(&LINT);
            assert!(!found.contains("SC2086"), "{path}: {found}");
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        stage.write("env.sh", "NAME=\"a b\"\n");
        let found = stage.run(&LINT);
        assert!(found.contains("SC2086"), "{path}: {found}");
        stage.sh("rm env.sh");
        let found = stage.run(&LINT);
        assert!(!found.contains("SC2034"), "{path}: {found}");
    }
}
