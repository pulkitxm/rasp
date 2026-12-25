#![cfg(all(target_os = "linux", feature = "js", feature = "python"))]

use std::path::Path;
use std::process::{Command, Stdio};

use nix::sys::resource::{UsageWho, getrusage};

fn pages(root: &Path, args: &[&str]) -> i64 {
    let taken = || {
        getrusage(UsageWho::RUSAGE_CHILDREN)
            .unwrap()
            .minor_page_faults()
    };
    let before = taken();
    let status = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_NO_CACHE", "1")
        .env("RAYON_NUM_THREADS", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(status.code().is_some_and(|code| code < 2), "{args:?}");
    taken() - before
}

#[test]
fn grep_files_and_loc_load_no_formatter_and_no_linter() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("a.py"), "import os\n").unwrap();
    std::fs::write(root.join("a.js"), "const a = 1;\n").unwrap();
    let bare = pages(root, &["--version"]);
    let loading = [
        &["lint", "."][..],
        &["fmt", "--check", "."],
        &["spell", "."],
    ]
    .map(|args| pages(root, args) - bare);
    let least = loading.into_iter().min().unwrap();
    for args in [
        &["grep", "-j1", "import", "."][..],
        &["files", "-j1", "a"],
        &["loc"],
    ] {
        let taken = pages(root, args) - bare;
        assert!(
            taken * 2 < least,
            "{args:?} touched {taken} pages more than --version, and the lint, fmt and spell commands {loading:?}"
        );
    }
}
