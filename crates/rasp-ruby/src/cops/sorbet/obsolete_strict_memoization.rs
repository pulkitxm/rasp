use super::lost_comments::has_comment_inside;
use super::memoization::{Memoization, memoization};
use super::version::is_sorbet_at_least;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::line_length::line_length;
use crate::kind::Kind;
use crate::util::{signed, spaces};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Begin],
    autocorrect: true,
    may_change_code: true,
    make: |cx| {
        Box::new(ObsoleteStrictMemoization {
            is_relevant: is_sorbet_at_least(cx, "0.5.10210"),
        })
    },
    ..CopDef::new("Sorbet/ObsoleteStrictMemoization")
};

const MESSAGE: &str = "This two-stage workaround for memoization in `#typed: strict` files is no \
                       longer necessary. See \
                       https://sorbet.org/docs/type-assertions#put-type-assertions-behind-memoization.";

struct ObsoleteStrictMemoization {
    is_relevant: bool,
}

fn merged(cx: &Cx<'_>, found: &Memoization<'_>, value: Node<'_>, indent: &str) -> String {
    let (name, library) = (found.name, found.library.source());
    let (value, kind) = (value.source(), found.kind.source());
    let line = format!("{name} ||= {library}.let({value}, {library}.nilable({kind}))");
    let length = line_length(cx, &format!("{indent}{line}"));
    let is_long = cx.max_line_length().is_some_and(|max| length > signed(max));
    if !is_long && !line.contains('\n') {
        return line;
    }
    let indented = |source: &str| source.replace('\n', &format!("\n{indent}"));
    let (value, kind) = (indented(value), indented(kind));
    format!(
        "{name} ||= {library}.let(\n{indent}  {value},\n{indent}  \
         {library}.nilable({kind}),\n{indent})"
    )
}

fn has_multiline_text(node: Node<'_>) -> bool {
    let is_text = |node: Node<'_>| node.is_any_str() || node.is_any(&[Kind::Dsym, Kind::Regexp]);
    node.each_node()
        .any(|part| is_text(part) && (part.is_heredoc() || part.is_multiline()))
}

fn is_argument(value: Node<'_>) -> bool {
    let is_open_list = value.is(Kind::Array) && value.loc_begin().is_none();
    !is_open_list && !value.is(Kind::Rescue)
}

fn is_kept<'a>(cx: &Cx<'a>, found: &Memoization<'a>, value: Node<'a>) -> bool {
    let range = cx.range(found.declaration.begin_pos(), found.assignment.end_pos());
    is_argument(value)
        && !has_comment_inside(cx, range)
        && !has_multiline_text(value)
        && !has_multiline_text(found.kind)
}

impl<'a> Cop<'a> for ObsoleteStrictMemoization {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let memoization = memoization(node).filter(|_| self.is_relevant);
        let reads_itself = |found: &Memoization<'a>| {
            found.value.is(Kind::Ivar) && found.value.sym(0) == Some(found.name)
        };
        let Some(found) = memoization.filter(reads_itself) else {
            return;
        };
        cx.add(found.declaration, MESSAGE, |fix| {
            let value = found.assignment.node(1);
            if let Some(value) = value.filter(|value| is_kept(cx, &found, *value)) {
                let indent = spaces(node.column());
                let whole = cx.range(found.declaration.begin_pos(), found.assignment.end_pos());
                fix.replace(whole, merged(cx, &found, value, &indent));
            }
        });
    }
}
