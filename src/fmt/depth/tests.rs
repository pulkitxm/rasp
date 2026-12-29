use super::{MAX_NESTING, Syntax, nesting};

const JS: Syntax = Syntax::Script { jsx: true };
const TS: Syntax = Syntax::Script { jsx: false };
const HTML: Syntax = Syntax::Markup { expressions: false };
const VUE: Syntax = Syntax::Vue;
const SVELTE: Syntax = Syntax::Markup { expressions: true };

fn lines(count: usize, line: &str) -> String {
    format!("{line}\n").repeat(count)
}

fn indented(count: usize, unit: &str, line: &str) -> String {
    (0..count).fold(String::new(), |mut text, level| {
        text.push_str(&unit.repeat(level));
        text.push_str(line);
        text.push('\n');
        text
    }) + &unit.repeat(count)
        + "pass\n"
}

fn generate(count: usize, mut line: impl FnMut(usize) -> String) -> String {
    (0..count).fold(String::new(), |mut text, index| {
        text.push_str(&line(index));
        text
    })
}

#[test]
fn one_level_per_construct_in_every_syntax() {
    let n = 37;
    let yaml: String = (0..n).fold(String::new(), |mut yaml, level| {
        yaml.push_str(&"  ".repeat(level));
        yaml.push_str("a:\n");
        yaml
    }) + &"  ".repeat(n)
        + "b: 1\n";
    let wide_yaml = yaml.replace("  ", "    ");
    let cases = [
        (format!("{}x{}", "[".repeat(n), "]".repeat(n)), TS),
        (
            format!("{}color: red;{}", "a {".repeat(n), "}".repeat(n)),
            Syntax::Css,
        ),
        (
            format!("{}x{}", "<div>".repeat(n), "</div>".repeat(n)),
            HTML,
        ),
        (format!("{} x\n", ">".repeat(n)), Syntax::Markdown),
        (format!("{} x\n", "> ".repeat(n)), Syntax::Markdown),
        (format!("{}x\n", "- ".repeat(n)), Syntax::Markdown),
        (format!("{}\n", "> ".repeat(n)), Syntax::Markdown),
        (format!("{}\n", "- ".repeat(n)), Syntax::Markdown),
        (format!("{}x\n", "- ".repeat(n)), Syntax::Yaml),
        (yaml, Syntax::Yaml),
        (wide_yaml, Syntax::Yaml),
        (
            format!("a = {}1{}\n", "[".repeat(n), "]".repeat(n)),
            Syntax::Toml,
        ),
        (format!("{}c++;\n", "for (;;) ".repeat(n)), JS),
        (format!("{}c++;\n", "for (;;)\n".repeat(n)), JS),
        (format!("x = {}c;\n", "a ? b : ".repeat(n)), JS),
        (format!("x = {}1;\n", "a => ".repeat(n)), JS),
        (format!("x = {}a;\n", "!".repeat(n)), JS),
        (format!("x = {}a;\n", "- ".repeat(n)), JS),
        (format!("{}1;\n", "a = ".repeat(n + 1)), JS),
        (format!("x = a{};\n", ".b".repeat(n)), JS),
        (format!("x = a{};\n", "()".repeat(n)), JS),
        (format!("x = {}A;\n", "new ".repeat(n)), JS),
        (format!("x = {}a;\n", "await ".repeat(n)), JS),
        (
            format!("if (a) x();{}\n", " else if (a) x();".repeat(n)),
            JS,
        ),
        (format!("if (a) {{}}{}\n", " else if (a) {}".repeat(n)), JS),
        (
            format!("x = {}y{};\n", "<a>".repeat(n), "</a>".repeat(n)),
            JS,
        ),
        (
            format!("type T = {}B{};\n", "A<".repeat(n), ">".repeat(n)),
            TS,
        ),
        (
            format!("x = `${{{}1{}}}`;\n", "[".repeat(n), "]".repeat(n)),
            JS,
        ),
        (
            format!("x = {}1{}\n", "[".repeat(n), "]".repeat(n)),
            Syntax::Python,
        ),
        (indented(n, "    ", "if a:"), Syntax::Python),
        (indented(n, "\t", "for a in b:"), Syntax::Python),
        (format!("x = {}1\n", "lambda: ".repeat(n)), Syntax::Python),
        (format!("x = a{}\n", ".b".repeat(n)), Syntax::Python),
        (format!("x = {}a\n", "not ".repeat(n)), Syntax::Python),
        (format!("x = {}a\n", "-".repeat(n)), Syntax::Python),
        (format!("x = {}a\n", "~".repeat(n)), Syntax::Python),
        (format!("x = a{}\n", "[0]".repeat(n)), Syntax::Python),
        (format!("x = f{}\n", "()".repeat(n)), Syntax::Python),
        (format!("{}x;\n", generate(n, |i| format!("l{i}: "))), JS),
        (
            format!("{} b{}\n", "*a ".repeat(n), " a*".repeat(n)),
            Syntax::Markdown,
        ),
        (
            format!("{}x{}\n", "![".repeat(n), "](a)".repeat(n)),
            Syntax::Markdown,
        ),
        (
            format!("{}x{}\n", "![\n".repeat(n), "\n][a]".repeat(n)),
            Syntax::Mdx,
        ),
    ];
    for (text, syntax) in cases {
        let found = nesting(&text, syntax);
        assert!(
            (n..=n + 3).contains(&found),
            "{syntax:?} found {found} levels for {n} in {text:.120}"
        );
    }
}

