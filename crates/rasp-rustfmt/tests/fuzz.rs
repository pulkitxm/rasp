#![cfg(test)]
#![expect(
    clippy::arithmetic_side_effects,
    clippy::ptr_arg,
    clippy::string_slice,
    reason = "a panic in this test is a failed test, and all edits share one signature"
)]

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::panic::{AssertUnwindSafe, catch_unwind, set_hook};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant};
use std::{env, fs, iter, thread};

use rasp_rustfmt::{Channel, Config, format_without_hidden_failures};

const SEED: u64 = 0x5eed;
const CASES: u64 = 6_000;
const WORKERS: u64 = 2;
const MAX_FILES: usize = 6000;
const MAX_FILE: usize = 1 << 17;
const MAX_TEXT: usize = 1 << 14;
const SHRINK_TIME: Duration = Duration::from_secs(20);

static RUNNING: RwLock<()> = RwLock::new(());
static PANIC: Mutex<Option<String>> = Mutex::new(None);

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }

    fn below(&mut self, limit: usize) -> usize {
        usize::try_from(self.next() % limit.max(1) as u64).unwrap()
    }

    fn one_in(&mut self, chance: usize) -> bool {
        self.below(chance) == 0
    }

    fn pick<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.below(from.len())]
    }
}

fn rust_files(folder: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

fn corpus(random: &mut Random, reads_registry: bool) -> Vec<String> {
    let mut own = Vec::new();
    rust_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut own);
    let mut others = Vec::new();
    let home = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".cargo")));
    if let Some(home) = home.filter(|_| reads_registry) {
        rust_files(&home.join("registry").join("src"), &mut others);
    }
    own.sort();
    others.sort();
    for index in (1..others.len()).rev() {
        others.swap(index, random.below(index + 1));
    }
    others.truncate(MAX_FILES);
    own.into_iter()
        .chain(others)
        .filter_map(|path| fs::read_to_string(path).ok())
        .filter(|text| text.len() < MAX_FILE)
        .collect()
}

fn part<'a>(random: &mut Random, text: &'a str) -> &'a str {
    let mut starts = vec![0];
    let mut position = 0;
    let mut was_end = true;
    for line in text.split_inclusive('\n') {
        if was_end && !line.starts_with([' ', '\t', '}', ')', '\n']) {
            starts.push(position);
        }
        was_end = line.trim_end().is_empty() || line.starts_with(['}', ')']);
        position += line.len();
    }
    let first = random.below(starts.len());
    let last = first + 1 + random.below(4);
    let end = starts.get(last).copied().unwrap_or(text.len());
    let mut end = end.min(starts[first] + MAX_TEXT);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[starts[first]..end]
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn quoted(text: &str) -> Option<usize> {
    let mut chars = text.char_indices().skip(1);
    while let Some((index, c)) = chars.next() {
        match c {
            '"' => return Some(index + 1),
            '\\' => _ = chars.next(),
            _ => {}
        }
    }
    None
}

fn token_length(text: &str) -> usize {
    if text.starts_with("//") {
        return text.find('\n').unwrap_or(text.len());
    }
    if text.starts_with("/*") {
        return text.find("*/").map_or(text.len(), |end| end + 2);
    }
    let first = text.chars().next().unwrap();
    let same = |test: fn(char) -> bool| text.find(|c| !test(c)).unwrap_or(text.len());
    match first {
        '"' => quoted(text).unwrap_or(1),
        _ if first.is_whitespace() => same(char::is_whitespace),
        _ if is_word(first) => same(is_word),
        _ => first.len_utf8(),
    }
}

fn tokens(mut text: &str) -> Vec<String> {
    let mut found = Vec::new();
    while !text.is_empty() {
        let (token, rest) = text.split_at(token_length(text));
        found.push(token.to_owned());
        text = rest;
    }
    found
}

fn group_end(tokens: &[String], start: usize) -> usize {
    let mut depth = 0_usize;
    for (index, token) in tokens.iter().enumerate().skip(start) {
        match token.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 {
            return index + 1;
        }
    }
    tokens.len()
}

