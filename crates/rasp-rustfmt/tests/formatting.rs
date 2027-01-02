#![cfg(test)]

use rasp_rustfmt::{Channel, Config, format};
use std::collections::BTreeSet;

#[path = "../../../tests/support/growth.rs"]
mod growth;

fn formatted(text: &str) -> String {
    format(text, &Config::default()).unwrap()
}

fn refusal(text: &str) -> String {
    format(text, &Config::default()).unwrap_err().to_string()
}

#[test]
fn files_that_rustfmt_would_damage_are_refused() {
    for (text, expected) in [
        (
            "trait T {\n    #![allow(dead_code)]\n}\nfn  f() {}\n",
            "`#`",
        ),
        ("extern \"C\" {\n    static X: u8 = 0;\n}\n", "`=`"),
        ("unsafe mod inner;\n", "`unsafe`"),
        ("enum E {\n    pub V,\n}\n", "`pub`"),
        (
            "fn main() {\n    m!(\n        f() // comment\n    );\n}\n",
            "`unbalanced delimiters`",
        ),
        (
            "fn f<'a, T>() where 'a:, T: {}\n",
            "formatting breaks the code",
        ),
    ] {
        let message = refusal(text);
        assert!(message.contains(expected), "{text}: {message}");
    }
}

#[test]
fn rewrites_that_keep_the_meaning_are_allowed() {
    for (text, expected) in [
        (
            "use b::{self};\nuse a;\nfn f() -> () { return (1.0); }\n",
            "use a;\nuse b::{self};\nfn f() -> () {\n    return (1.0);\n}\n",
        ),
        (
            "fn f() { match x { | A | B => { (1, 2) } C => { g() } } }\n",
            "fn f() {\n    match x {\n        A | B => (1, 2),\n        C => g(),\n    }\n}\n",
        ),
        (
            "extern fn f() {}\nfn g() { for x in y {}; }\n",
            "extern \"C\" fn f() {}\nfn g() {\n    for x in y {}\n}\n",
        ),
        (
            "#[derive(A)]\n#[derive(B)]\nstruct S;\n",
            "#[derive(A, B)]\nstruct S;\n",
        ),
        (
            "macro_rules! m { ($a:expr) => ( $a ) }\n",
            "macro_rules! m {\n    ($a:expr) => {\n        $a\n    };\n}\n",
        ),
        (
            "fn f() { let x = ((a, b)); let y = |a| { a + 1 }; }\n",
            "fn f() {\n    let x = ((a, b));\n    let y = |a| a + 1;\n}\n",
        ),
    ] {
        assert_eq!(formatted(text), expected);
    }
}

#[test]
fn leading_pipes_keep_the_meaning() {
    let setting = "match_arm_leading_pipes = \"Always\"";
    let config = Config::from_toml(setting, None, Channel::Stable).unwrap();
    let text = "fn f() {\n    match x {\n        A => 1 | 2,\n        #[cfg(b)]\n        B => |y| y | 1,\n        C => {}\n    }\n}\n";
    let expected = "fn f() {\n    match x {\n        | A => 1 | 2,\n        #[cfg(b)]\n        | B => |y| y | 1,\n        | C => {}\n    }\n}\n";
    assert_eq!(format(text, &config).unwrap(), expected);
}

#[test]
fn deep_method_calls_in_struct_fields_stay_fast() {
    let mut text = "x".to_owned();
    for _ in 0..12 {
        text = format!("S {{ f: Some(Box::new(g(|a| {{ h({text}) }}))) }}");
    }
    let once = formatted(&format!("fn main() {{\n    {text}\n}}\n"));
    assert_eq!(formatted(&once), once);
}

#[test]
fn one_run_is_enough_where_rustfmt_needs_two() {
    let once = formatted("use foo::{A, A};\nfn main() {}\n");
    assert_eq!(once, "use foo::A;\nfn main() {}\n");
    assert_eq!(formatted(&once), once);
}

#[test]
fn a_skipped_file_keeps_every_byte() {
    let text = "#![rustfmt::skip]\r\nfn  main( ) { }\r\n";
    assert_eq!(formatted(text), text);
}

#[test]
fn a_syntax_error_names_its_place() {
    let message = refusal("fn main() {\n    let = 1;\n}\n");
    assert!(message.starts_with("2:9: "), "{message}");
}

#[test]
fn a_hash_before_a_string_is_a_token_of_its_own() {
    let config = Config::from_toml("", Some("2021"), Channel::Stable).unwrap();
    for call in [
        "m!(#\"a(\"#)",
        "m!(###\"a\"###)",
        "m!(k #\"\"#)",
        "m!(#\"\")",
    ] {
        let text = format!("fn main() {{\n    {call};\n}}\n");
        assert_eq!(format(&text, &config).unwrap(), text);
    }
}

#[test]
fn literals_may_only_change_the_way_the_options_ask_for() {
    let text = "const A: [f64; 2] = [0XAB_u8 as f64, 0xAb as f64];\n";
    let config =
        Config::from_toml("hex_literal_case = \"Lower\"\n", None, Channel::Stable).unwrap();
    assert_eq!(
        format(text, &config).unwrap(),
        "const A: [f64; 2] = [0XAB_u8 as f64, 0xab as f64];\n"
    );
    let config = Config::from_toml(
        "float_literal_trailing_zero = \"Always\"\nformat_strings = true\nmax_width = 40\n",
        None,
        Channel::Nightly,
    )
    .unwrap();
    let text = "const A: f64 = 1.;\nconst B: &str = \"one two three four five six seven eight\";\n";
    assert_eq!(
        format(text, &config).unwrap(),
        "const A: f64 = 1.0;\nconst B: &str = \"one two three four \\\n                 five six seven eight\";\n"
    );
}

#[test]
fn a_module_that_may_define_macros_keeps_its_place() {
    for text in [
        "#[cfg_attr(test, macro_use)]\nmod zed;\nmod a;\n",
        "#[cfg_attr(test, cfg_attr(unix, macro_use(b)))]\nmod zed;\nmod a;\n",
        "#[cfg_attr(test, allow(x), macro_use)]\nextern crate zed;\nextern crate a;\n",
    ] {
        assert_eq!(formatted(text), text);
    }
    assert_eq!(
        formatted("#[cfg_attr(macro_use, allow(x))]\nmod zed;\nmod a;\n"),
        "mod a;\n#[cfg_attr(macro_use, allow(x))]\nmod zed;\n"
    );
}

#[test]
fn a_statement_after_a_loop_is_not_part_of_it() {
    for next in [
        "(a, b) = if c { d } else { e };",
        "[a, b] = if c { d } else { e };",
        "*a = if c { d } else { e };",
        "(a.b)(c).d = S { e };",
        "{ b };",
        "-{ a };",
        "&b == S {};",
        "<A>::b { c };",
    ] {
        for header in [
            "loop",
            "'a: loop",
            "while a",
            "while let P { x } = b",
            "while if a { b } else { c }",
            "while match a { _ => true }",
            "for P { x } in unsafe { b }",
            "for x in 0..",
            "for x in 0..1 << n",
            "while a << 1 != b",
            "while a <<= 1",
            "for x in a as Vec<u8>",
            "for x in foo::<A, { N }>()",
            "for x in foo::<{ N }, { M }>()",
            "while a > { b }",
            "while a >> { b } == c",
            "while 'a: { break 'a true }",
            "for x in 'l: { y }",
            "while let 0..=5 | S { .. } = x",
            "for 0..=5 | S { .. } in x",
        ] {
            let once = formatted(&format!("fn f() {{\n{header} {{ g() }};\n{next}\n}}\n"));
            let without = formatted(&format!("fn f() {{\n{header} {{ g() }}\n{next}\n}}\n"));
            assert_eq!(once, without);
        }
    }
}

