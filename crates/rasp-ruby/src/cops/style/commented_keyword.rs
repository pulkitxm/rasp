use crate::cop::{Cop, CopDef, Cx};
use crate::directive::before_directive;
use crate::file::Comment;
use crate::source::Source;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(CommentedKeyword),
    ..CopDef::new("Style/CommentedKeyword")
};

crate::regexes! {
    KEYWORD_LINE = r"^\s*(?:begin|class|def|end|module)\s";
    ALLOWED_COMMENT = r"#\s*:(?:nodoc|yields):";
    KEYWORD = r"(\S+).*#";
    SUBCLASS_DEFINITION = r"\A\s*class\s+(\w|::)+\s*<\s*(\w|::)+";
    METHOD_OR_END = r"\A\s*(def\s|end)";
    RBS_GENERICS = r"\A#\[.+\]";
    STEEP = r"#\ssteep:ignore(\s|\z)";
}

struct CommentedKeyword;

fn is_rbs_annotation(line: &str, comment: &str) -> bool {
    if SUBCLASS_DEFINITION.is_match(line) {
        RBS_GENERICS.is_match(comment)
    } else {
        METHOD_OR_END.is_match(line) && comment.starts_with("#:")
    }
}

fn is_offensive(src: &Source, line: &str, comment: &str) -> bool {
    KEYWORD_LINE.is_match(line)
        && !ALLOWED_COMMENT.is_match(line)
        && before_directive(src, line) == line
        && !is_rbs_annotation(line, comment)
        && !STEEP.is_match(comment)
}

fn check<'a>(cx: &Cx<'a>, comment: Comment<'a>) {
    let line = comment.range.source_line();
    if !is_offensive(cx.src, line, comment.text()) {
        return;
    }
    let Some(keyword) = KEYWORD
        .captures(line)
        .and_then(|found| Some(found.get(1)?.as_str()))
    else {
        return;
    };
    let message = format!("Do not place comments on the same line as the `{keyword}` keyword.");
    cx.add(comment.range, message, |fix| {
        fix.remove(with_surrounding_space(
            comment.range,
            Space::BOTH.no_newlines(),
        ));
        if keyword != "end" {
            fix.insert_before(
                cx.src.line_range(comment.line()),
                format!("{}\n", comment.text()),
            );
        }
    });
}

impl<'a> Cop<'a> for CommentedKeyword {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        for &comment in &cx.comments {
            check(cx, comment);
        }
    }
}
