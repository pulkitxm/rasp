#![expect(clippy::print_stdout, reason = "an example reports on standard output")]
use std::fmt::Write as _;
use std::time::Instant;

#[path = "../tests/support/mod.rs"]
mod support;

const STACK: usize = 512 << 20;

fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn section(name: &str, source: &str) -> String {
    match support::dump(source, true) {
        Ok(dump) => format!("#### {name}\nok\n{dump}"),
        Err(error) => format!("#### {name}\nerr {} {}\n", error.offset, error.message),
    }
}

fn snippets(path: &str) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.split("\n#### ")
        .map(|part| part.strip_prefix("#### ").unwrap_or(part))
        .filter_map(|part| part.split_once('\n'))
        .map(|(name, source)| {
            let ended = if source.ends_with('\n') { "" } else { "\n" };
            section(name, &format!("{source}{ended}"))
        })
        .collect()
}

fn hashes(path: &str) -> String {
    let list = std::fs::read_to_string(path).unwrap_or_default();
    let mut out = String::new();
    for file in list.lines() {
        let line = match std::fs::read(file).map(String::from_utf8) {
            Ok(Ok(source)) => match support::dump(&source, true) {
                Ok(dump) => writeln!(out, "{file}\tok\t{:x}\t", hash(&dump)),
                Err(error) => writeln!(out, "{file}\terr\t0\t{} {}", error.offset, error.message),
            },
            _ => writeln!(out, "{file}\tskip\t0\t"),
        };
        line.unwrap_or_default();
    }
    out
}

fn speed(path: &str) -> String {
    let list = std::fs::read_to_string(path).unwrap_or_default();
    let sources: Vec<String> = list
        .lines()
        .filter_map(|file| std::fs::read_to_string(file).ok())
        .collect();
    let bytes: usize = sources.iter().map(String::len).sum();
    let started = Instant::now();
    let lexed: Vec<_> = sources
        .iter()
        .filter_map(|source| Some((source, rasp_java::lexer::lex(source).ok()?)))
        .collect();
    let lexing = started.elapsed();
    let started = Instant::now();
    let nodes: usize = lexed
        .iter()
        .filter_map(|(source, lexed)| rasp_java::parser::parse(source, lexed).ok())
        .map(|(ast, _)| ast.len())
        .sum();
    let parsing = started.elapsed();
    #[expect(
        clippy::cast_precision_loss,
        reason = "a rate in megabytes per second needs no exactness"
    )]
    let rate = |seconds: f64| bytes as f64 / 1e6 / seconds;
    format!(
        "{} files, {bytes} bytes, {nodes} nodes, lexer {:.0} MB/s, parser {:.0} MB/s\n",
        sources.len(),
        rate(lexing.as_secs_f64()),
        rate(parsing.as_secs_f64()),
    )
}

fn identifiers() -> String {
    ["", "a"]
        .iter()
        .enumerate()
        .flat_map(|(place, prefix)| {
            ('\0'..=char::MAX)
                .filter(move |c| {
                    let source = format!("{prefix}{c}");
                    rasp_java::lexer::lex(&source).is_ok_and(|lexed| {
                        lexed.tokens.first().is_some_and(|first| {
                            first.kind == rasp_java::token::TokenKind::Identifier
                                && first.end as usize == source.len()
                        })
                    })
                })
                .map(move |c| format!("{place} {}\n", u32::from(c)))
        })
        .collect()
}

fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let output = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["snip", path] => snippets(path),
        ["hash", path] => hashes(path),
        ["speed", path] => speed(path),
        ["identifiers"] => identifiers(),
        ["file", path] => section(path, &std::fs::read_to_string(path).unwrap_or_default()),
        _ => "usage: dump (snip|hash|speed|file) PATH | identifiers\n".to_owned(),
    };
    print!("{output}");
}

fn main() {
    let worker = std::thread::Builder::new().stack_size(STACK).spawn(run);
    if let Ok(handle) = worker {
        handle.join().unwrap_or_default();
    }
}
