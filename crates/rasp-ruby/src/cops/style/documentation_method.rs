use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::annotation_comment::AnnotationKeywords;
use crate::cops::shared::documentation_comment::has_documentation_comment;
use crate::cops::shared::visibility_help::node_visibility;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    make: |cx| {
        Box::new(DocumentationMethod {
            keywords: AnnotationKeywords::new(cx),
            allowed: cx.config.strings("AllowedMethods"),
        })
    },
    ..CopDef::new("Style/DocumentationMethod")
};

struct DocumentationMethod {
    keywords: AnnotationKeywords,
    allowed: Vec<String>,
}

fn is_non_public(node: Node<'_>) -> bool {
    let has_modifier = node.is_any_def()
        && node.parent().is_some_and(|parent| {
            parent.is_adjacent_def_modifier()
                && parent.is_method_in(&["private", "protected", "private_class_method"])
        });
    has_modifier || node_visibility(node) != "public"
}

impl<'a> Cop<'a> for DocumentationMethod {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let name = node.method_name();
        if name == "initialize" || self.allowed.iter().any(|allowed| allowed == name) {
            return;
        }
        let modifier = node.parent().filter(|parent| {
            parent.is(Kind::Send)
                && parent.receiver().is_none()
                && parent.is_method_in(&["module_function", "ruby2_keywords"])
        });
        let node = modifier.unwrap_or(node);
        if (is_non_public(node) && !cx.config.truthy("RequireForNonPublicMethods"))
            || has_documentation_comment(cx, &self.keywords, node)
        {
            return;
        }
        cx.offense(node, "Missing method documentation comment.");
    }
}
