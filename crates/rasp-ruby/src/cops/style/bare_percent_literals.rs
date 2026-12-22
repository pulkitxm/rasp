use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str, Kind::Dstr],
    autocorrect: true,
    make: |_| Box::new(BarePercentLiterals),
    ..CopDef::new("Style/BarePercentLiterals")
};

struct BarePercentLiterals;

impl<'a> Cop<'a> for BarePercentLiterals {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(begin) = node.loc_begin().filter(|_| !node.is_heredoc()) else {
            return;
        };
        let Some(rest) = begin.source().strip_prefix('%') else {
            return;
        };
        let (good, bad, rest) = match (cx.style(), rest.strip_prefix('Q')) {
            ("bare_percent", Some(rest)) => ("%", "%Q", rest),
            ("percent_q", None)
                if rest.starts_with(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) =>
            {
                ("%Q", "%", rest)
            }
            _ => return,
        };
        cx.add(begin, format!("Use `{good}` instead of `{bad}`."), |fix| {
            fix.replace(begin, format!("{good}{rest}"));
        });
    }
}
