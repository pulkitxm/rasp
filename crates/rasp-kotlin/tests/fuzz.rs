#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::disallowed_methods,
    reason = "a fuzz test stops at the first thing that is wrong with itself"
)]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use rasp_kotlin::kind::{
    ANNOTATION_ENTRY, BLOCK_COMMENT, CONSTRUCTOR_CALLEE, EOL_COMMENT, EQ, IMPORT_DIRECTIVE,
    LABEL_QUALIFIER, RETURN, VALUE_ARGUMENT_NAME,
};
use rasp_kotlin::parser::parse;
use rasp_kotlin::tree::{Node, Tree};
use rasp_kotlin::{Config, Failure, Limit, Limits, Loader, format, lint};

const CASES: u64 = 400;
const LONGEST: usize = 24_000;
const STACK: usize = 256 << 20;
const SLOW: Duration = Duration::from_secs(20);
const MOST_FINDINGS: usize = 12;
const PIECES: &[&str] = &[
    "\u{e9}",
    "\u{65e5}\u{672c}",
    "\u{1f469}\u{200d}\u{1f467}",
    "\u{a0}",
    "\u{200b}",
    "\u{2028}",
    "\u{feff}",
    "\u{3000}",
    "\u{0}",
    "\t",
    "\u{c}",
    "\r",
    "\r\n",
    "\n",
    "\n\n\n",
    " ",
    "    ",
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    "<",
    ">",
    "\"",
    "\"\"\"",
    "'",
    "`",
    "$",
    "${",
    "$$\"",
    ";",
    ",",
    ":",
    "::",
    ".",
    "?.",
    "?:",
    "!!",
    "->",
    "=",
    "@",
    "@file:",
    "#",
    "\\",
    "/*",
    "*/",
    "/**",
    "//",
    "// ktlint-disable\n",
    "// ktlint-disable max-line-length\n",
    "/* ktlint-disable */",
    "/* ktlint-enable */",
    "@Suppress(\"ktlint:standard:indent\") ",
    ".toString()",
    ".trimIndent()",
    " val ",
    " var ",
    " fun ",
    " class ",
    " object ",
    " interface ",
    " enum ",
    " if ",
    " else ",
    " when ",
    " is ",
    " in ",
    " as ",
    " by ",
    " try ",
    " catch ",
    " finally ",
    " return ",
    " throw ",
    " import ",
    " package ",
    " constructor",
    " get()",
    " where ",
    " typealias ",
];
const KEYS: &[&str] = &[
    "ktlint_code_style",
    "indent_size",
    "indent_style",
    "tab_width",
    "max_line_length",
    "end_of_line",
    "insert_final_newline",
    "ij_kotlin_allow_trailing_comma",
    "ij_kotlin_allow_trailing_comma_on_call_site",
    "ij_kotlin_imports_layout",
    "ij_kotlin_packages_to_use_import_on_demand",
    "ij_kotlin_indent_before_arrow_on_new_line",
    "ij_kotlin_line_break_after_multiline_when_entry",
    "ktlint_class_signature_rule_force_multiline_when_parameter_count_greater_or_equal_than",
    "ktlint_function_signature_body_expression_wrapping",
    "ktlint_function_signature_rule_force_multiline_when_parameter_count_greater_or_equal_than",
    "ktlint_function_naming_ignore_when_annotated_with",
    "ktlint_ignore_back_ticked_identifier",
    "ktlint_chain_method_rule_force_multiline_when_chain_operator_count_greater_or_equal_than",
    "ktlint_enum_entry_name_casing",
    "ktlint_experimental",
    "ktlint_standard",
    "ktlint_standard_indent",
    "ktlint_standard_max-line-length",
];
const VALUES: &[&str] = &[
    "ktlint_official",
    "intellij_idea",
    "android_studio",
    "enabled",
    "disabled",
    "true",
    "false",
    "tab",
    "space",
    "unset",
    "off",
    "0",
    "1",
    "2",
    "3",
    "8",
    "40",
    "100",
    "-1",
    "2147483647",
    "99999999999999999999",
    "lf",
    "crlf",
    "cr",
    "always",
    "multiline",
    "default",
    "*,^",
    "*,|,java.**,|,^",
    "^,",
    "|",
    "Composable, \u{e9}",
    "",
    "\u{65e5}\u{672c}",
    "upper_or_camel_cases",
];
const GUARDED: &str = "The ktlint rules would ";
static KEPT: AtomicU64 = AtomicU64::new(0);
const CRASHES_OF_KTLINT: &[&str] = &[
    "annotation-ordering",
    "argument-list-wrapping",
    "chain-method-continuation",
    "comma-spacing",
    "function-signature",
    "if-else-wrapping",
    "import-ordering",
    "indent",
    "kdoc-delimiter",
    "ktlint-suppression",
    "max-line-length",
    "multiline-if-else",
    "parameter-list-wrapping",
    "spacing-between-declarations-with-annotations",
    "spacing-between-declarations-with-comments",
    "string-template",
    "string-template-indent",
    "then-spacing",
    "trailing-comma-on-declaration-site",
    "when-entry-bracing",
    "wrapping",
];
const MAY_GO: &[&str] = &[
    "return",
    "Unit",
    "toString",
    "constructor",
    "Suppress",
    "file",
];
const ALL_RULES: &str = "every rule";

