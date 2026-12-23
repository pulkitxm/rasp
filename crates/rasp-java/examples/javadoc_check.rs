#![expect(clippy::print_stdout, reason = "an example reports on standard output")]
use rasp_java::javadoc::try_format_javadoc;
use std::fmt::Write as _;
use std::process::ExitCode;
use std::time::Instant;

struct Case {
    input: String,
    indent: usize,
    width: usize,
    expected: Option<String>,
}

fn read_number(data: &mut &[u8]) -> Option<u32> {
    let (head, rest) = data.split_first_chunk::<4>()?;
    *data = rest;
    Some(u32::from_be_bytes(*head))
}

#[expect(
    clippy::option_option,
    reason = "the outer value says the data was complete, the inner one that a text was recorded"
)]
fn read_text(data: &mut &[u8]) -> Option<Option<String>> {
    let length = read_number(data)?;
    if length == u32::MAX {
        return Some(None);
    }
    let (text, rest) = data.split_at_checked(length as usize)?;
    *data = rest;
    Some(Some(String::from_utf8_lossy(text).into_owned()))
}

fn read_case(data: &mut &[u8]) -> Option<Case> {
    let indent = read_number(data)? as usize;
    let width = read_number(data)? as usize;
    let input = read_text(data)??;
    let expected = read_text(data)?;
    Some(Case {
        input,
        indent,
        width,
        expected,
    })
}

fn describe(case: &Case, actual: Option<&String>) -> String {
    let mut text = format!("=== indent {} width {}\n", case.indent, case.width);
    _ = writeln!(text, "--- input\n{}", case.input);
    _ = writeln!(text, "--- input escaped\n{:?}", case.input);
    for (label, output) in [("expected", case.expected.as_ref()), ("actual", actual)] {
        _ = writeln!(text, "--- {label}");
        for line in output.map_or("(crash)", String::as_str).split('\n') {
            _ = writeln!(text, "{line}$");
        }
    }
    text
}

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let shown = std::env::var("SHOW")
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(3);
    let mut failed = false;
    for path in arguments.by_ref() {
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                println!("{path}: {error}");
                return ExitCode::FAILURE;
            }
        };
        let mut data = bytes.as_slice();
        let cases: Vec<Case> = std::iter::from_fn(|| read_case(&mut data)).collect();
        let started = Instant::now();
        let outputs: Vec<Option<String>> = cases
            .iter()
            .map(|case| try_format_javadoc(&case.input, case.indent, case.width).ok())
            .collect();
        let elapsed = started.elapsed();
        let mut wrong: Vec<(&Case, &Option<String>)> = cases
            .iter()
            .zip(&outputs)
            .filter(|(case, actual)| case.expected != **actual)
            .collect();
        wrong.sort_by_key(|(case, _)| case.input.len());
        for (case, actual) in wrong.iter().take(shown) {
            println!("{}", describe(case, actual.as_ref()));
        }
        let size: usize = cases.iter().map(|case| case.input.len()).sum();
        let crashes = cases.iter().filter(|case| case.expected.is_none()).count();
        let unchanged = cases
            .iter()
            .filter(|case| case.expected.as_ref() == Some(&case.input))
            .count();
        println!(
            "{path}: {} cases, {} different, {crashes} crashes, {unchanged} unchanged, {size} bytes in {elapsed:?}",
            cases.len(),
            wrong.len(),
        );
        failed |= !wrong.is_empty() || !data.is_empty();
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
