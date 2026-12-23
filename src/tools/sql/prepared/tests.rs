use std::sync::Arc;

use super::{Use, prepared};

#[test]
fn files_with_the_same_settings_share_one_linter() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for folder in ["one", "two", "upper"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    let settings = root.join("upper/.sqruff");
    let policy = |policy: &str| {
        let text =
            format!("[sqruff:rules:capitalisation.keywords]\ncapitalisation_policy = {policy}\n");
        std::fs::write(&settings, text).unwrap();
    };
    policy("upper");

    let one = prepared(&root.join("one/a.sql"), Use::Format).unwrap();
    let two = prepared(&root.join("two/b.sql"), Use::Format).unwrap();
    let upper = prepared(&root.join("upper/c.sql"), Use::Format).unwrap();
    let lint = prepared(&root.join("one/a.sql"), Use::Lint).unwrap();
    assert!(Arc::ptr_eq(&one, &two), "the same settings");
    assert!(!Arc::ptr_eq(&one, &upper), "other settings in the folder");
    assert!(!Arc::ptr_eq(&one, &lint), "another use");

    policy("lower");
    let lower = prepared(&root.join("upper/c.sql"), Use::Format).unwrap();
    assert!(!Arc::ptr_eq(&upper, &lower), "the settings file was edited");
}