const PIECES: &[&str] = &[
    "/* c */",
    "// c\n",
    "/// d\n",
    "//! d\n",
    "/** d */",
    "/*! d */",
    "/*\n * c\n */",
    "//\n",
    "/**/",
    "// \u{e9}\u{4e2d}\u{1f600}\n",
    "/* \u{4e2d}\u{6587} */",
    "/// ```\n/// let  x=1;\n/// ```\n",
    "/// - a\n///   b\n",
    "/// | a | b |\n",
    "// * a very long line of a list that has to be wrapped somewhere in the middle\n",
    "/// http://example.com/a/very/long/link/that/cannot/be/wrapped/at/all/because/it/has/no/space\n",
    "\"\u{4e2d}\u{6587}\\\n   x\"",
    "\"\\\\\\n\\\"\"",
    "r#\"a\"#",
    "b'\\n'",
    "'\\u{e9}'",
    "\u{e9}t\u{e9}",
    "r#type",
    "'a",
    "'a: ",
    "1",
    "1.",
    "0xAbC",
    "1e5f32",
    "1.0",
    "0..",
    "..=",
    "...",
    "..",
    "\n\n\n",
    "\n",
    "\t",
    " ",
    "\r\n",
    "\r",
    "\u{b}",
    "\u{2028}",
    "\u{a0}",
    "\u{feff}",
    "#[a]",
    "#![a]",
    "#[a(b, c = \"d\")]",
    "#[rustfmt::skip]",
    "#[cfg_attr(a, b, c)]",
    "#[derive(A, B)]",
    "#[derive()]",
    "#[doc = \"a\\nb\"]",
    "// @generated\n",
    "// rustfmt-skip\n",
    ",",
    ";",
    ":",
    "::",
    "=",
    "==",
    "=>",
    "->",
    "+",
    "-",
    "*",
    "&",
    "&&",
    "|",
    "||",
    "!",
    "?",
    "@",
    "$",
    "$a",
    "$a:expr",
    "$($a:tt)*",
    "$($a),+",
    "#",
    "~",
    "^",
    "<",
    ">",
    "<<",
    ">>",
    ">=",
    "+=",
    ".",
    ".a",
    ".a()",
    ".await",
    ".0.0",
    ".a::<A>()",
    "?.b",
    "<T>",
    "<'a, T: A + ?B, const N: usize = 1>",
    "<A = B>",
    "::<A, { 1 }>",
    "<A as B>::C",
    "for<'a> ",
    "()",
    "(,)",
    "[]",
    "{}",
    "( )",
    "{ }",
    "{;}",
    "(a)",
    "((a))",
    "[a; 2]",
    "{ a }",
    "|a| a",
    "|| {}",
    "move || ",
    "|&a, (b, c): D| -> E { b }",
    "a!()",
    "a![b, c]",
    "a! { b }",
    "a!{};",
    "vec![1; 2]",
    "println!(\"{}\", a)",
    "macro_rules! a { ($a:expr) => { $a }; () => {} }",
    "macro a($b:ident) { $b }",
    "lazy_static! { static ref A: B = C; }",
    "matches!(a, B | C)",
    "where ",
    "where T: A, 'a: 'b",
    "impl ",
    "dyn ",
    "impl A + 'a",
    "dyn for<'a> Fn(&'a A) -> B",
    "as ",
    "as u8",
    "if ",
    "else ",
    "else {}",
    "else if a {}",
    "if let A = b && c ",
    "match ",
    "match a { _ => {} }",
    "match a { A if b => c, | D | E => {} }",
    "loop {}",
    "while a {}",
    "for a in b {}",
    "'a: ",
    "break 'a b",
    "continue",
    "return ",
    "return",
    "yield ",
    "let a = b;",
    "let A(b) = c else { return };",
    "let ",
    "ref ",
    "mut ",
    "&mut ",
    "&raw const ",
    "*const ",
    "box ",
    "unsafe ",
    "unsafe {}",
    "async ",
    "async move {}",
    "const ",
    "const {}",
    "static ",
    "extern ",
    "extern \"C\" ",
    "pub ",
    "pub(crate) ",
    "pub(in a::b) ",
    "crate::",
    "self",
    "Self",
    "super::",
    "use a::{b, c::{self, d}, *};",
    "use a as _;",
    "use {a, b};",
    "use ::a;",
    "use a::{};",
    "extern crate a as b;",
    "mod a;",
    "mod a {}",
    "fn a() {}",
    "fn a();",
    "fn a<T>(self: A, b: &'a mut B, ...) -> C where T: D {}",
    "struct A;",
    "struct A(B, pub C);",
    "struct A { a: B, /* c */ pub(crate) b: C }",
    "enum A { B, C(D), E { f: G }, H = 1 }",
    "union A { a: B }",
    "trait A: B + C { type D; const E: F; fn g(); }",
    "trait A = B + C;",
    "impl<T> A for B<T> {}",
    "impl !A for B {}",
    "type A = B;",
    "type A<T> where T: B = C;",
    "const A: B = C;",
    "const _: () = {};",
    "static mut A: B;",
    "a + b * c - d",
    "a && b || c",
    "a..b",
    "a = b",
    "a += b",
    "!a",
    "-a",
    "*a",
    "&a",
    "&&a",
    "a as b",
    "a < b",
    "a.b.c.d()",
    "A { a, b: c, ..d }",
    "A { .. }",
    "a(b, |c| { d })",
    "a[b]",
    "a?",
    "(a, b)",
    "(a,)",
    "_",
    "{ let a = b; a }",
    "default ",
    "auto ",
    "final ",
    "gen {}",
    "do yeet ",
    "try {}",
    "become ",
    "safe ",
    "builtin # a",
    "---\na\n---\n",
    "#!/bin/sh\n",
];

