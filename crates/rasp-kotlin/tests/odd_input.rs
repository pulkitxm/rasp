#![expect(clippy::unwrap_used, reason = "a helper stops at the first surprise")]

use std::fmt::Write as _;

use rasp_kotlin::kind::BAD_CHARACTER;
use rasp_kotlin::parser::parse;
use rasp_kotlin::{Config, ConfigFailure, Loader, format, lint};
use tempfile::TempDir;

const CRASHED: &str = "The formatter stopped unexpectedly";

const SAMPLES: [&str; 6] = [
    include_str!("../../../tests/fixtures/kotlin/expressions.txt"),
    include_str!("../../../tests/fixtures/kotlin/imports_and_commas.txt"),
    include_str!("../../../tests/fixtures/kotlin/indentation.txt"),
    include_str!("../../../tests/fixtures/kotlin/naming_and_blank_lines.txt"),
    include_str!("../../../tests/fixtures/kotlin/signatures.txt"),
    include_str!("../../../tests/fixtures/kotlin/spacing.txt"),
];

const PIECES: &[&str] = &[
    "{",
    "}",
    "(",
    ")",
    "[",
    "]",
    "<",
    ">",
    "\"",
    "\"\"\"",
    "'",
    "'\\",
    "`",
    "`\u{e9}",
    "$",
    "${",
    "$$\"",
    "\\",
    "\\u00",
    "\\\u{1f600}",
    "/*",
    "/**",
    "*/",
    "//",
    "/** @param \u{e9} [a.`\u{1f600}",
    "/** ```\u{e9}\n",
    "/** ~~~",
    "*",
    "\n",
    "\r",
    "\r\n",
    "\t",
    " ",
    "\u{c}",
    "\u{0}",
    "\u{85}",
    "\u{a0}",
    "\u{2028}",
    "\u{feff}",
    "\u{e9}",
    "\u{1f600}",
    "\u{1d49c}",
    "\u{301}",
    "!is\u{1d49c}",
    "!in",
    "0x",
    "1e+",
    "1.\u{e9}",
    "@",
    "@[",
    "@Suppress(\"ktlint:standard:\u{e9}\")",
    "// ktlint-disable \u{e9}",
    "/* ktlint-disable \u{1f600} */",
    "/* ktlint-enable",
    ".trimIndent()",
    ".trimMargin(\"\u{e9}\")",
    "?.",
    "?:",
    "::",
    "->",
    ";;",
    "|",
    "import \u{e9}.",
    "class \u{1d49c}",
    "fun ",
    "val ",
    "if ",
    "else ",
    "when ",
    "by ",
];

const STYLES: [&[(&str, &str)]; 4] = [
    &[],
    &[
        ("ktlint_experimental", "enabled"),
        ("max_line_length", "30"),
    ],
    &[
        ("ktlint_code_style", "android_studio"),
        ("indent_style", "tab"),
        ("ktlint_experimental", "enabled"),
    ],
    &[
        ("ktlint_code_style", "intellij_idea"),
        ("indent_size", "unset"),
        ("max_line_length", "1"),
        ("end_of_line", "crlf"),
    ],
];

fn config(properties: &[(&str, &str)]) -> Config {
    Config::from_properties(
        properties
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
    )
}

fn check(source: &str, config: &Config) {
    for path in ["A.kt", "a.kts"] {
        let formatted = format(source, path, config).err();
        let (_, linted) = lint(source, path, config);
        for failure in [formatted, linted].into_iter().flatten() {
            assert_ne!(failure.message, CRASHED, "{path} {source:?}");
        }
    }
}

fn saved(editorconfig: &[u8]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".editorconfig"), editorconfig).unwrap();
    dir
}

fn load(dir: &TempDir) -> Result<Config, ConfigFailure> {
    Loader::new().load(&dir.path().join("a/\u{e9}.kt"))
}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let limit = u64::try_from(limit.max(1)).unwrap();
        usize::try_from((self.0 >> 11) % limit).unwrap()
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items.get(self.below(items.len())).copied().unwrap()
    }

    fn boundary(&mut self, text: &str) -> usize {
        text.floor_char_boundary(self.below(text.len() + 1))
    }

    fn mutate(&mut self, text: &mut String, pieces: &[&str]) {
        let (first, second) = (self.boundary(text), self.boundary(text));
        let (from, to) = (first.min(second), first.max(second));
        let near = text.floor_char_boundary(to.min(from + 30));
        match self.below(8) {
            0 => text.truncate(first),
            1 => drop(text.drain(..first)),
            2 => drop(text.drain(from..near)),
            3 => {
                let moved: String = text.drain(from..near).collect();
                text.insert_str(self.boundary(text), &moved);
            }
            4 => {
                let copied = text.get(from..near).unwrap().to_owned();
                text.insert_str(from, &copied);
            }
            _ => text.insert_str(first, self.pick(pieces)),
        }
    }
}

fn sources() -> Vec<&'static str> {
    let mut found = Vec::new();
    for mut rest in SAMPLES {
        while let Some((header, body)) = rest.split_once('\n') {
            let length = header.split(' ').nth(1).unwrap().parse().unwrap();
            let (source, others) = body.split_at(length);
            found.push(source);
            rest = others.trim_start_matches('\n');
        }
    }
    found
}