#[test]
fn ordinary_files_stay_shallow() {
    let changelog = lines(
        2000,
        "* **core:** fix the thing ([#123](https://github.com/o/r/issues/123)) ([abc1234](https://github.com/o/r/commit/abc1234)), see <https://example.com/x> and `Promise<void>`",
    );
    let api = lines(
        2000,
        "- `get<T>(key: string): Promise<Map<string, Array<T>>>` returns a Map<string, T> (or `undefined`) :-(",
    );
    let fence = format!(
        "# API\n\n```ts\n{}```\n\nSome <b>bold</b> text and a <br> break.\n",
        lines(2000, "const a = ref<number>(0); if (a < b) { c(); }")
    );
    let html_table = format!("<table>\n{}</table>\n", lines(2000, "<tr><td>1<td>2"));
    let html_list = format!("<ul>\n{}</ul>\n<p>one\n<p>two\n", lines(2000, "<li>item"));
    let vue = format!(
        "<template>\n  <p v-if=\"a < b\">{{{{ n > 1 ? 'many' : 'one' }}}}</p>\n</template>\n<script setup lang=\"ts\">\n{}</script>\n",
        lines(2000, "const a = ref<number>(0)")
    );
    let no_semicolons = lines(
        3000,
        "if (x) return\nfoo = bar ? baz : qux\nconst f = (a) => a.b.c(d)",
    );
    let minified = lines(
        1,
        &"for(i=0;i<n;i++){if(a[i]<b){c=d?e:f}}x=y<z,w=v<u;".repeat(3000),
    );
    let jsx = lines(
        2000,
        "const a = <p className=\"x\">don't stop {n > 1 ? 'a' : 'b'} <br /></p>;",
    );
    let regexes = lines(3000, "const r = /'[(]/g; const s = \"(((\"; // [[[");
    let interface = format!("interface X {{\n{}}}\n", lines(3000, "  a?: string"));
    let class_fields = format!("class A {{\n{}}}\n", lines(3000, "  a = () => this.b"));
    let css = lines(
        3000,
        "a::before { content: \"(\"; background: url(http://x/y.png); }",
    );
    let yaml = lines(
        3000,
        "- name: x (y\n  run: echo \"[\" # {\n  text: |\n      [[[\n        (((",
    );
    let cases = [
        (changelog, Syntax::Markdown),
        (api, Syntax::Markdown),
        (fence, Syntax::Markdown),
        (html_table, HTML),
        (html_list, HTML),
        (vue, VUE),
        (no_semicolons, JS),
        (minified, JS),
        (jsx, JS),
        (regexes, JS),
        (interface, TS),
        (class_fields, TS),
        (css, Syntax::Css),
        (yaml, Syntax::Yaml),
    ];
    for (text, syntax) in cases {
        let found = nesting(&text, syntax);
        assert!(found < 10, "{syntax:?} found {found} levels in {text:.160}");
    }
}

