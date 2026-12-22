use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Alias],
    methods: &["alias_method"],
    autocorrect: true,
    make: |_| Box::new(Alias),
    ..CopDef::new("Style/Alias")
};

crate::regexes! {
    BAREWORD = r"\A[A-Za-z_]\w*[?!=]?\z";
}

struct Alias;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Lexical,
    Dynamic,
    InstanceEval,
}

fn scope(node: Node<'_>) -> Scope {
    node.ancestors()
        .find_map(|parent| match parent.kind() {
            Kind::Class | Kind::Module => Some(Scope::Lexical),
            Kind::Def | Kind::Defs => Some(Scope::Dynamic),
            Kind::Block | Kind::Numblock | Kind::Itblock if parent.is_method("instance_eval") => {
                Some(Scope::InstanceEval)
            }
            Kind::Block | Kind::Numblock | Kind::Itblock => Some(Scope::Dynamic),
            _ => None,
        })
        .unwrap_or(Scope::Lexical)
}

fn scope_description(node: Node<'_>) -> &'static str {
    match node
        .ancestor_of(&[Kind::Class, Kind::Module])
        .map(Node::kind)
    {
        None => "at the top level",
        Some(Kind::Class) => "in a class body",
        Some(_) => "in a module body",
    }
}

fn is_bareword_symbol(node: Node<'_>) -> bool {
    node.is(Kind::Sym)
        && node.sym(0).is_some_and(|name| {
            let source = node.source();
            BAREWORD.is_match(name)
                || !(source.starts_with(":\"")
                    || source.starts_with(":'")
                    || name.starts_with(['@', '$']))
        })
}

fn identifier(node: Node<'_>) -> String {
    match node.sym(0) {
        Some(name) if is_bareword_symbol(node) => format!(":{name}"),
        _ => node.source().to_owned(),
    }
}

fn check_alias_method<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let arguments = node.arguments();
    let (true, &[new, old], Some(selector)) = (
        node.receiver().is_none() && cx.is_style("prefer_alias"),
        arguments.as_slice(),
        node.loc_selector(),
    ) else {
        return;
    };
    let is_value_used = node.is_argument() || node.parent().is_some_and(Node::is_assignment);
    if is_value_used || !(new.is(Kind::Sym) && old.is(Kind::Sym)) || scope(node) == Scope::Dynamic {
        return;
    }
    let message = format!(
        "Use `alias` instead of `alias_method` {}.",
        scope_description(node)
    );
    cx.add(selector, message, |fix| {
        fix.replace(
            node,
            format!("alias {} {}", identifier(new), identifier(old)),
        );
    });
}

fn check_alias<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let (Some(new), Some(old), Some(keyword)) = (node.node(0), node.node(1), node.loc_keyword())
    else {
        return;
    };
    let scope = scope(node);
    if scope == Scope::InstanceEval
        || new.is(Kind::Gvar)
        || old.is(Kind::Gvar)
        || node.ancestor_of(&[Kind::Def]).is_some()
    {
        return;
    }
    if scope == Scope::Dynamic || cx.is_style("prefer_alias_method") {
        cx.add(keyword, "Use `alias_method` instead of `alias`.", |fix| {
            fix.replace(
                node,
                format!("alias_method {}, {}", identifier(new), identifier(old)),
            );
        });
        return;
    }
    let is_symbol = |node: Node<'_>| node.source().starts_with(':') && is_bareword_symbol(node);
    if let (true, true, Some(new_name), Some(old_name)) =
        (is_symbol(new), is_symbol(old), new.sym(0), old.sym(0))
    {
        let message = format!(
            "Use `alias {new_name} {old_name}` instead of `alias {} {}`.",
            new.source(),
            old.source()
        );
        cx.add(new.range().join(old.range()), message, |fix| {
            fix.replace(new, new_name);
            fix.replace(old, old_name);
        });
    }
}

impl<'a> Cop<'a> for Alias {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Alias) {
            check_alias(cx, node);
        } else {
            check_alias_method(cx, node);
        }
    }
}
