use std::fmt::Write;
use std::time::{Duration, Instant};

use rasp_go::{FormatError, Options, format};

const TIMES_AS_MANY: usize = 8;
const MOST_TIMES_AS_LONG: u32 = 24;
const TRIES: usize = 4;

fn grows_in_a_straight_line(
    many: usize,
    source_and_output: impl Fn(usize) -> (String, String),
) -> Result<(), FormatError> {
    let few = many / TIMES_AS_MANY;
    let mut fastest = [Duration::MAX; 2];
    for _ in 0..TRIES {
        for (fastest, count) in fastest.iter_mut().zip([few, many]) {
            let (source, expected) = source_and_output(count);
            let start = Instant::now();
            let output = format(&source, Options { simplify: true })?;
            *fastest = start.elapsed().min(*fastest);
            assert!(output == expected, "{count} are not formatted as expected");
        }
        let [of_few, of_many] = fastest;
        if of_many < of_few * MOST_TIMES_AS_LONG {
            return Ok(());
        }
    }
    panic!("{few} and {many} took {fastest:?}");
}

#[test]
fn a_long_method_chain_grows_in_a_straight_line() -> Result<(), FormatError> {
    grows_in_a_straight_line(30_000, |links| {
        let mut source = String::from("package a\n\nvar x = a");
        for index in 0..links {
            let _ = write!(source, ".b{index}(1)");
        }
        source.push('\n');
        (source.clone(), source)
    })
}

#[test]
fn many_runs_of_imports_with_comments_are_sorted_in_a_straight_line() -> Result<(), FormatError> {
    grows_in_a_straight_line(60_000, |runs| {
        let mut source = String::from("package a\n\nimport (\n");
        let mut sorted = source.clone();
        for index in 0..runs {
            let end = if index + 1 == runs { "" } else { "\n" };
            let _ = write!(source, "\t\"m{index}b\" // c\n\t\"m{index}a\"\n{end}");
            let _ = write!(sorted, "\t\"m{index}a\"\n\t\"m{index}b\" // c\n{end}");
        }
        source.push_str(")\n");
        sorted.push_str(")\n");
        (source, sorted)
    })
}

#[test]
fn many_empty_groups_with_comments_are_dropped_in_a_straight_line() -> Result<(), FormatError> {
    grows_in_a_straight_line(60_000, |groups| {
        let source = format!("package a\n\n{}", "var ()\n\n// c\n\n".repeat(groups));
        let comments = vec!["// c\n"; groups].join("\n");
        (source, format!("package a\n\n{comments}"))
    })
}
