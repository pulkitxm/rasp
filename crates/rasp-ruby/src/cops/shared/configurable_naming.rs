use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;
use crate::ruby_regex::Regexp;

crate::regexes! {
    SNAKE_CASE = r"^@{0,2}[\d[[:lower:]]_]+[!?=]?$";
    CAMEL_CASE = r"^@{0,2}(?:_|_?[[[:lower:]]][\d[[:lower:]][[:upper:]]]*)[!?=]?$";
}

#[must_use]
pub fn is_valid_name(cx: &Cx<'_>, node: Node<'_>, name: &str) -> bool {
    let format = if cx.is_style("camelCase") {
        &CAMEL_CASE
    } else {
        &SNAKE_CASE
    };
    format.is_match(name) || is_class_emitter_method(node, name)
}

#[must_use]
pub fn is_class_emitter_method(node: Node<'_>, name: &str) -> bool {
    node.is(Kind::Defs)
        && node
            .ancestors()
            .find(|ancestor| !ancestor.is(Kind::Defs))
            .is_some_and(|outer| {
                outer.child_nodes().any(|class| {
                    class.is(Kind::Class) && class.loc_name().is_some_and(|range| range.is(name))
                })
            })
}

#[must_use]
pub fn is_listed(names: &[String], name: &str) -> bool {
    !names.is_empty() && names.contains(&name.replace(['@', '$'], ""))
}

#[derive(Debug)]
pub struct ForbiddenNames {
    identifiers: Vec<String>,
    patterns: Result<Vec<Regexp>, String>,
}

impl ForbiddenNames {
    #[must_use]
    pub fn new(cx: &Cx<'_>) -> Self {
        let patterns = cx.config.strings("ForbiddenPatterns");
        Self {
            identifiers: cx.config.strings("ForbiddenIdentifiers"),
            patterns: patterns
                .iter()
                .map(|pattern| Regexp::compile(pattern, ""))
                .collect(),
        }
    }

    #[must_use]
    pub fn contains(&self, cx: &Cx<'_>, name: &str) -> bool {
        if is_listed(&self.identifiers, name) {
            return true;
        }
        let Ok(patterns) = &self.patterns else {
            cx.abort();
            return false;
        };
        patterns.iter().any(|pattern| pattern.is_match(name))
    }
}
