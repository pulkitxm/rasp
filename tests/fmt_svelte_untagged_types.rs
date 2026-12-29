#![cfg(all(feature = "markup", feature = "js"))]

use std::path::Path;
use std::process::Command;

fn rasp_ends(code: i32, dir: &Path, text: &str) -> String {
    let path = dir.join("a.svelte");
    std::fs::write(&path, text).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "."])
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(code), "{said}");
    assert_eq!(said.contains("holds code that does not parse"), code == 2);
    std::fs::read_to_string(&path).unwrap()
}

fn check_ends(code: i32, source: &str, expected: &str) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    assert_eq!(rasp_ends(code, dir.path(), source), expected);
    assert_eq!(
        rasp_ends(code, dir.path(), expected),
        expected,
        "second run"
    );
}

fn check(source: &str, expected: &str) {
    check_ends(0, source, expected);
}

#[test]
fn a_script_with_types_and_no_lang_is_formatted() {
    check(
        r#"<script context="module">
export type A = { b:string }
</script>

<script>
interface A { b:string }
let a:A = $state({ b:'c' })
let c = a as A;
</script>

<p>{a.b}</p>
"#,
        r#"<script context="module">
  export type A = { b: string };
</script>

<script>
  interface A {
    b: string;
  }
  let a: A = $state({ b: "c" });
  let c = a as A;
</script>

<p>{a.b}</p>
"#,
    );
}

#[test]
fn a_script_in_plain_js_or_with_an_error_prints_as_before() {
    check(
        "<script>\nlet a = b < c > (d)\n</script>\n\n<p>{a}</p>\n",
        "<script>\n  let a = (b < c) > d;\n</script>\n\n<p>{a}</p>\n",
    );
    let broken = "<script>\n  let a = ;\n  const   b = 1\n</script>\n\n<p>a</p>\n";
    check_ends(2, broken, broken);
}