#[test]
fn a_loop_after_an_item_is_found() {
    for item in [
        "fn g<F: for<'a> Fn(&'a u8)>(f: F) {}",
        "fn g<F>(f: F) where F: for<'a> Fn(&'a u8) {}",
        "trait A: for<'a> B<'a> {}",
        "impl<T: for<'a> X<'a>> A for T {}",
        "impl A for B where for<'a> E: F<'a>, {}",
        "impl A for for<'a> fn(&'a u8) {}",
        "struct Q<F: for<'a> Fn(&'a u8)> { f: F }",
    ] {
        let once = formatted(&format!("fn f() {{ {item} loop {{ a() }}; }}\n"));
        let without = formatted(&format!("fn f() {{ {item} loop {{ a() }} }}\n"));
        assert_eq!(once, without);
    }
}

#[test]
fn the_value_of_a_loop_stays_unused() {
    assert_eq!(
        formatted("fn f() {\n    || { 'a: loop {} };\n    g();\n}\n"),
        "fn f() {\n    || 'a: loop {};\n    g();\n}\n"
    );
    for text in [
        "fn f() {\n    let f = || {\n        loop {\n            break 1;\n        };\n    };\n}\n",
        "fn f() {\n    match x {\n        _ => {\n            'a: loop {\n                break 'a 1;\n            };\n        }\n    }\n}\n",
        "fn f() {\n    loop {\n        break g();\n    };\n    g();\n}\n",
        "fn f() {\n    let f = || {\n        loop {\n            m!(a);\n        };\n    };\n}\n",
    ] {
        assert_eq!(formatted(text), text);
    }
    assert_eq!(
        formatted("fn f() {\n    let f = || { loop { if !(a) { break } }; };\n}\n"),
        "fn f() {\n    let f = || loop {\n        if !(a) {\n            break;\n        }\n    };\n}\n"
    );
}

#[test]
fn a_harmless_rewrite_is_not_refused() {
    for (text, expected) in [
        (
            "fn f() {\n    let f = || { match loop { break a } { _ => b } };\n}\n",
            "fn f() {\n    let f = || match loop {\n        break a;\n    } {\n        _ => b,\n    };\n}\n",
        ),
        (
            "macro_rules! r {\n    () => {\n        impl A {\n            const O: P = t!(\n                a,\n                /** e\n                 * d\n                 */\n                b\n            );\n        }\n    };\n}\n",
            "macro_rules! r {\n    () => {\n        impl A {\n            const O: P = t!(\n                a,\n                /** e\n                 * d\n                 */\n                b\n            );\n        }\n    };\n}\n",
        ),
        (
            "fn f() {\n    impl<T> A for B<T> where T: C, { }\n    let a = D {\n        b: c\n    };\n}\n",
            "fn f() {\n    impl<T> A for B<T> where T: C {}\n    let a = D { b: c };\n}\n",
        ),
        (
            "fn f() {\n    x >> ((y << 3)) as u32;\n}\n",
            "fn f() {\n    x >> (y << 3) as u32;\n}\n",
        ),
        (
            "fn f() {\n    if x {\n        return A::<'a, T> { b: b }\n    }\n}\n",
            "fn f() {\n    if x {\n        return A::<'a, T> { b: b };\n    }\n}\n",
        ),
        (
            "fn f<T>() where T: A<B, { C }> {}\n",
            "fn f<T>()\nwhere\n    T: A<B, { C }>,\n{\n}\n",
        ),
        (
            "fn f() {\n    match a {\n        _ => { (1,) }\n    }\n}\n",
            "fn f() {\n    match a {\n        _ => (1,),\n    }\n}\n",
        ),
        (
            "fn f() {\n    use b;;use a;\n}\n",
            "fn f() {\n    use a;\n    use b;\n}\n",
        ),
        (
            "fn f() {\n    while unsafe { X }[0] {};\n    while { a }() {};\n    for x in f::<{ N }, u8>() {};\n}\n",
            "fn f() {\n    while unsafe { X }[0] {}\n    while { a }() {}\n    for x in f::<{ N }, u8>() {}\n}\n",
        ),
        (
            "fn f() {\n    return 1;;\n}\n",
            "fn f() {\n    return 1;\n}\n",
        ),
        (
            "fn f() {\n    match a {\n        b => { { |x| x } }\n    }\n}\n",
            "fn f() {\n    match a {\n        b => |x| x,\n    }\n}\n",
        ),
    ] {
        assert_eq!(formatted(text), expected);
    }
}

#[test]
fn a_closure_may_move_into_the_block_of_its_arm() {
    let config = Config::from_toml(
        "use_small_heuristics = \"Max\"\nmax_width = 60\n",
        None,
        Channel::Stable,
    )
    .unwrap();
    let closure = "|x| c(ddddddddddddddddd, eeeeeeeeeeeeeeeee)";
    let text = format!("fn f() {{\n    match a {{\n        Bbbbbbbbb => {closure},\n    }}\n}}\n");
    let expected = format!(
        "fn f() {{\n    match a {{\n        Bbbbbbbbb => {{\n            {closure}\n        }}\n    }}\n}}\n"
    );
    assert_eq!(format(&text, &config).unwrap(), expected);
}

#[test]
fn a_macro_gets_the_tokens_that_were_written() {
    for text in [
        "m!( & &x )",
        "m!( ((1)) )",
        "m!( 0 . 1 )",
        "m!( for<> fn() )",
        "m!( { let a = & &x; 2 } )",
        "m!( match x { & &y => 1, _ => 2 } )",
        "m!( |a: & &str| 3 )",
        "m!( Vec<Vec<u8> > )",
        "m!( & &&x )",
        "m!( | || 1 )",
        "m!( extern fn( ) )",
        "m!( { pub(in crate) fn a() {} } )",
        "m!(\n        /// two  \n        /// b\n        fn f() { g(& &x) }\n    )",
    ] {
        let text = format!("fn f() {{\n    {text};\n}}\n");
        assert_eq!(formatted(&text), text);
    }
    for (text, expected) in [
        ("m!( &&x, &mut  &y )", "m!(&&x, &mut &y)"),
        ("m!( |x| { x } )", "m!(|x| { x })"),
        ("m!( 0x6C ..=0x7A )", "m!(0x6C..=0x7A)"),
        ("m!( x. 0. b( ) )", "m!(x.0.b())"),
        (
            "m!( {\n        /// one \n        fn a() {}\n    } )",
            "m!({\n        /// one\n        fn a() {}\n    })",
        ),
        ("m!( a.1.0 , b.0 .1 )", "m!(a.1 .0, b.0 .1)"),
        ("n( vec!( 1 , 2 ) )", "n(vec![1, 2])"),
        ("n( vec![ ((1)) ; 3 ] )", "n(vec![(1); 3])"),
        ("m( & &x, ((1)) )", "m(&&x, (1))"),
        ("n!( m!( & &x ) , 1 )", "n!(m!( & &x ), 1)"),
    ] {
        assert_eq!(
            formatted(&format!("fn f() {{\n    {text};\n}}\n")),
            format!("fn f() {{\n    {expected};\n}}\n")
        );
    }
    let config = Config::from_toml("hex_literal_case = \"Lower\"", None, Channel::Stable).unwrap();
    assert_eq!(
        format("fn f() {\n    m!(0x6C ..= 0x7A);\n}\n", &config).unwrap(),
        "fn f() {\n    m!(0x6c..=0x7a);\n}\n"
    );
}

