use rustc_hash::{FxHashMap, FxHashSet};

use indexmap::{IndexMap, IndexSet};

use crate::ast::Node;
use crate::kind::Kind;

pub(crate) const BLOCKS: &[Kind] = &[Kind::Block, Kind::Numblock, Kind::Itblock];
const SCOPES: &[Kind] = &[
    Kind::Block,
    Kind::Numblock,
    Kind::Itblock,
    Kind::Class,
    Kind::Sclass,
    Kind::Defs,
    Kind::Module,
    Kind::Def,
];
pub(crate) const ARGUMENTS: &[Kind] = &[
    Kind::Arg,
    Kind::Optarg,
    Kind::Restarg,
    Kind::Kwarg,
    Kind::Kwoptarg,
    Kind::Kwrestarg,
    Kind::Blockarg,
    Kind::Shadowarg,
];
const OPERATOR_ASSIGNMENTS: &[Kind] = &[Kind::OrAsgn, Kind::AndAsgn, Kind::OpAsgn];
pub(crate) const RESERVED_WORDS: &[&str] = &[
    "__ENCODING__",
    "__FILE__",
    "__LINE__",
    "BEGIN",
    "END",
    "alias",
    "and",
    "begin",
    "break",
    "case",
    "class",
    "def",
    "do",
    "else",
    "elsif",
    "end",
    "ensure",
    "false",
    "for",
    "if",
    "in",
    "module",
    "next",
    "nil",
    "not",
    "or",
    "redo",
    "rescue",
    "retry",
    "return",
    "self",
    "super",
    "then",
    "true",
    "undef",
    "unless",
    "until",
    "when",
    "while",
    "yield",
];

#[derive(Clone, Copy, Debug)]
pub struct Branch<'a> {
    child: Node<'a>,
    control: Node<'a>,
}

impl PartialEq for Branch<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.child.same(other.child)
    }
}

impl<'a> Branch<'a> {
    fn of(target: Node<'a>, scope: &Scope<'a>) -> Option<Self> {
        for child in std::iter::once(target).chain(target.ancestors()) {
            let control = child.parent()?;
            if !scope.includes(child) {
                return None;
            }
            let index = child.sibling_index()?;
            let is_always_run = match control.kind() {
                Kind::If
                | Kind::While
                | Kind::Until
                | Kind::WhilePost
                | Kind::UntilPost
                | Kind::Case
                | Kind::CaseMatch
                | Kind::And
                | Kind::AndAsgn
                | Kind::Or
                | Kind::OrAsgn
                | Kind::OpAsgn => index == 0,
                Kind::For => index < 2,
                Kind::Rescue => false,
                Kind::Ensure => index + 1 == control.child_count(),
                _ => continue,
            };
            if !is_always_run {
                return Some(Self { child, control });
            }
        }
        None
    }

    fn may_run_incompletely(self) -> bool {
        self.control.is_any(&[Kind::Rescue, Kind::Ensure]) && self.child.sibling_index() == Some(0)
    }

    fn ancestors(self, scope: &Scope<'a>) -> impl Iterator<Item = Self> {
        std::iter::successors(Self::of(self.control, scope), |branch| {
            Self::of(branch.control, scope)
        })
    }

    fn is_exclusive_with(self, other: Self, scope: &Scope<'a>) -> bool {
        for branch in std::iter::once(self).chain(self.ancestors(scope)) {
            if branch.may_run_incompletely() {
                return false;
            }
            let shared = std::iter::once(other)
                .chain(other.ancestors(scope))
                .find(|ancestor| ancestor.control.same(branch.control));
            if let Some(shared) = shared {
                return !shared.child.same(branch.child);
            }
        }
        false
    }

    fn may_raise_into(self, reference: Node<'_>, scope: &Scope<'a>) -> bool {
        self.ancestors(scope).any(|ancestor| {
            ancestor.may_run_incompletely()
                && !covers(ancestor.child, reference)
                && (ancestor.control.is(Kind::Rescue) || covers(ancestor.control, reference))
        })
    }
}

fn covers(container: Node<'_>, node: Node<'_>) -> bool {
    container.same(node) || container.range().contains(node.range())
}