#[test]
fn inputs_from_the_review_stay_shallow() {
    let python = format!(
        "def f(\n        a,\n            b,\n):\n    \"\"\"Docs with ((( and [[[.\n\n        more\n    \"\"\"\n{}",
        lines(
            3000,
            "    x = call(a, b)  # (((\n    y = 1.5 + a.b + f'{c}'\n    z = (\n  1\n    )"
        )
    );
    let cases = [
        (python, Syntax::Python),
        (
            format!(
                "| a | b |\n| - | - |\n{}",
                lines(1001, "| Vec<Ti> | a list |")
            ),
            Syntax::Markdown,
        ),
        (
            generate(1001, |i| format!("- Fix Option<T> handling in case {i}\n")),
            Syntax::Markdown,
        ),
        (
            format!(
                "{} closed*\n",
                lines(1, &"see *args and _kw_ and *b* here ".repeat(2000))
            ),
            Syntax::Markdown,
        ),
        (
            format!(
                "x = {};\n",
                (0..1100)
                    .map(|i| format!("a{i} < b{i}"))
                    .collect::<Vec<_>>()
                    .join(" && ")
            ),
            JS,
        ),
        (
            format!(
                "switch (x) {{\n{}  y();\n}}\n",
                generate(2000, |i| format!("  case {i}:\n"))
            ),
            JS,
        ),
        (
            format!(
                "const o = {{\n{}}};\n",
                generate(2000, |i| format!("  k{i}: v{i},\n"))
            ),
            TS,
        ),
        (
            format!(
                "x = {}\n",
                (0..2000)
                    .map(|i| format!("a.b{i} + f({i}) - g(-y)"))
                    .collect::<Vec<_>>()
                    .join(" + ")
            ),
            Syntax::Python,
        ),
        (
            lines(2000, "x = -a if not b and not c else ~d[0]"),
            Syntax::Python,
        ),
    ];
    let deltas = generate(2000, |i| format!("    event{i}: [{{ it's (\n"));
    for start in [
        "body: '",
        "- '",
        "- request:\n    name: plain text\n    body: '",
        "body:\n  '",
    ] {
        let text = format!(
            "{start}first\n{}    last'\nafter: 1\n",
            deltas.replace('\'', "''")
        );
        let found = nesting(&text, Syntax::Yaml);
        assert!(found < 10, "{start} found {found} levels");
    }
    let text = format!("body: \"first \\\"\n{deltas}    last\"\nafter: 1\n");
    let found = nesting(&text, Syntax::Yaml);
    assert!(found < 10, "double quotes found {found} levels");
    for header in ["|-", "|+", ">-", ">+", "|2", ">2-", "| # comment"] {
        let script = generate(1001, |i| format!("  {}- step{i}\n", " ".repeat(i)));
        let text = format!("script: {header}\n{script}after: 1\n");
        let found = nesting(&text, Syntax::Yaml);
        assert!(found < 10, "block scalar {header} found {found} levels");
    }
    for (text, syntax) in cases {
        let found = nesting(&text, syntax);
        assert!(found < 10, "{syntax:?} found {found} levels in {text:.160}");
    }
}

#[test]
fn generics_and_comments_in_tsx_stay_shallow() {
    for line in [
        "const a = <T,>(b: T) => b;",
        "const a = <T, U>(b: T, c: U) => b;",
        "const a = <T extends B>(b: T) => b;",
        "const a = <T extends keyof B<C>, U = D>(b: T) => b;",
        "const a = <const T,>(b: T) => b;",
        "type A = <T>(b: T) => T;",
        "type A = { b: <T>(c: Array<T>) => B<T>; c: Map<D, Array<B>> };",
        "let a: <T>(b: (c: T) => B<T>, d: A<T>) => void = b;",
        "x = <A<B> c={1} />;",
        "x = <A<B, C<D, () => E>> c=\"d\">e</A>;",
        "x = <A /* > */ b />;",
        "x = <A // >\n  b />;",
        "x = <A b=<c /> />;",
        "x = <A extends /><const /></A>;",
        "x = <A extends=\"b\">c</A>;",
        "x = {} / 1;",
        "x = a.map((b) => ({})) / 2;",
        "x = 1<<y; z <<= x<<y;",
        "x = of<A>(b);",
        "for (const x of <a />) as<B>(c);",
        "x = <a b=\"c\n  (((\" />;",
        "x = <a b=\"\\\" c='((('>d</a>;",
        "() => {\n  // Read a.ts.\n  return /[(]/.test(b);\n};",
        "x = 'a\\\r\n(((';",
    ] {
        let found = nesting(&lines(2000, line), JS);
        assert!(found < 10, "{line} found {found} levels");
    }
}

#[test]
fn generics_after_a_generic_signature_in_tsx_stay_shallow() {
    for signature in [
        "type A = <T>(b: T) => T;",
        "interface A { <T>(b: T): Array<T>; new <T>(b: T): A }",
        "x = <A>(b)</A>;",
        "x = { <A>(b)</A> };",
    ] {
        let text = format!("{signature}\n{}", lines(2000, "let b: Array<C>;"));
        assert!(nesting(&text, JS) < 10, "{signature}");
    }
}