#[test]
fn an_empty_comment_in_a_chain_is_kept() {
    let chain = "fn f() {\n    a()\n        //\n        .b(1)\n        .c();\n    d(x, y);\n}\n";
    let joined = "fn f() {\n    a().b(1).c();\n    d(x, y);\n}\n";
    for (options, expected) in [("", chain), ("use_try_shorthand = true\n", joined)] {
        let config = Config::from_toml(options, None, Channel::Stable).unwrap();
        assert_eq!(format(chain, &config).unwrap(), expected, "{options}");
        let untidy = chain.replace("d(x, y)", "d( x,y )");
        assert_eq!(format(&untidy, &config).unwrap(), expected, "{options}");
    }
}

#[test]
fn a_try_that_would_bind_differently_is_refused() {
    let config =
        Config::from_toml("use_try_shorthand = true\n", Some("2015"), Channel::Stable).unwrap();
    assert_eq!(
        format("fn f() {\n    try!(a.b());\n}\n", &config).unwrap(),
        "fn f() {\n    a.b()?;\n}\n"
    );
    assert_eq!(
        format("fn f() {\n    try!(write!(a, \"b\"));\n}\n", &config).unwrap(),
        "fn f() {\n    write!(a, \"b\")?;\n}\n"
    );
    assert_eq!(
        format(
            "fn f() {\n    try!(a.b::<C<D>, _>());\n    try!(<A as B>::c());\n}\n",
            &config
        )
        .unwrap(),
        "fn f() {\n    a.b::<C<D>, _>()?;\n    <A as B>::c()?;\n}\n"
    );
    for text in [
        "fn f() {\n    retry!(& &x, ((1)));\n}\n",
        "fn f() {\n    m!(\"use try!\", & &a, ((1)));\n}\n",
        "fn f() {\n    m!(try!(a), & &a);\n}\n",
    ] {
        assert_eq!(format(text, &config).unwrap(), text);
    }
    assert_eq!(
        format("fn f() {\n    m!( try!( a ), &b );\n}\n", &config).unwrap(),
        "fn f() {\n    m!(a?, &b);\n}\n"
    );
    for text in [
        "fn f() {\n    try!(a..b);\n}\n",
        "fn f() {\n    try!(return x);\n}\n",
    ] {
        drop(format(text, &config).unwrap_err());
    }
}

#[test]
fn a_long_run_of_attributes_ends_soon() {
    let text = format!("{}fn f() {{}}\n", "#[a]\n".repeat(20_000));
    assert_eq!(formatted(&text), text);
}

#[test]
fn a_macro_that_is_kept_leaves_the_rest_alone() {
    for (text, expected) in [
        (
            "fn a() {}\n\n\n\nfn f() {\n    m!(& &x, \n        y);\n}\n",
            "fn a() {}\n\nfn f() {\n    m!(& &x,\n        y);\n}\n",
        ),
        (
            "fn a() {}\n\n\n\nfn f() {\n    m!(& &x, \"a \n b\", \n        y);\n}\n",
            "fn a() {}\n\nfn f() {\n    m!(& &x, \"a \n b\", \n        y);\n}\n",
        ),
        (
            "extern \"C\" {\n    m!(\n        a, & &b\n    );\n    fn  f();\n}\n",
            "extern \"C\" {\n    m!(\n        a, & &b\n    );\n    fn f();\n}\n",
        ),
        (
            "macro_rules! a {\n    ($x:expr) => { foo( $x ); m!( & &$x ); };\n}\n",
            "macro_rules! a {\n    ($x:expr) => {\n        foo($x);\n        m!( & &$x );\n    };\n}\n",
        ),
        (
            "macro_rules! a {\n    () => { f( 1 ); m!( & &x,\n   \"a\n b\" ); };\n}\n",
            "macro_rules! a {\n    () => {\n        f(1);\n        m!( & &x,\n   \"a\n b\" );\n    };\n}\n",
        ),
        (
            "fn f() {\n    n!( a ,m!({\n        \"a\": \"b \\\n            c\"\n    }));\n}\n",
            "fn f() {\n    n!(\n        a,\n        m!({\n            \"a\": \"b \\\n                c\"\n        })\n    );\n}\n",
        ),
    ] {
        assert_eq!(formatted(text), expected);
    }
    let text = "fn g() {\n    println!(\n        \"a\nb {}\",\n        ((x))\n    );\n}\n";
    assert_eq!(formatted(text), text);
    let text = format!(
        "fn g() {{\n    let x = a.b(|c| {{\n        a.push(m!(#a: b)); \n        c.d(\"{}\").e(1).f(2)\n    }}).g(1);\n}}\n",
        "b".repeat(90)
    );
    assert_eq!(formatted(&text), text);
    let text = "fn g() {\n    m!( a => \"a\n   b\",\n c\n );\n}\n";
    let moved = "fn g() {\n    m!( a => \"a\n   b\",\n    c\n    );\n}\n";
    assert_eq!(formatted(text), moved);
    assert_eq!(formatted(moved), moved);
}

#[test]
fn an_index_after_a_dot_is_not_a_float() {
    for setting in ["Always", "IfNoPostfix", "Never"] {
        let toml = format!("float_literal_trailing_zero = \"{setting}\"\n");
        let config = Config::from_toml(&toml, None, Channel::Nightly).unwrap();
        assert_eq!(
            format("fn f() {\n    let a = t.0.0;\n    m!(a.1.0);\n}\n", &config).unwrap(),
            "fn f() {\n    let a = t.0 .0;\n    m!(a.1 .0);\n}\n"
        );
        format(
            "fn f() {\n    let a = 0.0..1.0;\n    let b = 0.0..=2.;\n}\n",
            &config,
        )
        .unwrap();
    }
    let config =
        Config::from_toml("hex_literal_case = \"Lower\"\n", None, Channel::Stable).unwrap();
    assert_eq!(
        format("fn f() {\n    let a = 0xAA..0xBB;\n}\n", &config).unwrap(),
        "fn f() {\n    let a = 0xaa..0xbb;\n}\n"
    );
}

#[test]
fn many_commas_and_semicolons_end_soon() {
    let commas = |count| {
        let commas = "A, ".repeat(count);
        format!("fn f() {{\n    m! {{ return < {commas} }}\n}}\n")
    };
    let semicolons = |count| {
        let semicolons = "    if c {d()};\n".repeat(count);
        format!("fn f() {{\n    for a in b {{}}\n{semicolons}}}\n")
    };
    for (name, text) in [
        ("commas", &commas as &dyn Fn(usize) -> String),
        ("semicolons", &semicolons),
    ] {
        growth::in_a_straight_line(name, 20_000, text, |text| {
            drop(format(text, &Config::default()));
        });
    }
}

fn nightly(options: &str) -> Config {
    Config::from_toml(options, Some("2021"), Channel::Nightly).unwrap()
}

#[test]
fn a_doc_attribute_does_not_look_at_the_docs_of_another_item() {
    for attributes in [
        "#[doc = \"b\"]",
        "#[doc = include_str!(\"b.md\")]",
        "#[doc(hidden)]\n    #[doc = \"b\"]\n    #[inline]",
    ] {
        let source = format!(
            "mod m {{\n  /**\n    a\n  */\n  pub fn  f() {{}}\n\n    {attributes}\n    /// c\n    pub fn g() {{}}\n}}\n"
        );
        assert!(formatted(&source).contains("pub fn f() {}"), "{source}");
    }
}

#[test]
fn docs_of_a_macro_body_are_judged_where_they_end_up() {
    let item = "/** A typed id.\n         *\n         *     f();\n         */\n        #[derive(Clone)]\n        /// See b.\n        pub struct";
    let source = |space| {
        format!(
            "macro_rules! id {{\n    ($a:ident) => {{\n        {item}{space}$a(u32);\n    }};\n}}\n"
        )
    };
    assert_eq!(formatted(&source("  ")), source(" "));
    let breaks = |space| {
        format!(
            "macro_rules! m {{\n    () => {{\n        /// a  \n        /// b\n        struct{space}A;\n    }};\n}}\n"
        )
    };
    assert_eq!(formatted(&breaks("  ")), breaks(" "));
}

