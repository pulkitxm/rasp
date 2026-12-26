use std::path::Path;
use std::process::Command;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    for (name, text) in files {
        let path = project.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap_or(&path))
            .unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
    }
    project
}

fn lint(root: &Path, args: &[&str]) -> (Vec<String>, Vec<String>) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json"])
        .args(args)
        .current_dir(root)
        .env("RASP_OFFLINE", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("RASP_BUF")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let shown = String::from_utf8_lossy(&output.stderr).into_owned();
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}: {shown}"));
    let list = |key: &str, show: &dyn Fn(&serde_json::Value) -> String| {
        let mut found: Vec<String> = report[key]
            .as_array()
            .unwrap_or_else(|| panic!("{report}"))
            .iter()
            .map(show)
            .collect();
        found.sort();
        found
    };
    let text = |value: &serde_json::Value| value.as_str().unwrap_or_default().replace('\\', "/");
    (
        list("diagnostics", &|found| {
            format!(
                "{}:{} {}",
                text(&found["path"]),
                found["line"],
                text(&found["rule"])
            )
        }),
        list("failed", &|failed| text(&failed["message"])),
    )
}

fn assert_ends(found: &[String], ends: &[&str]) {
    assert_eq!(found.len(), ends.len(), "{found:?}");
    for (found, end) in found.iter().zip(ends) {
        assert!(found.ends_with(end), "{found} {end}");
    }
}

const USER: &str = "syntax = \"proto3\";\npackage p.a.v1;\nmessage User {}\n";
const TEAM: &str = "syntax = \"proto3\";\npackage p.a.v1;\nimport \"p/a/v1/user.proto\";\nmessage Team {\n  User user = 1;\n}\n";

#[test]
fn a_folder_outside_of_the_current_one_is_linted_as_its_own_project() {
    let project = project(&[
        ("here/rasp.toml", ""),
        ("there/buf.yaml", "version: v2\nmodules:\n  - path: proto\n"),
        ("there/proto/p/a/v1/user.proto", USER),
        ("there/proto/p/a/v1/bad.proto", &TEAM.replace("Team", "bad")),
        ("other/proto/broken.proto", "message {\n"),
    ]);
    let here = project.path().join("here");
    let bad = ["there/proto/p/a/v1/bad.proto:4 buf/MESSAGE_PASCAL_CASE"];
    for target in ["../there", "../there/proto/p/a/v1/bad.proto"] {
        let (found, failed) = lint(&here, &[target]);
        assert_ends(&found, &bad);
        assert_eq!(failed, [""; 0], "{target}");
    }
    let (found, failed) = lint(&here, &["../other"]);
    let mut all = found.iter().chain(&failed);
    assert!(
        all.any(|line| line.contains("other/proto/broken.proto")),
        "{found:?} {failed:?}"
    );
}

#[test]
fn projects_outside_are_apart_from_each_other_and_from_the_current_one() {
    let user = "syntax = \"proto3\";\npackage foo.v1;\nmessage user {}\n";
    let project = project(&[
        ("here/rasp.toml", ""),
        ("here/foo/v1/user.proto", user),
        ("one/rasp.toml", ""),
        ("one/foo/v1/user.proto", user),
        ("two/.git/HEAD", ""),
        ("two/foo/v1/user.proto", user),
    ]);
    let here = project.path().join("here");
    let (found, failed) = lint(&here, &[".", "../one", "../two"]);
    let mut ends: Vec<&str> = found
        .iter()
        .map(|line| {
            let known = ["one/foo", "two/foo"];
            known
                .into_iter()
                .find(|name| line.contains(name))
                .unwrap_or("here")
        })
        .collect();
    ends.sort_unstable();
    assert_eq!(ends, ["here", "one/foo", "two/foo"], "{found:?}");
    assert_eq!(failed, [""; 0]);
}

#[test]
fn the_root_of_a_folder_outside_is_found_without_a_config() {
    let project = project(&[
        ("here/rasp.toml", ""),
        ("x/p/a/v1/user.proto", USER),
        ("x/p/a/v1/team.proto", TEAM),
        ("o/p/a/v1/user.proto", USER),
        (
            "o/p/a/v1/more/team.proto",
            &TEAM.replace("p.a.v1;", "p.a.v1.more;"),
        ),
    ]);
    let here = project.path().join("here");
    assert_eq!(lint(&here, &["../x/p/a/v1"]), (Vec::new(), Vec::new()));
    let (found, failed) = lint(&here, &["../o"]);
    assert!(
        !found.iter().any(|line| line.contains("COMPILE")),
        "{found:?}"
    );
    assert_eq!(failed, [""; 0]);
}

#[cfg(unix)]
#[test]
fn a_linked_file_is_linted_where_its_link_is() {
    let project = project(&[
        ("here/rasp.toml", ""),
        (
            "here/buf.yaml",
            "version: v2\nlint:\n  use: [MESSAGE_PASCAL_CASE]\n",
        ),
        (
            "there/m.proto",
            "syntax = \"proto3\";\npackage other;\nmessage m {}\n",
        ),
    ]);
    let here = project.path().join("here");
    std::os::unix::fs::symlink("../there/m.proto", here.join("m.proto"))
        .unwrap_or_else(|error| panic!("{error}"));
    let expected = vec!["m.proto:3 buf/MESSAGE_PASCAL_CASE".to_owned()];
    for target in [".", "m.proto", "../here/m.proto"] {
        assert_eq!(lint(&here, &[target]), (expected.clone(), Vec::new()));
    }
}
