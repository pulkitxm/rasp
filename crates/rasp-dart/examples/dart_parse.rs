use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use rasp_dart::ast::{Ast, Entity, Node, NodeId};
use rasp_dart::token::{TokenId, TokenKind};
use rasp_dart::{Error, Options, Version, parse};

fn collect(path: &Path, files: &mut Vec<PathBuf>) {
    if path.is_dir() {
        let mut entries: Vec<_> = std::fs::read_dir(path)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .collect();
        entries.sort();
        for entry in entries {
            if !entry.is_symlink() {
                collect(&entry, files);
            }
        }
    } else if path
        .extension()
        .is_some_and(|extension| extension == "dart")
    {
        files.push(path.to_path_buf());
    }
}

fn first_token(ast: &Ast, entity: Entity) -> TokenId {
    match entity {
        Entity::Node(node) => ast.begin(node),
        Entity::Token(token) => token,
    }
}

fn walk(ast: &Ast, node: NodeId, seen: &mut Vec<(TokenId, bool)>) {
    let mut entities = Vec::new();
    ast.node(node)
        .entities(ast, &mut |entity| entities.push(entity));
    entities.sort_by_key(|&entity| ast.token(first_token(ast, entity)).offset);
    for entity in entities {
        match entity {
            Entity::Node(child) => {
                assert_eq!(ast.parent(child), Some(node), "wrong parent");
                walk(ast, child, seen);
            }
            Entity::Token(token) => {
                seen.push((token, matches!(ast.node(node), Node::SymbolLiteral(_))))
            }
        }
    }
}

fn problem(ast: &Ast) -> Option<String> {
    let mut seen = Vec::new();
    walk(ast, ast.root, &mut seen);
    let mut token = ast.first_token;
    let mut end = 0;
    let mut previous = token;
    for (expected, symbol) in seen {
        loop {
            let current = ast.token(token);
            if current.previous != previous {
                return Some(format!("{}: broken links", current.offset));
            }
            let mut gap = String::new();
            let mut at = end;
            for comment in ast.comments_before(token) {
                gap.push_str(&ast.source[at as usize..comment.offset as usize]);
                at = comment.end;
            }
            gap.push_str(&ast.source[at as usize..current.offset as usize]);
            if !gap.trim_matches('\u{feff}').trim().is_empty() {
                return Some(format!("{}: lost text {gap:?}", current.offset));
            }
            end = current.end;
            if token == expected {
                break;
            }
            let separator =
                current.kind == TokenKind::Comma || (symbol && current.kind == TokenKind::Period);
            if !separator {
                return Some(format!(
                    "{}: {:?} is not in the tree, expected {:?} at {}",
                    current.offset,
                    ast.lexeme(token),
                    ast.lexeme(expected),
                    ast.token(expected).offset
                ));
            }
            previous = token;
            token = current.next;
        }
        previous = token;
        token = ast.next(token);
    }
    None
}

fn describe(source: &str, options: &Options) -> String {
    match parse(source, options) {
        Ok(ast) => problem(&ast).map_or_else(|| "ok".to_string(), |text| format!("BAD {text}")),
        Err(Error::Syntax { offset, message }) => {
            let line = source[..offset].matches('\n').count() + 1;
            format!("syntax {line} {offset} {message}")
        }
        Err(Error::Unsupported { offset, message }) => format!("UNSUPPORTED {offset} {message}"),
        Err(error) => format!("UNEXPECTED {error}"),
    }
}

fn run() {
    let mut options = Options::default();
    let mut files = Vec::new();
    let mut only_parse = false;
    let mut args = std::env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--version" => {
                let value = args.next().unwrap();
                let (major, minor) = value.split_once('.').unwrap();
                options.language_version =
                    Version::new(major.parse().unwrap(), minor.parse().unwrap());
            }
            "--experiment" => options.experiments.push(args.next().unwrap()),
            "--time" => only_parse = true,
            "-" => {
                let mut source = String::new();
                std::io::stdin().read_to_string(&mut source).unwrap();
                let mut out = std::io::stdout().lock();
                writeln!(out, "{}", describe(&source, &options)).unwrap();
            }
            path => collect(Path::new(path), &mut files),
        }
    }
    let mut out = std::io::stdout().lock();
    if only_parse {
        let sources: Vec<_> = files.iter().flat_map(std::fs::read_to_string).collect();
        let bytes: usize = sources.iter().map(String::len).sum();
        let start = std::time::Instant::now();
        let parsed = sources
            .iter()
            .filter(|source| parse(source, &options).is_ok())
            .count();
        let elapsed = start.elapsed();
        writeln!(out, "{parsed} files, {bytes} bytes, {elapsed:?}").unwrap();
        return;
    }
    for path in files {
        let Ok(source) = std::fs::read_to_string(&path) else {
            writeln!(out, "unreadable\t{}", path.display()).unwrap();
            continue;
        };
        writeln!(out, "{}\t{}", describe(&source, &options), path.display()).unwrap();
    }
}

fn main() {
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(run)
        .unwrap()
        .join()
        .unwrap();
}
