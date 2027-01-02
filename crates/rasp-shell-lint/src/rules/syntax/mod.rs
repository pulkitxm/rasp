mod arithmetic;
mod backquotes;
mod broken;
mod conditions;
mod contradictions;
mod directives;
mod heredocs;
mod lists;
mod negations;
mod operands;
mod operators;
mod patterns;
mod redirects;
mod returns;
mod shebang;
mod spacing;
mod subshells;
pub(crate) mod unreadable;

use crate::script::Script;

use super::{Check, error, info, optional, reading, script, source, style, warning};

fn behind_blanks(script: &Script<'_>, from: usize) -> usize {
    let rest = script.text.get(from..).unwrap_or_default();
    from + rest.len() - rest.trim_start_matches([' ', '\t']).len()
}

pub(super) const CHECKS: &[Check] = &[
    source(&[error(1018)], crate::blanks::named),
    script(&[error(2127)], patterns::without_subshell),
    script(&[error(2265), warning(2266)], lists::lost_halves),
    source(
        &[
            info(1009),
            error(1020),
            error(1035),
            error(1036),
            error(1039),
            error(1046),
            error(1047),
            error(1049),
            error(1050),
            error(1054),
            error(1055),
            error(1056),
            error(1058),
            error(1061),
            error(1062),
            error(1064),
            error(1065),
            error(1070),
            error(1069),
            error(1072),
            error(1073),
            error(1088),
            error(1089),
            error(1102),
            error(1105),
            error(1140),
            error(1141),
            error(2079),
        ],
        broken::syntax,
    ),
    source(
        &[
            error(1008),
            error(1071),
            error(1084),
            error(1104),
            error(1113),
            error(1114),
            error(1115),
            error(1128),
            error(2096),
            error(2148),
            warning(2187),
            error(2239),
            error(2246),
        ],
        shebang::check,
    ),
    reading(&[warning(1007)], spacing::after_equals),
    reading(&[error(1097)], spacing::doubled_equals),
    reading(&[error(1039)], heredocs::indented_ends),
    reading(&[error(1017)], returns::carriage_returns),
    reading(&[error(1035)], unreadable::missing_spaces),
    reading(
        &[
            error(1103),
            warning(1107),
            error(1123),
            error(1124),
            error(1126),
            error(1145),
            error(1146),
        ],
        directives::check,
    ),
    script(&[error(2283), error(2284)], spacing::before_equals),
    script(&[style(2006)], backquotes::old),
    script(&[style(2004)], arithmetic::dollars),
    script(&[style(2007)], arithmetic::old_brackets),
    script(&[style(2322), style(2323)], arithmetic::parentheses),
    script(&[info(2015)], lists::not_an_if),
    script(
        &[
            error(2070),
            error(2077),
            error(2078),
            style(2143),
            error(2157),
            error(2158),
            error(2159),
            style(2160),
            style(2161),
        ],
        operands::check,
    ),
    script(
        &[warning(2055), warning(2252), warning(2333)],
        contradictions::between_tests,
    ),
    script(
        &[warning(2056), warning(2334)],
        contradictions::in_arithmetic,
    ),
    script(&[style(2331), error(2332)], operators::files),
    script(&[warning(2166)], operators::joins),
    script(
        &[
            error(2071),
            error(2074),
            warning(2076),
            style(2268),
            warning(2309),
        ],
        operators::comparisons,
    ),
    script(
        &[
            error(2127),
            warning(2194),
            warning(2221),
            warning(2222),
            optional(info(2249), "add-default-case"),
        ],
        patterns::check,
    ),
    script(
        &[
            style(2236),
            style(2237),
            optional(style(2335), "avoid-negated-conditions"),
        ],
        negations::turned_around,
    ),
    script(
        &[
            optional(style(2243), "avoid-nullary-conditions"),
            optional(style(2244), "avoid-nullary-conditions"),
        ],
        negations::implicit,
    ),
    script(
        &[
            optional(style(2292), "require-double-brackets"),
            optional(style(2338), "require-double-equals"),
        ],
        negations::brackets,
    ),
    script(&[warning(2188), error(2189)], redirects::without_command),
    script(&[warning(2065)], redirects::instead_of_operator),
    script(
        &[style(2233), style(2234), style(2235)],
        subshells::around_tests,
    ),
];
