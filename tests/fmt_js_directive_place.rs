#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

fn assert_formats(source: &str, formatted: &str) {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    for source in [source, formatted] {
        let output = prettier::format_stdin(rasp, &["fmt"], "a.ts", source);
        assert_eq!(output.status.code(), Some(0), "{source}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            formatted,
            "{source}"
        );
    }
}

#[test]
fn a_directive_stays_above_the_member_it_is_for() {
    assert_formats(
        "foo\n  // @ts-ignore\n  .bar.baz();\n",
        "foo\n  // @ts-ignore\n  .bar.baz();\n",
    );
    assert_formats(
        "foo.a\n  // @ts-expect-error\n  .bar.baz().qux();\n",
        "foo.a\n  // @ts-expect-error\n  .bar.baz()\n  .qux();\n",
    );
    assert_formats(
        "foo\r\n  // @ts-ignore\r\n  .bar?.baz();\r\n",
        "foo\n  // @ts-ignore\n  .bar?.baz();\n",
    );
    assert_formats(
        "foo\n  // @ts-ignore\n  .bar. // @ts-ignore\n  baz();\n",
        "foo\n  // @ts-ignore\n  .bar // @ts-ignore\n  .baz();\n",
    );
    assert_formats(
        "foo().a. // @ts-ignore\n bar();\n",
        "foo()\n  .a // @ts-ignore\n  .bar();\n",
    );
}

#[test]
fn a_directive_stays_above_the_type_it_is_for() {
    assert_formats(
        "type T = B[\n  // @ts-ignore\n  \"missing\"];\n",
        "type T = B[\n  // @ts-ignore\n  \"missing\"\n];\n",
    );
    assert_formats(
        "type T = B[ /* c */ // @ts-ignore\n  \"missing\"];\n",
        "type T = B[ /* c */ // @ts-ignore\n  \"missing\"\n];\n",
    );
    assert_formats(
        "type T = B extends\n  // @ts-expect-error\n  Missing ? 1 : 2;\n",
        "type T = B extends\n  // @ts-expect-error\n  Missing\n  ? 1\n  : 2;\n",
    );
    assert_formats(
        "function f(x): x is\n  // @ts-ignore\n  Missing {}\n",
        "function f(x): x is\n  // @ts-ignore\n  Missing {}\n",
    );
}

#[test]
fn a_comment_before_a_non_null_assertion_keeps_it_on_its_line() {
    prettier::assert_matches_prettier(
        "a.ts",
        "this.foo.bar /* ok */!.baz(function(){a;}).then(x=>{b;}).catch(y=>{c;});\n",
    );
    assert_formats(
        "a.b() /* c */!.d(() => {e;}).f(() => {g;}).h(() => {i;});\n",
        "a.b() /* c */!\n  .d(() => {\n    e;\n  })\n  .f(() => {\n    g;\n  })\n  .h(() => {\n    i;\n  });\n",
    );
}
