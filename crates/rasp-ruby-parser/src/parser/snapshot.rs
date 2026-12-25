use std::cell::RefCell;
use std::rc::Rc;

use super::parse::YYStack;
use crate::{Lexer, Loc};

pub(crate) struct Snapshot {
    pub(crate) stack: YYStack,
    pub(crate) lexer: Lexer,
    pub(crate) shared: Vec<Box<dyn Fn()>>,
    pub(crate) comment_count: usize,
    pub(crate) token_count: usize,
    pub(crate) diagnostic_count: usize,
    pub(crate) last_token_type: i32,
    pub(crate) body_clause: Option<Loc>,
    pub(crate) read_end: usize,
    pub(crate) next_rejected: usize,
    pub(crate) last_shifted: i32,
    pub(crate) open_string: Option<i32>,
    pub(crate) error_status: i32,
    pub(crate) error_count: i32,
}

pub(crate) fn restorer<T: Clone + 'static>(shared: &Rc<RefCell<T>>) -> Box<dyn Fn()> {
    let shared = Rc::clone(shared);
    let value = shared.borrow().clone();
    Box::new(move || {
        shared.replace(value.clone());
    })
}
