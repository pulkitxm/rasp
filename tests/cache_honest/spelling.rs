use crate::stage::Stage;

const SPELL: [&str; 1] = ["spell"];
const FINDING: &str = "`teh` should be `the`";
const ALLOWED: &str = "[default.extend-words]\nteh = \"teh\"\n";

#[test]
fn a_config_that_was_gone_before_its_name_was_noted_is_forgotten() {
    let stage = Stage::new(&[("a.txt", "teh end\n"), ("_typos.toml", ALLOWED)]);
    let during = stage.between(["spelling", "spelled"], &SPELL, "rm _typos.toml", "true");
    assert!(!during.contains(FINDING), "{during}");
    for _ in 0..2 {
        let after = stage.run(&SPELL);
        assert!(after.contains(FINDING), "{after}");
    }
}