fn deleted(random: &mut Random, tokens: &mut Vec<String>, spare: &[String]) {
    _ = spare;
    let start = random.below(tokens.len());
    let end = if random.one_in(2) {
        group_end(tokens, start)
    } else {
        (start + 1 + random.below(3)).min(tokens.len())
    };
    _ = tokens.drain(start..end);
}

fn duplicated(random: &mut Random, tokens: &mut Vec<String>, spare: &[String]) {
    _ = spare;
    let start = random.below(tokens.len());
    let copy = tokens[start..group_end(tokens, start)].to_vec();
    let times = if random.one_in(8) { 40 } else { 1 };
    let at = if random.one_in(2) {
        start
    } else {
        random.below(tokens.len())
    };
    if copy.len() * times < 4000 {
        _ = tokens.splice(
            at..at,
            copy.iter().cycle().take(copy.len() * times).cloned(),
        );
    }
}

fn swapped(random: &mut Random, tokens: &mut Vec<String>, spare: &[String]) {
    _ = spare;
    let first = random.below(tokens.len());
    let is_alike = |token: &String| {
        let kind = |text: &str| {
            let first = text.chars().next();
            first.map(|first| (first.is_whitespace(), is_word(first)))
        };
        kind(token) == kind(&tokens[first])
    };
    let offset = random.below(tokens.len());
    let second = (0..tokens.len())
        .map(|index| (index + offset) % tokens.len())
        .find(|index| *index != first && is_alike(&tokens[*index]));
    tokens.swap(first, second.unwrap_or(first));
}

fn inserted(random: &mut Random, tokens: &mut Vec<String>, spare: &[String]) {
    _ = spare;
    let at = random.below(tokens.len() + 1);
    tokens.insert(at, (*random.pick(PIECES)).to_owned());
}

fn replaced(random: &mut Random, tokens: &mut Vec<String>, spare: &[String]) {
    _ = spare;
    let start = random.below(tokens.len());
    if !tokens[start].trim().is_empty() {
        let end = group_end(tokens, start);
        _ = tokens.splice(start..end, iter::once((*random.pick(PIECES)).to_owned()));
    }
}

