use std::fs;
use std::path::Path;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn every_file_of_the_rustfmt_port_says_where_it_comes_from() {
    let source = root().join("crates/rasp-rustfmt/src");
    let mut files = 0;
    for entry in ignore::Walk::new(&source) {
        let entry = entry.unwrap();
        if entry.path().is_dir() {
            continue;
        }
        files += 1;
        let text = fs::read_to_string(entry.path())
            .unwrap()
            .replace("\r\n", "\n");
        let notice = text
            .strip_prefix("/*! ")
            .and_then(|text| text.split_once(" */\n\n"))
            .map_or("", |(notice, _)| notice);
        let is_named = notice == "Written for rasp, not ported. MIT OR Apache-2.0, see `NOTICE`."
            || notice
                .strip_prefix("Ported from `")
                .and_then(|text| text.split_once(".rs` of rust-lang/rust 1.100.1, and changed.\n"))
                .is_some_and(|(origin, rest)| {
                    ["compiler/rustc_", "src/tools/rustfmt/src/"]
                        .iter()
                        .any(|folder| origin.starts_with(folder))
                        && rest
                            == "Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`."
                });
        assert!(
            is_named,
            "{} has to start with a notice like the files next to it",
            entry.path().display()
        );
    }
    assert!(files > 60, "{files}");
}

#[test]
fn the_tree_holds_one_license_of_musl_and_one_script() {
    let mut licenses = Vec::new();
    let mut scripts = Vec::new();
    for folder in ["crates", "data", "packaging", "scripts", "src"] {
        for entry in ignore::Walk::new(root().join(folder)) {
            let entry = entry.unwrap();
            let Ok(text) = fs::read_to_string(entry.path()) else {
                continue;
            };
            let path = entry.path().strip_prefix(root()).unwrap();
            let path = path.to_str().unwrap().replace('\\', "/");
            if text.contains("2005-2020 Rich Felker") {
                licenses.push(path);
            } else if ["/licenses.py", "notices.py"]
                .iter()
                .any(|name| path.ends_with(name))
            {
                scripts.push(path);
            }
        }
    }
    assert_eq!(licenses, ["packaging/licenses/musl.txt"]);
    assert_eq!(scripts, ["scripts/licenses.py"]);
}
