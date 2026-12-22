use rasp_java::lint::{checkstyle, pmd};
use rasp_java::token::SyntaxError;

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let is_pmd = args.next_if(|arg| arg == "pmd").is_some();
    for path in args {
        let full = std::path::absolute(&path).unwrap_or_default();
        let full = full.to_string_lossy();
        let source = std::fs::read(&path).unwrap_or_default();
        let source = String::from_utf8_lossy(&source);
        let name = path.rsplit('/').next().unwrap_or(&path);
        let lines = if is_pmd {
            pmd_lines(&full, &source)
        } else {
            checkstyle_lines(&full, &source)
        };
        match lines {
            Ok(lines) => lines.iter().for_each(|line| println!("{name} {line}")),
            Err(error) => println!("{name}: error at {}: {}", error.offset, error.message),
        }
    }
}

fn checkstyle_lines(name: &str, source: &str) -> Result<Vec<String>, SyntaxError> {
    let found = checkstyle::check(name, source)?;
    Ok(found
        .iter()
        .map(|found| {
            format!(
                "{} {} {}",
                found.line,
                found.column.unwrap_or_default(),
                found.rule
            )
        })
        .collect())
}

fn pmd_lines(name: &str, source: &str) -> Result<Vec<String>, SyntaxError> {
    let found = pmd::check(name, source)?;
    Ok(found
        .iter()
        .map(|found| {
            let ((line, column), (end_line, end_column)) = (found.start, found.end);
            format!("{line} {column} {end_line} {end_column} {}", found.rule)
        })
        .collect())
}