#[test]
fn trailing_spaces_of_code_in_a_kept_macro_are_removed() {
    let source = |space| {
        format!(
            "macro_rules! m {{\n    ($($t:tt)*) => {{{space}\n        /// a  \n        /// b\n        $($t)*\n    }};\n}}\nfn f() {{}}\n"
        )
    };
    assert_eq!(formatted(&source(" ")), source(""));
}

#[test]
fn a_macro_that_would_lose_a_comment_is_kept() {
    let kept = "macro_rules /* comment */ ! name { () => {} }\n";
    assert_eq!(
        formatted(&format!("{kept}fn  f() {{}}\n")),
        format!("{kept}fn f() {{}}\n")
    );
}

#[test]
fn a_macro_in_a_macro_body_does_not_move() {
    let source = "macro_rules! a {\n    ($d:tt $name:ident) => {\n        macro_rules! $name {\n            ($d($d x:expr),*) => {\n                [$d($d x),*]\n            };\n        }\n    };\n}\n";
    assert_eq!(formatted(source), source);
}

#[test]
fn a_blank_edge_between_outer_and_inner_docs_stays() {
    let method = "impl A {\n    /// a\n    fn f() {\n        /*!\n    b\n    */\n    }\n}\n";
    assert_eq!(
        formatted("impl A {\n  /// a\n  fn  f() {\n    /*!\n    b\n    */\n  }\n}\n"),
        method
    );
    let source = "/// a\npub fn  f() {\n  /*!\n  b\n  */\n}\n";
    assert_eq!(
        formatted(source),
        "/// a\npub fn f() {\n    /*!\n  b\n  */\n}\n"
    );
    for item in ["pub fn f()", "pub mod m", "impl A"] {
        let kept = format!("/**\n * a\n   */\n{item} {{\n    //! b\n}}\n");
        assert_eq!(formatted(&kept), kept);
    }
}

#[test]
fn an_empty_doc_line_next_to_another_attribute_stays() {
    let config = Config::from_toml(
        "wrap_comments = true\nnormalize_comments = true\n",
        None,
        Channel::Nightly,
    )
    .unwrap();
    for kept in [
        "/// # a\n///\n#[cfg_attr(b, doc = \"```\")]\n/// c\nfn f() {}\n",
        "/// # a\n#[c]\n/** \n * b\n */\nfn f() {}\n",
    ] {
        let source = kept.replace("fn f", "fn  f");
        assert_eq!(format(&source, &config).unwrap(), kept);
    }
}

#[test]
fn docs_that_are_kept_together_stay_indented() {
    for docs in [
        "/** a\n          b */\n    /// c",
        "/// a\n    /**\n     * b  \n     */\n    /// c",
    ] {
        let kept = format!("impl S {{\n    {docs}\n    #[inline]\n    fn f() {{}}\n}}\n");
        assert_eq!(formatted(&kept.replace("fn f", "fn  f")), kept);
    }
    let inner = "fn f() {\n    //! a\n    /*!\n     b\n      c\n     */\n}\n";
    assert_eq!(formatted(&inner.replace("fn f", "fn  f")), inner);
}

#[test]
fn a_blank_edge_between_two_doc_comments_stays() {
    let kept = "/// a\n/** \n * b\n */\nfn f() {}\n";
    assert_eq!(formatted(kept), kept);
    let above = "#[doc = \"a\"]\n/** \n * b\n */\nfn f() {}\n";
    assert_eq!(formatted(above), above);
    let below = "/**\n * a\n   */\n#[doc = \"b\"]\nfn f() {}\n";
    assert_eq!(formatted(below), below);
    let apart = "/// a\n#[c]\n/** \n * b\n   */\n#[d]\n/// e\nfn f() {}\n";
    assert_eq!(formatted(apart), apart);
    assert_eq!(
        formatted("/** \n * b\n   */\nfn f() {}\n"),
        "/**\n * b\n */\nfn f() {}\n"
    );
}

#[test]
fn a_raw_name_in_lazy_static_stays_raw() {
    assert_eq!(
        formatted("lazy_static! { static ref r#type: u8 = 1; }\n"),
        "lazy_static! {\n    static ref r#type: u8 = 1;\n}\n"
    );
}

#[test]
fn a_matcher_keeps_its_tokens() {
    let config = nightly("format_macro_matchers = true\n");
    for (matcher, expected) in [
        ("( $a:expr,$b:expr, )", "($a:expr, $b:expr,)"),
        ("( ($a:expr) )", "(($a:expr))"),
        ("( $a:expr,$b:expr )", "($a:expr, $b:expr)"),
    ] {
        let text = format!("macro_rules! m {{\n    {matcher} => {{\n        1\n    }};\n}}\n");
        let formatted = format(&text, &config).unwrap();
        assert!(formatted.contains(expected), "{matcher}: {formatted}");
        assert_eq!(format(&formatted, &config).unwrap(), formatted);
    }
}

#[test]
fn a_macro_that_shows_its_tokens_gets_them_unchanged() {
    for (call, expected) in [
        ("stringify!(a, b,)", "stringify!(a, b,)"),
        ("stringify!(a+b)", "stringify!(a+b)"),
        ("stringify! {x: x}", "stringify! {x: x}"),
        ("core::stringify!(a+b)", "core::stringify!(a+b)"),
        ("m!(stringify!(a+b))", "m!(stringify!(a+b))"),
        ("quote!(((a)), b,)", "quote!(((a)), b,)"),
        ("stringify!( a ,b )", "stringify!( a ,b )"),
        ("stringify!(  a, b  )", "stringify!(a, b)"),
    ] {
        assert_eq!(
            formatted(&format!("fn f() {{\n    let a = {call};\n}}\n")),
            format!("fn f() {{\n    let a = {expected};\n}}\n")
        );
    }
}

#[test]
fn a_float_in_quoted_code_follows_its_setting() {
    for (setting, call, expected) in [
        ("Always", "quote!(a = 2.)", "quote!(a = 2.0)"),
        (
            "Always",
            "quote::quote!(f(2., 1e3))",
            "quote::quote!(f(2.0, 1.0e3))",
        ),
        ("Always", "parse_quote!(2.)", "parse_quote!(2.0)"),
        ("Never", "quote!(a = 2.0)", "quote!(a = 2.)"),
        ("Always", "quote!(((2.)), b,)", "quote!(((2.)), b,)"),
        ("Always", "stringify!(2.)", "stringify!(2.)"),
        ("Always", "concat!(2., 3.0)", "concat!(2., 3.0)"),
        ("Always", "quote!(stringify!(2.))", "quote!(stringify!(2.))"),
        ("Never", "stringify!(2.0)", "stringify!(2.0)"),
        ("Preserve", "quote!(a = 2.)", "quote!(a = 2.)"),
    ] {
        let config = nightly(&format!("float_literal_trailing_zero = \"{setting}\"\n"));
        assert_eq!(
            format(&format!("fn f() {{\n    let a = {call};\n}}\n"), &config).unwrap(),
            format!("fn f() {{\n    let a = {expected};\n}}\n"),
            "{setting}"
        );
    }
}

