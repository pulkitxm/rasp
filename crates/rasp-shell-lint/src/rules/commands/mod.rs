mod appending;
mod builtins;
mod characters;
mod echoes;
mod files;
mod formats;
mod names;
mod options;
mod pipelines;
mod portable;
mod reading;
mod redirected;
mod replaced;
mod risky;

use rasp_shell::ast::{Assign, Command};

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
    script(&[warning(2313)], reading::patterns),
    script(&[optional(info(2230), "deprecate-which")], replaced::which),
    script(&[info(2196), info(2197)], replaced::greps),
    script(
        &[
            style(2003),
            error(2304),
            warning(2306),
            warning(2307),
            info(2308),
        ],
        replaced::expr,
    ),
    script(
        &[warning(2238), error(2259), error(2260), error(2261)],
        redirected::competing,
    ),
    script(&[info(2291)], echoes::gaps),
    script(&[warning(2336)], replaced::copies),
    script(
        &[info(2009), warning(2010), info(2012), style(2126)],
        pipelines::neighbours,
    ),
    script(&[style(2001)], pipelines::replacements),
    script(&[style(2129)], appending::repeated),
    script(&[info(2059), error(2182), warning(2183)], formats::printf),
    script(
        &[optional(style(2002), "useless-use-of-cat")],
        pipelines::single_files,
    ),
    script(&[warning(2038), warning(2011)], pipelines::lists_of_files),
    script(&[style(2000)], pipelines::lengths),
    script(&[info(2018), info(2019), info(2021)], characters::ranges),
    script(
        &[
            info(2185),
            error(2224),
            error(2225),
            warning(2226),
            warning(2253),
            warning(2174),
        ],
        files::arguments,
    ),
    script(
        &[warning(2213), warning(2214), warning(2220)],
        options::cases,
    ),
    script(&[warning(2121)], builtins::set),
    script(&[warning(2240)], builtins::sourced),
    script(&[style(2219)], builtins::calculated),
    script(&[error(2173), warning(2172)], builtins::signals),
    script(&[warning(2064)], builtins::traps),
    script(&[warning(2184)], builtins::unset),
    script(&[warning(2024)], builtins::privileged),
    script(&[error(2142)], builtins::aliases),
    script(&[warning(2262), info(2263)], builtins::aliases_too_late),
    script(&[error(2144)], risky::patterns_in_tests),
    script(&[info(2028)], risky::escapes),
    script(&[warning(2115)], risky::removals),
    script(&[info(2017)], risky::divisions),
    script(&[error(2170)], risky::numbers),
    script(
        &[error(2111), warning(2112), warning(2113)],
        names::functions,
    ),
    script(&[warning(2209)], names::values),
    script(&[error(2107)], names::joined_tests),
    script(&[error(2037), warning(2215)], names::options_alone),
    script(&[warning(2217)], names::unread),
];

fn direct<'s, 'a>(
    script: &'s Script<'a>,
    names: &'static [&'static str],
) -> impl Iterator<Item = &'s Call<'a>> {
    script.named(names).filter(|call| {
        call.at == 0 || call.at == 1 && call.words.first().is_some_and(|name| name.is("builtin"))
    })
}

fn name_end(assign: &Assign) -> Option<usize> {
    Some(offset(assign.name.as_ref()?.end))
}

fn whole(script: &Script<'_>, call: &Call<'_>) -> (usize, usize) {
    whole_stmt(script, call.stmt)
}

fn whole_stmt(script: &Script<'_>, stmt: Id) -> (usize, usize) {
    let spans = script
        .tree
        .children(stmt)
        .map(|child| match script.tree.node(child) {
            Some(Node::Redirect(redirect)) => (offset(redirect.pos()), offset(redirect.word.end())),
            Some(Node::Command(Command::Decl(decl))) => {
                let (start, end) = script.span(child);
                let name = decl.args.last().filter(|last| !last.naked);
                (start, name.and_then(name_end).unwrap_or(end))
            }
            _ => script.span(child),
        });
    spans
        .reduce(|all, next| (all.0.min(next.0), all.1.max(next.1)))
        .unwrap_or_else(|| script.span(stmt))
}
