use std::path::Path;
use std::process::Command;

fn rasp(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("RASP_NO_DAEMON", "1")
        .env("CI", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let said = [out.stdout, out.stderr].concat();
    (
        out.status.code(),
        String::from_utf8_lossy(&said).into_owned(),
    )
}

#[test]
fn a_translation_gets_the_key_of_the_source() {
    for (ending, source, before, reply, after) in [
        (
            "yaml",
            "\"t\\tb\":\n  Save. Go: y\n  b: x\n",
            "\"t\\tb\":\n  b: fx\n",
            r#"{"fr":{"t\tb.Save. Go":"fy"}}"#,
            "{\"t\\tb\":{\"b\":\"fx\",\"Save. Go\":\"fy\"}}",
        ),
        (
            "yaml",
            "v1.2:\n  Loading...: x\n  b: y\n",
            "{v1.2: {b: fy}}\n",
            r#"{"fr":{"v1.2.Loading...":"fx"}}"#,
            r#"{"v1.2":{"b":"fy","Loading...":"fx"}}"#,
        ),
        (
            "yaml",
            "a: x\n",
            "{}\n",
            r#"{"fr":{"a":"fx"}}"#,
            r#"{"a":"fx"}"#,
        ),
        (
            "yaml",
            "en:\n  a: x\n  b.c: y\n",
            "{fr: {a: fx}}\n",
            r#"{"fr":{"b.c":"fy"}}"#,
            r#"{"fr":{"a":"fx","b.c":"fy"}}"#,
        ),
        (
            "json",
            r#"{"n":{"Hi. You":"y","b":"x"},"Loading...":"l"}"#,
            r#"{"n":{"b":"fx"}}"#,
            r#"{"fr":{"n.Hi. You":"fy","Loading...":"fl"}}"#,
            r#"{"n":{"b":"fx","Hi. You":"fy"},"Loading...":"fl"}"#,
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        std::fs::create_dir(dir.join("messages")).unwrap();
        std::fs::write(dir.join("rasp.toml"), "[i18n]\nsource = \"en\"\n").unwrap();
        std::fs::write(dir.join(format!("messages/en.{ending}")), source).unwrap();
        let target = dir.join(format!("messages/fr.{ending}"));
        std::fs::write(&target, before).unwrap();
        std::fs::write(dir.join("reply"), reply).unwrap();
        let (code, said) = rasp(dir, &["i18n", "translate", "--apply", "reply"]);
        assert_eq!(code, Some(0), "{source}\n{said}");
        let text = std::fs::read_to_string(&target).unwrap();
        let now: serde_json::Value = serde_yaml_ng::from_str(&text).unwrap();
        let wanted: serde_json::Value = serde_json::from_str(after).unwrap();
        assert_eq!(now, wanted, "{source}\n{text}");
    }
}
