use crate::cop::{Cop, CopDef, Cx};

pub static COP: CopDef = CopDef {
    make: |_| Box::new(AsciiIdentifiers),
    ..CopDef::new("Naming/AsciiIdentifiers")
};

struct AsciiIdentifiers;

impl<'a> Cop<'a> for AsciiIdentifiers {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        if cx.src.text.is_ascii() {
            return;
        }
        for token in cx.lexed_tokens() {
            let message = if token.is("tIDENTIFIER") {
                "Use only ascii symbols in identifiers."
            } else if token.is("tCONSTANT") && cx.config.truthy("AsciiConstants") {
                "Use only ascii symbols in constants."
            } else {
                continue;
            };
            let range = token.range(cx.src);
            let ascii = range.source().chars().take_while(char::is_ascii).count();
            let others = range
                .source()
                .chars()
                .skip(ascii)
                .take_while(|c| !c.is_ascii())
                .count();
            if others > 0 {
                let begin = range.begin_pos() + ascii;
                cx.offense(cx.range(begin, begin + others), message);
            }
        }
    }
}