fn spliced(random: &mut Random, tokens: &mut Vec<String>, spare: &[String]) {
    let start = random.below(tokens.len());
    let end = group_end(tokens, start);
    let offset = random.below(spare.len());
    let is_group = matches!(tokens[start].as_str(), "(" | "[" | "{");
    let from = (0..spare.len())
        .map(|index| (index + offset) % spare.len())
        .find(|index| !is_group || spare[*index] == tokens[start])
        .unwrap_or(offset);
    let new = spare[from..group_end(spare, from)].to_vec();
    _ = tokens.splice(start..end, new);
}

fn respaced(random: &mut Random, tokens: &mut Vec<String>, spare: &[String]) {
    _ = spare;
    let spaces = [
        "",
        " ",
        "\n",
        "\t",
        "\n\n\n\n",
        "\r\n",
        "          ",
        "\n                    ",
    ];
    let chance = 1 + random.below(30);
    let same = random.one_in(2).then(|| *random.pick(&spaces));
    for token in tokens {
        if token.trim().is_empty() && random.one_in(chance) {
            *token = (*same.as_ref().unwrap_or_else(|| random.pick(&spaces))).to_owned();
        }
    }
}

fn commented(random: &mut Random, tokens: &mut Vec<String>, spare: &[String]) {
    _ = spare;
    let comments = [
        " /* c */ ",
        " // c\n",
        "\n// c\n",
        "/* \u{4e2d} */",
        "\n/* a\n   b */\n",
    ];
    let chance = 2 + random.below(40);
    for token in tokens {
        if token.trim().is_empty() && random.one_in(chance) {
            *token = (*random.pick(&comments)).to_owned();
        }
    }
}

fn widened(random: &mut Random, tokens: &mut Vec<String>, spare: &[String]) {
    _ = spare;
    let start = random.below(tokens.len());
    let long = [
        "a_name_that_is_much_longer_than_most_of_the_names_in_this_file_and_does_not_fit_anywhere",
        "\u{4e2d}\u{6587}\u{4e2d}\u{6587}\u{4e2d}\u{6587}\u{4e2d}\u{6587}\u{4e2d}\u{6587}\u{4e2d}\u{6587}",
        "x",
    ];
    if tokens[start].starts_with(is_word) {
        tokens[start] = (*random.pick(&long)).to_owned();
    } else if tokens[start].starts_with('"') && tokens[start].len() > 1 {
        tokens[start] = format!("\"{}\"", "a b\\n \u{4e2d}, ".repeat(1 + random.below(20)));
    }
}

type Mutation = fn(&mut Random, &mut Vec<String>, &[String]);

const MUTATIONS: &[Mutation] = &[
    deleted, duplicated, swapped, inserted, inserted, replaced, replaced, spliced, spliced,
    respaced, commented, widened,
];

fn mutated(random: &mut Random, corpus: &[String]) -> String {
    let text = random.pick(corpus);
    let mut tokens = tokens(part(random, text));
    let other = random.pick(corpus);
    let spare = self::tokens(part(random, other));
    let count = [0, 1, 1, 1, 2, 2, 3, 5, 12][random.below(9)];
    for _ in 0..count {
        if !tokens.is_empty() && !spare.is_empty() {
            random.pick(MUTATIONS)(random, &mut tokens, &spare);
        }
    }
    let mut text = tokens.concat();
    if random.one_in(20) {
        let mut end = random.below(text.len() + 1);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text = if random.one_in(2) {
            text[..end].to_owned()
        } else {
            text[end..].to_owned()
        };
    }
    if random.one_in(20) {
        text = text.replace('\n', "\r\n");
    }
    if random.one_in(30) {
        text.insert(0, '\u{feff}');
    }
    text
}

const NUMBERS: &[u64] = &[
    0,
    0,
    1,
    2,
    3,
    4,
    5,
    7,
    8,
    10,
    13,
    16,
    20,
    30,
    40,
    60,
    80,
    100,
    120,
    200,
    1000,
    8096,
    65_536,
    4_294_967_295,
    9_223_372_036_854_775_807,
];

