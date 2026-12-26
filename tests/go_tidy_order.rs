#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

const FIRST: &str =
    "go: example.com/a imports\\n\\texample.com/a/one: module lookup disabled by GOPROXY=off";
const SECOND: &str = "go: example.com/b@v1.0.0: module lookup disabled by GOPROXY=off";
const THIRD: &str = "go: example.com/c@v1.0.0: module lookup disabled by GOPROXY=off";

fn told(lines: [&str; 3]) -> String {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let write = |path: &Path, text: &str| {
        std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
    };
    std::fs::create_dir_all(dir.path().join(".git")).unwrap_or_else(|error| panic!("{error}"));
    write(
        &dir.path().join("go.mod"),
        "module example.com/app\n\ngo 1.22\n",
    );
    write(&dir.path().join("main.go"), "package main\n");
    let go = dir.path().join("fake-go");
    let lines = lines.join("\\n");
    write(
        &go,
        &format!(
            "#!/bin/sh\ncase $1 in mod) ;; vet) echo '{{}}'; exit 0 ;; *) exit 0 ;; esac\nprintf '{lines}\\n' >&2\nexit 1\n"
        ),
    );
    std::fs::set_permissions(&go, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|error| panic!("{error}"));
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "."])
        .current_dir(dir.path())
        .env("RASP_GO", &go)
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let all = String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();
    all.lines()
        .find(|line| line.contains("is tidy: "))
        .map_or_else(|| panic!("no reason was told: {all}"), ToOwned::to_owned)
}

#[test]
fn a_go_mod_tidy_that_fails_tells_the_same_reason_in_any_order() {
    let told_first = told([FIRST, SECOND, THIRD]);
    assert!(
        told_first.contains("modules that are not downloaded"),
        "{told_first}"
    );
    assert_eq!(told([THIRD, SECOND, FIRST]), told_first);
    assert_eq!(told([SECOND, FIRST, THIRD]), told_first);
}
