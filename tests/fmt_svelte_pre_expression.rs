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

fn rasp(dir: &Path, text: &str) -> String {
    rasp_ends(0, dir, text)
}

fn check(source: &str, expected: &str) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    assert_eq!(rasp(dir.path(), source), expected);
    assert_eq!(rasp(dir.path(), expected), expected, "second run");
}

#[test]
fn expressions_in_preformatted_elements_are_formatted() {
    check(
        r#"<pre>a {x?1:2}
  <b class="q">c {  y }</b>  {@html f(a,b)}
	{"}"} { {a:1}.a }
</pre>
<pre>
  {JSON.stringify(first.value.nested.property, null, 2)} {second.value.nested.property.another}
</pre>
<div>
  <pre class="a">{JSON.stringify(first.value.nested.property, null, 2)} {second.value.nested.property.another}</pre>
</div>
<pre>{JSON.stringify(x,null,2)}</pre>
<pre>
{first.value.nested.property && second.value.nested.property && third.value.nested.property}
</pre>
<textarea a>
   {first.value.nested.property && second.value.nested.property && third.value.nested.property}
</textarea>
<pre>
{first.map((x) => { return x; })}
</pre>
"#,
        r#"<pre>a {x ? 1 : 2}
  <b class="q">c {y}</b>  {@html f(a, b)}
	{"}"} {{ a: 1 }.a}
</pre>
<pre>
  {JSON.stringify(first.value.nested.property, null, 2)} {second.value.nested
    .property.another}
</pre>
<div>
  <pre class="a">{JSON.stringify(first.value.nested.property, null, 2)} {second
      .value.nested.property.another}</pre>
</div>
<pre>{JSON.stringify(x, null, 2)}</pre>
<pre>
{first.value.nested.property &&
    second.value.nested.property &&
    third.value.nested.property}
</pre>
<textarea a>
   {first.value.nested.property &&
    second.value.nested.property &&
    third.value.nested.property}
</textarea>
<pre>
{first.map((x) => {
    return x;
  })}
</pre>
"#,
    );
}

#[test]
fn text_and_other_code_in_preformatted_elements_stay_as_written() {
    for (source, code) in [
        (
            "<pre>  a   b\n    {c  d} {e /* f */}\n{g // h\n}  </pre>\n",
            2,
        ),
        ("<pre>{#if a}  b\n c {/if}</pre>\n", 0),
        ("<pre\n  >a   <!-- b   --></pre\n>\n", 0),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        let formatted = rasp_ends(code, dir.path(), source);
        let body = |text: &str| {
            let start = text.find('>').unwrap() + 1;
            let end = text.rfind("</pre").unwrap();
            text.get(start..end).unwrap().to_owned()
        };
        assert_eq!(body(&formatted), body(source));
    }
}

#[test]
fn two_slashes_in_a_string_are_no_line_comment() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let source = "<pre>{  a   +  \"//\" } {  url(`https://a.b`)  }</pre>\n";
    let expected = "<pre>{a + \"//\"} {url(`https://a.b`)}</pre>\n";
    assert_eq!(rasp(dir.path(), source), expected);
}
