use crate::ast::LocKey;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::heredoc::counts_blank_lines;
use crate::kind::Kind;
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str, Kind::Dstr, Kind::Xstr],
    autocorrect: true,
    make: |_| Box::new(RedundantHeredocDelimiterQuotes),
    ..CopDef::new("Style/RedundantHeredocDelimiterQuotes")
};

struct RedundantHeredocDelimiterQuotes;

crate::regexes! {
    OPENING = r#"(<<[~-]?)['"`]?([^'"`]+)['"`]?"#;
    NON_WORD = r"\W";
    INTERPOLATION_OR_ESCAPE = r"#(\{|@|\$)|\\";
}

impl<'a> Cop<'a> for RedundantHeredocDelimiterQuotes {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(body), Some(end)) = (node.loc(LocKey::HeredocBody), node.loc(LocKey::HeredocEnd))
        else {
            return;
        };
        let Some(opening) = OPENING.captures(node.source()) else {
            return;
        };
        let kind = &opening[1];
        let delimiter = node.source().replace(|c| kind.contains(c), "");
        let is_redundant = delimiter.starts_with('"')
            || (delimiter.starts_with('\'') && !INTERPOLATION_OR_ESCAPE.is_match(body.source()));
        if !is_redundant || NON_WORD.is_match(end.source().strip_ws()) {
            return;
        }
        let replacement = format!("{kind}{}", &opening[2]);
        let message =
            format!("Remove the redundant heredoc delimiter quotes, use `{replacement}` instead.");
        let is_read_differently = || {
            NON_WORD.is_match(&opening[2])
                || (delimiter.starts_with('\'') && kind == "<<~" && counts_blank_lines(node))
        };
        let is_kept = cx.keeps_code() && is_read_differently();
        cx.add(node, message, |fix| {
            if !is_kept {
                fix.replace(node, replacement);
            }
        });
    }
}
