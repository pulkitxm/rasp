#![cfg(feature = "js")]

use std::io::Write as _;
use std::process::{Command, Stdio};

fn formatted(text: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", "page.html"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn two_types_in_comments_are_not_one_template_tag() {
    let source = "<script>\n  f( 1);\n  const d = {\n    /** @type {{ a: string } | undefined} */\n    s: 1,\n  };\n  /** @param {A & { b?: number }} event */\n  function g(event) {}\n</script>\n";
    assert_eq!(formatted(source), source.replace("f( 1)", "f(1)"));
    let twice = "<script>\n  /** @type {{ a: {{ b: 1 } | 2} */\n  f( 1);\n  /** @type {{ c: 1 }} */\n  g( 2);\n  /* }} */\n</script>\n";
    assert_eq!(
        formatted(twice),
        twice.replace("f( 1)", "f(1)").replace("g( 2)", "g(2)")
    );
}

#[test]
fn a_template_tag_with_a_comment_mark_beside_it_stays_a_tag() {
    for tag in [
        "{{/* note */}}",
        "{{ x | replace \"*/\" \"\" }}",
        "{{- /* a */ x -}}",
    ] {
        for before in ["// see src/*.js", "const glob = \"src/*.js\";"] {
            let source =
                format!("<script>\n  {before}\n  f( 1);\n  const c = '{tag}';\n</script>\n");
            assert_eq!(formatted(&source), source.replace("f( 1)", "f(1)"));
        }
    }
    let within = "<script>\n  /* {{ a }} and {{#if b}} */\n  f( 1);\n  /* {{/if}} */\n  const c = \"{{ d }}\";\n</script>\n";
    assert_eq!(formatted(within), within.replace("f( 1)", "f(1)"));
}