fn window(text: &str, random: &mut Random) -> String {
    let start = random.boundary(text);
    let end = text.floor_char_boundary(text.len().min(start + 300));
    text.get(start..end).unwrap().to_owned()
}

#[test]
fn mutated_code_never_stops_the_process() {
    let sources = sources();
    assert!(sources.len() > 200, "{}", sources.len());
    let configs = STYLES.map(config);
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    for round in 0..1500 {
        let source = random.pick(&sources);
        let mut text = window(source, &mut random);
        for _ in 0..=random.below(3) {
            random.mutate(&mut text, PIECES);
        }
        check(&text, &configs[round % configs.len()]);
    }
}

#[test]
fn every_piece_at_every_place_of_a_line_is_handled() {
    let config = config(STYLES[1]);
    let source = "/** \u{e9} [b] */ val a = \"\u{1f600}${b}\"";
    for (at, _) in source.char_indices() {
        let (before, after) = source.split_at(at);
        for piece in PIECES.iter().step_by(3) {
            check(&format!("{before}{piece}{after}"), &config);
        }
        check(before, &config);
        check(after, &config);
    }
}

#[test]
fn odd_code_is_handled() {
    let config = config(STYLES[1]);
    for source in [
        "",
        "\u{feff}",
        "\u{feff}\u{feff}val a = 1",
        "\r",
        "\r\r\n\n\r",
        "\0",
        "\u{e9}",
        "val a = 1\rval b = 2\r",
        "val a = 1\r\n\r\n\r\n\r\nval b = 2",
        "#!\u{e9}",
        "#!",
        "/*",
        "/**",
        "/***/",
        "/**\u{e9}",
        "/*\u{e9}/*\u{1f600}*/",
        "/** `\u{e9}",
        "/** ``` \u{e9}\n * ```",
        "/** @\u{e9}",
        "/** @see \u{1d49c}.",
        "/** [\u{e9}.`\u{1f600}`.] */",
        "/** \\\u{e9}*/",
        "/**\t\t\u{e9}\r\n*\t*/",
        "/*\n \u{e9}*\n\t*\u{2028}\n*/",
        "val a = \"\u{e9}",
        "val a = \"\\",
        "val a = \"\\u12\u{e9}",
        "val a = \"\\\u{1f600}\"",
        "val a = \"$\u{e9}$\"",
        "val a = \"\"\"\u{e9}",
        "val a = \"\"\"\"\"",
        "val a = \"\"\"\n\t\u{e9}\n  $b\"\"\".trimIndent()",
        "val a = $$$\"\"\"$$\u{e9}$$${b}",
        "val a = '\\\u{e9}",
        "val a = '\u{1f600}",
        "val `\u{e9}",
        "val ``",
        "val a = b !is\u{1d49c}",
        "val a = b !is",
        "val a = 0x\u{e9}",
        "val a = 1e",
        "val a = .1f\u{e9}",
        "// ktlint-disable \u{1f600}",
        "/*\u{e9} ktlint-disable */",
        "/* ktlint-disable no-wildcard-imports \u{e9} */\n/* ktlint-enable \u{e9}",
        "@Suppress(\"ktlint:\u{e9}\") val a = 1",
        "import \u{1d49c}",
        "import a.\u{e9}.",
        "import `\u{e9}`.`",
        "fun \u{1d49c}\u{301}() {}",
        "class \u{1f80} {}",
        "}}}}",
        "{{{{",
        "\u{85}\u{a0}\u{2028}",
        "fun f() {\n\u{c}\ta()\n \t}",
    ] {
        check(source, &config);
        check(&source.replace('\n', "\r\n"), &config);
        check(&format!("{source}\n"), &config);
    }
}

#[test]
fn a_tree_of_odd_code_still_holds_all_of_it() {
    for source in [
        "val a = '\\\u{e9}",
        "a !is\u{1d49c}",
        "/** ``` \u{e9}",
        "\u{1f600}`\u{e9}",
        "\"\\u12\u{e9}${\u{301}",
        "\r\u{feff}\0",
    ] {
        for script in [false, true] {
            let tree = parse(source, script);
            assert_eq!(tree.text(tree.root()), source);
        }
    }
    let tree = parse("\u{1f600}", false);
    assert!(
        tree.descendants(tree.root())
            .any(|node| tree.kind(node) == BAD_CHARACTER)
    );
}

#[test]
fn a_huge_indent_is_refused() {
    let source = "class A {\n\tval a = 1\n}\n";
    for (value, wanted) in [
        ("2147483647", "of at most 1000"),
        ("1001", "of at most 1000"),
        ("2147483648", "above 0"),
        ("99999999999999999999", "above 0"),
        ("-9223372036854775808", "above 0"),
        ("-1", "above 0"),
        ("0", "above 0"),
        ("+", "above 0"),
        ("\u{664}", "above 0"),
    ] {
        let config = config(&[("indent_size", value)]);
        let message = format!(
            "The indent_size in .editorconfig must be a whole number {wanted}, not `{value}`"
        );
        assert_eq!(
            format(source, "A.kt", &config).unwrap_err().message,
            message
        );
        assert_eq!(lint(source, "A.kt", &config).1.unwrap().message, message);
    }
    let config = config(&[("indent_size", "1000"), ("max_line_length", "off")]);
    let wide = format!("class A {{\n{}val a = 1\n}}\n", " ".repeat(1000));
    assert_eq!(format(source, "A.kt", &config).unwrap(), wide);
}

