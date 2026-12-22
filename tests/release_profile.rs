#[test]
fn a_crash_in_one_file_does_not_end_the_release_binary() {
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
    let manifest: toml::Table = manifest.unwrap().parse().unwrap();
    let release = &manifest["profile"]["release"];
    assert_eq!(
        release.get("panic").and_then(toml::Value::as_str),
        Some("unwind"),
        "a formatter that panics must fail one file, and only unwinding can contain it"
    );
}
