use std::fmt::Write;
use std::time::{Duration, Instant};

use rasp_go::{FormatError, Options, format};

const LIMIT: Duration = Duration::from_secs(20);

fn settles_in_time(source: &str) -> Result<String, FormatError> {
    let start = Instant::now();
    let output = format(source, Options { simplify: true })?;
    let elapsed = start.elapsed();
    assert!(elapsed < LIMIT, "{} bytes took {elapsed:?}", source.len());
    Ok(output)
}

#[test]
fn a_long_method_chain_grows_in_a_straight_line() -> Result<(), FormatError> {
    let mut source = String::from("package a\n\nvar x = a");
    for index in 0..30_000 {
        let _ = write!(source, ".b{index}(1)");
    }
    source.push('\n');
    assert_eq!(settles_in_time(&source)?, source);
    Ok(())
}

#[test]
fn many_repeated_imports_are_merged_in_a_straight_line() -> Result<(), FormatError> {
    let mut source = String::from("package a\n\nimport (\n");
    for index in 0..400_000 {
        let _ = writeln!(source, "\t\"m{}\"", index % 2);
    }
    source.push_str(")\n");
    assert_eq!(
        settles_in_time(&source)?,
        "package a\n\nimport (\n\t\"m0\"\n\t\"m1\"\n)\n"
    );
    Ok(())
}

#[test]
fn many_empty_groups_with_comments_are_dropped_in_a_straight_line() -> Result<(), FormatError> {
    let source = format!("package a\n\n{}", "var ()\n\n// c\n\n".repeat(60_000));
    let output = settles_in_time(&source)?;
    assert_eq!(output.matches("// c").count(), 60_000);
    assert!(!output.contains("var"));
    Ok(())
}

#[test]
fn a_list_nested_in_the_first_element_is_measured_once() -> Result<(), FormatError> {
    let depth = 1500;
    let source = format!(
        "package a\n\nvar x = {}T{{\n}}{}\n",
        "T{".repeat(depth),
        "}".repeat(depth)
    );
    let output = settles_in_time(&source)?;
    assert_eq!(output.matches("T{").count(), depth + 1);
    Ok(())
}
