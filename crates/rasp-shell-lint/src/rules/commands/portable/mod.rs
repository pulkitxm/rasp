mod builtins;
mod conditions;
mod params;
mod syntax;
mod words;

use super::{Check, error, script, warning};
use crate::commands::Call;
use crate::dialect::Dialect;
use crate::found::{Found, Level};
use crate::script::Script;
use crate::tree::{Id, Node, offset};

pub(super) const COMMANDS: Check = script(
    &[
        warning(3001),
        warning(3004),
        warning(3005),
        warning(3006),
        warning(3007),
        warning(3008),
        warning(3010),
        warning(3029),
        warning(3032),
        warning(3033),
        warning(3034),
        warning(3035),
    ],
    syntax::commands,
);

pub(super) const REDIRECTS: Check = script(
    &[
        warning(3011),
        warning(3020),
        warning(3021),
        warning(3022),
        warning(3023),
        warning(3025),
        warning(3031),
    ],
    syntax::redirects,
);

pub(super) const VALUES: Check = script(
    &[
        warning(3018),
        warning(3019),
        warning(3024),
        warning(3030),
        warning(3052),
    ],
    syntax::values,
);

pub(super) const PATTERNS: Check = script(
    &[warning(3002), warning(3009), warning(3026)],
    words::patterns,
);

pub(super) const CONDITIONS: Check = script(
    &[
        warning(3012),
        warning(3014),
        warning(3015),
        warning(3016),
        warning(3017),
        warning(3062),
        warning(3063),
    ],
    conditions::operators,
);

pub(super) const EXPANSIONS: Check = script(
    &[
        warning(3053),
        warning(3054),
        warning(3055),
        warning(3056),
        warning(3057),
        warning(3058),
        warning(3059),
        warning(3060),
    ],
    params::expansions,
);

pub(super) const VARIABLES: Check = script(&[warning(3028)], params::variables);

pub(super) const OPTIONS: Check = script(
    &[
        warning(3036),
        warning(3037),
        warning(3038),
        warning(3045),
        warning(3050),
        warning(3061),
        error(3426),
    ],
    builtins::options,
);

pub(super) const SWITCHES: Check = script(
    &[warning(3040), warning(3041), warning(3042)],
    builtins::switches,
);

pub(super) const SIGNALS: Check = script(
    &[warning(3047), warning(3048), warning(3049)],
    builtins::signals,
);

pub(super) const NAMES: Check = script(
    &[warning(3039), warning(3043), warning(3044), warning(3046)],
    builtins::names,
);

struct Notes<'s, 'a, 'f> {
    script: &'s Script<'a>,
    found: &'f mut Found,
}

impl<'s, 'a, 'f> Notes<'s, 'a, 'f> {
    fn of(script: &'s Script<'a>, found: &'f mut Found) -> Option<Self> {
        script.dialect.is_posix().then_some(Self { script, found })
    }

    const fn is_sh(&self) -> bool {
        matches!(self.script.dialect, Dialect::Sh)
    }

    const fn is_busybox(&self) -> bool {
        matches!(self.script.dialect, Dialect::Busybox)
    }

    fn add(&mut self, code: u16, span: (usize, usize), what: &str) {
        if self.is_sh() {
            let message =
                format!("{what} is not part of the standard for sh, so not every sh can run this");
            self.found.add(code, span, message);
        } else {
            let message = format!("{} does not know {what}", self.script.dialect.name());
            self.found.at_level(code, Level::Error, span, message);
        }
    }

    fn unless_busybox(&mut self, code: u16, span: (usize, usize), what: &str) {
        if !self.is_busybox() {
            self.add(code, span, what);
        }
    }

    fn only_sh(&mut self, code: u16, span: (usize, usize), what: &str) {
        if self.is_sh() {
            self.add(code, span, what);
        }
    }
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
            _ => script.span(child),
        });
    spans
        .reduce(|all, next| (all.0.min(next.0), all.1.max(next.1)))
        .unwrap_or_else(|| script.span(stmt))
}
