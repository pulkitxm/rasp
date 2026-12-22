use crate::kinds::{Kind, LangOpts};
#[derive(Debug, Clone, Copy, Default)]
pub struct RawToken {
    pub kind: Kind,
    pub start: u32,
    pub len: u32,
}
pub struct RawLexer<'a> {
    pub text: &'a str,
    pub lang: LangOpts,
    pub pos: usize,
}
impl<'a> RawLexer<'a> {
    pub fn new(text: &'a str, lang: LangOpts) -> Self {
        Self { text, lang, pos: 0 }
    }
    pub fn set_comment_retention(&mut self, _keep: bool) {}
    pub fn set_keep_whitespace(&mut self, _keep: bool) {}
    pub fn seek(&mut self, _offset: usize) {}
    pub fn position(&self) -> usize {
        self.pos
    }
    pub fn lex(&mut self) -> RawToken {
        RawToken {
            kind: Kind::Eof,
            start: 0,
            len: 0,
        }
    }
}
