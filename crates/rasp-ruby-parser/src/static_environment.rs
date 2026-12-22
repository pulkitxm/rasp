use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

/// Stack of local variables in nested scopes
///
/// Each scope represents a Ruby scope:
///
/// ```test
/// # 1
/// class A
///   # 1, 2
///   def m
///     # 1, 2, 3
///   end
///   # 1, 2
/// end
/// # 1
/// ```
///
/// In the example above comments show what's in the stack.
/// Basically, it's pushed when you enter a new scope
/// and it's popped when exit it.
#[derive(Debug, Clone, Default)]
pub struct StaticEnvironment {
    pub(crate) variables: Rc<RefCell<BTreeSet<String>>>,
    pub(crate) stack: Rc<RefCell<Vec<Scope>>>,
}

#[derive(Debug, Clone)]
pub(crate) enum Scope {
    Static { outer: BTreeSet<String> },
    Dynamic { own: Vec<String> },
}

const FORWARD_ARGS: &str = "FORWARD_ARGS";
const CONFLICT: &str = "CONFLICT ";
const ANONYMOUS_BLOCKARG: &str = "ANONYMOUS_BLOCKARG";
const ANONYMOUS_RESTARG: &str = "ANONYMOUS_RESTARG";
const ANONYMOUS_KWRESTARG: &str = "ANONYMOUS_KWRESTARG";

impl StaticEnvironment {
    /// Constructor
    pub fn new() -> Self {
        Self {
            variables: Rc::new(RefCell::new(BTreeSet::new())),
            stack: Rc::new(RefCell::new(vec![])),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.stack.borrow().is_empty()
    }

    /// Performs a push, doesn't inherit previously declared variables in the new scope
    ///
    /// Handles class/module scopes
    pub fn extend_static(&self) {
        let variables = std::mem::take(&mut *self.variables.borrow_mut());
        let scope = Scope::Static { outer: variables };
        self.stack.borrow_mut().push(scope);
    }

    /// Performs a push, inherits previously declared variables in the new scope
    ///
    /// Handles block/lambda scopes
    pub fn extend_dynamic(&self) {
        let scope = Scope::Dynamic { own: Vec::new() };
        self.stack.borrow_mut().push(scope);
    }

    /// Performs pop
    pub fn unextend(&self) {
        let scope = self
            .stack
            .borrow_mut()
            .pop()
            .expect("expected static_env to have at least one frame");
        let mut variables = self.variables.borrow_mut();
        match scope {
            Scope::Static { outer } => *variables = outer,
            Scope::Dynamic { own } => {
                for name in own {
                    variables.remove(&name);
                }
            }
        }
    }

    /// Declares a new variable in the current scope
    pub fn declare(&self, name: &str) {
        let is_new = self.variables.borrow_mut().insert(name.to_string());
        if is_new {
            if let Some(Scope::Dynamic { own }) = self.stack.borrow_mut().last_mut() {
                own.push(name.to_string());
            }
        }
    }

    /// Returns `true` if variable with a given `name` is declared in the current scope
    pub fn is_declared(&self, name: &str) -> bool {
        self.variables.borrow().get(name).is_some()
    }

    pub(crate) fn declare_forward_args(&self) {
        self.declare(FORWARD_ARGS);
    }

    pub(crate) fn is_forward_args_declared(&self) -> bool {
        self.is_declared(FORWARD_ARGS)
    }

    fn declare_anonymous(&self, name: &str, conflicts: bool) {
        if conflicts {
            self.declare(&[CONFLICT, name].concat());
        } else {
            self.declare(name);
        }
    }

    fn is_anonymous_declared(&self, name: &str) -> bool {
        self.is_declared(name) && !self.is_declared(&[CONFLICT, name].concat())
    }

    pub(crate) fn declare_anonymous_blockarg(&self, conflicts: bool) {
        self.declare_anonymous(ANONYMOUS_BLOCKARG, conflicts)
    }

    pub(crate) fn is_anonymous_blockarg_declared(&self) -> bool {
        self.is_anonymous_declared(ANONYMOUS_BLOCKARG)
    }

    pub(crate) fn declare_anonymous_restarg(&self, conflicts: bool) {
        self.declare_anonymous(ANONYMOUS_RESTARG, conflicts)
    }

    pub(crate) fn is_anonymous_restarg_declared(&self) -> bool {
        self.is_anonymous_declared(ANONYMOUS_RESTARG)
    }

    pub(crate) fn declare_anonymous_kwrestarg(&self, conflicts: bool) {
        self.declare_anonymous(ANONYMOUS_KWRESTARG, conflicts)
    }

    pub(crate) fn is_anonymous_kwrestarg_declared(&self) -> bool {
        self.is_anonymous_declared(ANONYMOUS_KWRESTARG)
    }
}

#[test]
fn test_declare() {
    let env = StaticEnvironment::new();
    assert!(!env.is_declared("foo"));

    env.declare("foo");
    assert!(env.is_declared("foo"));
}

#[test]
fn test_extend_static() {
    let env = StaticEnvironment::new();

    env.declare("foo");
    env.extend_static();
    env.declare("bar");

    assert!(!env.is_declared("foo"));
    assert!(env.is_declared("bar"));
}

#[test]
fn test_extend_dynamic() {
    let env = StaticEnvironment::new();

    env.declare("foo");
    env.extend_dynamic();
    env.declare("bar");

    assert!(env.is_declared("foo"));
    assert!(env.is_declared("bar"));
}

#[test]
fn test_unextend() {
    let env = StaticEnvironment::new();

    env.declare("foo");
    env.extend_dynamic();
    env.declare("bar");
    env.unextend();

    assert!(env.is_declared("foo"));
    assert!(!env.is_declared("bar"));
}

#[test]
fn a_scope_ends_with_its_own_variables() {
    let env = StaticEnvironment::new();

    env.declare("outer");
    env.extend_dynamic();
    env.declare("outer");
    env.declare("block");
    env.extend_static();
    env.declare("block");
    env.declare("method");
    env.extend_dynamic();
    env.declare("inner");
    env.unextend();
    assert!(env.is_declared("block"));
    assert!(env.is_declared("method"));
    assert!(!env.is_declared("inner"));
    env.unextend();
    assert!(env.is_declared("outer"));
    assert!(env.is_declared("block"));
    assert!(!env.is_declared("method"));
    env.unextend();
    assert!(env.is_declared("outer"));
    assert!(!env.is_declared("block"));
}