struct Random(u64);

impl Random {
    const fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, end: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(end.max(1)).unwrap()).unwrap()
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

fn collect(directory: &Path, seeds: &mut Vec<String>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect(&path, seeds);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "kt" || extension == "kts")
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            seeds.push(text);
        }
    }
}

fn samples(seeds: &mut Vec<String>) {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/kotlin");
    for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
        let text = std::fs::read_to_string(entry.path()).unwrap();
        let mut rest = text.as_str();
        while let Some((header, after)) = rest
            .strip_prefix("== ")
            .and_then(|rest| rest.split_once('\n'))
        {
            let length: usize = header.split_once(' ').unwrap().0.parse().unwrap();
            seeds.push(after[..length].to_owned());
            rest = after[length..].trim_start_matches('\n');
        }
    }
    seeds.sort();
}

fn tokens(text: &str) -> Vec<&str> {
    let kind = |c: char| (c.is_alphanumeric() || c == '_', c.is_whitespace());
    let mut tokens = Vec::new();
    let mut start = 0;
    let mut previous = None;
    for (at, c) in text.char_indices() {
        let current = kind(c);
        if previous.is_some_and(|before| before != current || current == (false, false)) {
            tokens.push(&text[start..at]);
            start = at;
        }
        previous = Some(current);
    }
    if start < text.len() {
        tokens.push(&text[start..]);
    }
    tokens
}

fn window<'a>(random: &mut Random, text: &'a str) -> &'a str {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    if lines.is_empty() || (text.len() < LONGEST && random.below(3) == 0) {
        return text;
    }
    let start = random.below(lines.len());
    let count = 1 + random.below(60);
    let before: usize = lines[..start].iter().map(|line| line.len()).sum();
    let length: usize = lines[start..]
        .iter()
        .take(count)
        .map(|line| line.len())
        .sum();
    &text[before..before + length]
}

fn mutate(random: &mut Random, text: &str, seeds: &[String]) -> String {
    let mut tokens = tokens(text);
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    let at = random.below(tokens.len() + 1);
    match random.below(16) {
        0..=2 => {
            let number = 1000 + random.below(9000);
            let comment = match random.below(3) {
                0 => format!("/* k{number}k */"),
                1 => format!(" // k{number}k\n"),
                _ => format!("/** k{number}k */"),
            };
            tokens.insert(at, &comment);
            return tokens.concat();
        }
        3..=5 => tokens.insert(at, random.pick(PIECES)),
        6 | 7 if !tokens.is_empty() => _ = tokens.remove(at.min(tokens.len() - 1)),
        8 | 9 if !tokens.is_empty() => {
            let (one, other) = (random.below(tokens.len()), random.below(tokens.len()));
            tokens.swap(one, other);
        }
        10 if !lines.is_empty() => {
            _ = lines.remove(random.below(lines.len()));
            return lines.concat();
        }
        11 if !lines.is_empty() => {
            let line = lines[random.below(lines.len())];
            lines.insert(random.below(lines.len()), line);
            return lines.concat();
        }
        12 => {
            let seed = &seeds[random.below(seeds.len())];
            let other = window(random, seed);
            lines.insert(random.below(lines.len() + 1), other);
            return lines.concat();
        }
        13 => tokens.truncate(at),
        14 => {
            let depth = 1 + random.below(60);
            let (open, close) =
                [("(", ")"), ("{", "}"), ("[", "]"), ("\"${", "}\"")][random.below(4)];
            return format!("{}{text}{}", open.repeat(depth), close.repeat(depth));
        }
        15 if random.below(2) == 0 => return text.replace('\n', "\r\n"),
        _ => return text.trim_end().to_owned(),
    }
    tokens.concat()
}

