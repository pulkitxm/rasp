use crate::cop::{Cop, CopDef, Cx};
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(EndOfLine),
    ..CopDef::new("Layout/EndOfLine")
};

struct EndOfLine;

impl<'a> Cop<'a> for EndOfLine {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let last_line = cx
            .lexed_tokens()
            .last()
            .map_or(cx.line_count(), |token| cx.token_line(token));
        let requires_return = match cx.style() {
            "native" => cfg!(windows),
            style => style == "crlf",
        };
        let message = if requires_return {
            "Carriage return character missing."
        } else {
            "Carriage return character detected."
        };
        let lines = cx.src.raw.split_inclusive('\n').take(last_line).enumerate();
        for (index, line) in lines {
            let is_offense = if requires_return {
                !line.ends_with("\r\n")
                    && (cx.style() == "native" || index + 1 < last_line || line.ends_with('\n'))
            } else {
                line.ends_with('\r') || line.ends_with("\r\n")
            };
            if is_offense {
                let start = cx.src.line_start(index + 1);
                cx.offense(cx.range(start, start + line.char_len()), message);
                return;
            }
        }
    }
}
