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
        for (stack, unread) in [(SMALLEST, 50_000), (LARGE, 50_000)] {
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
fn the_limit_is_the_same_for_every_kind_of_level() {
    for part in [
        "[", "{", "`${", "typeof ", "void ", "delete ", "await ", "new ", "do ", "a=>", "!", "~",
        "if(1)", "a?b:",
    ] {
        for before in ["", FUNCTION, &FUNCTION.repeat(5000)] {
            for stack in [SMALLEST, LARGE] {
                let is_refused = |times: usize| {
                    let text = format!("{before}{}", part.repeat(times));
                    is_script_too_deep(text.as_bytes(), false, stack)
                };
                assert!(is_refused(MAX_NESTING + 10), "{part}");
                assert!(!is_refused(5000), "{part}");
            }
        }
    }
}

#[test]
fn a_script_is_never_deeper_than_its_estimate() {
    const TOKENS: [&str; 58] = [
        "typeof", "void", "delete", "await", "new", "yield", "do", "else", "if", "for", "while",
        "return", "case", "default", "x", "1", "1.", ".5", "é", "#p", "$", "@", "\\", "`", "${",
        "(", ")", "[", "]", "{", "}", "<", ">", "</a>", "<a", "/>", "=", "==", "=>", "+", "++",
        "-", "!", "~", "?", "?.", "??", ":", ";", ",", ".", "...", "/", "//", "/*", "*/", "'",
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
        let mut text = String::new();
        for _ in 0..next(200) {
            text.push_str(chosen[next(few)]);
            text.push_str(["", " ", "\n"][next(3)]);
        }
        for jsx in [true, false] {
            let (deep, most) = (
                super::depth::nesting(&text, super::depth::Syntax::Script { jsx }),
                super::most_levels(text.as_bytes()),
            );
            assert!(deep <= most, "{round}: {deep} over {most} in {text:?}");
        }
    }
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
fn python_that_nests_is_always_read() {
    let parts = [
        "(", "[", "{", ")", "]", "}", "()(", "\\)(", "\\](", "\\)[", "a", " ", ",", ".b", "-", "+",
        "~", "not ", "lambda ", "lambda: ", ":", "=", "\n", "\n ", "\n  ", "\n\t\t\t", "\n    ",
        "'s'", "# c\n", "if ", " else ", " ** ", "1.5",
    ];
    let mut seed: usize = 7;
    let mut random = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % (1 << 31);
        (seed >> 8) % below
    };
    let read = |text: &str| {
        let nesting = super::depth::nesting(text, super::depth::Syntax::Python);
        assert!(
            nesting == 0 || super::python_could_nest(text, nesting - 1),
            "{nesting}: {text:?}"
        );
        nesting
    };
    for _ in 0..4_000 {
        let mut chosen = vec![parts[random(parts.len())]];
        for _ in 0..random(3) {
            chosen.push(parts[random(parts.len())]);
        }
        let text: String = (0..60).map(|_| chosen[random(chosen.len())]).collect();
        let _ = read(&text);
    }
    for part in parts {
        let _ = read(&part.repeat(3_000));
    }
    let stairs = (0..300).fold(String::new(), |stairs, width| {
        stairs + &" ".repeat(width) + "a\n"
    });
    assert_eq!(read(&stairs), 299);
}

#[test]
fn deep_python_is_found_whatever_nests_it() {
    let limit = super::MAX_PYTHON_NESTING;
    for open in [
        "(", "[", "not ", "lambda: ", "-", "+", "~", "()(", ".a", "\\)(",
    ] {
        let deep = |levels: usize| format!("x = a{}\n", open.repeat(levels));
        let refused = |levels| super::python_too_deep(&deep(levels)).is_some();
        assert!(refused(limit + 10), "{open}");
        assert!(!refused(1_250), "{open}");
    }
}

#[test]
fn ordinary_python_is_not_read_for_its_nesting() {
    let class = "class A(B):\n    def f(self, a, b=None):\n        return self.b.c(a, [b])\n\n";
    assert!(!super::python_could_nest(
        &class.repeat(1_000),
        super::MAX_PYTHON_NESTING
    ));
}