#[test]
fn a_doc_comment_the_options_would_break_is_kept_and_the_rest_is_formatted() {
    let config = nightly(
        "wrap_comments = true\nnormalize_comments = true\nformat_code_in_doc_comments = true\ncomment_width = 40\n",
    );
    for doc in [
        "///     let x = 1;",
        "/// Some words that are long enough to wrap them.\n/// # Heading",
        "/// See [`a`](trait.Bbbbbbbbbbbbbbbbbbbbbbbbbbbbb.html#method.a).",
    ] {
        let once = format(&format!("{doc}\nfn  f() {{}}\n"), &config).unwrap();
        assert_eq!(once, format!("{doc}\nfn f() {{}}\n"));
    }
    assert_eq!(
        format(
            "/// Some words that are long enough to wrap them.\nfn f() {}\n",
            &config
        )
        .unwrap(),
        "/// Some words that are long enough to\n/// wrap them.\nfn f() {}\n"
    );
}

#[test]
fn a_block_doc_comment_keeps_its_stars_and_line_breaks() {
    for doc in [
        "/**\n  * one\n    * nested\n  * two\n*/",
        "/**\n * First\n  * Second\n * Third\n */",
        "/// Title\n/** Example:\n\n```text  \nx\n```\n*/",
        "/// Title\n/** Foo.  \nx\n*/",
    ] {
        assert_eq!(
            formatted(&format!("{doc}\nfn  f() {{}}\n")),
            format!("{doc}\nfn f() {{}}\n")
        );
    }
    let kept =
        "macro_rules! m {\n    () => {\n/** Foo.  \n x\n */\n        fn f( ) {}\n    };\n}\n";
    assert_eq!(
        formatted(&format!("{kept}fn  f() {{}}\n")),
        format!("{kept}fn f() {{}}\n")
    );
}

#[test]
fn wrapping_leaves_markdown_that_is_not_prose() {
    let config = nightly("wrap_comments = true\n");
    let long = "word ".repeat(17);
    let code = "code ".repeat(20);
    let code = code.trim_end();
    for doc in [
        format!("/// {long}end [^0]\n/// [^0]: <url>"),
        format!("/// {long}end\\\n/// new line"),
        format!("/// {long}end\n/// ="),
        format!("/// {long}end\n/// --"),
        format!("/// a | {long}end\n/// :--- | :---\n/// c | d\n/// e | f"),
        format!("/// a | b\n/// :--- | :---\n/// c | {long}end\n/// e | f"),
        format!("/// * a\n///\n///       {code}"),
        format!("/// <pre>\n///   {code}\n///   x\n/// </pre>"),
        format!("/// <script>\n/// // {code}\n/// foo();\n/// </script>"),
        format!("/// > ```\n/// > {code}\n/// > ```"),
        format!("/// - ```\n///   {code}\n///   ```"),
    ] {
        assert_eq!(
            format(&format!("{doc}\nfn  f() {{}}\n"), &config).unwrap(),
            format!("{doc}\nfn f() {{}}\n")
        );
    }
}

#[test]
fn a_comment_stays_with_its_import_or_module() {
    for (text, expected) in [
        (
            "use b;\nuse a; // about a\n\nfn f() {}\n",
            "use a; // about a\nuse b;\n\nfn f() {}\n",
        ),
        (
            "pub mod b;\nmod a; /* about a */\nfn f() {}\n",
            "mod a; /* about a */\npub mod b;\nfn f() {}\n",
        ),
        (
            "extern crate b;\nextern crate a; // about a",
            "extern crate a; // about a\nextern crate b;\n",
        ),
        (
            "use a;\nuse b;  // about b\n\nfn f() {}\n",
            "use a;\nuse b; // about b\n\nfn f() {}\n",
        ),
        (
            "mod m {\n    use c;\n    use b;\n    use a; // rasp-ignore\n}\n",
            "mod m {\n    use a; // rasp-ignore\n    use b;\n    use c;\n}\n",
        ),
    ] {
        assert_eq!(formatted(text), expected);
        assert_eq!(formatted(expected), expected);
    }
    let text = "use crate::a;\nuse std::b; // about b\nfn f() {}\n";
    let config = nightly("group_imports = \"StdExternalCrate\"\n");
    assert_eq!(
        format(text, &config).unwrap(),
        "use std::b; // about b\n\nuse crate::a;\nfn f() {}\n"
    );
}

#[test]
fn a_comment_stays_when_its_import_gets_shorter() {
    for (text, expected) in [
        ("use b::c as c; // c\n", "use b::c; // c\n"),
        ("use b::{c as c, d}; // c\n", "use b::{c, d}; // c\n"),
        (
            "pub(in crate) use b::c; // c\n",
            "pub(crate) use b::c; // c\n",
        ),
        ("pub(in super) mod b; // c\n", "pub(super) mod b; // c\n"),
    ] {
        assert_eq!(formatted(text), expected);
    }
}

#[test]
fn an_html_block_in_a_list_ends_with_the_list() {
    let config =
        nightly("wrap_comments = true\ncomment_width = 40\nformat_code_in_doc_comments = true\n");
    let after = "///\n/// ```text\n/// -->\n/// ```\n///\n/// Some words that are long enough to wrap them\n/// ===\n///\n/// ```\n/// let a = 1;\n/// ```\n";
    let lines = "short\nsome *words* here that are long enough to wrap\nx\n";
    let block = |first: &str, other: &str, open: &str, close: &str| {
        let lines = lines.replace('\n', &format!("\n/// {other}"));
        format!("/// {first}{open}\n/// {other}{lines}{close}\n")
    };
    for docs in [
        format!("/// - <!-- a\n{after}"),
        format!("/// > <!-- a\n{after}"),
        format!("/// - a\n///\n///   <!-- b\n{after}"),
        format!("///     <!-- a\n{after}"),
        block("> ", "> ", "<pre>", "</pre>"),
        block("> ", "> ", "<script>", "</script>"),
        block("- ", "  ", "<pre>", "</pre>"),
        block("- > ", "  > ", "<pre>", "</pre>"),
        block("- ", "  ", "<textarea>", "</textarea>"),
        block("1. ", "   ", "<!--", "-->"),
        block("- ", "  ", "<?", "?>"),
        block("- ", "  ", "<![CDATA[", "]]>"),
    ] {
        let formatted = format(&format!("{docs}fn  f() {{}}\n"), &config).unwrap();
        assert_eq!(formatted, format!("{docs}fn f() {{}}\n"));
    }
    let left = "/// - <pre>\n///\n/// Then some words that go on and on and on until\n/// the end.\nfn f() {}\n";
    let wrapped = format(left, &config).unwrap();
    assert!(
        wrapped.contains("/// Then some words that go on and on\n"),
        "{wrapped}"
    );
    let placeholders = "/// - <prefix> short\n///\n/// Then some words that go on and on and on until\n/// the end.\nfn f() {}\n";
    let wrapped = format(placeholders, &config).unwrap();
    assert!(
        wrapped.contains("/// Then some words that go on and on\n"),
        "{wrapped}"
    );
}

#[test]
fn a_comment_never_moves_behind_other_code() {
    let config = nightly("reorder_impl_items = true\n");
    let text = "impl A {\n    fn b() {}\n    type D = u8; // about D\n    fn a() {}\n}\n";
    let message = format(text, &config).unwrap_err().to_string();
    assert!(message.contains("about D"), "{message}");
    let text = "macro_rules! m {\n    ($n:ident, $v:ident) => {\n        new($n, $v// about v\n        )\n    };\n}\n";
    assert_eq!(formatted(text), text);
}