fn is_in_modifier_conditional(assignment: Node<'_>, reference: Node<'_>) -> bool {
    assignment
        .ancestors()
        .filter(|node| {
            node.is_any(&[Kind::If, Kind::While, Kind::Until]) && node.is_modifier_form()
        })
        .filter_map(|node| Some((node, node.condition()?)))
        .find(|(_, condition)| covers(*condition, assignment))
        .is_some_and(|(node, condition)| covers(node, reference) && !covers(condition, reference))
}

#[derive(Clone, Debug)]
pub struct Assignment<'a> {
    pub node: Node<'a>,
    pub references: Vec<Node<'a>>,
    pub is_reassigned: bool,
    branch: Option<Branch<'a>>,
}

impl<'a> Assignment<'a> {
    #[must_use]
    pub fn is_referenced(&self) -> bool {
        !self.references.is_empty()
    }

    #[must_use]
    pub fn is_used(&self, variable: &Variable<'a>) -> bool {
        self.is_referenced()
            || (!self.is_reassigned && variable.is_captured_by_block && variable.is_referenced())
    }

    #[must_use]
    pub fn is_regexp_named_capture(&self) -> bool {
        self.node.is(Kind::MatchWithLvasgn)
    }

    #[must_use]
    pub fn is_exception_assignment(&self) -> bool {
        self.node
            .parent()
            .is_some_and(|parent| parent.is(Kind::Resbody) && parent.node(1) == Some(self.node))
    }

    #[must_use]
    pub fn meta_assignment(&self) -> Option<Node<'a>> {
        let parent = self.node.parent()?;
        if parent.is_any(OPERATOR_ASSIGNMENTS) && self.node.sibling_index() == Some(0) {
            return Some(parent);
        }
        self.multiple_assignment()
            .or_else(|| (parent.is(Kind::Splat) || parent.is(Kind::For)).then_some(parent))
            .or_else(|| {
                parent
                    .parent()
                    .filter(|outer| parent.is(Kind::Mlhs) && outer.is(Kind::For))
            })
    }

    fn multiple_assignment(&self) -> Option<Node<'a>> {
        let parent = self.node.parent()?;
        let list = if parent.is(Kind::Splat) {
            parent.parent()?
        } else {
            parent
        };
        if !list.is(Kind::Mlhs) {
            return None;
        }
        let mut outer = parent.parent()?;
        while outer.is(Kind::Mlhs) {
            outer = outer.parent()?;
        }
        outer.is(Kind::Masgn).then_some(outer)
    }

    #[must_use]
    pub fn is_operator_assignment(&self) -> bool {
        self.is_meta(OPERATOR_ASSIGNMENTS)
    }

    #[must_use]
    pub fn is_multiple_assignment(&self) -> bool {
        self.is_meta(&[Kind::Masgn])
    }

    #[must_use]
    pub fn is_rest_assignment(&self) -> bool {
        self.is_meta(&[Kind::Splat])
    }

    #[must_use]
    pub fn is_for_assignment(&self) -> bool {
        self.is_meta(&[Kind::For])
    }

    fn is_meta(&self, kinds: &[Kind]) -> bool {
        self.meta_assignment()
            .is_some_and(|node| node.is_any(kinds))
    }
}

#[derive(Clone, Debug)]
pub struct Variable<'a> {
    pub name: &'a str,
    pub declaration: Node<'a>,
    pub scope: usize,
    pub assignments: Vec<Assignment<'a>>,
    pub references: Vec<Node<'a>>,
    pub is_captured_by_block: bool,
    pub shadowed: Option<usize>,
}

impl Variable<'_> {
    #[must_use]
    pub fn is_referenced(&self) -> bool {
        !self.references.is_empty()
    }

    #[must_use]
    pub fn is_used(&self) -> bool {
        self.is_captured_by_block || self.is_referenced()
    }

    #[must_use]
    pub fn should_be_unused(&self) -> bool {
        self.name.starts_with('_')
    }

    #[must_use]
    pub fn is_argument(&self) -> bool {
        self.declaration.is_any(ARGUMENTS)
    }

    #[must_use]
    pub fn is_keyword_argument(&self) -> bool {
        self.declaration.is_any(&[Kind::Kwarg, Kind::Kwoptarg])
    }

    #[must_use]
    pub fn is_explicit_block_local(&self) -> bool {
        self.declaration.is(Kind::Shadowarg)
    }
}

