use super::super::tree::Id;
use super::commands::{Cmd, leading};
use super::{Lint, Severity};
use crate::ast::{Word, WordPart};
use crate::walk::Node;

const PORTABLE: &[&str] = &["0", "1", "2", "3", "6", "9", "14", "15"];

pub(super) fn check(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    if !cmd.runs(&["trap"]) {
        return;
    }
    let [(id, action), signals @ ..] = cmd.args() else {
        return;
    };
    if leading(action).starts_with('-') {
        return;
    }
    expanded(lint, *id, action);
    for (id, signal) in signals {
        let Some(name) = super::super::words::literal(signal) else {
            continue;
        };
        let upper = name.to_uppercase();
        let short = upper.strip_prefix("SIG").unwrap_or(&upper);
        if matches!(short, "KILL" | "STOP" | "9") {
            lint.at(
                2173,
                Severity::Error,
                *id,
                "This signal cannot be caught, so the trap never runs.",
            );
        } else if !name.is_empty()
            && name.bytes().all(|b| b.is_ascii_digit())
            && !PORTABLE.contains(&name.as_ref())
        {
            lint.at(
                2172,
                Severity::Warning,
                *id,
                "The number of this signal differs between systems. Use its name.",
            );
        }
    }
}

fn expanded(lint: &mut Lint<'_, '_>, id: Id, action: &Word) {
    let [WordPart::Double(double)] = action.parts.as_slice() else {
        return;
    };
    if double.dollar {
        return;
    }
    let tree = lint.tree;
    for part in tree.children(id).flat_map(|id| tree.children(id)) {
        if let Node::Part(WordPart::Param(_) | WordPart::Cmd(_) | WordPart::Arithm(_)) =
            tree.node(part)
            && !matches!(tree.node(part), Node::Part(WordPart::Arithm(sum)) if sum.bracket)
            && !fixed(lint, part)
        {
            lint.at(
                2064,
                Severity::Warning,
                part,
                "This expands when the trap is set, not when the signal comes. Use single quotes.",
            );
        }
    }
}

fn fixed(lint: &Lint<'_, '_>, part: Id) -> bool {
    matches!(lint.tree.node(part), Node::Part(WordPart::Param(param)) if param.simple())
        && lint.flow.is_readonly(part)
}
