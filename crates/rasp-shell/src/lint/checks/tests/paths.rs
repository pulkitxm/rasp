use super::cond::constant;
use super::words::flag_text;
use super::{Lint, Severity};
use crate::ast::{Assign, Command, Word, WordPart};
use crate::lint::tree::Id;
use crate::lint::words::{assign_name, part_literal};
use crate::walk::Node;

const MAX_VARIANTS: usize = 256;

const TOP: [&str; 19] = [
    "", "bin", "boot", "dev", "etc", "home", "lib", "lib64", "media", "mnt", "opt", "proc", "root",
    "run", "sbin", "srv", "sys", "usr", "var",
];

const USR: [&str; 8] = [
    "bin", "include", "lib", "lib64", "libexec", "local", "sbin", "share",
];

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Command(Command::Call(_)) => remove(lint, id),
            Node::Assign(assign) => tilde(lint, assign),
            _ => {}
        }
    }
}

fn remove(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let mut words = tree.words(id);
    let name = words.next().and_then(|(_, word)| constant(word));
    if name.is_none_or(|name| name.rsplit('/').next() != Some("rm")) {
        return;
    }
    let args: Vec<(Id, &Word)> = words.collect();
    let recursive = args
        .iter()
        .map(|(_, word)| {
            let mut text = String::new();
            flag_text(&word.parts, &mut text);
            text
        })
        .take_while(|text| text != "--")
        .any(|text| {
            text == "--recursive"
                || (text.starts_with('-')
                    && !text.starts_with("--")
                    && text.contains(['r', 'R', '$']))
        });
    for (id, word) in args {
        let system = variants(word)
            .iter()
            .any(|path| is_system(path) && (recursive || path.ends_with('*')));
        if system {
            lint.at(
                2114,
                Severity::Warning,
                id,
                "This deletes a directory of the system.",
            );
        }
    }
}

fn is_system(path: &str) -> bool {
    if !path.starts_with('/') {
        return false;
    }
    let mut names = path
        .split('/')
        .filter(|name| !matches!(*name, "" | "." | ".." | "*" | "**"));
    let first = names.next().unwrap_or_default();
    let second = names.next();
    names.next().is_none()
        && second.map_or_else(
            || TOP.contains(&first),
            |second| first == "usr" && USR.contains(&second),
        )
}

fn variants(word: &Word) -> Vec<String> {
    let mut text = String::new();
    for part in &word.parts {
        match part {
            WordPart::Lit(lit) => text.push_str(&lit.value),
            _ => match part_literal(part, false) {
                Some(value) => {
                    for c in value.chars() {
                        if "{},\\".contains(c) {
                            text.push('\\');
                        }
                        text.push(c);
                    }
                }
                None => text.push('\u{2}'),
            },
        }
    }
    let mut pending = vec![text];
    let mut found = Vec::new();
    while let Some(text) = pending.pop() {
        if found.len() + pending.len() > MAX_VARIANTS {
            break;
        }
        match alternatives(&text) {
            Some(more) => pending.extend(more),
            None => found.push(crate::lint::words::unescape(&text, false)),
        }
    }
    found
}

fn alternatives(text: &str) -> Option<Vec<String>> {
    let mut depth = 0_usize;
    let mut cuts = Vec::new();
    let mut open = 0;
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => _ = chars.next(),
            '{' => {
                if depth == 0 {
                    open = at;
                    cuts.clear();
                }
                depth += 1;
            }
            ',' if depth == 1 => cuts.push(at),
            '}' if depth > 0 => {
                depth -= 1;
                if depth == 0 && !cuts.is_empty() {
                    let before = text.get(..open)?;
                    let after = text.get(at + 1..)?;
                    let mut from = open + 1;
                    cuts.push(at);
                    let mut out = Vec::new();
                    for cut in &cuts {
                        out.push(format!("{before}{}{after}", text.get(from..*cut)?));
                        from = cut + 1;
                    }
                    return Some(out);
                }
            }
            _ => {}
        }
    }
    None
}

fn tilde(lint: &mut Lint<'_, '_>, assign: &Assign) {
    let (Some("PATH"), Some(name), Some(value), false) = (
        assign_name(assign),
        &assign.name,
        &assign.value,
        assign.append,
    ) else {
        return;
    };
    let quoted = value.parts.iter().any(|part| match part {
        WordPart::Single(single) => single.value.contains('~'),
        WordPart::Double(double) => double
            .parts
            .iter()
            .any(|part| matches!(part, WordPart::Lit(lit) if lit.value.contains('~'))),
        _ => false,
    });
    if quoted {
        lint.span(
            2147,
            Severity::Warning,
            (name.pos.offset() as usize, name.end.offset() as usize),
            "A quoted `~` in `PATH` stays as it is. Use `$HOME`.",
        );
    }
}
