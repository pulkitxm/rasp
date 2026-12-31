mod appending;
mod formats;
mod pipelines;
mod portable;
mod reading;
mod replaced;

use super::{Check, error, info, optional, script, style, warning};
use crate::commands::Call;
use crate::script::Script;
use crate::tree::{Id, Node, offset};

pub(super) const CHECKS: &[Check] = &[
    portable::COMMANDS,
    portable::REDIRECTS,
    portable::VALUES,
    portable::PATTERNS,
    portable::CONDITIONS,
    portable::EXPANSIONS,
    portable::VARIABLES,
    portable::OPTIONS,
    portable::SWITCHES,
    portable::SIGNALS,
    portable::NAMES,
    script(&[info(2162)], reading::backslashes),
    script(&[optional(info(2230), "deprecate-which")], replaced::which),
    script(&[info(2196), info(2197)], replaced::greps),
    script(&[style(2003)], replaced::expr),
    script(&[warning(2336)], replaced::copies),
    script(
        &[info(2009), warning(2010), info(2012), style(2126)],
        pipelines::neighbours,
    ),
    script(&[style(2001)], pipelines::replacements),
    script(&[style(2129)], appending::repeated),
    script(&[info(2059)], formats::printf),
];

fn whole(script: &Script<'_>, call: &Call<'_>) -> (usize, usize) {
    whole_stmt(script, call.stmt)
}

fn whole_stmt(script: &Script<'_>, stmt: Id) -> (usize, usize) {
    let spans = script
        .tree
        .children(stmt)
        .map(|child| match script.tree.node(child) {
            Some(Node::Redirect(redirect)) => (offset(redirect.pos()), offset(redirect.word.end())),
            _ => script.span(child),
        });
    spans
        .reduce(|all, next| (all.0.min(next.0), all.1.max(next.1)))
        .unwrap_or_else(|| script.span(stmt))
}
