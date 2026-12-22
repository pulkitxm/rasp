use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::annotation_comment::AnnotationKeywords;
use crate::cops::shared::documentation_comment::has_documentation_comment;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Module, Kind::Class],
    make: |cx| {
        Box::new(Documentation {
            keywords: AnnotationKeywords::new(cx),
            allowed: cx.config.strings("AllowedConstants"),
        })
    },
    ..CopDef::new("Style/Documentation")
};

struct Documentation {
    keywords: AnnotationKeywords,
    allowed: Vec<String>,
}

crate::regexes! {
    NODOC = r"^#\s*:nodoc:";
    NODOC_ALL = r"^#\s*:nodoc:\s+all\s*$";
}

fn is_constant_definition(node: Node<'_>) -> bool {
    node.is_any(&[Kind::Class, Kind::Module, Kind::Casgn])
}

fn is_constant_visibility_declaration(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.child_count() == 3
        && node.receiver().is_none()
        && node.is_method_in(&["public_constant", "private_constant"])
        && node
            .first_argument()
            .is_some_and(|arg| arg.is_any(&[Kind::Sym, Kind::Str]))
}

fn is_namespace(body: Node<'_>) -> bool {
    if body.is(Kind::Begin) {
        body.child_nodes()
            .all(|child| is_constant_definition(child) || is_constant_visibility_declaration(child))
    } else {
        is_constant_definition(body)
    }
}

fn is_include_statement_only(node: Node<'_>) -> bool {
    let is_include = node.is(Kind::Send)
        && node.child_count() == 3
        && node.receiver().is_none()
        && node.is_method_in(&["include", "extend", "prepend"])
        && node.first_argument().is_some_and(|arg| arg.is(Kind::Const));
    is_include
        || node
            .children()
            .all(|child| child.node().is_some_and(is_include_statement_only))
}

fn is_nodoc<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let mut current = Some(node);
    let mut pattern = &NODOC;
    while let Some(node) = current {
        if node.child(0).is_none() {
            return false;
        }
        let comment = node
            .node(0)
            .and_then(|first| cx.comments_of(first).first().copied());
        if comment.is_some_and(|c| c.line() == node.first_line() && pattern.is_match(c.text())) {
            return true;
        }
        pattern = &NODOC_ALL;
        current = node.parent();
    }
    false
}

fn outer_module(node: Node<'_>) -> Option<Node<'_>> {
    node.each_node().find(|n| {
        n.is(Kind::Const)
            && n.namespace()
                .is_some_and(|space| space.is(Kind::Const) && space.namespace().is_none())
    })
}

fn is_nodoc_self_or_outer_module<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    is_nodoc(cx, node)
        || (node
            .loc_name()
            .is_some_and(|name| name.source().contains("::"))
            && outer_module(node).is_some_and(|outer| is_nodoc(cx, outer)))
}

fn qualify<'a>(node: Node<'a>, parts: &mut Vec<&'a str>) -> Option<()> {
    if node.is_any(&[Kind::Cbase, Kind::Self_]) || node.is_call() || node.kind().is_variable() {
        parts.push(node.source());
        return Some(());
    }
    if !node.is(Kind::Const) {
        return None;
    }
    if let Some(space) = node.namespace() {
        qualify(space, parts)?;
    }
    parts.push(node.short_name());
    Some(())
}

fn identifier(node: Node<'_>) -> Option<String> {
    let mut nodes = vec![node];
    nodes.extend(
        node.ancestors()
            .filter(|n| n.is_any(&[Kind::Class, Kind::Module])),
    );
    let mut parts = Vec::new();
    for node in nodes.into_iter().rev() {
        qualify(node.node(0)?, &mut parts)?;
    }
    Some(parts.join("::").replacen("::::", "::", 1))
}

impl<'a> Cop<'a> for Documentation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let body = node.body();
        if body.is_some_and(is_namespace) || (node.is(Kind::Class) && body.is_none()) {
            return;
        }
        let (Some(constant), Some(name)) = (node.node(0), node.loc_name()) else {
            return;
        };
        if has_documentation_comment(cx, &self.keywords, node)
            || self
                .allowed
                .iter()
                .any(|name| name == constant.short_name())
            || is_nodoc_self_or_outer_module(cx, node)
            || body.is_some_and(is_include_statement_only)
        {
            return;
        }
        let Some(identifier) = identifier(node) else {
            return;
        };
        let message = format!(
            "Missing top-level documentation comment for `{} {identifier}`.",
            node.kind().name()
        );
        cx.offense(node.range().with_end(name.end_pos()), message);
    }
}
