use std::path::PathBuf;

use crate::stage::Stage;

const LINT: [&str; 1] = ["lint"];
const FINDING: &str = "no-debugger";
const CONFIG: &str = "import { rules } from \"./rules.mjs\";\nexport default { rules };\n";
const OFF: &str = "export const rules = { \"no-debugger\": \"off\" };\n";
const ON: &str = "export const rules = { \"no-debugger\": \"error\" };\n";

fn node() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap();
    std::env::split_paths(&path)
        .map(|dir| dir.join("node"))
        .find(|node| node.is_file())
        .expect("the tests of configs in JavaScript need Node.js")
}

fn stage(rules: &str) -> Stage {
    let node = node();
    let node = node.display();
    let stage = Stage::new(&[
        ("oxlint.config.ts", CONFIG),
        ("rules.mjs", rules),
        ("a.js", "debugger;\n"),
    ])
    .tool("UNREAD", "*--version*)", &format!("'{node}' \"$@\""))
    .on_path("node");
    std::thread::sleep(std::time::Duration::from_millis(100));
    stage
}

#[test]
fn a_file_that_the_config_loads_held_another_text_only_during_the_run() {
    let stage = stage(ON);
    let during = stage.while_it_runs(
        &LINT,
        "cp rules.mjs kept; echo 'export const rules = { \"no-debugger\": \"off\" };' > rules.mjs",
        "mv kept rules.mjs",
    );
    assert!(!during.contains(FINDING), "{during}");
    for _ in 0..2 {
        let after = stage.run(&LINT);
        assert!(after.contains(FINDING), "{after}");
    }
}

#[test]
fn a_config_of_an_ordinary_run_is_taken_from_the_cache() {
    let stage = stage(ON);
    for runs in [1, 0] {
        let said = stage.run(&LINT);
        assert!(said.contains(FINDING), "{said}");
        assert_eq!(stage.runs(), runs);
    }
    stage.write("rules.mjs", OFF);
    let after = stage.run(&LINT);
    assert!(!after.contains(FINDING), "{after}");
}
