use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str, Kind::Dstr, Kind::Xstr],
    autocorrect: true,
    make: |cx| {
        Box::new(HeredocDelimiterCase {
            is_uppercase: cx.is_style("uppercase"),
        })
    },
    ..CopDef::new("Naming/HeredocDelimiterCase")
};

struct HeredocDelimiterCase {
    is_uppercase: bool,
}

impl HeredocDelimiterCase {
    fn correct(&self, text: &str) -> String {
        if self.is_uppercase {
            text.to_uppercase()
        } else {
            text.to_lowercase()
        }
    }
}

impl<'a> Cop<'a> for HeredocDelimiterCase {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(body), Some(end)) = (node.loc(LocKey::HeredocBody), node.loc(LocKey::HeredocEnd))
        else {
            return;
        };
        let delimiter = end.source().strip_ws();
        let corrected = self.correct(delimiter);
        if delimiter == corrected
            || body
                .source()
                .split_inclusive('\n')
                .any(|line| line.strip_ws() == corrected)
        {
            return;
        }
        cx.add(
            end,
            format!("Use {} heredoc delimiters.", cx.style()),
            |fix| {
                fix.replace(node, self.correct(node.source()));
                fix.replace(end, self.correct(end.source()));
            },
        );
    }
}
