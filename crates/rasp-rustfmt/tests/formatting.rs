use rasp_rustfmt::{Channel, Config, format};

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
            "macro_rules /* comment */ ! name { () => {} }\n",
            "`comment`",
        ),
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
