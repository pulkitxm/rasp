/*! Written for rasp, not ported. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use std::path::PathBuf;

use memchr::memmem;

use crate::bug::run_limited;
use crate::verify::Node::{self, Group, Leaf};
use crate::verify::read;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Module {
    pub path: PathBuf,
    pub is_file: bool,
    pub is_beside: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Modules {
    pub opts_out: bool,
    pub skipped: Vec<Module>,
    pub formatted: Vec<Module>,
}

#[must_use]
pub fn may_skip_modules(text: &str) -> bool {
    memmem::find(text.as_bytes(), b"rustfmt").is_some()
}

#[expect(clippy::missing_errors_doc, reason = "this code has no comments")]
pub fn declared_modules(text: &str) -> Result<Modules, String> {
    run_limited(text.len(), || modules_in(text))
}

fn modules_in(text: &str) -> Modules {
    let Some(source) = read(text) else {
        return Modules::default();
    };
    let mut modules = Modules {
        opts_out: opts_out(&source.nodes),
        ..Modules::default()
    };
    collect(&source.nodes, &Place::default(), &mut modules);
    modules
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

fn string(node: &Node<'_>) -> Option<String> {
    let Leaf(text) = node else {
        return None;
    };
    if let Some(raw) = text.strip_prefix('r') {
        let raw = raw.trim_matches('#');
        return Some(raw.strip_prefix('"')?.strip_suffix('"')?.to_owned());
    }
    let text = text.strip_prefix('"')?.strip_suffix('"')?;
    Some(text.replace("\\\\", "\\"))
}

#[derive(Default)]
struct Paths {
    direct: Option<String>,
    conditional: Vec<String>,
}

impl Paths {
    fn add(&mut self, attribute: &[Node<'_>], is_conditional: bool) {
        match attribute {
            [Leaf("path"), Leaf("="), path] => {
                if is_conditional {
                    self.conditional.extend(string(path));
                } else if self.direct.is_none() {
                    self.direct = string(path);
                }
            }
            [Leaf("cfg_attr"), Group("(", inner)] => {
                for applied in inner.split(|node| *node == Leaf(",")).skip(1) {
                    self.add(applied, true);
                }
            }
            _ => {}
        }
    }
}

const MAX_INLINE_MODULES: usize = 8;

#[derive(Default)]
struct Place {
    folder: PathBuf,
    depth: usize,
    is_beside: bool,
    is_skipped: bool,
}

impl Place {
    fn module(&self, path: &str, is_file: bool) -> Module {
        Module {
            path: self.folder.join(path),
            is_file,
            is_beside: self.is_beside || self.depth == 0 && is_file,
        }
    }
}

fn opts_out(nodes: &[Node<'_>]) -> bool {
    nodes.windows(3).any(
        |nodes| matches!(nodes, [Leaf("#"), Leaf("!"), Group("[", attribute)] if skips(attribute)),
    )
}

fn collect(nodes: &[Node<'_>], place: &Place, modules: &mut Modules) {
    let mut is_skipped = place.is_skipped;
    let mut paths = Paths::default();
    let mut rest = nodes;
    while let [first, tail @ ..] = rest {
        rest = tail;
        match (first, tail) {
            (Leaf("#"), [Group("[", attribute), tail @ ..]) => {
                is_skipped |= skips(attribute);
                paths.add(attribute, false);
                rest = tail;
                continue;
            }
            (Leaf("pub"), [Group("(", _), tail @ ..]) => {
                rest = tail;
                continue;
            }
            (Leaf("pub" | "unsafe"), _) => continue,
            (Leaf("mod"), [Leaf(name), Leaf(";"), tail @ ..]) => {
                let found = if is_skipped {
                    &mut modules.skipped
                } else {
                    &mut modules.formatted
                };
                if let Some(path) = &paths.direct {
                    found.push(place.module(path, true));
                } else {
                    found.push(place.module(name.trim_start_matches("r#"), false));
                    found.extend(
                        paths
                            .conditional
                            .iter()
                            .map(|path| place.module(path, true)),
                    );
                }
                rest = tail;
            }
            (Leaf("mod"), [Leaf(name), Group("{", inner), tail @ ..]) => {
                if place.depth < MAX_INLINE_MODULES {
                    let path = paths.direct.as_deref();
                    let inside = place.module(
                        path.unwrap_or(name.trim_start_matches("r#")),
                        path.is_some(),
                    );
                    let inside = Place {
                        folder: inside.path,
                        depth: place.depth.plus(1),
                        is_beside: inside.is_beside,
                        is_skipped: is_skipped || opts_out(inner),
                    };
                    collect(inner, &inside, modules);
                }
                rest = tail;
            }
            (Leaf("cfg_if" | "cfg_select"), [Leaf("!"), Group("{", inner), tail @ ..]) => {
                for branch in inner {
                    if let Group("{", items) = branch {
                        collect(items, place, modules);
                    }
                }
                rest = tail;
            }
            _ => {}
        }
        is_skipped = place.is_skipped;
        paths = Paths::default();
    }
}