const COUNTS: &[&str] = &[
    "max_width",
    "max_width",
    "max_width",
    "max_width",
    "tab_spaces",
    "fn_call_width",
    "attr_fn_like_width",
    "struct_lit_width",
    "struct_variant_width",
    "array_width",
    "chain_width",
    "single_line_if_else_max_width",
    "single_line_let_else_max_width",
    "doc_comment_code_block_width",
    "comment_width",
    "comment_width",
    "short_array_element_width_threshold",
    "struct_field_align_threshold",
    "enum_discrim_align_threshold",
    "blank_lines_upper_bound",
    "inline_attribute_width",
    "generated_marker_line_search_limit",
];

const SWITCHES: &[&str] = &[
    "hard_tabs",
    "hard_tabs",
    "wrap_comments",
    "wrap_comments",
    "format_code_in_doc_comments",
    "format_code_in_doc_comments",
    "normalize_comments",
    "normalize_doc_attributes",
    "format_strings",
    "format_strings",
    "format_macro_matchers",
    "format_macro_bodies",
    "empty_item_single_line",
    "struct_lit_single_line",
    "fn_single_line",
    "where_single_line",
    "merge_imports",
    "reorder_imports",
    "reorder_modules",
    "reorder_impl_items",
    "space_before_colon",
    "space_after_colon",
    "spaces_around_ranges",
    "remove_nested_parens",
    "combine_control_expr",
    "overflow_delimited_expr",
    "match_arm_blocks",
    "match_arm_indent",
    "force_multiline_blocks",
    "trailing_semicolon",
    "match_block_trailing_comma",
    "merge_derives",
    "use_try_shorthand",
    "use_field_init_shorthand",
    "force_explicit_abi",
    "condense_wildcard_suffixes",
    "error_on_line_overflow",
    "error_on_unformatted",
    "format_generated_files",
];

const CHOICES: &[(&str, &[&str])] = &[
    ("newline_style", &["Auto", "Windows", "Unix", "Native"]),
    ("indent_style", &["Visual", "Block"]),
    ("indent_style", &["Visual"]),
    ("use_small_heuristics", &["Off", "Max", "Default"]),
    (
        "doc_comment_code_block_small_heuristics",
        &["Inherit", "Off", "Max", "Default"],
    ),
    ("hex_literal_case", &["Preserve", "Upper", "Lower"]),
    (
        "float_literal_trailing_zero",
        &["Preserve", "Always", "IfNoPostfix", "Never"],
    ),
    ("imports_indent", &["Visual", "Block"]),
    (
        "imports_layout",
        &["Vertical", "Horizontal", "HorizontalVertical", "Mixed"],
    ),
    (
        "imports_granularity",
        &["Preserve", "Crate", "Module", "Item", "One"],
    ),
    ("group_imports", &["Preserve", "StdExternalCrate", "One"]),
    ("type_punctuation_density", &["Compressed", "Wide"]),
    ("binop_separator", &["Front", "Back"]),
    ("match_arm_leading_pipes", &["Always", "Never", "Preserve"]),
    ("fn_params_layout", &["Compressed", "Tall", "Vertical"]),
    (
        "brace_style",
        &["AlwaysNextLine", "PreferSameLine", "SameLineWhere"],
    ),
    (
        "control_brace_style",
        &["AlwaysSameLine", "ClosingNextLine", "AlwaysNextLine"],
    ),
    ("trailing_comma", &["Always", "Never", "Vertical"]),
    ("style_edition", &["2015", "2018", "2021", "2024", "2027"]),
    ("version", &["One", "Two"]),
];

