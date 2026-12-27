use std::fmt::Write as _;
use std::io::Write as _;

use rasp_kotlin::parser::parse;
use rasp_kotlin::tree::Tree;
use sha1::{Digest as _, Sha1};

fn normalised(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_owned(),
        None => text,
    }
}

fn dump(tree: &Tree) -> String {
    let mut out = String::new();
    let mut next = Some((tree.root(), 0_usize));
    while let Some((node, depth)) = next {
        let _ = write!(out, "{depth} {}", tree.kind(node).name());
        if let Some(message) = tree.error_message(node) {
            out.push_str(" !");
            out.push_str(message);
        }
        let first = tree.first(node);
        if first.is_none() {
            let text = tree.text(node).replace('\\', "\\\\").replace('\n', "\\n");
            let _ = write!(out, " '{text}'");
        }
        out.push('\n');
        next = first.map(|child| (child, depth + 1)).or_else(|| {
            let mut current = Some((node, depth));
            while let Some((candidate, level)) = current {
                if let Some(sibling) = tree.next(candidate) {
                    return Some((sibling, level));
                }
                current = tree
                    .parent(candidate)
                    .and_then(|parent| Some((parent, level.checked_sub(1)?)));
            }
            None
        });
    }
    out
}

fn run() -> std::io::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let mut out = std::io::stdout().lock();
    let parsed = |path: &str| -> std::io::Result<String> {
        let text = normalised(&std::fs::read(path)?);
        Ok(dump(&parse(&text, is_script(path))))
    };
    match arguments.as_slice() {
        [flag, list] if flag == "-l" => {
            for path in std::fs::read_to_string(list)?.lines() {
                let text = parsed(path)?;
                let failed = text.contains(" !") && text.contains("PsiErrorElement");
                let mut line = String::new();
                for byte in Sha1::digest(text.as_bytes()) {
                    let _ = write!(line, "{byte:02x}");
                }
                writeln!(out, "{line} {} {path}", if failed { 'E' } else { '-' })?;
            }
        }
        [flag, list] if flag == "-t" => {
            let mut texts = Vec::new();
            for path in std::fs::read_to_string(list)?.lines() {
                texts.push((normalised(&std::fs::read(path)?), is_script(path)));
            }
            let bytes: usize = texts.iter().map(|(text, _)| text.len()).sum();
            let start = std::time::Instant::now();
            for (text, script) in &texts {
                std::hint::black_box(parse(text, *script));
            }
            let elapsed = start.elapsed();
            writeln!(out, "{bytes} bytes in {elapsed:?}")?;
        }
        [path] => out.write_all(parsed(path)?.as_bytes())?,
        _ => writeln!(out, "usage: kotlin_ast FILE | -l LIST | -t LIST")?,
    }
    Ok(())
}

fn is_script(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|extension| extension == "kts")
}

fn main() -> std::io::Result<()> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(run)?
        .join()
        .unwrap_or(Ok(()))
}
