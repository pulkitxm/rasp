use std::path::Path;

#[test]
fn patterns_are_read_by_the_globset_that_builds_no_full_tables() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
    let lock = read("Cargo.lock").replace('\r', "");
    let globsets: Vec<&str> = lock
        .split("\n\n")
        .filter(|package| package.contains("\nname = \"globset\"\n"))
        .collect();
    assert!(
        matches!(globsets.as_slice(), [only] if !only.contains("\nsource = ")),
        "another globset is in use: {globsets:?}"
    );
    let source = read("crates/globset/src/lib.rs");
    let [built, without] = ["Regex::config()", ".dfa(false)"].map(|part| source.matches(part));
    assert_eq!(built.count(), without.count());
}