#[test]
fn odd_config_values_are_handled() {
    let source =
        "class A(val b:Int,val c: Int) {\n\tfun f(a: Int)=listOf(1,2).map{it}.first()\n}\n";
    let numbers = [
        "2147483647",
        "2147483648",
        "-2147483649",
        "0",
        "1",
        "-1",
        "+7",
        "1e9",
        "off",
        "unset",
        "tab",
        "\u{e9}",
        "",
    ];
    for name in [
        "max_line_length",
        "tab_width",
        "indent_size",
        "ktlint_argument_list_wrapping_ignore_when_parameter_count_greater_or_equal_than",
        "ktlint_chain_method_rule_force_multiline_when_chain_operator_count_greater_or_equal_than",
        "ktlint_class_signature_rule_force_multiline_when_parameter_count_greater_or_equal_than",
        "ktlint_function_signature_rule_force_multiline_when_parameter_count_greater_or_equal_than",
    ] {
        for value in numbers {
            check(source, &config(&[(name, value)]));
        }
    }
    for value in [
        "*",
        "**",
        "^",
        "^**",
        "|",
        ",,",
        "|,*",
        "*,\u{e9}**,^\u{e9}",
        "\u{1f600}",
    ] {
        let config = config(&[("ij_kotlin_imports_layout", value)]);
        check("import \u{e9}.a\nimport a.b as c\nimport b\n", &config);
    }
}

#[test]
fn odd_config_files_are_read() {
    for text in [
        "",
        "\u{feff}",
        "\u{feff}[*]\nindent_size = 2",
        "[",
        "[]",
        "[*",
        "[*]\n=",
        "[*]\n\u{e9}",
        "[*]\n\u{e9} = \u{1f600} # \u{e9}",
        "[*]\n\u{130} : \u{e9}\u{301};",
        "[*] ;\u{e9}\na=b",
        "[\u{e9}{]\na=b",
        "[{\u{e9}]\na=b",
        "[{\u{e9}}]\na=b",
        "[{a,{b,\u{e9}]\na=b",
        "[{{{{{{}}]\na=b",
        "[}}}}]\na=b",
        "[{1..\u{e9}}]\na=b",
        "[{99999999999999999999..1}]\na=b",
        "[{-2147483648..2147483647}.kt]\na=b",
        "[[\u{e9}]\na=b",
        "[[!]\na=b",
        "[a[/]]\na=b",
        "[**/**/]\na=b",
        "[\\]\na=b",
        "[\\\u{e9}\\\\{\\}]\na=b",
        "[*]\r\nindent_style = tab\r\ntab_width = \u{e9}\r\n",
        "[*]\rindent_size = 2\r",
        "a = \0",
        "\0 = a",
    ] {
        if let Ok(config) = load(&saved(text.as_bytes())) {
            check("class A {\n\tval a=1\n}\n", &config);
        }
    }
    assert!(load(&saved(b"[*]\n\xff\xfe = \xf0\x9f")).is_ok());
    let open = format!("[{}]\na=b", "{a,".repeat(5000));
    assert!(load(&saved(open.as_bytes())).is_ok());
    let nested = format!("[{}{}]\na=b", "{a,".repeat(5000), "}".repeat(5000));
    assert!(load(&saved(nested.as_bytes())).is_ok());
}

#[test]
fn mutated_config_files_never_stop_the_process() {
    let pieces = [
        "[",
        "]",
        "{",
        "}",
        ",",
        "..",
        "*",
        "**",
        "?",
        "!",
        "\\",
        "/",
        "-",
        "=",
        ":",
        ";",
        "#",
        "\n",
        "\r",
        "\0",
        " ",
        "\t",
        "\u{e9}",
        "\u{1f600}",
        "\u{feff}",
        "9999999999",
        "unset",
    ];
    let mut random = Random(0x0123_4567_89ab_cdef);
    for _ in 0..1500 {
        let mut text = String::from("root = true\n");
        for glob in ["*.{kt,kts}", "{a,b}/**/[!x-z]?.kt", "{1..9}\\{.kt"] {
            writeln!(text, "[{glob}]\nindent_size = 2 # a\nindent_style: tab").unwrap();
        }
        for _ in 0..=random.below(5) {
            random.mutate(&mut text, &pieces);
        }
        if let Ok(config) = load(&saved(text.as_bytes())) {
            let (_, failure) = lint("class A {\n\tval a=1\n}\n", "A.kt", &config);
            assert_ne!(
                failure.map(|failure| failure.message).as_deref(),
                Some(CRASHED),
                "{text:?}"
            );
        }
    }
}
