mod arrays;
mod braces;
mod compares;
mod every;
mod foreign;
mod globs;
mod marks;
mod names;
mod outputs;
mod single;
mod splitting;
mod values;

use super::{Check, error, info, optional, reading, script, style, warning};

pub(super) const CHECKS: &[Check] = &[
    script(
        &[
            info(2086),
            info(2223),
            optional(style(2248), "quote-safe-variables"),
        ],
        splitting::params,
    ),
    script(&[warning(2046)], splitting::substitutions),
    reading(&[warning(1083)], braces::literal),
    script(&[info(2016)], single::expansions),
    script(&[warning(2206), warning(2207)], arrays::split_elements),
    script(
        &[warning(2128), warning(2178), warning(2179)],
        arrays::without_index,
    ),
    script(&[warning(2048), error(2068)], every::unquoted),
    script(&[error(2145)], every::joined_with_text),
    script(&[warning(2124)], every::assigned),
    script(&[warning(2198), error(2199)], every::tested),
    script(&[warning(2294)], every::evaluated),
    script(&[info(2035)], globs::may_be_options),
    script(&[warning(2125)], globs::assigned),
    script(&[warning(2061)], globs::given_to_find),
    script(&[warning(2060)], globs::given_to_tr),
    script(&[warning(2062), warning(2063)], globs::given_to_grep),
    script(&[warning(2254), warning(2053)], globs::matched),
    script(&[info(2231)], globs::looped_over),
    script(&[info(2295)], globs::cut_off),
    script(
        &[warning(2043), warning(2044), error(2045), info(2013)],
        globs::loops,
    ),
    script(&[style(2005)], outputs::printed),
    script(&[style(2116)], outputs::repeated),
    script(&[warning(2091), warning(2092)], outputs::run),
    reading(&[info(1003), warning(1011), warning(1112)], marks::single),
    reading(&[warning(1078), info(1079)], marks::long),
    reading(&[warning(1010)], marks::keywords),
    reading(&[error(1087)], marks::indexes),
    reading(&[info(1001), warning(1012)], marks::backslashes),
    script(&[info(2026), warning(2027), warning(2140)], marks::gaps),
    script(&[warning(2139)], marks::aliases),
    script(&[info(2102)], marks::brackets),
    script(&[info(2014)], globs::run_too_early),
    script(&[warning(2051)], globs::ranges),
    script(&[warning(2088)], values::home),
    script(&[warning(2089), warning(2090)], values::quotes),
    script(&[warning(2190)], values::keys),
    script(&[warning(2054)], values::commas),
    script(&[warning(2141)], values::separators),
    script(&[warning(2050)], compares::fixed),
    script(&[warning(2210)], compares::numbers),
    script(&[info(2029)], compares::remote),
    script(&[error(2066)], compares::one_word),
    script(
        &[
            warning(2211),
            error(2270),
            error(2271),
            error(2272),
            error(2273),
            error(2274),
            error(2275),
            error(2276),
            error(2281),
            error(2282),
            error(2286),
            error(2287),
            warning(2288),
        ],
        names::commands,
    ),
    reading(&[error(1081)], names::keywords),
    script(&[warning(2171)], names::closing_brackets),
    script(
        &[optional(style(2250), "require-variable-braces")],
        names::braces,
    ),
    script(
        &[
            error(2082),
            error(2296),
            error(2297),
            error(2298),
            error(2300),
            error(2301),
        ],
        foreign::expansion,
    ),
];