#[test]
fn hidden_depth_is_still_counted() {
    let n = MAX_NESTING + 1;
    let deep = "[".repeat(n) + "1" + &"]".repeat(n);
    let cases = [
        (format!("x = {{}}/1 + {deep};\n"), JS),
        (format!("const a = <T,>(b: T) => b;\nx = {deep};\n"), JS),
        (format!("const a = <A<B, C>>b</A>;\nx = {deep};\n"), JS),
        (
            format!("{}x{}", "<div><br/>".repeat(n), "</div>".repeat(n)),
            HTML,
        ),
        (
            format!(
                "const r = /'/; const a = {}1{};\n",
                "[".repeat(n),
                "]".repeat(n)
            ),
            JS,
        ),
        (
            format!(
                "x = <p>don't</p>; y = {}1{};\n",
                "[".repeat(n),
                "]".repeat(n)
            ),
            JS,
        ),
        (
            format!(
                "<template><p :a=\"{}1{}\">x</p></template>\n",
                "[".repeat(n),
                "]".repeat(n)
            ),
            VUE,
        ),
        (
            format!("<p>{{/* a */ {}{}}}</p>\n", "[".repeat(n), "]".repeat(n)),
            Syntax::Astro,
        ),
        (
            format!(
                "---\nconst a = 1;\n---\n<p>{{/a/.test(b) && {}{}}}</p>\n",
                "[".repeat(n),
                "]".repeat(n)
            ),
            Syntax::Astro,
        ),
        (
            format!("<title>{{{}{}}}</title>\n", "[".repeat(n), "]".repeat(n)),
            SVELTE,
        ),
        (
            format!(
                "<script>\nx = {}1{};\n</script>\n",
                "[".repeat(n),
                "]".repeat(n)
            ),
            HTML,
        ),
        (
            format!("```js\nx = {}1{};\n```\n", "[".repeat(n), "]".repeat(n)),
            Syntax::Markdown,
        ),
        (
            format!("a: plain\n  'tis\nb: {}1{}\n", "[".repeat(n), "]".repeat(n)),
            Syntax::Yaml,
        ),
        (
            format!("a: 'one\n  two'\nb: {}1{}\n", "[".repeat(n), "]".repeat(n)),
            Syntax::Yaml,
        ),
        (
            format!("a: \"one\n---\nb: {}1{}\n", "[".repeat(n), "]".repeat(n)),
            Syntax::Yaml,
        ),
        (
            format!(
                "{{#if a}}{}{}\n",
                "{#if a}".repeat(n),
                "{/if}".repeat(n + 1)
            ),
            VUE,
        ),
    ];
    for (text, syntax) in cases {
        assert!(
            nesting(&text, syntax) > MAX_NESTING,
            "{syntax:?} missed depth in {text:.120}"
        );
    }
}

#[cfg(feature = "js")]
#[test]
fn a_long_script_is_weighed_in_pieces_like_a_whole() {
    let text = "typeof (a) in b, c + d; ".repeat(300);
    for shift in 0..24 {
        let bytes = &text.as_bytes()[shift..];
        let (most, _) = super::weigh((0, 0), bytes);
        assert!(super::may_be_deeper_than(most - 1, bytes), "{shift}");
        assert!(!super::may_be_deeper_than(most, bytes), "{shift}");
    }
}

#[cfg(feature = "js")]
#[test]
fn a_script_is_never_deeper_than_its_estimate() {
    const TOKENS: [&str; 71] = [
        "class",
        "*",
        "**",
        "%",
        "&",
        "|",
        "^",
        "in",
        "instanceof",
        "as",
        "satisfies",
        "extends",
        "of",
        "typeof",
        "void",
        "delete",
        "await",
        "new",
        "yield",
        "do",
        "else",
        "if",
        "for",
        "while",
        "return",
        "case",
        "default",
        "x",
        "1",
        "1.",
        ".5",
        "é",
        "#p",
        "$",
        "@",
        "\\",
        "`",
        "${",
        "(",
        ")",
        "[",
        "]",
        "{",
        "}",
        "<",
        ">",
        "</a>",
        "<a",
        "/>",
        "=",
        "==",
        "=>",
        "+",
        "++",
        "-",
        "!",
        "~",
        "?",
        "?.",
        "??",
        ":",
        ";",
        ",",
        ".",
        "...",
        "/",
        "//",
        "/*",
        "*/",
        "'",
        "\"",
    ];
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state >> 33).unwrap() % below
    };
    for round in 0..20_000 {
        let few = 1 + next(6);
        let chosen: Vec<&str> = (0..few).map(|_| TOKENS[next(TOKENS.len())]).collect();
        let text = generate(next(200), |_| {
            let space = ["", " ", "\n"][next(3)];
            format!("{}{space}", chosen[next(few)])
        });
        for syntax in [JS, TS] {
            let (most, _) = super::weigh((0, 0), text.as_bytes());
            let deep = nesting(&text, syntax);
            assert!(deep <= most, "{round}: {deep} over {most} in {text:?}");
            let deep = super::levels(usize::MAX, &text, syntax == JS);
            assert!(deep <= most, "{round}: {deep} over {most} in {text:?}");
            let between_words = crate::nesting::bytes_between_words(text.as_bytes());
            let deep = nesting(&text, syntax);
            assert!(
                deep <= between_words + 1,
                "{round}: {deep} over {between_words} in {text:?}"
            );
            let is_found = |limit| super::may_be_deeper_than(limit, text.as_bytes());
            assert!(
                !is_found(most) && (most == 0 || is_found(most - 1)),
                "{round}: {most} in {text:?}"
            );
        }
    }
}

