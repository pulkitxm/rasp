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
    assert_formats(
        "(window as any // prettier-ignore\n// @ts-ignore\n).foo.bar(1);\n",
        "(window as any // prettier-ignore\n// @ts-ignore\n).foo\n  .bar(1);\n",
    );
    assert_formats(
        "(w // @ts-ignore\n).foo.bar(1);\n(window as any // @ts-ignore\n).foo.bar(1);\n",
        "w // @ts-ignore\n  .foo.bar(1);\n(window as any) // @ts-ignore\n  .foo.bar(1);\n",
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

#[test]
fn a_directive_stays_above_the_type_of_a_member() {
    for directive in [
        "@ts-ignore",
        "@ts-expect-error",
        "eslint-disable-next-line no-x",
        "oxlint-disable-next-line no-x",
        "biome-ignore lint: x",
        "deno-lint-ignore no-x",
    ] {
        let line = format!("\n    // {directive}\n    Missing");
        let kept = format!(" // {directive}\n  Missing");
        for (before, after) in [
            ("interface I {\n  a:", ";\n}\n"),
            ("interface I {\n  a?:", ";\n}\n"),
            ("type T = [\n  a:", ",\n];\n"),
            ("type T = [\n  a?:", ",\n];\n"),
            ("type T = {\n  [K in Keys]:", ";\n};\n"),
            ("type T = {\n  [K in Keys as Name]:", ";\n};\n"),
            ("class C {\n  a:", ";\n}\n"),
        ] {
            assert_formats(
                &format!("{before}{line}{after}"),
                &format!("{before}{kept}{after}"),
            );
        }
        for before in ["K in", "K in Keys as"] {
            assert_formats(
                &format!("type T = {{\n  [{before}{line}]: 1;\n}};\n"),
                &format!(
                    "type T = {{\n  [\n    {before} // {directive}\n    Missing\n  ]: 1;\n}};\n"
                ),
            );
        }
        for before in [
            "class C {\n  a",
            "class C {\n  accessor a",
            "interface I {\n  a",
        ] {
            assert_formats(
                &format!("{before}\n    // {directive}\n    : Missing;\n}}\n"),
                &format!("{before} // {directive}\n  : Missing;\n}}\n"),
            );
        }
        for kept in [
            format!("client\n  // {directive}\n  .internal.reset();\n"),
            format!("type T = Row[\n  // {directive}\n  \"missing\"\n];\n"),
            format!("type T = A extends\n  // {directive}\n  Missing\n  ? 1\n  : 2;\n"),
        ] {
            assert_formats(&kept, &kept);
        }
    }
    assert_formats(
        "type T = {\n  [K in Keys]:\n    // @ts-ignore\n    // eslint-disable-next-line no-x\n    Missing;\n};\n",
        "type T = {\n  [K in Keys]: // @ts-ignore\n  // eslint-disable-next-line no-x\n  Missing;\n};\n",
    );
    assert_formats(
        "interface I {\n  a: // biome-ignore-end lint: x\n    B;\n}\n",
        "interface I {\n  a: B; // biome-ignore-end lint: x\n}\n",
    );
    assert_formats(
        "interface I {\n  a: // plain\n    B;\n}\ntype T = [\n  a: // plain\n    B,\n];\n",
        "interface I {\n  a: B; // plain\n}\ntype T = [\n  a: B, // plain\n];\n",
    );
}
