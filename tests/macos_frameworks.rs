#![cfg(target_os = "macos")]

use std::process::Command;

#[test]
fn rasp_starts_without_the_frameworks_it_does_not_use() {
    let output = Command::new("otool")
        .args(["-L", env!("CARGO_BIN_EXE_rasp")])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let linked = String::from_utf8(output.stdout).unwrap();
    assert!(linked.contains("libSystem"), "{linked}");
    let mut unused = vec!["Foundation.framework/Versions/C", "libiconv"];
    if cfg!(not(debug_assertions)) {
        unused.extend(["libobjc", "IOKit.framework"]);
    }
    for library in unused {
        assert!(!linked.contains(library), "{linked}");
    }
}
