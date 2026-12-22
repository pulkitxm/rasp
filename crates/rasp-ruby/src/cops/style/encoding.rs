use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::magic_comment::{Keyword, MagicComment};
use crate::source::RubyStr;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(Encoding),
    ..CopDef::new("Style/Encoding")
};

struct Encoding;

const MSG: &str = "Unnecessary utf-8 encoding comment.";

impl<'a> Cop<'a> for Encoding {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        for (number, line) in cx.lines().filter(|(_, line)| !line.starts_with("#!")) {
            let comment = MagicComment::parse(line);
            if !comment.is_valid() {
                return;
            }
            let is_utf8 = comment
                .value(Keyword::Encoding)
                .is_some_and(|encoding| encoding.eq_ignore_ascii_case("utf-8"));
            if !is_utf8 {
                continue;
            }
            let range = cx.src.line_range(number);
            cx.add(range, MSG, |fix| {
                let text = comment.without(Keyword::Encoding);
                if text.is_blank() {
                    fix.remove(with_surrounding_space(range, Space::RIGHT));
                } else {
                    fix.replace(range, text);
                }
            });
        }
    }
}