fn options(random: &mut Random) -> (String, bool, &'static str) {
    let is_nightly = !random.one_in(3);
    let edition = *random.pick(&["2015", "2018", "2021", "2024", "2024"]);
    let mut lines = BTreeMap::new();
    let amount = [0, 1, 2, 4, 8, 20][random.below(6)];
    for _ in 0..amount {
        let (name, value) = match random.below(3) {
            0 => (*random.pick(COUNTS), random.pick(NUMBERS).to_string()),
            1 => (*random.pick(SWITCHES), (!random.one_in(3)).to_string()),
            _ => {
                let (name, values) = random.pick(CHOICES);
                (*name, format!("\"{}\"", random.pick(values)))
            }
        };
        _ = lines.insert(name, value);
    }
    if random.one_in(40) {
        _ = lines.insert("skip_macro_invocations", "[\"*\"]".to_owned());
    }
    let mut toml = String::new();
    for (name, value) in lines {
        writeln!(toml, "{name} = {value}").unwrap();
    }
    (toml, is_nightly, edition)
}

struct Case {
    seed: u64,
    text: String,
    toml: String,
    is_nightly: bool,
    edition: &'static str,
}

impl Case {
    fn new(seed: u64, corpus: &[String]) -> Self {
        let mut random = Random(seed);
        let text = mutated(&mut random, corpus);
        let (toml, is_nightly, edition) = options(&mut random);
        Self {
            seed,
            text,
            toml,
            is_nightly,
            edition,
        }
    }

    fn failure(&self) -> Result<bool, String> {
        let channel = if self.is_nightly {
            Channel::Nightly
        } else {
            Channel::Stable
        };
        let config = Config::from_toml(&self.toml, Some(self.edition), channel).unwrap();
        let run = |text: &str| {
            catch_unwind(AssertUnwindSafe(|| {
                format_without_hidden_failures(text, &config)
            }))
            .map_err(|error| {
                let place = PANIC.lock().unwrap().take().unwrap_or_default();
                format!("panic at {place}: {}", message(&*error))
            })
        };
        let formatted = match run(&self.text)? {
            Ok(formatted) => formatted,
            Err(error) if is_internal(&error.message) => return Err(error.message),
            Err(_) => return Ok(false),
        };
        match run(&formatted)? {
            Ok(again) if again == formatted => Ok(true),
            Ok(_) => Err("the output changes again".to_owned()),
            Err(error) if LIMITS.iter().any(|limit| error.message.contains(limit)) => Ok(false),
            Err(error) => Err(format!("the output is refused: {}", error.message)),
        }
    }

    fn keeps(&mut self, text: String, key: &str) -> bool {
        let old = std::mem::replace(&mut self.text, text);
        let is_same = self.failure().err().as_deref() == Some(key);
        if !is_same {
            self.text = old;
        }
        is_same
    }

    fn shrink(&mut self, key: &str) {
        let start = Instant::now();
        let mut size = tokens(&self.text).len();
        let mut length = usize::MAX;
        while size > 1 || self.text.len() < length {
            length = self.text.len();
            let mut at = 0;
            loop {
                let parts = tokens(&self.text);
                if at >= parts.len() || start.elapsed() > SHRINK_TIME {
                    break;
                }
                let end = (at + size).min(parts.len());
                let group = group_end(&parts, at);
                if self.keeps([&parts[..at], &parts[end..]].concat().concat(), key) {
                    continue;
                }
                let is_smaller = group > at + 1
                    && (self.keeps([&parts[..at], &parts[group..]].concat().concat(), key)
                        || self.keeps(
                            [&parts[..at], &parts[at + 1..group - 1], &parts[group..]]
                                .concat()
                                .concat(),
                            key,
                        ));
                if !is_smaller {
                    at += size;
                }
            }
            size = (size >> 1).max(1);
        }
        for line in self.toml.clone().lines() {
            let old = self.toml.clone();
            self.toml = self.toml.replace(&format!("{line}\n"), "");
            if self.failure().err().as_deref() != Some(key) {
                self.toml = old;
            }
        }
    }
}

const LIMITS: &[&str] = &[
    "too much blank space",
    "too complex to format",
    "nested too deeply to format",
];

const RUSTFMT_PANICS_TOO: &[&str] = &[
    "`tab_spaces` is 0",
    "`tab_spaces` is 0 and `hard_tabs` is on",
    "the maximum width is too small for the generics of an enum",
    "too much blank space",
];

