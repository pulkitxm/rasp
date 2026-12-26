fn names(lock: &str) -> Vec<&str> {
    lock.lines()
        .filter_map(|line| line.strip_prefix("name = \"")?.strip_suffix('"'))
        .collect()
}

#[test]
fn ruffs_language_server_is_not_built() {
    let locked = names(include_str!("../Cargo.lock"));
    assert!(locked.contains(&"rasp-ruff"), "{locked:?}");
    assert!(!locked.contains(&"ruff_server"), "{locked:?}");
}

#[test]
fn package_names_are_read_with_either_line_ending() {
    let lock = "[[package]]\nname = \"ruff_server\"\nversion = \"0.0.24\"\n";
    assert_eq!(names(lock), ["ruff_server"]);
    assert_eq!(names(&lock.replace('\n', "\r\n")), ["ruff_server"]);
}
