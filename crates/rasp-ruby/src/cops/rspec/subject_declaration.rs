use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::description::description_text;
use crate::cops::rspec::language::{HELPERS, Language, SUBJECTS};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    autocorrect: true,
    make: |_| Box::new(SubjectDeclaration),
    ..CopDef::new("RSpec/SubjectDeclaration")
};

struct SubjectDeclaration;

fn defines_subject(method: &str, name: &str) -> bool {
    name == "subject" && matches!(method, "let" | "let!" | "subject" | "subject!")
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let language = Language::of(cx);
    if !language.is_own_call(node, SUBJECTS.or(HELPERS)) {
        return None;
    }
    let name = node
        .first_argument()
        .filter(|name| name.is_any(&[Kind::Sym, Kind::Str]))?;
    let defined = description_text(name);
    if !language.has(&defined, SUBJECTS) {
        return None;
    }
    let method = node.method_name();
    let message = if language.has(method, HELPERS) {
        "Use subject explicitly rather than using let"
    } else {
        "Ambiguous declaration of subject"
    };
    let selector = node.loc_selector()?;
    let removed = match node.arguments().get(1) {
        Some(next) => Some(name.range().with_end(next.begin_pos())),
        None => node
            .loc_begin()
            .zip(node.loc_end())
            .map(|(begin, end)| begin.with_end(end.end_pos())),
    };
    cx.add(node, message, |fix| {
        if cx.keeps_code() && !defines_subject(method, &defined) {
            return;
        }
        if let Some(removed) = removed {
            fix.replace(selector, method.replacen("let", "subject", 1));
            fix.remove(removed);
        }
    });
    Some(())
}

impl<'a> Cop<'a> for SubjectDeclaration {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
