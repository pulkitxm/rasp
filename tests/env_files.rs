use std::fmt::Write as _;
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

fn found_in(schema: &str, env: &str) -> Vec<String> {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join(".git")).unwrap();
    std::fs::write(folder.path().join(".env.schema"), schema).unwrap();
    std::fs::write(folder.path().join(".env"), env).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["env", "check", "--format", "json"])
        .current_dir(folder.path())
        .env_remove("GITHUB_ACTIONS")
        .env_remove("CI")
        .env("RASP_TEST_PORT", "8080")
        .env_remove("RASP_TEST_UNSET")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let read: serde_json::Value = serde_json::from_str(&text)
        .unwrap_or_else(|_| panic!("{text}{}", String::from_utf8_lossy(&output.stderr)));
    read["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| format!("{} {}", found["line"], found["message"].as_str().unwrap()))
        .collect()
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
    let schema = "[env]\nexample = \"env.txt\"\n[env.vars.A]\n";
    let (code, said) = checked(&[("rasp.toml", schema), (".env", "A=1\n")]);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("[env].example names env.txt"), "{said}");
}

#[test]
fn a_file_is_layered_on_the_env_file_of_its_own_folder() {
    let schema = "[env]\nfiles = [\"apps/*/.env\", \"apps/*/.env.*\", \"apps/*/*.env\"]\n[env.vars.PORT]\n[env.vars.DB]\ntype = \"url\"\nrequired = true\n";
    let mut files = vec![
        ("rasp.toml", schema),
        ("apps/api/.env", "PORT=1\n"),
        ("apps/web/.env", "DB=http://w/db\n"),
        ("apps/web/.env.local", "PORT=1\n"),
        ("apps/web/prod.env", "PORT=1\n"),
    ];
    for has_root in [false, true] {
        if has_root {
            files.push((".env", "DB=http://root/db\n"));
        }
        let (code, said) = checked(&files);
        assert_eq!(code, 1, "{said}");
        assert_eq!(
            said.matches("DB is required but not set").count(),
            2,
            "{said}"
        );
        for file in ["apps/api/.env", "apps/web/prod.env"] {
            assert!(said.contains(file), "{file}: {said}");
        }
        assert!(!said.contains("apps/web/.env.local"), "{said}");
    }
}

#[test]
fn a_dollar_behind_a_backslash_in_double_quotes_stays() {
    let env = r#"USER_NAME=bob
PW="ab\$USER_NAME"
BRACED="\${USER_NAME}-$USER_NAME"
AGAIN=$PW
PLAIN="a\$5"
ONE='ab\$USER_NAME'
"#;
    let names = ["PW", "BRACED", "AGAIN", "PLAIN", "ONE"];
    let prints = names.map(|name| format!("printenv {name} >> out.txt"));
    let config = format!(
        "[tasks.show]\nrun = '{}'\nenv_file = \".env\"\ncache = false\n",
        prints.join("; ")
    );
    let dir = project(&[("rasp.toml", &config), (".env", env)]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["run", "show"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let got = std::fs::read_to_string(dir.path().join("out.txt")).unwrap();
    let wanted = "ab$USER_NAME\n${USER_NAME}-bob\nab$USER_NAME\na$5\nab\\$USER_NAME\n";
    assert_eq!(got.replace("\r\n", "\n"), wanted);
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

#[test]
fn a_comment_after_the_equals_sign_is_no_value() {
    let found = found_in(
        "# @required\nKEY=\n# @type=int\nPORT=\nCOLOR=\n",
        "KEY= # the key of the shop\nPORT=\t# 3000\nCOLOR=#ff0000\n",
    );
    assert_eq!(found, ["1 KEY is required but empty"]);
}

#[test]
fn the_first_comment_behind_a_value_ends_it() {
    let found = found_in(
        "# @type=int\nA=\n# @type=int\nB=\nC=\n",
        "A=1\t# one #two\nB=2 \t#x # y\nC=a#b\n",
    );
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn an_open_quote_hides_no_other_variable() {
    let schema = "# @required\nA=\n# @required\nB=\n# @required\nC=\n";
    let message = "1 A sets a quote";
    for (env, line) in [
        ("A=\"one\nB=\"two\"\nC=three\n", 1),
        ("A=\"one\nB=two\nC=three\n", 1),
        ("B='two'\nA='it is\nC=three # it's\n", 2),
    ] {
        let found = found_in(schema, env);
        assert_eq!(
            found,
            [format!("{line} quoted value is never closed")],
            "{message} {env}"
        );
    }
    let found = found_in(schema, "A=\"one\ntwo\" # two lines\nB='x\n\ny'\nC=`z`\n");
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn every_way_to_set_a_variable_is_read() {
    let found = found_in(
        "# @type=url\nLINK=\n# @type=int\nPORT=\nNAME=\n",
        "LINK: https://example.com/?a=b\nexport\tPORT=3000\nNAME : x=y\n",
    );
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn a_reference_to_another_variable_has_its_value() {
    let found = found_in(
        "# @type=int\nPORT=\n# @type=int\nWEB=\n# @type=url\nLINK=\n# @type=int\nSPARE=\n# @type=int\nOUTER=\n# @type=int\nPLAIN=\n# @type=int\nLOST=\nHOST=\n",
        &"PORT=3000\nHOST=\"shop.test\"\nWEB=${PORT}\nLINK=\"http://${HOST}:$PORT/x\"\nSPARE=@RASP_TEST_UNSET:-4000}\nOUTER=${RASP_TEST_PORT}\nPLAIN='${PORT}'\nLOST=${RASP_TEST_UNSET}\n"
            .replace('@', "${"),
    );
    assert_eq!(
        found,
        ["7 PLAIN must be an integer", "8 LOST must be an integer"]
    );
}

#[test]
fn references_that_multiply_each_other_do_not_fill_the_memory() {
    let mut env = "I=long\n".to_owned();
    for (name, next) in "ABCDEFGH".chars().zip("BCDEFGHI".chars()) {
        writeln!(env, "{name}={}", format!("${next}").repeat(30)).unwrap();
    }
    env.push_str("Z=${I}\n");
    let schema = "# @type=int\nA=\nB=\nC=\nD=\nE=\nF=\nG=\nH=\nI=\nZ=\n";
    assert_eq!(found_in(schema, &env), ["2 A must be an integer"]);
}
