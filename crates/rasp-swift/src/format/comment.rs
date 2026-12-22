use super::config::Indent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentKind {
    Line,
    DocLine,
    Block,
    DocBlock,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub kind: CommentKind,
    pub leading_indent: Option<Indent>,
    pub text: Vec<String>,
    pub length: usize,
}

impl Comment {
    pub fn new(_kind: CommentKind, _leading_indent: Option<Indent>, _text: &str) -> Self {
        todo!()
    }
}
