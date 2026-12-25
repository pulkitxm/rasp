use crate::cop::{Cop, CopDef, Cx};
use crate::file::Comment;
use crate::source::{RubyStr, is_space};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(LeadingCommentSpace),
    ..CopDef::new("Layout/LeadingCommentSpace")
};

struct LeadingCommentSpace;

crate::regexes! {
    RBS_ANNOTATION = r"\A(?:#:|#\[.+\]|#\|)";
}

fn is_space_missing(text: &str) -> bool {
    let rest = text.trim_start_matches('#');
    rest.len() < text.len()
        && !text.starts_with("#++")
        && !text.starts_with("#--")
        && rest.starts_with(|c| !is_space(c) && c != '=')
}

fn is_allowed(cx: &Cx<'_>, comment: Comment<'_>) -> bool {
    let text = comment.text();
    let is_file = |name| cx.path().rsplit('/').next() == Some(name);
    let allows = |key| cx.config.truthy(key);
    (allows("AllowDoxygenCommentStyle") && text.starts_with("#*"))
        || (allows("AllowGemfileRubyComment") && is_file("Gemfile") && text.starts_with("#ruby"))
        || (allows("AllowRBSInlineAnnotation") && RBS_ANNOTATION.is_match(text))
        || (allows("AllowSteepAnnotation") && (text.starts_with("#$") || text.starts_with("#:")))
        || (allows("AllowYARDCommentBlockSeparator")
            && text.strip_prefix("#-").is_some_and(RubyStr::is_blank))
        || (comment.line() == 1 && text.starts_with("#\\") && is_file("config.ru"))
}

impl<'a> Cop<'a> for LeadingCommentSpace {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let mut shebang_line = 0;
        for comment in &cx.comments {
            let (range, text, line) = (comment.range, comment.text(), comment.line());
            let is_shebang = text.starts_with("#!");
            if is_shebang && line == shebang_line + 1 {
                shebang_line = line;
                continue;
            }
            if is_space_missing(text) && !is_allowed(cx, *comment) {
                cx.add(*comment, "Missing space after `#`.", |fix| {
                    fix.insert_after(range.resize(1), " ");
                });
            }
        }
    }
}
