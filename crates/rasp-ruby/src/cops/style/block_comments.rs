use crate::cop::{Cop, CopDef, Cx};
use crate::file::Comment;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(BlockComments),
    ..CopDef::new("Style/BlockComments")
};

const BEGIN_LENGTH: usize = "=begin\n".len();
const END_LENGTH: usize = "\n=end".len();

crate::regexes! {
    UNCOMMENTED_LINE = r"\n(?=[^#])";
}

struct BlockComments;

fn as_line_comments(contents: &str) -> String {
    let contents = format!("# {contents}").replace("\n\n", "\n#\n");
    UNCOMMENTED_LINE.replace_all(&contents, |_| "\n# ".to_owned())
}

fn check<'a>(cx: &Cx<'a>, comment: Comment<'a>) {
    cx.add(comment.range, "Do not use block comments.", |fix| {
        let (begin, end) = (comment.range.begin_pos(), comment.range.end_pos());
        let contents_begin = begin + BEGIN_LENGTH;
        let closing = if comment.text().ends_with('\n') {
            cx.range(end - END_LENGTH, end)
        } else {
            cx.range(end - END_LENGTH - 1, end - 2)
        };
        if closing.begin_pos() < contents_begin {
            cx.abort();
            return;
        }
        fix.remove(cx.range(begin, contents_begin));
        let contents = cx.range(contents_begin, closing.begin_pos());
        if !contents.is_empty() {
            fix.replace(contents, as_line_comments(contents.source()));
        }
        fix.remove(closing);
    });
}

impl<'a> Cop<'a> for BlockComments {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        for &comment in cx.comments.iter().filter(|comment| comment.is_document()) {
            check(cx, comment);
        }
    }
}
