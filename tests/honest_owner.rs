#![cfg(all(unix, feature = "python"))]

use std::io::Write as _;
use std::os::unix::fs::{PermissionsExt as _, chown};
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};

const USER: u32 = 65534;

fn rasp(root: &Path, args: &[&str]) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .uid(USER)
        .gid(USER)
        .env("HOME", root)
        .env("RASP_CACHE_DIR", root.join(".git/cache"))
        .env_remove("GITHUB_ACTIONS")
        .output()
}

#[test]
fn a_python_file_that_went_to_another_owner_is_not_clean_from_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let file = root.join("closed.py");
    std::fs::write(&file, "a = 1\n").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_hours(1))
        .unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    let given = [&file, &root.join(".git"), &root]
        .iter()
        .all(|path| chown(path, Some(USER), Some(USER)).is_ok());
    if !given || rasp(&root, &["--version"]).is_err() {
        drop(writeln!(
            std::io::stderr(),
            "skipped: this user cannot give a file to another owner"
        ));
        return;
    }
    let commands: [&[&str]; 3] = [&["fmt", "--check"], &["lint"], &["check"]];
    for args in commands {
        for _ in 0..2 {
            let output = rasp(&root, args).unwrap();
            assert_eq!(output.status.code(), Some(0), "{args:?} {output:?}");
        }
    }
    chown(&file, Some(0), Some(0)).unwrap();
    for args in commands {
        let output = rasp(&root, args).unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?} {output:?}");
        let said = String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr);
        assert!(said.contains("closed.py"), "{args:?} {said}");
    }
}
