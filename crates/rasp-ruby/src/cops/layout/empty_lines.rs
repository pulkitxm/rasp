use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_lines::first_char;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(EmptyLines),
    ..CopDef::new("Layout/EmptyLines")
};

struct EmptyLines;

impl<'a> Cop<'a> for EmptyLines {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        if !cx.src.text.contains("\n\n\n") {
            return;
        }
        let mut previous = 1;
        for token in cx.tokens {
            let current = cx.token_line(token);
            if current > previous + 2 {
                for line in previous + 1..current {
                    if cx.line(line - 1).is_empty() && cx.line(line).is_empty() {
                        let range = first_char(cx, line);
                        cx.add(range, "Extra blank line detected.", |fix| fix.remove(range));
                    }
                }
            }
            previous = current;
        }
    }
}
