use crate::stage::{Stage, settled};

const LINT: [&str; 1] = ["lint"];
const ORDER: &str = "ruff/I001";

#[test]
fn a_module_that_was_there_only_while_imports_were_sorted_is_forgotten() {
    let stage = Stage::new(&[
        ("pyproject.toml", "[tool.ruff.lint]\nselect = [\"I\"]\n"),
        ("a.py", "import numpy\nimport shop\n"),
    ]);
    settled();
    let during = stage.between(
        ["linting", "persisting"],
        &LINT,
        "touch shop.py",
        "rm shop.py",
    );
    assert!(during.contains(ORDER), "{during}");
    for _ in 0..2 {
        let after = stage.run(&LINT);
        assert!(!after.contains(ORDER), "{after}");
    }
}
