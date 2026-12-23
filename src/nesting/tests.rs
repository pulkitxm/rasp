use rasp_write::stack::SMALLEST;

use super::{
    HARMLESS_NESTING, MAX_NESTING, has_brackets_for, is_script_too_deep, start_of_the_rest,
};

const LARGE: usize = usize::MAX >> 1;

const FUNCTION: &str =
    "export const add = (a: number, b?: number[]) => ({ sum: a + (b ?? [0])[0] });\n";

#[test]
fn the_end_of_an_ordinary_file_is_not_read_again() {
    for functions in [1, 200, 2000, 20_000] {
        let text = FUNCTION.repeat(functions);
        for (stack, unread) in [(SMALLEST, 60_000), (LARGE, 100_000)] {
            let start = start_of_the_rest(text.as_bytes(), stack);
            assert!(text.len() - start >= text.len().min(unread), "{functions}");
            assert!(
                !is_script_too_deep(text.as_bytes(), false, stack),
                "{functions}"
            );
        }
    }
}

fn pattern(open: &str, group: &str, levels: usize, close: &str) -> String {
    let groups = group.repeat(levels);
    let ends = group
        .replace("28", "29")
        .replace("50", "51")
        .replace("(?:", "(")
        .replace('(', ")");
    format!("{open}{groups}a{}{close};\n", ends.repeat(levels))
}

#[test]
fn deep_scripts_are_found_wherever_the_depth_starts() {
    let filler = FUNCTION.repeat(5000);
    let deep = |levels: usize| "[".repeat(levels) + &"]".repeat(levels);
    for (text, expected) in [
        (deep(MAX_NESTING), false),
        (deep(2 * MAX_NESTING), true),
        (format!("{filler}{}", deep(2 * MAX_NESTING)), true),
        (format!("{};\n{filler}", deep(2 * MAX_NESTING)), true),
        (format!("{};\n{filler}", deep(MAX_NESTING)), false),
        (
            format!(
                "{}{filler}{}",
                "{".repeat(HARMLESS_NESTING + 1),
                deep(MAX_NESTING)
            ),
            true,
        ),
        ("`${".repeat(MAX_NESTING), true),
        (pattern("/", "(", MAX_NESTING, "/"), false),
        (pattern("/", "(", MAX_NESTING + 1, "/"), true),
        (pattern("/", "(?:", 2 * MAX_NESTING, "/"), true),
        (pattern("RegExp(\"", "(", 2 * MAX_NESTING, "\")"), true),
        (pattern("RegExp('", "\\x28", 2 * MAX_NESTING, "')"), true),
        (pattern("RegExp(`", "\\u{28}", 2 * MAX_NESTING, "`)"), true),
        (pattern("RegExp('", "\\050", 2 * MAX_NESTING, "')"), true),
        (pattern("RegExp('", "\\u{028}", 2 * MAX_NESTING, "')"), true),
        (pattern("RegExp('", "\\\\(", 2 * MAX_NESTING, "')"), false),
        (pattern("RegExp('", "[(]", 2 * MAX_NESTING, "')"), false),
        (pattern("/", "\\(", 2 * MAX_NESTING, "/"), false),
        (pattern("/", "[(]", 2 * MAX_NESTING, "/"), false),
        (pattern("text = (\"", "(", 2 * MAX_NESTING, "\")"), false),
        (format!("{filler}/(a)/;").repeat(2), false),
        ("RegExp(\"(a)(b)\");\n".repeat(2 * MAX_NESTING), false),
    ] {
        let start: String = text.chars().take(40).collect();
        let too_deep = |stack| is_script_too_deep(text.as_bytes(), false, stack);
        assert_eq!(too_deep(LARGE), expected, "{start}");
        assert!(too_deep(SMALLEST) || !expected, "{start}");
    }
}

#[test]
fn short_words_are_read_when_the_stack_is_small() {
    let script = format!("{}x;", "do ".repeat(83_000));
    assert!(is_script_too_deep(script.as_bytes(), false, SMALLEST));
}

#[test]
fn brackets_that_could_fill_every_stack_are_counted_without_reading_the_code() {
    let hidden = format!("x = \"{}\";\n", "[".repeat(2 * MAX_NESTING));
    assert!(has_brackets_for(hidden.as_bytes(), SMALLEST));
    assert!(!has_brackets_for(hidden.as_bytes(), 4 * SMALLEST));
    let flat = "x([{ a: '(' }], ')');\n".repeat(100_000);
    assert!(!has_brackets_for(flat.as_bytes(), SMALLEST));
}

#[test]
fn every_level_needs_a_byte_between_words() {
    for level in [
        "[", "typeof ", "a?", "a=>", "if(a)", "<a>", "a.", "\\050", "-",
    ] {
        let bytes = super::bytes_between_words(level.repeat(1000).as_bytes());
        assert!((1000..=3000).contains(&bytes), "{level} has {bytes}");
    }
    assert_eq!(
        super::bytes_between_words("a\u{e9}1".repeat(1000).as_bytes()),
        0
    );
}

#[test]
fn python_openers_never_hide_a_deep_file() {
    let parts = [
        "(", "[", "{", ")", "]", "}", "()(", "a", " ", ",", ".b", "-", "+", "~", "not ", "lambda ",
        "lambda: ", ":", "=", "\n", "\n ", "\n  ", "\n\t\t\t", "\n    ", "\n      ", "'s'",
        "# c\n", "if ", " else ", " ** ", "1.5",
    ];
    let mut seed: usize = 7;
    let mut deepest = 0;
    for round in 0..4_000 {
        let chosen = 1 + round % parts.len();
        let mut text = String::new();
        for _ in 0..60 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % (1 << 31);
            text.push_str(parts[(round + (seed >> 8) % chosen) % parts.len()]);
        }
        let nesting = super::depth::nesting(&text, super::depth::Syntax::Python);
        let blanks = text.matches([' ', '\t']).count();
        let levels = (1..).take_while(|level| level * (level + 1) / 2 <= blanks);
        let bound = 2 * super::python_openers(&text) + levels.count();
        assert!(nesting <= bound, "{nesting} > {bound}: {text:?}");
        deepest = deepest.max(nesting);
    }
    assert!(deepest >= 60, "{deepest}");
}

#[test]
fn deep_python_is_found_whatever_nests_it() {
    let limit = super::MAX_PYTHON_NESTING;
    for (open, middle) in [
        ("(", "1"),
        ("[", ""),
        ("not ", "a"),
        ("lambda: ", "a"),
        ("-", "a"),
        ("()(", ""),
        ("a.", "b"),
    ] {
        let deep = |levels: usize| format!("x = {}{middle}\n", open.repeat(levels));
        assert!(
            super::python_too_deep(&deep(limit + 10)).is_some(),
            "{open}"
        );
        assert!(super::python_too_deep(&deep(limit / 8)).is_none(), "{open}");
    }
}