#[test]
fn a_tab_in_the_code_of_a_doc_comment_stays() {
    for text in [
        "/** a\n\n```\nlet text = \"a\n\tb\";\n```\n*/\nfn f() {}\n",
        "/** a\n\n```text\na\n\tb\n```\n*/\nfn f() {}\n",
        "/** a\n\n    let text = \"a\n    \tb\";\n*/\nfn f() {}\n",
    ] {
        assert_eq!(formatted(text), text);
    }
    let config = Config::from_toml("hard_tabs = true\n", None, Channel::Stable).unwrap();
    assert_eq!(
        format("/*!\n```ignore\nfn f() {\n    g();\n}\n```\n*/\n", &config).unwrap(),
        "/*!\n```ignore\nfn f() {\n\tg();\n}\n```\n*/\n"
    );
    assert_eq!(
        formatted("/**\n\ta\n\tb\n*/\nfn  f() {}\n"),
        "/**\n    a\n    b\n*/\nfn f() {}\n"
    );
}

#[test]
fn a_doc_test_survives_the_options_that_rewrite_comments() {
    for (options, text) in [
        (
            "normalize_comments = true\n",
            "/** ---\n    assert_eq!(1, 1);\ntail\n*/\npub fn f() {}\n",
        ),
        (
            "normalize_doc_attributes = true\n",
            "#[doc = \"    assert_eq!(1, 2);\"]\n/// tail\npub fn f() {}\n",
        ),
        (
            "wrap_comments = true\n",
            "/// <!-- a -->\n///     assert_eq!(1, 1); assert_eq!(2, 2); assert_eq!(3, 3); assert_eq!(\"a b\", \"a b\");\npub fn f() {}\n",
        ),
        (
            "wrap_comments = true\n",
            "/// a\n/// ===\n///     assert_eq!(1, 1); assert_eq!(2, 2); assert_eq!(3, 3); assert_eq!(\"a b\", \"a b\");\npub fn f() {}\n",
        ),
        (
            "wrap_comments = true\n",
            "#[doc = \"```\"]\n/// assert_eq!(1, 1); assert_eq!(2, 2); assert_eq!(3, 3); assert_eq!(\"a b c d\", \"a b c d\");\n#[doc = \"```\"]\npub fn f() {}\n",
        ),
        (
            "wrap_comments = true\n",
            "/// * * *\n///   Some text.\npub fn f() {}\n",
        ),
    ] {
        let config = nightly(options);
        match format(text, &config) {
            Ok(formatted) => assert_eq!(formatted, text, "{options}"),
            Err(error) => assert!(error.message.contains("meaning"), "{options}: {error}"),
        }
    }
}

#[test]
fn text_behind_an_html_block_is_never_wrapped() {
    let config = nightly("wrap_comments = true\ncomment_width = 40\n");
    for start in [
        "<!-- a -->",
        "<pre>a</pre> ",
        "- <!-- b --> ",
        "> <!-- a --> ",
        "<!DOCTYPE a> ",
        "<?php a ?> ",
        "<![CDATA[ a ]]> ",
    ] {
        let line = format!("/// {start}Some *words* here that go on and on until");
        let text = format!("{line}\n/// the end of it all.\nfn  f() {{}}\n");
        let expected = format!("{line}\n/// the end of it all.\nfn f() {{}}\n");
        assert_eq!(format(&text, &config).unwrap(), expected);
    }
}

#[test]
fn an_import_that_may_be_a_function_stays_beside_its_module() {
    let config = nightly("imports_granularity = \"One\"\n");
    let keeps = |text: &str| {
        let merged = format(text, &config).unwrap_or_else(|error| panic!("{text}{error}"));
        assert!(!merged.contains("self,"), "{text}{merged}");
        assert_eq!(format(&merged, &config).unwrap(), merged, "{text}");
        merged
    };
    let joins = |text: &str| {
        let merged = format(text, &config).unwrap_or_else(|error| panic!("{text}{error}"));
        assert!(merged.contains("{self"), "{text}{merged}");
        assert_eq!(format(&merged, &config).unwrap(), merged, "{text}");
    };
    let settles = |text: &str| {
        let merged = format(text, &config).unwrap_or_else(|error| panic!("{text}{error}"));
        assert_eq!(format(&merged, &config).unwrap(), merged, "{text}");
    };
    let import = "use m::{x, Z};\nuse m::x::Y;\n";
    assert!(keeps(&format!("{import}fn f() {{\n    x();\n}}\n")).contains("use m::{x, x::Y, Z};"));
    for imports in [
        import,
        "use m::{Z, x};\nuse m::x::Y;\nuse p::*;\n",
        "use m::x::Y;\nuse m::{x, Z};\n",
        "use m::x::{Y, W};\nuse m::x;\nuse m::x::V;\n",
        "use m::{x::{Y, W}, x, Z};\nuse m::x::V;\n",
        "use x::Y;\nuse x;\nuse x::Z;\n",
        "use m::{y as x, Z};\nuse m::y::Y;\n",
        "use a::m::{x, Z};\nuse a::m::x::b::Y;\n",
    ] {
        for call in [
            "x()",
            "x::<u8>()",
            "x::<[u8; N >> 1]>()",
            "x!()",
            "x![]",
            "r#x()",
            "S { a: x() }",
            "g(0..x())",
            "g(0..=x())",
            "self::x()",
            "[x(), 1]",
        ] {
            keeps(&format!("{imports}fn f() {{\n    let x = {call};\n}}\n"));
        }
        keeps(&format!("{imports}#[x]\nfn f() {{}}\n"));
        keeps(&format!("{imports}#[x(1)]\nfn f() {{}}\n"));
        keeps(&format!(
            "{imports}mod t {{\n    use super::*;\n    fn f() {{\n        x();\n    }}\n}}\n"
        ));
        for call in ["x::y()", "a.x()", "b::x()"] {
            settles(&format!("{imports}fn f() {{\n    {call};\n}}\n"));
        }
        settles(imports);
    }
    joins(import);
    keeps("#![no_std]\nuse alloc::{vec, Z};\nuse alloc::vec::Vec;\nfn f() {\n    vec![1];\n}\n");
    keeps(
        "fn x() -> u8 {\n    2\n}\nfn f() {\n    use m::{x, Z};\n    use m::x::Y;\n    x();\n}\n",
    );
    keeps("pub use m::{x, Z};\npub use m::x::Y;\n");
    for attribute in ["cfg_attr(a, x)", "cfg_attr(a, x(1))", "derive(A, x)"] {
        keeps(&format!("{import}#[{attribute}]\nstruct S;\n"));
    }
    for (text, merged) in [
        (
            "pub use anyhow;\npub use bytes::Bytes;\npub use serde;\npub use std::fmt;\n",
            "pub use {anyhow, bytes::Bytes, serde, std::fmt};\n",
        ),
        ("pub use b::c;\npub use d;\n", "pub use {b::c, d};\n"),
        (
            "use a::A;\nuse b;\nuse c::C;\nuse d;\nfn f() {\n    b();\n}\n",
            "use {a::A, b, c::C, d};\nfn f() {\n    b();\n}\n",
        ),
        (
            "use anyhow;\nuse serde::Serialize;\nuse tokio;\n#[tokio::main]\nasync fn main() {\n    anyhow!(1);\n}\n",
            "use {anyhow, serde::Serialize, tokio};\n#[tokio::main]\nasync fn main() {\n    anyhow!(1);\n}\n",
        ),
        (
            "use b;\nuse a::A;\nuse b::c;\nuse d;\nfn f() {\n    b();\n}\n",
            "use {a::A, b, b::c, d};\nfn f() {\n    b();\n}\n",
        ),
    ] {
        assert_eq!(keeps(text), merged);
    }
    keeps("pub(crate) use m::x::Y;\npub(crate) use m::{x, Z};\n");
    joins("use m::{x::{self, W}, Z};\nuse m::x::Y;\nfn f() {\n    x();\n}\n");
    joins(
        "use std::{Z, fmt};\nuse std::fmt::Debug;\nuse p::*;\nimpl A for B {\n    fn fmt(&self, f: &mut fmt::Formatter) {\n        self.fmt(f)\n    }\n}\n",
    );
    let by_crate = nightly("imports_granularity = \"Crate\"\n");
    let text = "use x;\nuse x::Y;\nfn f() {\n    x!();\n}\n";
    assert_eq!(format(text, &by_crate).unwrap(), text);
}

