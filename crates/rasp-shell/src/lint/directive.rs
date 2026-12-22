use super::shell::Shell;
use super::tree::{Id, Tree, stmt_start};
use crate::walk::Node;

pub(super) struct Disable {
    pub(super) start: usize,
    pub(super) stop: usize,
    pub(super) from: u16,
    pub(super) to: u16,
}

#[derive(Default)]
pub(super) struct Directives {
    pub(super) shell: Option<Shell>,
    pub(super) disabled: Vec<Disable>,
    pub(super) enabled: Vec<String>,
}

impl Directives {
    pub(super) fn disables(&self, code: u16, at: usize) -> bool {
        self.disabled
            .iter()
            .any(|off| (off.from..=off.to).contains(&code) && (off.start..off.stop).contains(&at))
    }
}

pub(super) fn body(comment: &str) -> Option<&str> {
    let rest = comment.trim_start().strip_prefix("shellcheck")?;
    rest.starts_with([' ', '\t']).then(|| rest.trim_start())
}

fn code(text: &str) -> Option<u16> {
    text.strip_prefix("SC").unwrap_or(text).parse().ok()
}

fn range(text: &str) -> Option<(u16, u16)> {
    if text == "all" {
        return Some((0, u16::MAX));
    }
    match text.split_once('-') {
        Some((from, to)) => Some((code(from)?, code(to)?.checked_sub(1)?)),
        None => code(text).map(|code| (code, code)),
    }
}

pub(super) fn keys(body: &str) -> impl Iterator<Item = (&str, &str)> {
    body.split([' ', '\t'])
        .take_while(|word| !word.starts_with('#'))
        .filter_map(|word| word.split_once('='))
        .map(|(key, value)| (key, value.trim_matches(['"', '\''])))
}

pub(super) fn disables(body: &str, code: u16) -> bool {
    keys(body)
        .filter(|(key, _)| *key == "disable")
        .flat_map(|(_, value)| value.split(',').filter_map(range))
        .any(|(from, to)| (from..=to).contains(&code))
}

fn scope(tree: &Tree<'_>, id: Id, hash: usize, first: usize) -> Option<(usize, usize)> {
    if hash < first {
        return Some((0, usize::MAX));
    }
    tree.ancestors(id).find_map(|id| match tree.node(id) {
        Node::Stmt(stmt) if hash < stmt_start(stmt) => Some((stmt_start(stmt), tree.stop(id))),
        Node::Stmt(_) => Some((0, 0)),
        _ => None,
    })
}

pub(super) fn read(tree: &Tree<'_>, header: usize) -> Directives {
    let mut directives = Directives::default();
    let first = tree
        .children(0)
        .find(|id| matches!(tree.node(*id), Node::Stmt(_)))
        .map_or(usize::MAX, |id| tree.span(id).0);
    for (id, comment) in tree.comments() {
        let Some(body) = body(&comment.text) else {
            continue;
        };
        let hash = tree.span(id).0;
        if hash < header {
            continue;
        }
        let Some((start, stop)) = scope(tree, id, hash, first) else {
            continue;
        };
        for (key, value) in keys(body) {
            match key {
                "disable" => directives
                    .disabled
                    .extend(
                        value
                            .split(',')
                            .filter_map(range)
                            .map(|(from, to)| Disable {
                                start,
                                stop,
                                from,
                                to,
                            }),
                    ),
                "enable" => directives
                    .enabled
                    .extend(value.split(',').map(str::to_owned)),
                "shell" if hash < first && directives.shell.is_none() => {
                    directives.shell = Some(Shell::from_name(value).unwrap_or(Shell::Bash));
                }
                _ => {}
            }
        }
    }
    directives
}
