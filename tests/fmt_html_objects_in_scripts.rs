#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = r#"<!doctype html>
<html>
  <body>
    <script>
      const ending = kind => `a.${{ text: 'txt', page: "html" }[kind]}`;
      function show() { if (ending) { list.forEach(one => { one.open() })}}
      const call = first(()=>{{ let a = 1; use(a) } return 2});
      if (a) { while (b) { c() }}
    </script>
  </body>
</html>
"#;

#[test]
fn an_object_in_a_script_is_no_template_tag() {
    assert_matches_prettier("a.html", SOURCE);
}

#[test]
fn a_template_tag_in_a_script_stays_as_written() {
    for tag in [
        "{{ value|tojson }}",
        "{{ {'a': 1}[key] }}",
        "{{ text|default('}')  }}",
        "{{!  a } b  }}",
        "{{--  a } b  --}}",
    ] {
        let source = format!("<script>\n  const a = '{tag}'  ;\n  const b = `{tag}`;\n</script>\n");
        let expected = source.replace("  ;", ";");
        let out = prettier::format_stdin(
            env!("CARGO_BIN_EXE_rasp").as_ref(),
            &["fmt"],
            "a.html",
            &source,
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout), expected, "{tag}");
    }
}