fn imported_paths(text: &str) -> BTreeSet<String> {
    let mut paths = BTreeSet::new();
    let words = text
        .lines()
        .take_while(|line| !line.starts_with("fn "))
        .collect::<String>()
        .replace("pub ", "")
        .replace("use ", "")
        .replace(' ', "");
    for tree in words.split(';').filter(|tree| !tree.is_empty()) {
        let mut open = vec![String::new()];
        let mut path = String::new();
        for c in tree.chars().chain([',']) {
            match c {
                '{' => {
                    open.push(path.clone());
                }
                ',' | '}' => {
                    if !path.is_empty() && !path.ends_with("::") {
                        paths.insert(path);
                    }
                    if c == '}' {
                        open.pop();
                        path = String::new();
                    } else {
                        path = open.last().unwrap().clone();
                    }
                }
                _ => path.push(c),
            }
        }
    }
    paths
}

#[test]
fn random_imports_keep_every_name_and_settle() {
    let mut state = 7_u64;
    let mut pick = |count: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from(state >> 33).unwrap() % count
    };
    let names = ["a", "b", "c", "d"];
    for round in 0..2_000 {
        let granularity = ["One", "Crate", "Module", "Item"][round % 4];
        let config = nightly(&format!("imports_granularity = \"{granularity}\"\n"));
        let visibility = ["", "", "pub "][pick(3)];
        let lines: Vec<String> = (0..=pick(6))
            .map(|_| {
                let path: Vec<&str> = (0..=pick(3)).map(|_| names[pick(4)]).collect();
                format!("{visibility}use {};\n", path.join("::"))
            })
            .collect();
        let called = names[pick(4)];
        let text = format!("{}fn f() {{\n    {called}();\n}}\n", lines.concat());
        let formatted = format(&text, &config).unwrap_or_else(|error| panic!("{text}{error}"));
        assert_eq!(format(&formatted, &config).unwrap(), formatted, "{text}");
        let (before, after) = (imported_paths(&text), imported_paths(&formatted));
        for path in &before {
            let names_a_crate = !path.contains("::") && granularity != "One";
            let may_be_a_function = !visibility.is_empty() && !names_a_crate
                || path.rsplit("::").next() == Some(called);
            assert!(
                after.contains(path)
                    || !may_be_a_function && after.contains(&format!("{path}::self")),
                "{path} of {granularity}\n{text}{formatted}"
            );
        }
        for path in &after {
            let path = path.strip_suffix("::self").unwrap_or(path);
            assert!(before.contains(path), "{path}\n{text}{formatted}");
        }
    }
}

const COMMENTS: &str = "wrap_comments = true\nnormalize_comments = true\nmax_width = 40\n";

fn assert_settles(cases: &[(&str, &str)], config: &Config) {
    for (text, expected) in cases {
        let formatted = format(text, config).unwrap_or_else(|error| panic!("{text}{error}"));
        assert_eq!(formatted, *expected, "{text}");
        assert_eq!(format(expected, config).unwrap(), *expected, "{text}");
    }
}

#[test]
fn a_comment_with_its_own_opener_is_wrapped() {
    assert_settles(
        &[
            (
                "fn f() {}\n//~[msrv, stable]^ ERROR the trait is not implemented for it\n",
                "fn f() {}\n//~[msrv, stable]^ ERROR the trait is\n//~[msrv, not implemented for it\n",
            ),
            (
                "fn f() {}\n//~ ERROR the trait is not implemented for it\n//~ NOTE see it\n",
                "fn f() {}\n//~ ERROR the trait is not implemented\n//~ for it NOTE see it\n",
            ),
            (
                "fn a() {} //~ ERROR it must take an argument\nfn b() {}\n//~^ ERROR the trait on this type is unsupported\n",
                "fn a() {} //~ ERROR it must take an\n          //~ argument\nfn b() {}\n//~^ ERROR the trait on this type is\n//~^ unsupported\n",
            ),
            (
                "fn f() {\n    // > one two three four five six seven\n    // > eight\n    g();\n}\n",
                "fn f() {\n    // > one two three four five six\n    // > seven\n    // > eight\n    g();\n}\n",
            ),
        ],
        &nightly(COMMENTS),
    );
}

#[test]
fn html_and_breaks_without_a_meaning_are_wrapped() {
    assert_settles(
        &[
            (
                "/// <div class=\"a\">\n/// One two three four five six seven eight.\n/// </div>\n///\n/// a\nfn f() {}\n",
                "/// <div class=\"a\">\n/// One two three four five six seven\n/// eight. </div>\n///\n/// a\nfn f() {}\n",
            ),
            (
                "/// One two three four five six seven eight  \n///\n/// a\nfn f() {}\n",
                "/// One two three four five six seven\n/// eight\n///\n/// a\nfn f() {}\n",
            ),
        ],
        &nightly(COMMENTS),
    );
    for kept in [
        "/// <div><pre>\n/// One two three four five six seven eight.\n/// </pre></div>\nfn f() {}\n",
        "/// One two three four five six\n/// <div>seven eight nine ten\n///\n/// a</div>\nfn f() {}\n",
    ] {
        assert_eq!(format(kept, &nightly(COMMENTS)).unwrap(), kept);
    }
}

#[test]
fn a_comment_is_kept_when_other_lines_would_change_what_it_shows() {
    for kept in [
        "/// </pre>one two three four five six seven  \n/// ten\nfn f() {}\n",
        "/**\n</pre>one two  \nthree\n*/\nfn f() {}\n",
        "/**\none two  \n===three\n*/\nfn f() {}\n",
        "/**\none two  \n---</div>\n*/\nfn f() {}\n",
        "/**\none two  \n```three`\n*/\nfn f() {}\n",
        "/**\none | two  \n--|--three\n*/\nfn f() {}\n",
        "/**\none two  \n--|--\n*/\nfn f() {}\n",
        "/// - one two  \n/// ===\nfn f() {}\n",
        "/// > > one two  \n/// > > three\nfn f() {}\n",
        "/// - # One two three four five six seven\nfn f() {}\n",
        "/// > | one | two | three |\n/// > | --- | --- | --- |\n/// > | four | five | six seven eight nine |\nfn f() {}\n",
        "/// > - > one two three four five six seven eight\nfn f() {}\n",
        "/// > <p>\n/// > > one two three four five six seven eight\nfn f() {}\n",
        "/// </b>\n/// > one two three four five six seven eight\nfn f() {}\n",
        "/// -\n///\n///     one two three four five six seven\nfn f() {}\n",
        "/// - one\n/// # Two\n///     three four five six seven eight\nfn f() {}\n",
        "/// - one\n/// > two  \n/// > three\nfn f() {}\n",
        "/**\n- one\n> two  \n> three\n*/\nfn f() {}\n",
        "/// - <div>\n/// one two  \n/// three\nfn f() {}\n",
        "/**\n- <div>\none two  \nthree\n*/\nfn f() {}\n",
        "/// <p>one <pre>\n/// two three four five six seven eight nine\n/// </pre>\nfn f() {}\n",
        "/**\n<p>one <pre>\ntwo three four five six seven eight nine\n</pre>\n*/\nfn f() {}\n",
        "/// <div><pre>\n/// one two three four five six seven eight nine\n/// </pre>\nfn f() {}\n",
        "/// - 10. one two three four five six 10.\nfn f() {}\n",
    ] {
        assert_eq!(
            format(kept, &nightly("wrap_comments = true\nmax_width = 40\n")).unwrap(),
            kept
        );
    }
}

