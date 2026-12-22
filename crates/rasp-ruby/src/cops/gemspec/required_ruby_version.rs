use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["required_ruby_version="],
    make: |_| Box::new(RequiredRubyVersion),
    ..CopDef::new("Gemspec/RequiredRubyVersion")
};

struct RequiredRubyVersion;

fn is_dynamic(version: Node<'_>) -> bool {
    (version.is(Kind::Send) && version.receiver().is_none())
        || version.kind().is_variable()
        || version
            .descendants()
            .any(|node| node.is(Kind::Send) || node.kind().is_variable())
}

fn is_requirement(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.is_method("new")
        && node.receiver().is_some_and(|class| {
            class.is(Kind::Const)
                && class.short_name() == "Requirement"
                && class.namespace().is_some_and(|gem| {
                    gem.is(Kind::Const) && gem.short_name() == "Gem" && gem.namespace().is_none()
                })
        })
}

fn defined_version(version: Node<'_>) -> Option<&str> {
    if version.is(Kind::Str) {
        return version.str_value();
    }
    let versions: Vec<_> = if version.is(Kind::Array) && version.child_count() == 2 {
        version.child_nodes().collect()
    } else if is_requirement(version) {
        version.arguments()
    } else {
        return None;
    };
    if !versions.iter().all(|version| version.is(Kind::Str)) {
        return None;
    }
    versions
        .into_iter()
        .filter_map(Node::str_value)
        .find(|text| text.contains(['>', '=']))
}

fn minor_version(text: &str) -> String {
    let digits: Vec<_> = text
        .chars()
        .filter(char::is_ascii_digit)
        .take(2)
        .map(String::from)
        .collect();
    digits.join(".")
}

impl<'a> Cop<'a> for RequiredRubyVersion {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let is_specified = cx.root.is_some_and(|root| {
            root.each_node().any(|node| {
                node.is(Kind::Send)
                    && node.is_method("required_ruby_version=")
                    && node.child_count() == 3
            })
        });
        if !is_specified {
            cx.offense(
                cx.range(0, 0),
                "`required_ruby_version` should be specified.",
            );
        }
    }

    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(version) = node.first_argument() else {
            return cx.abort();
        };
        let target = format!("{}.{}", cx.ruby / 10, cx.ruby % 10);
        if is_dynamic(version)
            || defined_version(version).map(minor_version) == Some(target.clone())
        {
            return;
        }
        cx.offense(
            version,
            format!(
                "`required_ruby_version` and `TargetRubyVersion` ({target}, which may be \
                 specified in .rubocop.yml) should be equal."
            ),
        );
    }
}
