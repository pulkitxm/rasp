use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Gvar, Kind::NthRef, Kind::BackRef],
    autocorrect: true,
    make: |_| Box::new(PerlBackrefs),
    ..CopDef::new("Style/PerlBackrefs")
};

struct PerlBackrefs;

fn preferred_expression(node: Node<'_>) -> Option<(String, String)> {
    if let Some(number) = node.child(0).int() {
        return Some((format!("${number}"), format!("Regexp.last_match({number})")));
    }
    let name = node.sym(0)?;
    let expression = match name {
        "$&" | "$MATCH" => "Regexp.last_match(0)",
        "$`" | "$PREMATCH" => "Regexp.last_match.pre_match",
        "$'" | "$POSTMATCH" => "Regexp.last_match.post_match",
        _ => return None,
    };
    Some((name.to_owned(), expression.to_owned()))
}

impl<'a> Cop<'a> for PerlBackrefs {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let parent = node.parent();
        if parent.is_some_and(|parent| parent.is(Kind::Alias)) {
            return;
        }
        let Some((original, mut preferred)) = preferred_expression(node) else {
            return;
        };
        if node.ancestor_of(&[Kind::Class, Kind::Module]).is_some() {
            preferred.insert_str(0, "::");
        }
        let message = format!("Prefer `{preferred}` over `{original}`.");
        let may_raise = !preferred.ends_with(')');
        cx.add(node, message, |fix| {
            if cx.keeps_code() && may_raise {
                return;
            }
            let is_interpolated =
                parent.is_some_and(|parent| parent.is_any(&[Kind::Dstr, Kind::Regexp, Kind::Xstr]));
            if is_interpolated {
                fix.replace(node, format!("{{{preferred}}}"));
            } else {
                fix.replace(node, &preferred);
            }
        });
    }
}
