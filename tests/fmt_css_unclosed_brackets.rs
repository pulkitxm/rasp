#![cfg(feature = "js")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const LEVELS: usize = 40;
const LONGEST_RUN: Duration = Duration::from_mins(1);

const REFUSED: &[(&str, &str, &str, &str, &str, &str)] = &[
    ("value-url.css", "a { b: ", "url(", "", "", " }\n"),
    ("custom-property.css", "a { --b: ", "url(", "", "", " }\n"),
    (
        "media-url.css",
        "@media ",
        "url(",
        "",
        "",
        " { a { b: c } }\n",
    ),
    ("closed-rules.css", "", "a:b{", "x", "}", "\n"),
    ("value-parenthesis.scss", "a { b: ", "(", "", "", " }\n"),
    ("value-url.scss", "a { b: ", "url(", "", "", " }\n"),
    ("variable.scss", "$a: ", "(b ", "", "", ";\n"),
    ("include.scss", "a { @include a(", "-(", "", "", "); }\n"),
    ("closed-functions.scss", "a { b: ", "f(", "x !", ")", " }\n"),
    ("closed-calc.scss", "a { b: ", "(calc(", "x !", "))", " }\n"),
    (
        "closed-if.scss",
        "@if ",
        "m.f(",
        "x !",
        ")",
        " { a { b: c } }\n",
    ),
    (
        "closed-selector.scss",
        "a",
        ":is(a ",
        "x !",
        ")",
        " { b: c }\n",
    ),
    ("closed-rules.scss", "", "a:b c{", "x", "}", "\n"),
    ("wrong-closer.scss", "a { b: ", "min(", "x", "]", " }\n"),
    ("value-url.less", "a { b: ", "url(", "", "", " }\n"),
    (
        "media-url.less",
        "@media ",
        "url(",
        "",
        "",
        " { a { b: c } }\n",
    ),
    (
        "closed-rulesets.less",
        "@layer ",
        "@r: {",
        "x !",
        "}",
        ";\n",
    ),
];

const SOUND: &[(&str, &str, &str)] = &[
    ("sound.css", "a{b:c;}", "a {\n  b: c;\n}\n"),
    (
        "sound.scss",
        "$a:(b:(c:1));a{&:hover{b:map.get($a,b)}}",
        "$a: (\n  b: (\n    c: 1,\n  ),\n);\na {\n  &:hover {\n    b: map.get($a, b);\n  }\n}\n",
    ),
    (
        "sound.less",
        ".m(@a:1){b:(@a+1)}a{.m(2);}",
        ".m(@a:1) {\n  b: (@a+1);\n}\na {\n  .m(2);\n}\n",
    ),
];

fn project(files: &[(&str, String)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in files {
        std::fs::write(root.join(rel), text).unwrap();
    }
    (dir, root)
}

fn limited(args: &[&str]) -> Command {
    let mut command = if cfg!(target_os = "linux") {
        let mut command = Command::new("sh");
        _ = command
            .arg("-c")
            .arg(r#"ulimit -v 6000000 && exec "$0" "$@""#)
            .arg(env!("CARGO_BIN_EXE_rasp"));
        command
    } else {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
    };
    _ = command.args(args);
    command
}

fn rasp(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let mut child = limited(args)
        .current_dir(root)
        .env("RAYON_NUM_THREADS", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > LONGEST_RUN {
            child.kill().unwrap();
            _ = child.wait().unwrap();
            panic!("rasp {args:?} still ran after {LONGEST_RUN:?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let output: Output = child.wait_with_output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), text)
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

fn nested(before: &str, open: &str, inner: &str, close: &str, after: &str) -> String {
    format!(
        "{before}{}{inner}{}{after}",
        open.repeat(LEVELS),
        close.repeat(LEVELS)
    )
}

fn assert_failed(text: &str, rel: &str) {
    assert!(
        text.lines()
            .any(|line| line.starts_with(&format!("failed {rel} "))),
        "{rel} not reported in {text}"
    );
}

#[test]
fn nested_brackets_that_do_not_parse_are_reported_in_little_time_and_memory() {
    let refused: Vec<(&str, String)> = REFUSED
        .iter()
        .map(|(rel, before, open, inner, close, after)| {
            (*rel, nested(before, open, inner, close, after))
        })
        .collect();
    let mut files = refused.clone();
    files.extend(
        SOUND
            .iter()
            .map(|(rel, text, _)| (*rel, (*text).to_owned())),
    );
    let (_dir, root) = project(&files);

    let (code, text) = rasp(&root, &["fmt", "--check", "."]);
    assert_eq!(code, Some(2), "{text}");
    for (rel, original) in &files {
        assert_eq!(&read(&root, rel), original, "--check rewrote {rel}");
    }
    for (rel, _) in &refused {
        assert_failed(&text, rel);
    }

    let (code, text) = rasp(&root, &["fmt", "."]);
    assert_eq!(code, Some(2), "{text}");
    for (rel, original) in &refused {
        assert_failed(&text, rel);
        assert_eq!(&read(&root, rel), original, "{rel} was rewritten");
    }
    for (rel, _, formatted) in SOUND {
        assert_eq!(&read(&root, rel), formatted, "{rel}");
    }
}

#[test]
fn nested_brackets_that_parse_are_formatted_and_stay_formatted() {
    let open = "(".repeat(LEVELS);
    let ranges = format!("{open}x{}", ":1)".repeat(LEVELS));
    let raw = format!("{open}x !{}", ")".repeat(LEVELS));
    let files = [
        (
            "container.scss",
            format!("@container {ranges} {{a{{b:c}}}}"),
            format!("@container {ranges} {{\n  a {{\n    b: c;\n  }}\n}}\n"),
        ),
        (
            "custom-property.scss",
            format!("a{{--b: {raw}}}"),
            format!("a {{\n  --b: {raw};\n}}\n"),
        ),
    ];
    let sources: Vec<(&str, String)> = files
        .iter()
        .map(|(rel, source, _)| (*rel, source.clone()))
        .chain([("map.scss", format!("$a: {ranges};\n"))])
        .collect();
    let (_dir, root) = project(&sources);

    let (code, text) = rasp(&root, &["fmt", "."]);
    assert_eq!(code, Some(0), "{text}");
    for (rel, _, formatted) in &files {
        assert_eq!(&read(&root, rel), formatted, "{rel}");
    }
    let compact = |text: &str| -> String {
        text.chars()
            .filter(|c| !c.is_whitespace() && *c != ',')
            .collect()
    };
    assert_eq!(
        compact(&read(&root, "map.scss")),
        compact(&format!("$a: {ranges};"))
    );
    let (code, text) = rasp(&root, &["fmt", "--check", "."]);
    assert_eq!(code, Some(0), "{text}");
}
