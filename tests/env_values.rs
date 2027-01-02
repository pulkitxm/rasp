#[path = "support/project.rs"]
mod project;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use project::Project;

const SHOW: &str = r#"
[tasks.show]
run = "cat said.txt"
env_file = ".env"
cache = false
"#;

fn shown(env: &str, said: &str) -> String {
    let project = Project::new(SHOW);
    project.write(".env", env);
    project.write("said.txt", said);
    let report = project.beside("report.json");
    let report = format!("--report=json={}", report.display());
    let text = project.passes(&["run", "show", &report]);
    let kept = std::fs::read_to_string(project.beside("report.json")).unwrap();
    let kept: serde_json::Value = serde_json::from_str(&kept).unwrap();
    assert!(kept.to_string().contains("***"), "{kept}");
    text + &kept.to_string()
}

fn given(run: &str, env: &str) -> String {
    let project = Project::new(&format!(
        "[tasks.give]\nrun = '''\n{run}\n'''\nenv_file = '.env'\ncache = false\n"
    ));
    project.write(".env", env);
    drop(project.passes(&["run", "give"]));
    std::fs::read_to_string(project.root().join("dist")).unwrap()
}

#[test]
fn a_value_is_hidden_in_every_way_that_tools_write_it() {
    let said = shown(
        "TOKEN=\"it's a p@ss/w&rd=<\u{e9}>\"\n",
        &[
            r#""it's a p@ss\/w&rd=<\u00e9>""#,
            "\"it's a p@ss/w\\u0026rd=\\u003c\u{e9}\\u003e\"",
            "it%27s+a+p%40ss%2Fw%26rd%3D%3C%C3%A9%3E",
            "it's%20a%20p%40ss%2fw%26rd%3d%3c%c3%a9%3e",
            "it's%20a%20p@ss/w&rd=%3C%C3%A9%3E",
            "+ : 'it'\\''s a p@ss/w&rd=<\u{e9}>'",
            "+ : 'it'\"'\"'s a p@ss/w&rd=<\u{e9}>'",
            "it\\'s\\ a\\ p@ss/w\\&rd=\\<\u{e9}\\>",
            "it&#39;s a p@ss/w&amp;rd=&lt;\u{e9}&gt;",
            "69742773206120704073732f772672643d3cc3a93e",
            "69742773206120704073732F772672643D3CC3A93E",
        ]
        .join("\n"),
    );
    for part in ["ss/", "ss\\/", "ss%2", "rd", "7372", "7264"] {
        assert!(!said.contains(part), "{part} is in {said}");
    }
}

#[test]
fn a_value_with_colors_in_it_is_hidden() {
    let said = shown(
        "TOKEN=first-middle-last\n",
        "a first-\u{1b}[01;31m\u{1b}[Kmiddle\u{1b}[m\u{1b}[K-last b\n\u{1b}[1mfirst-middle-last\u{1b}[0m c\n",
    );
    for part in ["first", "middle", "last"] {
        assert!(!said.contains(part), "{part} is in {said}");
    }
    assert!(said.contains(" b\n"), "{said}");
}

#[test]
fn a_value_in_base64_over_several_lines_is_hidden() {
    let lines: String = (0..8_u8)
        .map(|line| {
            let bytes: Vec<u8> = (0..48_u8)
                .map(|at| line.wrapping_mul(31) ^ at.wrapping_mul(7))
                .collect();
            BASE64_STANDARD.encode(bytes) + "\n"
        })
        .collect();
    for width in [64, 76] {
        let encoded = BASE64_STANDARD.encode(format!("user:{lines}"));
        let wrapped: Vec<&str> = encoded
            .as_bytes()
            .chunks(width)
            .map(|line| std::str::from_utf8(line).unwrap())
            .collect();
        let said = shown(&format!("KEY=\"{lines}\"\n"), &wrapped.join("\n"));
        let later = encoded.get(12..).unwrap().as_bytes();
        for part in later.windows(12) {
            let part = std::str::from_utf8(part).unwrap();
            assert!(!said.contains(part), "{part} is in {said}");
        }
    }
}

#[test]
fn a_very_long_value_is_hidden_in_base64_too() {
    let mut state = 7_u32;
    let value: String = (0..60_000)
        .map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            char::from(b'a' + u8::try_from((state >> 16) % 26).unwrap())
        })
        .collect();
    let encoded = BASE64_STANDARD.encode(&value);
    let wrapped: Vec<&str> = encoded
        .as_bytes()
        .chunks(76)
        .map(|line| std::str::from_utf8(line).unwrap())
        .collect();
    let said = shown(
        &format!("KEY={value}\n"),
        &format!("{value}\n{encoded}\n{}\n", wrapped.join("\n")),
    );
    assert!(said.len() < 12_000, "{} bytes", said.len());
    let part = encoded.get(4000..4012).unwrap();
    assert!(!said.contains(part), "{said}");
}

