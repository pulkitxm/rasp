use std::fmt::Write as _;
use std::process::Command;

fn check(schema: &str, env: &str) -> Vec<String> {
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
fn a_comment_after_the_equals_sign_is_no_value() {
    let found = check(
        "# @required\nKEY=\n# @type=int\nPORT=\nCOLOR=\n",
        "KEY= # the key of the shop\nPORT=\t# 3000\nCOLOR=#ff0000\n",
    );
    assert_eq!(found, ["1 KEY is required but empty"]);
}

#[test]
fn the_first_comment_behind_a_value_ends_it() {
    let found = check(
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
        let found = check(schema, env);
        assert_eq!(
            found,
            [format!("{line} quoted value is never closed")],
            "{message} {env}"
        );
    }
    let found = check(schema, "A=\"one\ntwo\" # two lines\nB='x\n\ny'\nC=`z`\n");
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn every_way_to_set_a_variable_is_read() {
    let found = check(
        "# @type=url\nLINK=\n# @type=int\nPORT=\nNAME=\n",
        "LINK: https://example.com/?a=b\nexport\tPORT=3000\nNAME : x=y\n",
    );
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn a_reference_to_another_variable_has_its_value() {
    let found = check(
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
    assert_eq!(check(schema, &env), ["2 A must be an integer"]);
}
