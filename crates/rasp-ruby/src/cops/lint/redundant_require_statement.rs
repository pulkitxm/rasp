use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::{Space, for_statement_removal, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["require"],
    autocorrect: true,
    make: |_| Box::new(RedundantRequireStatement),
    ..CopDef::new("Lint/RedundantRequireStatement")
};

struct RedundantRequireStatement;

fn is_loaded(feature: &str, ruby: u16) -> bool {
    let since = match feature {
        "enumerator" => 0,
        "thread" => 21,
        "rational" | "complex" => 22,
        "ruby2_keywords" => 27,
        "fiber" => 31,
        "set" => 32,
        "pathname" => 40,
        _ => return false,
    };
    ruby >= since
}

fn is_rescue_modifier<'a>(cx: &Cx<'a>, resbody: Node<'a>) -> bool {
    resbody
        .loc_keyword()
        .and_then(|keyword| cx.first_token_of(keyword))
        .is_some_and(|token| token.is_rescue_modifier())
}

fn is_value<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    match node.kind() {
        Kind::If => node.is_ternary(),
        Kind::Rescue => node
            .resbody_branches()
            .first()
            .is_some_and(|resbody| is_rescue_modifier(cx, *resbody)),
        Kind::Resbody => is_rescue_modifier(cx, node),
        Kind::Def | Kind::Defs => node.is_endless(),
        _ => false,
    }
}

fn is_statement<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let Some(parent) = node.parent() else {
        return true;
    };
    let is_node = |other: Option<Node<'_>>| other.is_some_and(|other| other.same(node));
    if is_value(cx, parent) {
        return false;
    }
    match parent.kind() {
        Kind::Begin | Kind::Kwbegin | Kind::Rescue | Kind::Ensure => true,
        Kind::If | Kind::While | Kind::Until => !is_node(parent.condition()),
        Kind::Case | Kind::CaseMatch => is_node(parent.else_branch()),
        Kind::Class
        | Kind::Module
        | Kind::Sclass
        | Kind::Def
        | Kind::Defs
        | Kind::Block
        | Kind::Numblock
        | Kind::Itblock
        | Kind::When
        | Kind::InPattern
        | Kind::For
        | Kind::Resbody => is_node(parent.body()),
        _ => false,
    }
}

impl<'a> Cop<'a> for RedundantRequireStatement {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_redundant = node.receiver().is_none()
            && node.child_count() == 3
            && node.node(2).is_some_and(|feature| {
                feature.is(Kind::Str)
                    && feature
                        .str_value()
                        .is_some_and(|name| is_loaded(name, cx.ruby))
            });
        if !is_redundant || !is_statement(cx, node) {
            return;
        }
        cx.add(node, "Remove unnecessary `require` statement.", |fix| {
            let modifier = node.parent().filter(|parent| parent.is_modifier_form());
            if let Some(modifier) = modifier {
                fix.insert_after(modifier, "\nend");
                fix.remove(with_surrounding_space(node, Space::RIGHT));
            } else {
                fix.remove(for_statement_removal(node));
            }
        });
    }
}
