use std::path::PathBuf;

use memchr::memmem;

use crate::bug::run_limited;
use crate::verify::Node::{self, Group, Leaf};
use crate::verify::read;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SkippedModules {
    pub whole_file: bool,
    pub by_name: Vec<PathBuf>,
    pub by_path: Vec<PathBuf>,
}

#[derive(Default)]
struct Declared {
    skipped: SkippedModules,
    formatted: SkippedModules,
}

#[must_use]
pub fn skipped_modules(text: &str) -> SkippedModules {
    if memmem::find(text.as_bytes(), b"skip").is_none() {
        return SkippedModules::default();
    }
    run_limited(text.len(), || declared_modules(text)).unwrap_or_default()
}

fn declared_modules(text: &str) -> SkippedModules {
    let Some(source) = read(text) else {
        return SkippedModules::default();
    };
    let mut declared = Declared::default();
    declared.skipped.whole_file = source.nodes.windows(3).any(
        |nodes| matches!(nodes, [Leaf("#"), Leaf("!"), Group("[", attribute)] if skips(attribute)),
    );
    collect(&source.nodes, &PathBuf::new(), 0, &mut declared);
    let Declared {
        mut skipped,
        formatted,
    } = declared;
    skipped
        .by_name
        .retain(|module| !formatted.by_name.contains(module));
    skipped
        .by_path
        .retain(|module| !formatted.by_path.contains(module));
    skipped
}

fn skips(attribute: &[Node<'_>]) -> bool {
    match attribute {
        [Leaf("rustfmt_skip")] | [Leaf("rustfmt"), Leaf("::"), Leaf("skip")] => true,
        [Leaf("cfg_attr"), Group("(", inner)] => {
            let mut parts = inner.split(|node| *node == Leaf(","));
            let (_, Some(applied)) = (parts.next(), parts.next()) else {
                return false;
            };
            skips(applied) && parts.all(<[Node<'_>]>::is_empty)
        }
        _ => false,
    }
}

fn path_of<'a>(attribute: &[Node<'a>]) -> Option<&'a str> {
    let [Leaf("path"), Leaf("="), Leaf(path)] = attribute else {
        return None;
    };
    path.strip_prefix('"')?.strip_suffix('"')
}

const MAX_INLINE_MODULES: usize = 8;

fn collect(nodes: &[Node<'_>], folder: &PathBuf, depth: usize, declared: &mut Declared) {
    let mut is_skipped = false;
    let mut path = None;
    let mut rest = nodes;
    while let [first, tail @ ..] = rest {
        rest = tail;
        match (first, tail) {
            (Leaf("#"), [Group("[", attribute), tail @ ..]) => {
                is_skipped |= skips(attribute);
                path = path.or_else(|| path_of(attribute));
                rest = tail;
                continue;
            }
            (Leaf("pub"), [Group("(", _), tail @ ..]) => {
                rest = tail;
                continue;
            }
            (Leaf("pub" | "unsafe"), _) => continue,
            (Leaf("mod"), [Leaf(name), Leaf(";"), tail @ ..]) => {
                let modules = if is_skipped {
                    &mut declared.skipped
                } else {
                    &mut declared.formatted
                };
                match path {
                    Some(path) => modules.by_path.push(folder.join(path)),
                    None => modules
                        .by_name
                        .push(folder.join(name.trim_start_matches("r#"))),
                }
                rest = tail;
            }
            (Leaf("mod"), [Leaf(_), Group("{", _), tail @ ..]) if depth == MAX_INLINE_MODULES => {
                rest = tail;
            }
            (Leaf("mod"), [Leaf(name), Group("{", inner), tail @ ..]) => {
                let folder = folder.join(path.unwrap_or(name.trim_start_matches("r#")));
                if is_skipped {
                    let mut all = Declared::default();
                    collect(inner, &folder, depth + 1, &mut all);
                    for modules in [all.skipped, all.formatted] {
                        declared.skipped.by_name.extend(modules.by_name);
                        declared.skipped.by_path.extend(modules.by_path);
                    }
                } else {
                    collect(inner, &folder, depth + 1, declared);
                }
                rest = tail;
            }
            (Group("{", inner), _) => collect(inner, folder, depth, declared),
            _ => {}
        }
        is_skipped = false;
        path = None;
    }
}
