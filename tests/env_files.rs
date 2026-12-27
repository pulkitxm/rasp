use std::path::Path;
use std::process::Command;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn check(dir: &Path) -> (i32, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["env", "check"])
        .current_dir(dir)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .output()
        .unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let said = format!("{}{}", text(&output.stdout), text(&output.stderr));
    (output.status.code().unwrap(), said)
}

fn checked(files: &[(&str, &str)]) -> (i32, String) {
    check(project(files).path())
}

#[test]
fn a_file_that_the_config_names_is_read_in_every_folder() {
    let schema = "[env]\nfiles = [\"target/.env\"]\n[env.vars.A]\ntype = \"int\"\n";
    let (code, said) = checked(&[("rasp.toml", schema), ("target/.env", "A=x\n")]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("target/.env"), "{said}");
}

#[test]
fn a_name_or_a_glob_without_a_file_gets_a_warning() {
    let schema =
        "[env]\nfiles = [\".env\", \"config/x.env\", \"nope*\", \"./*.env\"]\n[env.vars.A]\n";
    let (code, said) = checked(&[("rasp.toml", schema), (".env", "A=1\n")]);
    assert_eq!(code, 0, "{said}");
    for wanted in [
        "[env].files names config/x.env, which is not there",
        "[env].files has nope*, which matches no file",
    ] {
        assert!(said.contains(wanted), "{wanted}: {said}");
    }
    assert_eq!(said.matches("warning:").count(), 2, "{said}");
}

#[test]
fn an_example_that_is_not_there_is_an_error() {
    let schema = "[env]\nexample = \"env.sample\"\n[env.vars.A]\n";
    let (code, said) = checked(&[("rasp.toml", schema), (".env", "A=1\n")]);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("[env].example names env.sample"), "{said}");
}

#[cfg(unix)]
#[test]
fn only_an_unreadable_folder_that_a_glob_reaches_stops_the_check() {
    use std::os::unix::fs::PermissionsExt as _;

    for (closed, mode, wanted) in [("apps/b", 0o000, 2), ("data", 0o000, 0), ("", 0o311, 2)] {
        let schema = "[env]\nfiles = [\"apps/*/.env\"]\n[env.vars.A]\n";
        let files = [
            ("rasp.toml", schema),
            ("apps/a/.env", "A=1\n"),
            ("apps/b/.env", "B=1\n"),
            ("data/x", ""),
        ];
        let project = project(&files);
        let folder = project.path().join(closed);
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
        if std::fs::read_dir(&folder).is_ok() {
            return;
        }
        let (code, said) = check(project.path());
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        if wanted == 2 {
            assert_eq!(code, 2, "{said}");
            let named = if closed.is_empty() { "." } else { closed };
            assert!(said.contains(&format!("cannot read {named}")), "{said}");
        } else {
            assert!(!said.contains("cannot read data"), "{said}");
        }
    }
}