#[test]
fn a_dollar_that_stands_for_itself_stays() {
    let env = "WORD=\"pa\\$NAME\"\nBARE=pa\\${NAME}\nNAME=gone\nHARD='x$NAME'\nLINK=\"u:${HARD}@h\"\nCHAIN=$LINK/$NAME\n";
    let said = given(
        "printf '%s\\n' \"$WORD\" \"$BARE\" \"$LINK\" \"$CHAIN\" > dist",
        env,
    );
    assert_eq!(said, "pa$NAME\npa${NAME}\nu:x$NAME@h\nu:x$NAME@h/gone\n");
}

#[test]
fn a_variable_may_name_itself_and_a_default() {
    let project = Project::new(
        "[tasks.give]\nrun = 'echo \"$HOST\" > dist'\nenv_file = '.env'\ncache = false\n",
    );
    for (env, outer, wanted) in [
        ("HOST=$<RASP_TEST_OUTER:-localhost>", "", "localhost"),
        ("HOST=$<HOST:-localhost>", "", "localhost"),
        ("HOST=$<HOST:-localhost>:80", "shop.test", "shop.test:80"),
        ("HOST=$HOST:80", "shop.test", "shop.test:80"),
    ] {
        project.write(".env", &env.replace('<', "{").replace('>', "}"));
        let mut command = project.command(&["run", "give"]);
        let command = command.env("RASP_TEST_OUTER", outer).env("HOST", outer);
        let out = command.output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let said = std::fs::read_to_string(project.root().join("dist")).unwrap();
        assert_eq!(said.trim(), wanted, "{env}");
    }
}

#[test]
fn a_file_that_cannot_hold_secrets_is_told_before_anything_runs() {
    let project = Project::new(
        "[deploy.site]\nrun = 'echo ran >> $LOG'\nenv_file = '.env'\nneeds_env = 'TOKEN'\n",
    );
    let path = project.root().join(".env");
    std::fs::create_dir_all(&path).unwrap();
    let said = project.fails(&["deploy"], 2);
    assert!(said.contains(".env, and that is a folder"), "{said}");
    std::fs::remove_dir(&path).unwrap();
    project.write(".env", "A=1\nTOKEN=abcd\0efgh\n");
    let said = project.fails(&["deploy"], 2);
    assert!(said.contains(".env:2: TOKEN holds a null byte"), "{said}");
    std::fs::write(&path, b"\xff\xfeT\0O\0").unwrap();
    let said = project.fails(&["deploy"], 2);
    assert!(said.contains("save it as UTF-8"), "{said}");
    assert_eq!(project.said(), "");
}

#[test]
fn a_tracked_file_is_refused_however_its_name_is_written() {
    let project = Project::new("[tasks.give]\nrun = 'echo ran >> $LOG'\nenv_file = '.env.other'\n");
    project.write(".ENV.Other", "TOKEN=abcd1234\n");
    drop(project.git(&["add", "-f", ".ENV.Other"]));
    let said = project.fails(&["run", "give"], 2);
    let is_one_file = project.root().join(".env.other").is_file();
    let why = if is_one_file {
        "git tracks that file"
    } else {
        "which is not there"
    };
    assert!(said.contains(why), "{said}");
    if !is_one_file {
        project.write(".env.other", "TOKEN=abcd1234\n");
        drop(project.passes(&["run", "give"]));
        drop(project.git(&["add", "-N", "-f", ".env.other"]));
        let said = project.fails(&["run", "give"], 2);
        assert!(said.contains("git tracks that file"), "{said}");
    }
}

#[test]
fn a_long_log_of_a_server_starts_with_no_part_of_a_value() {
    let token = "first-part-of-it-middle-part-of-it-last-part-of-it";
    let project = Project::new(
        "[tasks.serve]\nrun = 'cat said.txt; exit 1'\nserves = 'http://127.0.0.1:9/'\nenv_file = '.env'\n",
    );
    project.write(".env", &format!("TOKEN={token}\n"));
    project.write("said.txt", &format!("{token} and more\n").repeat(1500));
    let said = project.fails(&["run", "serve"], 1);
    assert!(said.contains("*** and more"), "{said}");
    assert!(!said.contains("of-it and"), "{said}");
}
