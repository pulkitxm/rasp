#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

fn threads(root: &Path, asked: &str, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "default"])
        .args(args)
        .env("RAYON_NUM_THREADS", asked)
        .current_dir(root)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let (_, used) = text
        .rsplit_once(" using ")
        .unwrap_or_else(|| panic!("{output:?}"));
    used.split_whitespace().next().unwrap().to_owned()
}

#[test]
fn lint_takes_the_thread_count_from_the_flag_then_the_environment_up_to_64() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join("a.js"), "debugger;\n").unwrap();
    for (asked, args, used) in [
        ("3", &[][..], "3"),
        ("1000", &[], "64"),
        ("3", &["--threads", "2"], "2"),
        ("3", &["--threads", "1000"], "64"),
    ] {
        assert_eq!(
            threads(dir.path(), asked, args),
            used,
            "RAYON_NUM_THREADS={asked} {args:?}"
        );
    }
    let cores = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .min(64)
        .to_string();
    for asked in ["", "0", "many"] {
        assert_eq!(threads(dir.path(), asked, &[]), cores, "{asked:?}");
    }
}
