use rasp_swift::arena::Arena;
use rasp_swift::parser::{LanguageMode, parse_source_file};
use rasp_swift::syntax::SyntaxNode;
use std::io::{BufWriter, Write, stdin, stdout};

fn main() -> std::io::Result<()> {
    let mut out = BufWriter::new(stdout().lock());
    for path in stdin().lines() {
        let path = path?;
        let Ok(source) = std::fs::read_to_string(&path) else {
            writeln!(out, "=== {path} unreadable")?;
            continue;
        };
        let source = source.strip_prefix('\u{feff}').unwrap_or(&source);
        let arena = Arena::new();
        match parse_source_file(&arena, source, LanguageMode::Swift6) {
            Ok(file) => {
                writeln!(out, "=== {path} valid")?;
                out.write_all(file.syntax().dump().as_bytes())?;
            }
            Err(error) => {
                writeln!(out, "=== {path} invalid")?;
                writeln!(out, "!{} {}", error.offset, error.message)?;
            }
        }
    }
    out.flush()
}
