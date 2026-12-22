use std::process::Command;

const LINES: &[&str] = &[
    "const q = /'/g;",
    "const q = /\"/g;",
    "const q = /`/g;",
    "const q = /[`/]/;",
    "const q = /\\/*/;",
    "const q = x.replace(/'/g, \"\\\\'\");",
    "if (q) /'/.test(q);",
    "const q = [/\"/, 1 / 2];",
    "const q = a / b / \"c\";",
    "const q = x++ / 2; // it's",
    "const q = {}; /* { */",
    "/* see http://example.com */",
    "/* a /* b */",
    "/* don't */",
    "const q = `${\"}\"}`;",
    "const q = `a/*b`;",
];

fn formatted(source: &str) -> String {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join("a.svelte");
    std::fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", "a.svelte"])
        .current_dir(project.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{source}");
    std::fs::read_to_string(&path).unwrap()
}

#[test]
fn template_literals_after_a_regex_or_a_comment_keep_their_text() {
    for line in LINES {
        let script = format!("<script>\n  {line}\n  let a = `b\n    c`;\n</script>\n");
        assert_eq!(formatted(&script), script);
    }
}
