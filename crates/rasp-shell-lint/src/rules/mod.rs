mod commands;
mod quoting;
mod syntax;
mod variables;

pub(crate) use syntax::unreadable::{Unreadable, find as unreadable, reads_differently};

use crate::Source;
use crate::found::{Found, Level};
use crate::script::Script;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub code: u16,
    pub level: Level,
    pub optional: Option<&'static str>,
}

impl Rule {
    #[must_use]
    pub fn is_named(&self, name: &str) -> bool {
        self.optional
            .is_some_and(|optional| name == optional || name == "all")
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Run {
    Script(fn(&Script<'_>, &mut Found)),
    Reading(fn(&Script<'_>, &mut Found)),
    Source(fn(&Source<'_>, &mut Found)),
}

#[derive(Debug, Clone, Copy)]
pub struct Check {
    pub rules: &'static [Rule],
    pub run: Run,
}

const fn script(rules: &'static [Rule], run: fn(&Script<'_>, &mut Found)) -> Check {
    Check {
        rules,
        run: Run::Script(run),
    }
}

const fn reading(rules: &'static [Rule], run: fn(&Script<'_>, &mut Found)) -> Check {
    Check {
        rules,
        run: Run::Reading(run),
    }
}

const fn source(rules: &'static [Rule], run: fn(&Source<'_>, &mut Found)) -> Check {
    Check {
        rules,
        run: Run::Source(run),
    }
}

const fn error(code: u16) -> Rule {
    rule_at(code, Level::Error)
}

const fn warning(code: u16) -> Rule {
    rule_at(code, Level::Warning)
}

const fn info(code: u16) -> Rule {
    rule_at(code, Level::Info)
}

const fn style(code: u16) -> Rule {
    rule_at(code, Level::Style)
}

const fn rule_at(code: u16, level: Level) -> Rule {
    Rule {
        code,
        level,
        optional: None,
    }
}

const fn optional(rule: Rule, name: &'static str) -> Rule {
    Rule {
        optional: Some(name),
        ..rule
    }
}

pub fn checks() -> impl Iterator<Item = &'static Check> {
    [
        quoting::CHECKS,
        variables::CHECKS,
        commands::CHECKS,
        syntax::CHECKS,
    ]
    .into_iter()
    .flatten()
}

pub fn all() -> impl Iterator<Item = &'static Rule> {
    checks().flat_map(|check| check.rules)
}

#[must_use]
pub fn rule(code: u16) -> Option<&'static Rule> {
    all().find(|rule| rule.code == code)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::all;

    #[test]
    fn a_code_has_one_level_and_one_name() {
        let mut known = BTreeMap::new();
        for rule in all() {
            let before = *known.entry(rule.code).or_insert(rule);
            assert_eq!(before, rule, "SC{}", rule.code);
        }
    }
}