fn is_internal(message: &str) -> bool {
    message.contains("the formatter failed")
        || message
            .split_once("rustfmt cannot format this: ")
            .is_some_and(|(_, reason)| !RUSTFMT_PANICS_TOO.contains(&reason))
}

fn message(error: &(dyn Any + Send)) -> &str {
    error
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| error.downcast_ref::<&str>().copied())
        .unwrap_or_default()
}

#[derive(Default)]
struct Totals {
    formatted: usize,
    refused: usize,
    slowest: (Duration, u64),
    seen: BTreeSet<String>,
    reports: Vec<String>,
}

fn work(corpus: &[String], first: u64, end: Option<Instant>, totals: &Mutex<Totals>) {
    let mut seed = first;
    let current =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("fuzz-seed-{}", first % WORKERS));
    while end.map_or(seed < first + CASES, |end| Instant::now() < end) {
        fs::write(&current, format!("{seed:#x}")).unwrap();
        let mut case = Case::new(seed, corpus);
        let start = Instant::now();
        let running = RUNNING.read().unwrap();
        let result = case.failure();
        drop(running);
        let time = start.elapsed();
        if result.is_err() {
            let alone = RUNNING.write().unwrap();
            let key = case.failure().unwrap_err();
            if totals.lock().unwrap().seen.insert(key.clone()) {
                case.shrink(&key);
                let report = format!(
                    "seed {:#x}: {key}\nedition {}, nightly {}\n{}---\n{}\n---\n{:?}\n",
                    case.seed, case.edition, case.is_nightly, case.toml, case.text, case.text
                );
                totals.lock().unwrap().reports.push(report);
            }
            drop(alone);
        }
        let mut totals = totals.lock().unwrap();
        match result {
            Ok(true) => totals.formatted += 1,
            _ => totals.refused += 1,
        }
        totals.slowest = totals.slowest.max((time, seed));
        drop(totals);
        seed += WORKERS;
    }
}

fn number(name: &str) -> Option<u64> {
    let text = env::var(name).ok()?;
    text.strip_prefix("0x").map_or_else(
        || text.parse().ok(),
        |hex| u64::from_str_radix(hex, 16).ok(),
    )
}

#[test]
fn mutated_files_never_break_the_formatter() {
    set_hook(Box::new(|info| {
        if let Ok(mut place) = PANIC.lock() {
            *place = info.location().map(ToString::to_string);
        }
    }));
    let seconds = number("RASP_FUZZ_SECONDS");
    let corpus = corpus(&mut Random(SEED), seconds.is_some());
    let start = Instant::now();
    let end = seconds.map(|seconds| start + Duration::from_secs(seconds));
    let first = number("RASP_FUZZ_SEED").unwrap_or(SEED);
    let totals = Mutex::new(Totals::default());
    let results: Vec<_> = thread::scope(|scope| {
        let workers: Vec<_> = (0..WORKERS)
            .map(|worker| {
                let (corpus, totals) = (&corpus, &totals);
                scope.spawn(move || work(corpus, first + worker, end, totals))
            })
            .collect();
        workers
            .into_iter()
            .map(std::thread::ScopedJoinHandle::join)
            .collect()
    });
    _ = std::panic::take_hook();
    for result in results {
        if let Err(error) = result {
            panic!("a worker stopped: {}", message(&*error));
        }
    }
    let totals = totals.into_inner().unwrap();
    println!(
        "{} files, {} formatted, {} refused in {:?}, the slowest took {:?} with seed {:#x}",
        corpus.len(),
        totals.formatted,
        totals.refused,
        start.elapsed(),
        totals.slowest.0,
        totals.slowest.1
    );
    assert!(
        totals.reports.is_empty(),
        "{} failures; RASP_FUZZ_SEED repeats one, with RASP_FUZZ_SECONDS if that was set\n{}",
        totals.reports.len(),
        totals.reports.join("\n")
    );
}