#[test]
fn a_tag_that_opens_a_pre_may_be_wrapped() {
    assert_settles(
        &[(
            "/// <div class=\"one two\"><pre class=\"three\">\n///\n/// a\n/// </pre></div>\nfn f() {}\n",
            "/// <div class=\"one two\"><pre\n/// class=\"three\">\n///\n/// a\n/// </pre></div>\nfn f() {}\n",
        )],
        &nightly(COMMENTS),
    );
}

#[test]
fn an_import_of_a_crate_joins_what_it_holds() {
    let config = nightly("imports_granularity = \"Crate\"\n");
    assert_settles(
        &[
            (
                "pub use common;\npub use common::{A, B};\n",
                "pub use common::{self, A, B};\n",
            ),
            (
                "pub use x;\npub use x::Y;\nmacro_rules! x {\n    () => {};\n}\n",
                "pub use x;\npub use x::Y;\nmacro_rules! x {\n    () => {};\n}\n",
            ),
            (
                "pub use x;\nuse x::prelude::*;\npub use x::Y;\n",
                "pub use x;\nuse x::prelude::*;\npub use x::Y;\n",
            ),
            (
                "pub use m::x;\npub use m::x::Y;\n",
                "pub use m::{x, x::Y};\n",
            ),
        ],
        &config,
    );
    let old = Config::from_toml(
        "imports_granularity = \"Crate\"\n",
        Some("2015"),
        Channel::Nightly,
    )
    .unwrap();
    let text = "pub use x;\npub use x::Y;\n";
    assert_eq!(format(text, &old).unwrap(), text);
}

#[test]
fn options_also_reach_the_imports_and_patterns_of_a_macro_call() {
    assert_settles(
        &[
            (
                "m!({\n    #[cfg(a)]\n    pub(crate) use b::{c::D, e::F};\n\n    fn f() {}\n});\n",
                "m!({\n    #[cfg(a)]\n    pub(crate) use b::c::D;\n    #[cfg(a)]\n    pub(crate) use b::e::F;\n\n    fn f() {}\n});\n",
            ),
            (
                "fn f() {\n    m!(match x {\n        A(_, _) => 1,\n        B(a,  _) => 2,\n    });\n}\n",
                "fn f() {\n    m!(match x {\n        A(..) => 1,\n        B(a, _) => 2,\n    });\n}\n",
            ),
        ],
        &nightly("imports_granularity = \"Item\"\ncondense_wildcard_suffixes = true\n"),
    );
    let kept = "fn f() {\n    m!(match x {\n        A(_, _) => & &1,\n    });\n}\n";
    let config = nightly("condense_wildcard_suffixes = true\n");
    assert_eq!(format(kept, &config).unwrap(), kept);
}

#[test]
fn an_empty_comment_in_a_chain_may_go() {
    let config = Config::from_toml("use_try_shorthand = true\n", None, Channel::Stable).unwrap();
    assert_settles(
        &[(
            "fn f() {\n    self.with_config()\n        //\n        .limit(MAX_BODY_SIZE)\n        .read_to_vec()\n}\n",
            "fn f() {\n    self.with_config().limit(MAX_BODY_SIZE).read_to_vec()\n}\n",
        )],
        &config,
    );
    let told = "fn f() {\n    self.with_config()\n        // a\n        .limit(MAX_BODY_SIZE)\n        .read_to_vec()\n}\n";
    assert_eq!(format(told, &config).unwrap(), told);
}

#[test]
fn generics_that_an_assertion_compares_are_joined() {
    assert_settles(
        &[(
            "fn f() {\n    assert_eq!(g::<A<B> >(1),   2);\n    m!(g::<A<B> >(1),   2);\n}\n",
            "fn f() {\n    assert_eq!(g::<A<B>>(1), 2);\n    m!(g::<A<B> >(1),   2);\n}\n",
        )],
        &Config::default(),
    );
}

#[test]
fn a_comment_behind_the_last_import_stays_as_rustfmt_puts_it() {
    assert_settles(
        &[
            (
                "use a::e;\nuse b::f; // x\n// c\ntype A = b;\n",
                "use a::e;\nuse b::f; // x\n          // c\ntype A = b;\n",
            ),
            (
                "use c::e;\nuse b::f; // x\n// c\ntype A = b;\n",
                "use b::f; // x\nuse c::e;\n// c\ntype A = b;\n",
            ),
        ],
        &Config::default(),
    );
    assert_settles(
        &[(
            "use a::B;\nuse a::{C, D}; // x\ntype A = b;\n",
            "use a::{B, C, D}; // x\ntype A = b;\n",
        )],
        &nightly("imports_granularity = \"Crate\"\n"),
    );
}

#[test]
fn a_backslash_does_not_end_a_line_of_a_raw_string() {
    let text = "fn f() {\n        m!(\n            g(a),\n            @r\"\n        b \\\n          c, \\\n        d\",\n        );\n}\n";
    assert_eq!(
        formatted(text),
        "fn f() {\n    m!(\n        g(a),\n        @r\"\n        b \\\n          c, \\\n        d\",\n    );\n}\n"
    );
}

#[test]
fn a_block_comment_behind_a_match_arm_becomes_line_comments() {
    let config = nightly("normalize_comments = true\n");
    let arms = |comment: &str| {
        format!(
            "fn f() {{\n    match a {{\n        A => 1, {comment}\n        B => 2,\n    }}\n}}\n"
        )
    };
    for (comment, expected) in [
        (
            "/* one\n                 * two */",
            "// one\n        // two",
        ),
        (
            "/* one\n                 two\n                 */",
            "// one\n        // two",
        ),
        (
            "/* one /* a */\n                 * two */",
            "/* one /* a */\n                 * two */",
        ),
    ] {
        assert_eq!(format(&arms(comment), &config).unwrap(), arms(expected));
    }
}

#[test]
fn a_doc_line_without_a_space_does_not_keep_a_list_open() {
    let config = nightly(COMMENTS);
    assert_eq!(
        format(
            "/// - a\n///\n/// b\n///\n/// ```rust\n///let x = 1;\n/// ```\nfn f() {}\n",
            &config
        )
        .unwrap(),
        "/// - a\n///\n/// b\n///\n/// ```rust\n/// let x = 1;\n/// ```\nfn f() {}\n"
    );
}

#[test]
fn a_macro_call_that_would_lose_an_import_is_kept_and_the_rest_is_formatted() {
    let config = nightly("imports_granularity = \"Item\"\n");
    let kept = "m!(n, |a| {\n    #[cfg(a)]\n    use b::{C, D};\n    #[cfg(b)]\n    use b::C;\n    f( );\n});\n";
    assert_eq!(
        format(&format!("{kept}fn  f() {{}}\n"), &config).unwrap(),
        format!("{kept}fn f() {{}}\n")
    );
    assert_eq!(
        format("m!(n, |a| {\n    use b::{C, D};\n    f( );\n});\n", &config).unwrap(),
        "m!(n, |a| {\n    use b::C;\n    use b::D;\n    f();\n});\n"
    );
}

#[test]
fn a_quote_and_a_comparison_in_a_comment_are_wrapped() {
    let config = nightly("wrap_comments = true\ncomment_width = 30\n");
    assert_eq!(
        format(
            "// a is one of the words and b > c is one\nfn f() {}\n// > a quote of some words that is too long\nfn g() {}\n// one of the words we need and\n// > b is one of the words\nfn h() {}\n",
            &config
        )
        .unwrap(),
        "// a is one of the words and b\n// > c is one\nfn f() {}\n// > a quote of some words\n// > that is too long\nfn g() {}\n// one of the words we need\n// and\n// > b is one of the words\nfn h() {}\n"
    );
}
