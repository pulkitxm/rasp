use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::gem_declaration::is_gem_declaration;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["gem"],
    make: |cx| {
        Box::new(GemComment {
            allowed: cx.config.strings("AllowedGems"),
            only_for: cx.config.strings("OnlyFor"),
        })
    },
    ..CopDef::new("Bundler/GemComment")
};

crate::regexes! {
    RESTRICTIVE_VERSION = r"\A\s*(?:<|~>|\d|=)";
    COMMENT_LINE = r"^\s*#";
}

struct GemComment {
    allowed: Vec<String>,
    only_for: Vec<String>,
}

fn is_commented<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let line = node.first_line();
    cx.comments_of(node)
        .into_iter()
        .rfind(|comment| comment.line() <= line)
        .is_some_and(|comment| line - comment.line() <= 1 && COMMENT_LINE.is_match(comment.text()))
}

impl GemComment {
    fn is_option_checked(&self, node: Node<'_>) -> bool {
        let is_checked = |name: &str| self.only_for.iter().any(|option| option == name);
        let arguments = node.arguments();
        let versions = arguments.get(1..).unwrap_or_default();
        if versions
            .first()
            .is_some_and(|version| version.is(Kind::Str))
            && (is_checked("version_specifiers")
                || (is_checked("restrictive_version_specifiers")
                    && versions
                        .iter()
                        .filter(|version| version.is(Kind::Str))
                        .filter_map(|version| version.str_value())
                        .any(|version| RESTRICTIVE_VERSION.is_match(version))))
        {
            return true;
        }
        arguments
            .last()
            .filter(|options| options.is(Kind::Hash))
            .is_some_and(|options| {
                options
                    .pairs()
                    .into_iter()
                    .filter_map(Node::key)
                    .filter(|key| key.is_any(&[Kind::Sym, Kind::Str]))
                    .filter_map(|key| key.sym(0).or_else(|| key.str_value()))
                    .any(is_checked)
            })
    }
}

impl<'a> Cop<'a> for GemComment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !is_gem_declaration(node) {
            return;
        }
        let name = node.first_argument().and_then(Node::str_value);
        if self
            .allowed
            .iter()
            .any(|allowed| Some(allowed.as_str()) == name)
            || node.each_node().any(|part| is_commented(cx, part))
            || (!self.only_for.is_empty() && !self.is_option_checked(node))
        {
            return;
        }
        cx.offense(node, "Missing gem description comment.");
    }
}
