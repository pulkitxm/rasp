use super::sigil::{is_sigil, leading_comments};
use crate::cop::{Cop, CopDef, Cx};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(EnforceSingleSigil),
    ..CopDef::new("Sorbet/EnforceSingleSigil")
};

struct EnforceSingleSigil;

impl<'a> Cop<'a> for EnforceSingleSigil {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let sigils = leading_comments(cx).filter(|comment| is_sigil(comment.source()));
        for sigil in sigils.skip(1) {
            cx.add(sigil, "Files must only contain one sigil", |fix| {
                if !sigil.source().starts_with("=begin") {
                    let line = cx.src.line_range(sigil.line());
                    let end = (sigil.end_pos() + 1).min(cx.src.whole().end_pos());
                    fix.remove(line.with_end(end));
                }
            });
        }
    }
}