#[derive(Clone, Debug)]
pub struct Scope<'a> {
    pub node: Node<'a>,
    pub is_naked_top_level: bool,
    pub variables: IndexMap<&'a str, usize>,
}

fn is_outer_child(node: Node<'_>) -> bool {
    let (Some(parent), Some(index)) = (node.parent(), node.sibling_index()) else {
        return false;
    };
    match parent.kind() {
        Kind::Defs | Kind::Module | Kind::Sclass | Kind::Block => index == 0,
        Kind::Class => index < 2,
        _ => false,
    }
}

impl<'a> Scope<'a> {
    #[must_use]
    pub fn body(&self) -> Option<Node<'a>> {
        if self.is_naked_top_level {
            return Some(self.node);
        }
        self.node.node(match self.node.kind() {
            Kind::Module | Kind::Sclass => 1,
            Kind::Defs => 3,
            _ => 2,
        })
    }

    #[must_use]
    pub fn includes(&self, target: Node<'a>) -> bool {
        if target.same(self.node) {
            return self.is_naked_top_level;
        }
        let Some(parent) = target.parent() else {
            return false;
        };
        if parent.same(self.node) {
            return !is_outer_child(target);
        }
        (!parent.is_any(SCOPES) || is_outer_child(target))
            && !self.node.ancestors().any(|node| node.same(target))
    }

    #[must_use]
    pub fn nodes(&self) -> Vec<Node<'a>> {
        let mut out = Vec::new();
        if self.is_naked_top_level {
            out.push(self.node);
        }
        self.scan(self.node, &mut out);
        out
    }

    fn scan(&self, node: Node<'a>, out: &mut Vec<Node<'a>>) {
        for child in node.child_nodes() {
            if self.includes(child) {
                out.push(child);
                self.scan(child, out);
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct Variables<'a> {
    pub scopes: Vec<Scope<'a>>,
    pub all: Vec<Variable<'a>>,
    pub left: Vec<usize>,
    stack: Vec<usize>,
    scanned: FxHashSet<u32>,
    assigned: FxHashMap<(usize, Node<'a>), Vec<usize>>,
}

impl<'a> Variables<'a> {
    #[must_use]
    pub fn new(root: Option<Node<'a>>) -> Self {
        let mut variables = Self::default();
        if let Some(root) = root {
            variables.push(root);
            variables.process(root);
            variables.pop();
        }
        variables
    }

    pub fn of_scope(&self, scope: usize) -> impl Iterator<Item = &Variable<'a>> {
        self.scopes[scope]
            .variables
            .values()
            .map(|&index| &self.all[index])
    }

    #[must_use]
    pub fn is_method_argument(&self, variable: &Variable<'a>) -> bool {
        variable.is_argument() && self.scopes[variable.scope].node.is_any_def()
    }

    #[must_use]
    pub fn is_block_argument(&self, variable: &Variable<'a>) -> bool {
        variable.is_argument() && self.scopes[variable.scope].node.is(Kind::Block)
    }

    fn push(&mut self, node: Node<'a>) {
        self.stack.push(self.scopes.len());
        self.scopes.push(Scope {
            node,
            is_naked_top_level: !node.is_any(SCOPES),
            variables: IndexMap::new(),
        });
    }

    fn pop(&mut self) {
        self.left.extend(self.stack.pop());
    }

    fn visible_scopes(&self) -> impl Iterator<Item = usize> {
        let mut open = true;
        self.stack.iter().rev().copied().take_while(move |&scope| {
            let is_visible = open;
            open = self.scopes[scope].node.is_any(BLOCKS);
            is_visible
        })
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.visible_scopes()
            .find_map(|scope| self.scopes[scope].variables.get(name).copied())
    }

    fn accessible(&self) -> Vec<usize> {
        self.visible_scopes()
            .flat_map(|scope| self.scopes[scope].variables.values().copied())
            .collect()
    }

    fn declare(&mut self, name: &'a str, declaration: Node<'a>) {
        let Some(&scope) = self.stack.last() else {
            return;
        };
        let shadowed = self.find(name);
        self.scopes[scope].variables.insert(name, self.all.len());
        self.all.push(Variable {
            name,
            declaration,
            scope,
            assignments: Vec::new(),
            references: Vec::new(),
            is_captured_by_block: false,
            shadowed,
        });
    }

    fn declare_new(&mut self, name: &'a str, node: Node<'a>) {
        if self.find(name).is_none() {
            self.declare(name, node);
        }
    }

    fn mark_captured(&mut self, index: usize) {
        if let Some(&scope) = self.stack.last()
            && self.scopes[scope].node.is_any(BLOCKS)
            && self.all[index].scope != scope
        {
            self.all[index].is_captured_by_block = true;
        }
    }

    fn assign(&mut self, name: &str, node: Node<'a>) {
        let Some(index) = self.find(name) else {
            return;
        };
        self.mark_captured(index);
        let variable = &mut self.all[index];
        let branch = Branch::of(node, &self.scopes[variable.scope]);
        if let Some(last) = variable.assignments.last_mut()
            && !variable.is_captured_by_block
            && last.branch == branch
            && !last.is_referenced()
        {
            last.is_reassigned = true;
        }
        let equal = self.assigned.entry((index, node)).or_default();
        equal.push(variable.assignments.len());
        variable.assignments.push(Assignment {
            node,
            references: Vec::new(),
            is_reassigned: false,
            branch,
        });
    }

    fn reference(&mut self, name: &str, node: Node<'a>) {
        if let Some(index) = self.find(name) {
            self.mark_captured(index);
            self.reference_at(index, node);
        }
    }

    fn reference_at(&mut self, index: usize, node: Node<'a>) {
        let variable = &mut self.all[index];
        let scope = &self.scopes[variable.scope];
        variable.references.push(node);
        let reference = Branch::of(node, scope);
        let mut consumed: FxHashSet<u32> = FxHashSet::default();
        for assignment in variable.assignments.iter_mut().rev() {
            let branch = assignment.branch;
            if branch.is_some_and(|branch| consumed.contains(&branch.child.id())) {
                continue;
            }
            let is_exclusive = branch
                .zip(reference)
                .is_some_and(|(branch, reference)| branch.is_exclusive_with(reference, scope));
            if !is_exclusive {
                assignment.references.push(node);
            }
            if is_in_modifier_conditional(assignment.node, node) {
                continue;
            }
            let Some(branch) = branch.filter(|_| branch != reference) else {
                break;
            };
            if !branch.may_run_incompletely() && !branch.may_raise_into(node, scope) {
                consumed.insert(branch.child.id());
            }
        }
    }

    fn process_children(&mut self, node: Node<'a>) {
        for child in node.child_nodes() {
            if !self.scanned.contains(&child.id()) {
                self.process(child);
            }
        }
    }

    fn process(&mut self, node: Node<'a>) {
        let kind = node.kind();
        match kind {
            Kind::Lvasgn => {
                let name = node.sym(0).unwrap_or_default();
                self.declare_new(name, node);
                self.process_children(node);
                self.assign(name, node);
            }
            Kind::MatchWithLvasgn => self.process_named_captures(node),
            Kind::MatchVar => self.declare_new(node.sym(0).unwrap_or_default(), node),
            Kind::Masgn => {
                for index in [1, 0] {
                    if let Some(child) = node.node(index) {
                        self.process(child);
                    }
                }
            }
            Kind::Lvar => self.reference(node.sym(0).unwrap_or_default(), node),
            Kind::Rescue => {
                let has_retry = node
                    .child_nodes()
                    .filter(|child| child.is(Kind::Resbody))
                    .any(|child| child.descendants().any(|n| n.is(Kind::Retry)));
                self.process_children(node);
                if has_retry {
                    self.mark_loop(node);
                }
            }
            Kind::Zsuper => {
                for index in self.accessible() {
                    if self.is_method_argument(&self.all[index]) {
                        self.reference_at(index, node);
                    }
                }
            }
            Kind::Send => {
                let has_argument = node.node(2).is_some_and(|n| n.child_count() > 0);
                if node.is_method("binding") && !has_argument {
                    for index in self.accessible() {
                        self.reference_at(index, node);
                    }
                }
                self.process_children(node);
            }
            Kind::WhilePost | Kind::UntilPost | Kind::For | Kind::While | Kind::Until => {
                let order: &[usize] = match kind {
                    Kind::WhilePost | Kind::UntilPost | Kind::For => &[1, 0, 2],
                    _ => &[0, 1],
                };
                for &index in order {
                    if let Some(child) = node.node(index) {
                        self.process(child);
                    }
                }
                self.mark_loop(node);
            }
            _ if node.is_any(ARGUMENTS) => {
                if let Some(name) = node.sym(0) {
                    self.declare(name, node);
                }
                self.process_children(node);
            }
            _ if node.is_any(OPERATOR_ASSIGNMENTS) => self.process_operator_assignment(node),
            _ if node.is_any(SCOPES) => self.process_scope(node),
            _ => self.process_children(node),
        }
    }

    fn process_named_captures(&mut self, node: Node<'a>) {
        let names = node.node(0).map(capture_names).unwrap_or_default();
        for name in &names {
            self.declare_new(name, node);
        }
        for index in [1, 0] {
            if let Some(child) = node.node(index) {
                self.process(child);
            }
        }
        for name in names {
            self.assign(name, node);
        }
    }

    fn process_operator_assignment(&mut self, node: Node<'a>) {
        let Some(target) = node.lhs().filter(|lhs| lhs.is(Kind::Lvasgn)) else {
            self.process_children(node);
            return;
        };
        let name = target.sym(0).unwrap_or_default();
        self.declare_new(name, target);
        self.reference(name, node);
        if let Some(rhs) = node.rhs() {
            self.process(rhs);
        }
        self.assign(name, target);
    }

    fn process_scope(&mut self, node: Node<'a>) {
        let outer = match node.kind() {
            Kind::Def => 0,
            Kind::Class => 2,
            _ => 1,
        };
        for child in (0..outer).filter_map(|index| node.node(index)) {
            self.process(child);
            self.scanned.insert(child.id());
        }
        self.push(node);
        self.process_children(node);
        self.pop();
    }

    fn mark_loop(&mut self, node: Node<'a>) {
        let mut names = IndexSet::new();
        let mut assigned: FxHashMap<&str, FxHashSet<Node<'a>>> = FxHashMap::default();
        for inner in node.descendants() {
            match inner.kind() {
                Kind::Lvar => names.extend(inner.sym(0)),
                Kind::Lvasgn => {
                    let name = inner.sym(0).unwrap_or_default();
                    assigned.entry(name).or_default().insert(inner);
                }
                Kind::OrAsgn | Kind::AndAsgn | Kind::OpAsgn => {
                    let target = inner.lhs().filter(|lhs| lhs.is(Kind::Lvasgn));
                    names.extend(target.and_then(|lhs| lhs.sym(0)));
                }
                _ => {}
            }
        }
        for name in names {
            let Some(index) = self.find(name) else {
                continue;
            };
            let mut positions: Vec<usize> = assigned
                .get(name)
                .into_iter()
                .flatten()
                .filter_map(|&node| self.assigned.get(&(index, node)))
                .flatten()
                .copied()
                .collect();
            positions.sort_unstable();
            let assignments = &mut self.all[index].assignments;
            for &position in &positions {
                let assignment = &mut assignments[position];
                let branches = [Kind::If, Kind::Case, Kind::CaseMatch, Kind::Rescue];
                if assignment.node.ancestors().any(|n| n.is_any(&branches)) {
                    assignment.references.push(node);
                }
            }
            if let Some(&last) = positions.last() {
                assignments[last].references.push(node);
            }
        }
    }
}

#[must_use]
pub fn capture_names<'a>(regexp: Node<'a>) -> Vec<&'a str> {
    let mut names = Vec::new();
    for text in regexp.child_nodes().filter_map(|part| part.child(0).str()) {
        let mut rest = text;
        while let Some(at) = rest.find(['\\', '(']) {
            let is_escape = rest[at..].starts_with('\\');
            rest = &rest[at + 1..];
            if is_escape {
                let mut chars = rest.chars();
                chars.next();
                rest = chars.as_str();
                continue;
            }
            let Some((name, after)) = rest
                .strip_prefix("?<")
                .or_else(|| rest.strip_prefix("?'"))
                .and_then(|named| named.split_once(['>', '\'']))
            else {
                continue;
            };
            if is_local_variable_name(name) && !names.contains(&name) {
                names.push(name);
                rest = after;
            }
        }
    }
    names
}

#[must_use]
pub fn is_local_variable_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c == '_' || c.is_ascii_lowercase() || (!c.is_ascii() && !c.is_uppercase()))
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric() || !c.is_ascii())
        && !RESERVED_WORDS.contains(&name)
}