#[derive(Clone)]
struct Case {
    source: String,
    path: &'static str,
    properties: Vec<(String, String)>,
    is_read: bool,
}

fn case(random: &mut Random, seeds: &[String]) -> Case {
    let seed = &seeds[random.below(seeds.len())];
    let mut source = window(random, seed).to_owned();
    for _ in 0..random.below(5) {
        source = mutate(random, &source, seeds);
    }
    let mut properties = Vec::new();
    if random.below(2) == 0 {
        for _ in 0..=random.below(4) {
            properties.push((random.pick(KEYS).to_owned(), random.pick(VALUES).to_owned()));
        }
    }
    Case {
        source,
        path: if random.below(6) == 0 {
            "a.kts"
        } else {
            "A.kt"
        },
        properties,
        is_read: random.below(8) == 0,
    }
}

fn editorconfig(case: &Case) -> String {
    let lines = case
        .properties
        .iter()
        .fold(String::new(), |lines, (key, value)| {
            lines + key + " = " + value + "\n"
        });
    format!("root = true\n[*.{{kt,kts}}]\n{lines}")
}

fn config(case: &Case, folder: &Path) -> Option<Config> {
    let mut config = if case.is_read {
        std::fs::write(folder.join(".editorconfig"), editorconfig(case)).unwrap();
        Loader::new().load(&folder.join(case.path)).ok()?
    } else {
        Config::from_properties(case.properties.iter().cloned().collect::<HashMap<_, _>>())
    };
    config.limits = Limits {
        time: Some(SLOW),
        memory: Some(2 << 30),
    };
    Some(config)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Comment {
    None,
    Name,
    Line,
    Block(usize),
}

impl Comment {
    fn next(self, before: &str, token: &str) -> Self {
        match (self, before, token) {
            (Self::None, _, "`") => Self::Name,
            (Self::Name, _, "`") | (Self::Block(1), "*", "/") => Self::None,
            (Self::Name | Self::Line, ..) if token.contains(['\n', '\r']) => Self::None,
            (Self::None, "/", "/") => Self::Line,
            (Self::None, "/", "*") => Self::Block(1),
            (Self::Block(depth), "/", "*") => Self::Block(depth + 1),
            (Self::Block(depth), "*", "/") => Self::Block(depth - 1),
            _ => self,
        }
    }
}

fn is_left_open(text: &str) -> bool {
    let (mut comment, mut before) = (Comment::None, "");
    for token in tokens(text) {
        let next = comment.next(before, token);
        before = if next == comment { token } else { "" };
        comment = next;
    }
    matches!(comment, Comment::Block(_))
}

fn is_word(token: &str) -> bool {
    token.starts_with(|c: char| c.is_alphanumeric() || c == '_')
}

fn words(text: &str) -> BTreeMap<&str, usize> {
    let mut words = BTreeMap::new();
    for token in tokens(text).into_iter().filter(|token| is_word(token)) {
        let after_digits = token.trim_start_matches(|c: char| c.is_ascii_digit());
        let digits = &token[..token.len() - after_digits.len()];
        let word = if digits.is_empty() { token } else { digits };
        *words.entry(word).or_default() += 1;
    }
    words
}

fn returns(text: &str) -> usize {
    let tokens = tokens(text);
    let is_return =
        |token: &str| token.trim_start_matches(|c: char| c.is_ascii_digit()) == "return";
    let after = tokens.iter().skip(1).chain(std::iter::once(&""));
    let pairs = tokens.iter().zip(after);
    pairs
        .filter(|(token, next)| is_return(token) && **next != "@")
        .count()
}

#[derive(Default)]
struct Reading {
    code: String,
    text: String,
    rules: BTreeMap<String, usize>,
}

fn rule(id: &str) -> Option<&str> {
    let id = id.strip_prefix("ktlint")?;
    if id.is_empty() {
        return Some(ALL_RULES);
    }
    let id = id.strip_prefix(':')?;
    let named = ["standard:", "experimental:"];
    Some(
        named
            .iter()
            .find_map(|set| id.strip_prefix(set))
            .unwrap_or(id),
    )
}

fn suppressed(tree: &Tree, leaf: Node) -> Option<(Node, String)> {
    let is_annotation = |node: &Node| tree.kind(*node) == ANNOTATION_ENTRY;
    let annotation = tree.parents(leaf).find(is_annotation)?;
    let argument = tree
        .parents(leaf)
        .take_while(|parent| !is_annotation(parent))
        .filter(|parent| tree.text(*parent).starts_with("\"ktlint"))
        .last()?;
    let code: String = tree
        .descendants(argument)
        .filter(|part| tree.first(*part).is_none() && !tree.is_part_of_comment(*part))
        .map(|part| tree.text(part).split_whitespace().collect::<String>())
        .collect();
    Some((annotation, rule(code.trim_matches('"'))?.to_owned()))
}

fn is_names_of_suppress(tree: &Tree, leaf: Node) -> bool {
    let is_name =
        |node: Node| tree.is_kind(node, VALUE_ARGUMENT_NAME) && tree.text(node) == "names";
    let name = if tree.kind(leaf) == EQ {
        tree.prev_code_sibling(leaf)
    } else {
        tree.parents(leaf).nth(1)
    };
    let annotation = name
        .filter(|name| is_name(*name))
        .and_then(|name| tree.parents(name).nth(2));
    annotation
        .filter(|annotation| tree.kind(*annotation) == ANNOTATION_ENTRY)
        .and_then(|annotation| tree.find_child(annotation, CONSTRUCTOR_CALLEE))
        .is_some_and(|callee| ["Suppress", "SuppressWarnings"].contains(&&*tree.text(callee)))
}

fn read(text: &str, path: &str) -> Reading {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let tree = parse(&text, path != "A.kt");
    let mut reading = Reading::default();
    let mut rules = BTreeSet::new();
    for leaf in tree.descendants(tree.root()) {
        if tree.first(leaf).is_some() {
            continue;
        }
        let text = tree.text(leaf);
        let owner = |kind| tree.parents(leaf).find(|parent| tree.kind(*parent) == kind);
        let is_comment = tree.is_part_of_comment(leaf);
        let is_label =
            || owner(LABEL_QUALIFIER).is_some_and(|label| tree.is_kind(tree.parent(label), RETURN));
        if !is_comment
            && (owner(IMPORT_DIRECTIVE).is_some()
                || is_label()
                || is_names_of_suppress(&tree, leaf))
        {
            let joint = if text == "@" { "@" } else { " " };
            reading.code += joint;
            reading.text += joint;
        } else if !is_comment && let Some((annotation, id)) = suppressed(&tree, leaf) {
            if rules.insert((annotation, id.clone())) {
                *reading.rules.entry(id).or_default() += 1;
            }
        } else {
            let is_directive = matches!(tree.kind(leaf), EOL_COMMENT | BLOCK_COMMENT);
            let end = text.find("ktlint-").filter(|_| is_directive);
            reading.code += &text[..end.unwrap_or(text.len())];
            reading.text += &text;
            if end.is_some() {
                reading.code.push(' ');
            }
        }
    }
    reading
}

fn lost(source: &str, result: &str, path: &str) -> Option<String> {
    if words(source) == words(result) {
        return None;
    }
    let (before, after) = (read(source, path), read(result, path));
    if markers(&before.text) != markers(&after.text) {
        return Some(format!("a comment is gone or doubled: {result:?}"));
    }
    let values = |text: &str| text.matches('=').count();
    if returns(&before.code).saturating_sub(returns(&after.code))
        > values(&after.code).saturating_sub(values(&before.code))
    {
        return Some(format!("a return is gone: {result:?}"));
    }
    let count = |rule: &str| after.rules.get(rule).copied().unwrap_or_default();
    let mut rules = before.rules.iter();
    if count(ALL_RULES) == 0
        && let Some((rule, _)) = rules.find(|(rule, times)| count(rule) < **times)
    {
        return Some(format!("the suppressed rule {rule} is gone: {result:?}"));
    }
    let (before, after) = (words(&before.code), words(&after.code));
    let gone = before.iter().find(|(word, count)| {
        !MAY_GO.contains(word) && after.get(*word).copied().unwrap_or_default() < **count
    });
    gone.map(|(word, _)| format!("the word {word} is gone: {result:?}"))
}

fn markers(text: &str) -> Vec<&str> {
    let mut markers: Vec<&str> = text
        .match_indices('k')
        .filter_map(|(start, _)| text.get(start..start + 6))
        .filter(|marker| {
            marker.ends_with('k') && marker[1..5].bytes().all(|byte| byte.is_ascii_digit())
        })
        .collect();
    markers.sort_unstable();
    markers
}

#[test]
fn the_words_of_an_import_are_not_the_words_behind_it() {
    let count = |text| {
        words(&read(text, "A.kt").code)
            .into_keys()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(count("import a.b as c\nimport d.`e/*`\n"), [""; 0]);
    assert_eq!(
        count("import/*ktlint-enable*/ a./*ktlint-enable*/b\n"),
        [""; 0]
    );
    assert_eq!(count("import a\r.b.c\nimport a\r.b.c"), [""; 0]);
    assert_eq!(count("import a.b\nin \nval c"), ["c", "in", "val"]);
    assert_eq!(
        count("import a.b\nval c = import.d"),
        ["c", "d", "import", "val"]
    );
    assert_eq!(count("import a/* e */.b"), ["e"]);
}

fn accepted(source: &str, result: &str, path: &str) {
    assert_eq!(lost(source, result, path), None, "{source}");
}

fn found(source: &str, result: &str, what: &str) {
    let message = lost(source, result, "a.kts").unwrap_or_default();
    assert!(message.starts_with(what), "{source}: {message}");
}

#[test]
fn what_ktlint_takes_out_is_not_lost() {
    accepted(
        "import a.k3030k\nimport a.k3030k",
        "import a.k3030k\n",
        "A.kt",
    );
    accepted(
        "import a\r.b.C\nimport a\r.b.C\n class D",
        "import a\n    .b.C\n\nclass D\n",
        "A.kt",
    );
    accepted(
        "object import a.\nsealed   {}",
        "object import a.sealed {}\n",
        "a.kts",
    );
    accepted("a\nimport.\r\nB//", "a\nimport.B //\n", "a.kts");
    accepted(
        "package  import a.\npublic",
        "package import a.public\n",
        "a.kts",
    );
    accepted(
        "val a=`let`{return@`let`1}",
        "val a = `let` { 1 }\n",
        "A.kt",
    );
    accepted("val a=b{return@b 1}", "val a = b { 1 }\n", "A.kt");
    accepted(
        "@Suppress(\"ktlint:indent\")//ktlint-disable\nclass A",
        "@Suppress(\"ktlint\")\nclass A",
        "A.kt",
    );
    accepted(
        "@Suppress(\"ktlint:experimental:indent\")\nclass A",
        "@Suppress(\"ktlint:standard:indent\")\nclass A",
        "A.kt",
    );
    accepted(
        "@Suppress(names=[\"a\"])fun b():Unit{//ktlint-disable no-unit-return\n c({},fun():Int{return 1})}",
        "@Suppress(\"a\", \"ktlint:standard:no-unit-return\")\nfun b(): Unit {\n    c({}, fun(): Int = 1)\n}\n",
        "A.kt",
    );
    accepted(
        "{@Suppress(\"ktlint:indent\".trimIndent())(//ktlint-disable\n b)}",
        "{\n    @Suppress(\"ktlint\")(\n        b)\n}\n",
        "a.kts",
    );
    accepted(
        "@Suppress(\"ktlint:standard:\"+B)\nclass A // ktlint-disable",
        "@Suppress(\"ktlint\")\nclass A",
        "A.kt",
    );
    accepted(
        "@Suppress(\"ktlint:standard:\"+B)\nclass A",
        "@Suppress(\"ktlint:standard:\" + B)\nclass A",
        "A.kt",
    );
    accepted(
        "fun a():Unit{//\n //ktlint-disableno-unit-return\n b=c}",
        "fun a() { //\n    b = c\n}\n",
        "A.kt",
    );
}

#[test]
fn what_is_really_lost_is_found() {
    found(
        "import a.b\nval c = d",
        "import a.b\nval c = 1",
        "the word d",
    );
    found(
        "object import a.\nsealed {}",
        "object import a {}",
        "the word sealed",
    );
    found("a\nimport.b.c", "a\nimport.b", "the word c");
    found("import a/* k1234k */.b", "import a.b", "a comment");
    found("import a.b // k1234k\n", "import a.b\n", "a comment");
    found("val a = 1 /* k1234k */", "val a = 1", "a comment");
    found("val a = 1 /* b */", "val a = 1", "the word b");
    found("val k1234k = 1", "val b = 1", "a comment");
    found(
        "// ktlint-disable k1234k\nval a = 1",
        "val a = 1",
        "a comment",
    );
    found("b { return@b c }", "b { }", "the word c");
    found(
        "b { b@ while (true) { break@b } }",
        "b { b@ while (true) { break } }",
        "the word b",
    );
    found("fun a() { return }", "fun a() { }", "a return");
    found(
        "fun a() { if (b) return; c() }",
        "fun a() { if (b) c() }",
        "a return",
    );
    found("a(\"return@b\")", "a(\"return@\")", "the word b");
    found("a(\"ktlint:indent\")", "a(\"ktlint\")", "the word indent");
    found(
        "@Suppress(\"ktlint:indent\") val a = 1",
        "@Suppress(\"ktlint:filename\") val a = 1",
        "the suppressed rule indent",
    );
    found(
        "@Suppress(\"ktlint:indent\", \"b\") val a = 1",
        "@Suppress(\"ktlint\") val a = 1",
        "the word b",
    );
    found(
        "@Suppress(\"ktlint:standard:\" + B) val a = 1",
        "@Suppress(\"ktlint:standard:\") val a = 1",
        "the suppressed rule",
    );
    found(
        "@Suppress(names = [\"a\" + B, \"ktlint:indent\"]) val a = 1",
        "@Suppress(\"ktlint\") val a = 1",
        "the word B",
    );
    found(
        "@Suppress(names = [\"a\"]) val a = 1",
        "@Suppress(\"b\") val a = 1",
        "the word a",
    );
    found(
        "@A(names = [1]) val a = 1",
        "@A(1) val a = 1",
        "the word names",
    );
    found("a(names = 1)", "a(1)", "the word names");
    found(
        "@Suppress(\"ktlint:indent\" /* b */) val a = 1",
        "@Suppress(\"ktlint\") val a = 1",
        "the word b",
    );
    found(
        "when { a -> 0x4L/*ktlint-enable*/else -> 5 }",
        "when { a -> 0x4Lelse -> 5 }",
        "the word else",
    );
}

fn is_expected(failure: &Failure) -> bool {
    failure.is_syntax_error()
        || failure.limit == Some(Limit::Depth)
        || failure.message.starts_with("Formatting does not settle")
        || failure.message.contains(" in .editorconfig ")
        || failure.message.starts_with(GUARDED)
        || CRASHES_OF_KTLINT
            .iter()
            .any(|rule| failure.message.contains(&format!(":{rule}')")))
}

fn stopped_rule(message: &str) -> Option<&str> {
    let (_, rule) = message.split_once("Internal Error (rule '")?;
    rule.split_once('\'').map(|(rule, _)| rule)
}

fn ktlint_stops_too(case: &Case, message: &str) -> bool {
    let formats = message.starts_with("refused, ");
    let (Some(java), Some(jar), Some(rule)) = (
        std::env::var_os("RASP_PARITY_JAVA"),
        std::env::var_os("RASP_PARITY_KTLINT"),
        stopped_rule(message).filter(|_| formats || message.starts_with("lint stopped, ")),
    ) else {
        return false;
    };
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join(".editorconfig"), editorconfig(case)).unwrap();
    std::fs::write(folder.path().join(case.path), &case.source).unwrap();
    let output = std::process::Command::new(java)
        .arg("-jar")
        .arg(jar)
        .args(formats.then_some("--format"))
        .args(["--log-level=error", case.path])
        .current_dir(folder.path())
        .output()
        .unwrap();
    let said = [output.stdout, output.stderr].concat();
    String::from_utf8_lossy(&said).contains(&format!("Internal Error (rule '{rule}')"))
}

fn problem(case: &Case, folder: &Path) -> Option<String> {
    let config = config(case, folder)?;
    let source = &case.source;
    let started = Instant::now();
    let (_, failure) = lint(source, case.path, &config);
    if let Some(failure) = failure {
        if matches!(failure.limit, Some(Limit::Time | Limit::Memory)) {
            return Some(format!("lint passed a limit: {}", failure.message));
        }
        if !is_expected(&failure) {
            return Some(format!("lint stopped, {}", failure.message));
        }
    }
    let once = match format(source, case.path, &config) {
        Ok(once) => once,
        Err(failure) if matches!(failure.limit, Some(Limit::Time | Limit::Memory)) => {
            return Some(format!("format passed a limit: {}", failure.message));
        }
        Err(_) if is_left_open(source) => return None,
        Err(failure) if is_expected(&failure) => {
            if failure.message.starts_with(GUARDED) {
                _ = KEPT.fetch_add(1, Ordering::Relaxed);
            }
            return None;
        }
        Err(failure) => return Some(format!("refused, {}", failure.message)),
    };
    if started.elapsed() > SLOW * 2 {
        return Some("the time limit did not hold".to_owned());
    }
    match format(&once, case.path, &config) {
        Ok(twice) if twice == once => {}
        Ok(twice) => return Some(format!("a second run changes the file again: {twice:?}")),
        Err(failure) => {
            return Some(format!(
                "the result is refused: {}\n{once:?}",
                failure.message
            ));
        }
    }
    lost(source, &once, case.path)
}

fn guarded(case: &Case, folder: &Path) -> Option<String> {
    catch_unwind(AssertUnwindSafe(|| problem(case, folder))).unwrap_or_else(|panic| {
        let message = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("no message");
        Some(format!("it panicked: {message}"))
    })
}

fn kind(message: &str) -> &str {
    let end = if message.contains("Internal Error") {
        ')'
    } else {
        ':'
    };
    message.split([end, '\n']).next().unwrap_or(message)
}

fn smallest(case: &Case, folder: &Path, message: String) -> (Case, String) {
    let wanted = kind(&message).to_owned();
    let deadline = Instant::now() + Duration::from_secs(30);
    let (mut best, mut why) = (case.clone(), message);
    let splits: [fn(&str) -> Vec<&str>; 2] = [|text| text.split_inclusive('\n').collect(), tokens];
    for split in splits {
        let mut size = split(&best.source).len();
        while size > 0 {
            let mut start = 0;
            while start < split(&best.source).len() && Instant::now() < deadline {
                let mut parts = split(&best.source);
                let end = parts.len().min(start + size);
                drop(parts.drain(start..end));
                let shorter = Case {
                    source: parts.concat(),
                    ..best.clone()
                };
                match guarded(&shorter, folder).filter(|found| kind(found) == wanted) {
                    Some(found) => (best, why) = (shorter, found),
                    None => start = end,
                }
            }
            size /= 2;
        }
    }
    (best, why)
}

fn number(name: &str) -> Option<u64> {
    std::env::var(name).ok()?.trim().parse().ok()
}

#[test]
fn a_stop_that_ktlint_shares_is_no_fault() {
    if std::env::var_os("RASP_PARITY_KTLINT").is_none() {
        return;
    }
    let properties = [
        (
            "ktlint_chain_method_rule_force_multiline_when_chain_operator_count_greater_or_equal_than",
            "2",
        ),
        ("ktlint_experimental", "always"),
        ("max_line_length", "1"),
    ];
    let case = Case {
        source: "fun():Int=when{level<other->1override val  BusinessConnectionId}".to_owned(),
        path: "A.kt",
        properties: properties
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .into(),
        is_read: false,
    };
    let folder = tempfile::tempdir().unwrap();
    let message = problem(&case, folder.path()).unwrap();
    let rule = stopped_rule(&message).unwrap();
    assert_eq!(rule, "standard:binary-expression-wrapping", "{message}");
    assert!(ktlint_stops_too(&case, &message), "{message}");
    let other = message.replace(rule, "standard:filename");
    assert!(!ktlint_stops_too(&case, &other), "{other}");
}

#[test]
fn changed_files_never_crash_or_lose_anything() {
    let mut seeds = Vec::new();
    samples(&mut seeds);
    if let Some(folder) = std::env::var_os("KOTLIN_FUZZ_SOURCES") {
        let before = seeds.len();
        collect(Path::new(&folder), &mut seeds);
        assert!(seeds.len() > before, "no Kotlin files in {folder:?}");
    }
    assert!(!seeds.is_empty(), "no Kotlin files to change");
    let first = number("KOTLIN_FUZZ_SEED").unwrap_or(1) << 32;
    let deadline =
        number("KOTLIN_FUZZ_SECONDS").map(|seconds| Instant::now() + Duration::from_secs(seconds));
    let next = AtomicU64::new(0);
    let is_over = AtomicBool::new(false);
    let found: Mutex<Vec<(Case, String)>> = Mutex::new(Vec::new());
    std::panic::set_hook(Box::new(|_| {}));
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let started = Instant::now();
    let results = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kotlin-fuzz");
    std::fs::create_dir_all(&results).unwrap();
    std::thread::scope(|scope| {
        for thread in 0..threads {
            let running = results.join(format!("running-{thread}.txt"));
            let (seeds, found, next, is_over) = (&seeds, &found, &next, &is_over);
            let builder = std::thread::Builder::new().stack_size(STACK);
            let work = move || {
                let folder = tempfile::tempdir().unwrap();
                while !is_over.load(Ordering::Relaxed) {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    if deadline.map_or(index >= CASES, |deadline| Instant::now() >= deadline) {
                        break;
                    }
                    let case = case(&mut Random(first + index), seeds);
                    std::fs::write(
                        &running,
                        format!("{} {:?}\n{}", case.path, case.properties, case.source),
                    )
                    .unwrap();
                    let Some(message) = guarded(&case, folder.path()) else {
                        continue;
                    };
                    let is_known = found
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .iter()
                        .filter(|(_, earlier)| kind(earlier) == kind(&message))
                        .count()
                        >= 3;
                    if is_known {
                        continue;
                    }
                    let smaller = smallest(&case, folder.path(), message);
                    let mut found = found.lock().unwrap_or_else(PoisonError::into_inner);
                    found.push(smaller);
                    is_over.store(found.len() >= MOST_FINDINGS, Ordering::Relaxed);
                }
            };
            _ = builder.spawn_scoped(scope, work).unwrap();
        }
    });
    drop(std::panic::take_hook());
    let cases = next
        .into_inner()
        .saturating_sub(u64::try_from(threads).unwrap());
    let mut found = found.into_inner().unwrap_or_else(PoisonError::into_inner);
    found.retain(|(case, message)| !ktlint_stops_too(case, message));
    let summary = format!(
        "{cases} changed files from {} sources in {:.1} thread hours, {} left as they were by the guard, {} problems",
        seeds.len(),
        started.elapsed().as_secs_f64() * f64::from(u32::try_from(threads).unwrap()) / 3600.0,
        KEPT.load(Ordering::Relaxed),
        found.len()
    );
    println!("{summary}");
    assert!(cases > 0, "{summary}");
    if found.is_empty() {
        return;
    }
    let report: Vec<String> = found
        .iter()
        .enumerate()
        .map(|(index, (case, message))| {
            std::fs::write(results.join(format!("{index}.kt")), &case.source).unwrap();
            format!(
                "{message}\n{} {:?} {:?}",
                case.path, case.properties, case.source
            )
        })
        .collect();
    panic!("{summary}\n\n{}", report.join("\n\n"));
}
