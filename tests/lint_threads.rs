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

#[cfg(all(unix, feature = "python"))]
#[test]
fn a_repeated_lint_reads_deep_scripts_on_large_stacks() {
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let deep = format!("{}{}", "[".repeat(6_000), "]".repeat(6_000));
    write("deep.js", &format!("export const deep = {deep};\n"));
    write("a.py", "x = 1\n");
    std::thread::sleep(std::time::Duration::from_millis(3_100));
    let lint = || {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("lint")
            .current_dir(dir.path())
            .env("RASP_CACHE_DIR", cache.path())
            .output()
            .unwrap()
    };
    for run in ["first", "repeated"] {
        let output = lint();
        assert_eq!(output.status.code(), Some(0), "{run}: {output:?}");
    }
    write("a.py", "y = 2\n");
    let output = lint();
    assert_eq!(output.status.code(), Some(0), "after an edit: {output:?}");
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

#[cfg(feature = "python")]
#[test]
fn the_number_of_threads_for_scripts_holds_beside_ruff_configs() {
    let nested: [&[&str]; 3] = [&[], &["a"], &["a", "b", "c"]];
    for folders in nested {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join("a.js"), "export const a = 1;\n").unwrap();
        for folder in folders {
            let folder = dir.path().join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("ruff.toml"), "line-length = 90\n").unwrap();
        }
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--threads=1", "--format=default"])
            .current_dir(dir.path())
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let text =
            String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
        assert!(text.contains("using 1 threads"), "{folders:?}: {text}");
    }
}