#[cfg(feature = "js")]
#[test]
fn a_script_deeper_than_the_limit_is_found() {
    for part in [
        "(", "[", "{", "typeof ", "a=>", "!", "do ", "if(1)", "`${", "a?b:", "a.",
    ] {
        let text = part.repeat(200);
        assert!(super::is_script_deeper_than(150, &text, false), "{part}");
        assert!(!super::is_script_deeper_than(450, &text, false), "{part}");
    }
    assert!(!super::is_script_deeper_than(
        150,
        &"debugger;".repeat(200),
        false
    ));
}

#[cfg(feature = "js")]
#[test]
fn a_chain_with_commas_and_semicolons_is_found() {
    for part in [
        "for(;;)",
        "if(a,b)",
        "(a,b)=>",
        "a:for(;;)",
        "a[b,c]=",
        "a(b,c)**",
        "a(b,c) in ",
        "a/*,*/*",
        "a/*;*/^",
        "a==",
        "a/*,*/>=",
        "a/*,*/<=",
    ] {
        let text = part.repeat(5000);
        assert!(super::is_chain_longer_than(4900, &text), "{part}");
        assert!(!super::is_chain_longer_than(15_100, &text), "{part}");
        assert!(super::needs_room(&text), "{part}");
        assert!(
            super::is_too_deep_to_lint(&part.repeat(20_100), true),
            "{part}"
        );
    }
    assert!(super::is_too_deep(
        &"class extends ".repeat(1001),
        TS,
        MAX_NESTING
    ));
    assert!(!super::is_too_deep(
        &"class A extends B {}\nx = class {};\n".repeat(2000),
        TS,
        MAX_NESTING
    ));
    let text = "a(b, c);\n".repeat(20_000);
    assert!(!super::is_chain_longer_than(1000, &text));
}

#[test]
fn vue_closes_no_element_by_itself_outside_of_a_page() {
    for tag in ["p", "li", "td", "option"] {
        let many = format!("<{tag}>a").repeat(2000);
        let blocks = format!("<template>{many}</template>\n");
        assert_eq!(nesting(&blocks, VUE), MAX_NESTING + 1, "{tag}");
        for page in [
            "<!DOCTYPE html>\n",
            "<!-- a -->\n<!doctype html >\n",
            "<html>",
        ] {
            assert!(nesting(&format!("{page}{many}"), VUE) < 5, "{page}{tag}");
        }
        assert!(nesting(&format!("<html>{many}"), HTML) < 5, "{tag}");
    }
}

#[test]
fn marks_that_never_close_are_read_in_a_straight_line() {
    for unit in ["<script \"", "<p 'a' ", "<p a=\"b\" \"c\" "] {
        crate::growth::in_a_straight_line(
            unit,
            20_000,
            |count| unit.repeat(count),
            |text| assert!(nesting(text, VUE) <= 2, "{unit}"),
        );
    }
    for (syntax, unit) in [(Syntax::Mdx, "<!-- a "), (VUE, "<!DOCTYPE a ")] {
        crate::growth::in_a_straight_line(
            unit,
            60_000,
            |count| unit.repeat(count),
            |text| assert!(nesting(text, syntax) <= 2, "{unit}"),
        );
    }
    let text = format!("<p a=\"(\" \"b\" :c=\"{}\">d</p>\n", "[".repeat(50));
    assert!(nesting(&text, VUE) > 50);
}
