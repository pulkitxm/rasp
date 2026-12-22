use super::Lexeme;
use crate::arena::Arena;

#[derive(Clone, Copy, Debug)]
pub struct Cursor<'a> {
    source: &'a str,
}

#[derive(Clone, Copy, Debug)]
pub enum StateTransition<'a> {
    Pop,
    Placeholder(&'a str),
}

impl<'a> Cursor<'a> {
    pub fn new(source: &'a str) -> Self {
        Self { source }
    }

    pub fn next_token(&mut self, _arena: &'a Arena) -> Lexeme<'a> {
        todo!()
    }

    pub fn skip_bytes(&mut self, _count: usize) {
        todo!()
    }

    pub fn perform(&mut self, _transition: StateTransition<'a>, _arena: &'a Arena) {
        todo!()
    }

    pub fn has_progressed(&self, _previous: &Self) -> bool {
        todo!()
    }
}
