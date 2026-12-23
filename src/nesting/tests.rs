use super::{HARMLESS_NESTING, MAX_NESTING, script_too_deep, start_of_the_rest};

const FUNCTION: &str =
    "export const add = (a: number, b?: number[]) => ({ sum: a + (b ?? [0])[0] });\n";

#[test]
fn the_end_of_an_ordinary_file_is_not_read_again() {
    for functions in [1, 200, 2000, 20_000] {
        let text = FUNCTION.repeat(functions);
        let start = start_of_the_rest(text.as_bytes());
        assert!(text.len() - start >= text.len().min(100_000), "{functions}");
        assert_eq!(script_too_deep(text.as_bytes(), false), None, "{functions}");
    }
}

#[test]
fn deep_scripts_are_found_wherever_the_depth_starts() {
    let filler = FUNCTION.repeat(5000);
    let deep = |levels: usize| "[".repeat(levels) + &"]".repeat(levels);
    let groups = |levels: usize, end: &str| "(?:".repeat(levels) + "a" + &")+".repeat(levels) + end;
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
        (format!("x = {}b", "a ** ".repeat(60_000)), true),
        (
            format!("x = /{};\n{filler}", groups(2 * MAX_NESTING, "/")),
            true,
        ),
        (
            format!("x = /{};\n{filler}", groups(HARMLESS_NESTING, "/")),
            false,
        ),
        (
            format!("RegExp('{};\n{filler}", groups(2 * MAX_NESTING, "')")),
            true,
        ),
        (
            format!("RegExp(`{};\n{filler}", groups(2 * MAX_NESTING, "`)")),
            true,
        ),
    ] {
        let start: String = text.chars().take(40).collect();
        assert_eq!(
            script_too_deep(text.as_bytes(), false).is_some(),
            expected,
            "{start}"
        );
    }
}
