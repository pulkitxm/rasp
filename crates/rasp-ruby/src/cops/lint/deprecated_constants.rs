use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Const],
    autocorrect: true,
    make: |_| Box::new(DeprecatedConstants),
    ..CopDef::new("Lint/DeprecatedConstants")
};

struct DeprecatedConstants;

fn version_number(text: &str) -> f64 {
    let is_digit = |c: char| c.is_ascii_digit();
    let whole = text.len() - text.trim_start_matches(is_digit).len();
    let decimals = text[whole..].strip_prefix('.').map_or(0, |rest| {
        match rest.len() - rest.trim_start_matches(is_digit).len() {
            0 => 0,
            digits => digits + 1,
        }
    });
    text[..whole + decimals].parse().unwrap_or(0.0)
}

impl<'a> Cop<'a> for DeprecatedConstants {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let bad = node.source();
        let Some(constant) = cx
            .config
            .map("DeprecatedConstants")
            .and_then(|map| map.get(bad.strip_prefix("::").unwrap_or(bad)))
            .filter(|entry| entry.truthy() && node.expr().is_some())
        else {
            return;
        };
        let text = |key: &str| {
            constant
                .get(key)
                .filter(|value| value.truthy())
                .map(ToString::to_string)
        };
        let version = text("DeprecatedVersion");
        let since = version.as_deref().map_or(0.0, version_number);
        if f64::from(cx.ruby) / 10.0 < since {
            return;
        }
        let deprecated = version.map_or_else(String::new, |version| {
            format!(", deprecated since Ruby {version}")
        });
        if let Some(good) = text("Alternative") {
            let message = format!("Use `{good}` instead of `{bad}`{deprecated}.");
            cx.add(node, message, |fix| fix.replace(node, &good));
        } else {
            cx.offense(node, format!("Do not use `{bad}`{deprecated}."));
        }
    }
}
