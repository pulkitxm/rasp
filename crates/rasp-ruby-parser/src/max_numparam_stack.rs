use std::cell::RefCell;
use std::rc::Rc;

use crate::builder::ArgsType;
use crate::Node;

#[derive(Debug, Clone, Default)]
pub(crate) struct StackItem {
    pub(crate) value: i32,
    pub(crate) is_static: bool,
    it: bool,
    inner: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct MaxNumparamStack {
    pub(crate) stack: Rc<RefCell<Vec<StackItem>>>,
}

impl MaxNumparamStack {
    const ORDINARY_PARAMS: i32 = -1;

    pub(crate) fn new() -> Self {
        Self {
            stack: Rc::new(RefCell::new(vec![])),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.stack.borrow().is_empty()
    }

    pub(crate) fn set_has_ordinary_params(&self) {
        self.set(Self::ORDINARY_PARAMS)
    }

    pub(crate) fn has_outer_numparams(&self) -> bool {
        self.stack
            .borrow()
            .iter()
            .rev()
            .skip(1)
            .take_while(|item| !item.is_static)
            .any(|item| item.value > 0)
    }

    pub(crate) fn has_ordinary_params(&self) -> bool {
        self.top() == Self::ORDINARY_PARAMS
    }

    pub(crate) fn has_numparams(&self) -> bool {
        self.top() > 0
    }

    pub(crate) fn register(&self, numparam: i32) {
        self.set(std::cmp::max(self.top(), numparam))
    }

    pub(crate) fn top(&self) -> i32 {
        if let Some(stack_item) = self.stack.borrow().last() {
            stack_item.value
        } else {
            i32::MIN
        }
    }

    pub(crate) fn push(&self, is_static: bool) {
        self.stack.borrow_mut().push(StackItem {
            value: 0,
            is_static,
            it: false,
            inner: false,
        })
    }

    pub(crate) fn is_static(&self) -> bool {
        self.stack.borrow().last().is_none_or(|item| item.is_static)
    }

    pub(crate) fn is_outside_blocks(&self) -> bool {
        self.stack.borrow().iter().all(|item| item.is_static)
    }

    pub(crate) fn register_it(&self) {
        if let Some(item) = self.stack.borrow_mut().last_mut() {
            item.it = true;
        }
    }

    pub(crate) fn mark_outer(&self) {
        for item in self.stack.borrow_mut().iter_mut().rev().skip(1) {
            if item.is_static {
                break;
            }
            item.inner = true;
        }
    }

    pub(crate) fn has_inner(&self) -> bool {
        self.stack.borrow().last().is_some_and(|item| item.inner)
    }

    pub(crate) fn has_it(&self) -> bool {
        self.stack.borrow().last().is_some_and(|item| item.it)
    }

    pub(crate) fn args_type(&self, args: Option<Box<Node>>) -> ArgsType {
        if self.has_numparams() {
            self.mark_outer();
            ArgsType::Numargs(self.top() as u8)
        } else if self.has_it() {
            ArgsType::Numargs(0)
        } else {
            ArgsType::Args(args)
        }
    }

    pub(crate) fn pop(&self) {
        self.stack.borrow_mut().pop();
    }

    fn set(&self, value: i32) {
        let mut stack = self.stack.borrow_mut();
        let len = stack.len();
        stack[len - 1].value = value;
    }
}
