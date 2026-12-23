use std::collections::HashMap;

use crate::ast::Node;
use crate::config::{Config, Value};
use crate::cop::Cx;
use crate::kind::Kind;

pub const RUNNERS: &[&str] = &["to", "to_not", "not_to"];

const HOOK_SCOPES: &[&str] = &["each", "example", "context", "all", "suite"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Roles(u32);

impl Roles {
    const fn number(index: u32) -> Self {
        Self(1 << index)
    }

    #[must_use]
    pub const fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

pub const ERROR_MATCHERS: Roles = Roles::number(0);
pub const REGULAR_EXAMPLE_GROUPS: Roles = Roles::number(1);
pub const SKIPPED_EXAMPLE_GROUPS: Roles = Roles::number(2);
pub const FOCUSED_EXAMPLE_GROUPS: Roles = Roles::number(3);
pub const REGULAR_EXAMPLES: Roles = Roles::number(4);
pub const FOCUSED_EXAMPLES: Roles = Roles::number(5);
pub const SKIPPED_EXAMPLES: Roles = Roles::number(6);
pub const PENDING_EXAMPLES: Roles = Roles::number(7);
pub const EXPECTATIONS: Roles = Roles::number(8);
pub const HELPERS: Roles = Roles::number(9);
pub const HOOKS: Roles = Roles::number(10);
pub const INCLUDED_EXAMPLES: Roles = Roles::number(11);
pub const INCLUDED_CONTEXTS: Roles = Roles::number(12);
pub const SHARED_EXAMPLES: Roles = Roles::number(13);
pub const SHARED_CONTEXTS: Roles = Roles::number(14);
pub const SUBJECTS: Roles = Roles::number(15);
const RUNNER: Roles = Roles::number(16);

pub const EXAMPLE_GROUPS: Roles = REGULAR_EXAMPLE_GROUPS
    .or(SKIPPED_EXAMPLE_GROUPS)
    .or(FOCUSED_EXAMPLE_GROUPS);
pub const EXAMPLES: Roles = REGULAR_EXAMPLES
    .or(FOCUSED_EXAMPLES)
    .or(SKIPPED_EXAMPLES)
    .or(PENDING_EXAMPLES);
pub const INCLUDES: Roles = INCLUDED_EXAMPLES.or(INCLUDED_CONTEXTS);
pub const SHARED_GROUPS: Roles = SHARED_EXAMPLES.or(SHARED_CONTEXTS);
pub const SPEC_GROUPS: Roles = SHARED_GROUPS.or(EXAMPLE_GROUPS);

const SECTIONS: &[(&[&str], Roles)] = &[
    (&["ErrorMatchers"], ERROR_MATCHERS),
    (&["ExampleGroups", "Regular"], REGULAR_EXAMPLE_GROUPS),
    (&["ExampleGroups", "Skipped"], SKIPPED_EXAMPLE_GROUPS),
    (&["ExampleGroups", "Focused"], FOCUSED_EXAMPLE_GROUPS),
    (&["Examples", "Regular"], REGULAR_EXAMPLES),
    (&["Examples", "Focused"], FOCUSED_EXAMPLES),
    (&["Examples", "Skipped"], SKIPPED_EXAMPLES),
    (&["Examples", "Pending"], PENDING_EXAMPLES),
    (&["Expectations"], EXPECTATIONS),
    (&["Helpers"], HELPERS),
    (&["Hooks"], HOOKS),
    (&["Includes", "Examples"], INCLUDED_EXAMPLES),
    (&["Includes", "Context"], INCLUDED_CONTEXTS),
    (&["SharedGroups", "Examples"], SHARED_EXAMPLES),
    (&["SharedGroups", "Context"], SHARED_CONTEXTS),
    (&["Subjects"], SUBJECTS),
];

#[derive(Debug, Default)]
pub struct Language {
    roles: HashMap<String, Roles>,
}

impl Language {
    #[must_use]
    pub fn new(config: &Config) -> Self {
        let settings = config.get("RSpec").and_then(|own| own.get("Language"));
        let mut language = Self::default();
        for name in RUNNERS {
            language.add(name, RUNNER);
        }
        for (path, role) in SECTIONS {
            let section = path
                .iter()
                .try_fold(settings, |at, key| at.map(|value| value.get(key)))
                .flatten();
            for name in section.map(Value::strings).unwrap_or_default() {
                language.add(&name, *role);
            }
        }
        language
    }

    fn add(&mut self, name: &str, role: Roles) {
        let roles = self.roles.entry(name.to_owned()).or_default();
        *roles = roles.or(role);
    }

    #[must_use]
    pub fn of<'a>(cx: &Cx<'a>) -> &'a Self {
        cx.all.rspec_language()
    }

    #[must_use]
    pub fn has(&self, name: &str, roles: Roles) -> bool {
        self.roles
            .get(name)
            .is_some_and(|known| known.intersects(roles))
    }

    #[must_use]
    pub fn is_rspec_call(&self, node: Node<'_>, roles: Roles) -> bool {
        node.is(Kind::Send) && self.has(node.method_name(), roles) && is_rspec(node.receiver())
    }

    #[must_use]
    pub fn is_own_call(&self, node: Node<'_>, roles: Roles) -> bool {
        node.is(Kind::Send) && node.receiver().is_none() && self.has(node.method_name(), roles)
    }

    fn is_block_of(&self, node: Node<'_>, roles: Roles) -> bool {
        node.send_node()
            .is_some_and(|call| self.is_rspec_call(call, roles))
    }

    fn is_own_block(&self, node: Node<'_>, roles: Roles) -> bool {
        node.is(Kind::Block)
            && node
                .send_node()
                .is_some_and(|call| self.is_own_call(call, roles))
    }

    #[must_use]
    pub fn is_rspec_block(&self, node: Node<'_>) -> bool {
        node.send_node().is_some_and(|call| {
            call.is(Kind::Send)
                && is_rspec(call.receiver())
                && self.roles.contains_key(call.method_name())
        })
    }

    #[must_use]
    pub fn is_example_group(&self, node: Node<'_>) -> bool {
        self.is_block_of(node, EXAMPLE_GROUPS)
    }

    #[must_use]
    pub fn is_spec_group(&self, node: Node<'_>) -> bool {
        self.is_block_of(node, SPEC_GROUPS)
    }

    #[must_use]
    pub fn is_example_group_with_body(&self, node: Node<'_>) -> bool {
        node.is(Kind::Block) && self.is_example_group(node) && node.body().is_some()
    }

    #[must_use]
    pub fn is_example(&self, node: Node<'_>) -> bool {
        self.is_own_block(node, EXAMPLES)
    }

    #[must_use]
    pub fn is_hook(&self, node: Node<'_>) -> bool {
        node.send_node()
            .is_some_and(|call| self.is_own_call(call, HOOKS))
    }

    #[must_use]
    pub fn is_let(&self, node: Node<'_>) -> bool {
        self.is_own_block(node, HELPERS)
            || (node.child_count() == 4
                && self.is_own_call(node, HELPERS)
                && node.has_block_argument())
    }

    #[must_use]
    pub fn is_include(&self, node: Node<'_>) -> bool {
        self.is_own_block(node, INCLUDES) || self.is_own_call(node, INCLUDES)
    }

    #[must_use]
    pub fn is_subject(&self, node: Node<'_>) -> bool {
        self.is_own_block(node, SUBJECTS)
    }

    #[must_use]
    pub fn is_scope_change(&self, node: Node<'_>) -> bool {
        node.is(Kind::Block)
            && (self.is_block_of(node, SPEC_GROUPS) || self.is_own_block(node, INCLUDES))
    }
}

#[must_use]
pub fn is_explicit_rspec(node: Node<'_>) -> bool {
    node.is_global_const("RSpec")
}

#[must_use]
pub fn is_rspec(receiver: Option<Node<'_>>) -> bool {
    receiver.is_none_or(is_explicit_rspec)
}

#[must_use]
pub fn is_hook_scope(node: Node<'_>) -> bool {
    node.is(Kind::Sym) && node.sym(0).is_some_and(|name| HOOK_SCOPES.contains(&name))
}
