use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::kind::Kind;
use crate::rewriter::Ranged;
use crate::ruby_regex::Regexp;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Send, Kind::Def],
    validate: |config| {
        let prefixes = config.strings("NamePrefix");
        let forbidden = config.strings("ForbiddenPrefixes");
        match forbidden.iter().find(|prefix| !prefixes.contains(prefix)) {
            None => Ok(()),
            Some(prefix) => Err(format!(
                "The `Naming/PredicatePrefix` cop is misconfigured. Prefix {prefix} must be \
                 included in NamePrefix because it is included in ForbiddenPrefixes."
            )),
        }
    },
    make: |cx| {
        Box::new(PredicatePrefix {
            prefixes: cx.config.strings("NamePrefix"),
            forbidden: cx.config.strings("ForbiddenPrefixes"),
            macros: cx.config.strings("MethodDefinitionMacros"),
        })
    },
    ..CopDef::new("Naming/PredicatePrefix")
};

struct PredicatePrefix {
    prefixes: Vec<String>,
    forbidden: Vec<String>,
    macros: Vec<String>,
}

crate::patterns! {
    BOOLEAN_SIGNATURE = "(block (send nil? :sig) args (send _ :returns $_type))";
}

fn has_boolean_signature(node: Node<'_>) -> bool {
    node.left_sibling()
        .node()
        .and_then(|sibling| BOOLEAN_SIGNATURE.captures(sibling))
        .and_then(|found| found.first()?.node())
        .is_some_and(|kind| kind.source() == "T::Boolean")
}

impl PredicatePrefix {
    fn expected_name(&self, name: &str, prefix: &str) -> String {
        let mut expected = if self.forbidden.iter().any(|forbidden| forbidden == prefix) {
            name.replacen(prefix, "", 1)
        } else {
            name.to_owned()
        };
        if !name.ends_with('?') {
            expected.push('?');
        }
        expected
    }

    fn check<'a>(&self, cx: &Cx<'a>, name: &str, at: impl Ranged<'a>) {
        let at = at.as_range();
        if name.ends_with('=') || is_allowed_method(cx.config, name) {
            return;
        }
        for prefix in self.prefixes.iter().filter(|p| name.starts_with(*p)) {
            let Ok(pattern) = Regexp::compile(&format!("^{prefix}[^0-9]"), "") else {
                cx.abort();
                return;
            };
            let expected = self.expected_name(name, prefix);
            if pattern.is_match(name) && name != expected {
                cx.offense(at, format!("Rename `{name}` to `{expected}`."));
            }
        }
    }
}

impl<'a> Cop<'a> for PredicatePrefix {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Send) {
            let is_macro =
                node.receiver().is_none() && self.macros.iter().any(|name| node.is_method(name));
            if is_macro
                && let Some(argument) = node.node(2).filter(|name| name.is(Kind::Sym))
                && let Some(name) = argument.sym(0)
            {
                self.check(cx, name, argument);
            }
        } else if let Some(name) = node.loc_name()
            && (!cx.config.truthy("UseSorbetSigs") || has_boolean_signature(node))
        {
            self.check(cx, node.method_name(), name);
        }
    }
}
