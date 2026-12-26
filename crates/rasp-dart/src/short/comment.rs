#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CommentType {
    Doc,
    Line,
    Block,
    InlineBlock,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Comment<'a> {
    pub(super) text: &'a str,
    pub(super) kind: CommentType,
    pub(super) lines_before: i64,
    pub(super) flush_left: bool,
}

impl Comment<'_> {
    pub(super) fn is_generic_method(&self) -> bool {
        self.text.starts_with("/*<") || self.text.starts_with("/*=")
    }
}
