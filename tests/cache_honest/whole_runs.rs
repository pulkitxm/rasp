use crate::stage::{Stage, settled};

const LINT: [&str; 1] = ["lint"];
const FINDING: &str = "F401";

fn python() -> Stage {
    let stage = Stage::new(&[("a.py", "import os\n")]);
    stage.sh("git init -q");
    settled();
    stage
}

#[test]
fn a_config_above_the_project_that_was_there_only_during_the_run_is_forgotten() {
    let stage = python();
    let during = stage.between(
        ["remembering", "remembered"],
        &LINT,
        "echo 'lint.ignore = [\"F401\"]' > ../ruff.toml",
        "rm ../ruff.toml",
    );
    assert!(!during.contains(FINDING), "{during}");
    for _ in 0..2 {
        let after = stage.run(&LINT);
        assert!(after.contains(FINDING), "{after}");
    }
}

#[test]
fn what_an_ordinary_run_found_is_remembered() {
    let stage = python();
    let first = stage.between(["remembering", "remembered"], &LINT, "true", "true");
    assert!(first.contains(FINDING), "{first}");
    std::fs::write(stage.outside("log/remembering"), "").unwrap();
    let second = stage.run(&LINT);
    assert!(second.contains(FINDING), "{second}");
    assert!(stage.outside("log/remembering").exists());
}
