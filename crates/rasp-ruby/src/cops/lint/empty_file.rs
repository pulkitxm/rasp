use crate::cop::{Cop, CopDef, Cx};
use crate::source::RubyStr;
use crate::util::is_comment_line;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(EmptyFile),
    ..CopDef::new("Lint/EmptyFile")
};

struct EmptyFile;

impl<'a> Cop<'a> for EmptyFile {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let is_blank = || {
            cx.lines()
                .all(|(_, line)| line.is_blank() || is_comment_line(line))
        };
        if cx.src.is_empty() || (!cx.config.truthy("AllowComments") && is_blank()) {
            cx.offense(cx.range(0, 0), "Empty file detected.");
        }
    }
}
