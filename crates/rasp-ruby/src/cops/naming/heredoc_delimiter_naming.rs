use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::ruby_regex::Regexp;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str, Kind::Dstr, Kind::Xstr],
    make: |cx| {
        let forbidden = cx.config.strings("ForbiddenDelimiters");
        Box::new(HeredocDelimiterNaming(
            forbidden
                .iter()
                .map(|pattern| Regexp::compile(pattern, ""))
                .collect(),
        ))
    },
    ..CopDef::new("Naming/HeredocDelimiterNaming")
};

crate::regexes! {
    OPENING_DELIMITER = r#"(<<[~-]?)['"`]?([^'"`]+)['"`]?"#;
    WORD = r"\w";
}

struct HeredocDelimiterNaming(Result<Vec<Regexp>, String>);

impl<'a> Cop<'a> for HeredocDelimiterNaming {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(end) = node.loc(LocKey::HeredocEnd) else {
            return;
        };
        let delimiter = OPENING_DELIMITER
            .captures(node.source())
            .and_then(|found| found.get(2))
            .map_or("", |name| name.as_str());
        if WORD.is_match(delimiter) {
            let Ok(forbidden) = &self.0 else {
                cx.abort();
                return;
            };
            if !forbidden.iter().any(|pattern| pattern.is_match(delimiter)) {
                return;
            }
        }
        let range = if node.child_count() == 0 {
            node.range()
        } else {
            end
        };
        cx.offense(range, "Use meaningful heredoc delimiters.");
    }
}
