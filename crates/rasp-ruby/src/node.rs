use crate::ast::{Child, Descendants, LocKey, Node};
use crate::kind::Kind;
use crate::source::{Range, RubyStr};

pub const COMPARISON_OPERATORS: &[&str] = &["==", "===", "!=", "<=", ">=", ">", "<"];

pub const OPERATOR_METHODS: &[&str] = &[
    "|", "^", "&", "<=>", "==", "===", "=~", ">", ">=", "<", "<=", "<<", ">>", "+", "-", "*", "/",
    "%", "**", "~", "+@", "-@", "!@", "~@", "[]", "[]=", "!", "!=", "!~", "`",
];

const ENUMERATOR_METHODS: &[&str] = &[
    "collect",
    "collect_concat",
    "detect",
    "downto",
    "each",
    "find",
    "find_all",
    "find_index",
    "inject",
    "loop",
    "map!",
    "map",
    "reduce",
    "reject",
    "reject!",
    "reverse_each",
    "select",
    "select!",
    "times",
    "upto",
];

const KEYWORD_KINDS: &[Kind] = &[
    Kind::Alias,
    Kind::And,
    Kind::Break,
    Kind::Case,
    Kind::Class,
    Kind::Def,
    Kind::Defs,
    Kind::Defined,
    Kind::Kwbegin,
    Kind::Ensure,
    Kind::For,
    Kind::If,
    Kind::Module,
    Kind::Next,
    Kind::Not,
    Kind::Or,
    Kind::Postexe,
    Kind::Redo,
    Kind::Rescue,
    Kind::Retry,
    Kind::Return,
    Kind::Self_,
    Kind::Super,
    Kind::Zsuper,
    Kind::Undef,
    Kind::Until,
    Kind::When,
    Kind::While,
    Kind::Yield,
];

const ACCESS_MODIFIERS: &[&str] = &["public", "protected", "private", "module_function"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
}

fn signed(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

impl<'a> Node<'a> {
    fn unwrap_begin(self) -> Vec<Node<'a>> {
        match self.node(0) {
            Some(first) if first.is(Kind::Begin) => first.child_nodes().collect(),
            _ => self.child_nodes().collect(),
        }
    }

    #[must_use]
    pub fn is_call(self) -> bool {
        self.kind().is_call()
    }
    #[must_use]
    pub fn is_any_block(self) -> bool {
        self.kind().is_any_block()
    }
    #[must_use]
    pub fn is_any_def(self) -> bool {
        self.kind().is_any_def()
    }
    #[must_use]
    pub fn is_any_str(self) -> bool {
        self.kind().is_any_str()
    }

    #[must_use]
    pub fn is_dispatch(self) -> bool {
        matches!(
            self.kind(),
            Kind::Send | Kind::Csend | Kind::Super | Kind::Zsuper | Kind::Yield | Kind::Defined
        )
    }

    #[must_use]
    pub fn receiver(self) -> Option<Node<'a>> {
        match self.kind() {
            Kind::Send | Kind::Csend | Kind::Defs => self.node(0),
            Kind::Block | Kind::Numblock | Kind::Itblock => {
                self.send_node().filter(|n| n.is_call())?.node(0)
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn method_name(self) -> &'a str {
        match self.kind() {
            Kind::Send | Kind::Csend | Kind::Defs => self.sym(1).unwrap_or_default(),
            Kind::Def => self.sym(0).unwrap_or_default(),
            Kind::Super | Kind::Zsuper => "super",
            Kind::Yield => "yield",
            Kind::Defined => "defined?",
            Kind::Block | Kind::Numblock | Kind::Itblock => {
                self.send_node().map_or("", Node::method_name)
            }
            _ => "",
        }
    }

    #[must_use]
    pub fn is_method(self, name: &str) -> bool {
        self.method_name() == name
    }

    #[must_use]
    pub fn is_method_in(self, names: &[&str]) -> bool {
        names.contains(&self.method_name())
    }

    #[must_use]
    pub fn arguments(self) -> Vec<Node<'a>> {
        match self.kind() {
            Kind::Send | Kind::Csend => self.child_nodes_from(2),
            Kind::Super | Kind::Zsuper | Kind::Yield | Kind::Defined => {
                self.child_nodes().collect()
            }
            Kind::Return | Kind::Break | Kind::Next => self.unwrap_begin(),
            Kind::Block | Kind::Def | Kind::Defs => match self.args_node() {
                Some(args) if args.is(Kind::ForwardArgs) => vec![args],
                Some(args) => args.child_nodes().collect(),
                None => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    fn child_nodes_from(self, index: usize) -> Vec<Node<'a>> {
        self.children()
            .skip(index)
            .filter_map(Child::node)
            .collect()
    }

    #[must_use]
    pub fn args_node(self) -> Option<Node<'a>> {
        match self.kind() {
            Kind::Block | Kind::Def => self.node(1),
            Kind::Defs => self.node(2),
            _ => None,
        }
    }

    #[must_use]
    pub fn argument_list(self) -> Vec<Node<'a>> {
        let args = if self.is(Kind::Args) {
            Some(self)
        } else {
            self.args_node()
        };
        args.map_or_else(Vec::new, |args| {
            args.descendants()
                .filter(|node| node.kind().is_argument())
                .collect()
        })
    }

    #[must_use]
    pub fn first_argument(self) -> Option<Node<'a>> {
        match self.kind() {
            Kind::Send | Kind::Csend => self.node(2),
            _ => self.arguments().first().copied(),
        }
    }

    #[must_use]
    pub fn last_argument(self) -> Option<Node<'a>> {
        match self.kind() {
            Kind::Send | Kind::Csend if self.child_count() > 2 => self.last_child().node(),
            _ => self.arguments().last().copied(),
        }
    }

    #[must_use]
    pub fn has_arguments(self) -> bool {
        match self.kind() {
            Kind::Send | Kind::Csend => self.child_count() > 2,
            _ => !self.arguments().is_empty(),
        }
    }

    #[must_use]
    pub fn is_parenthesized(self) -> bool {
        self.loc_is(LocKey::End, ")")
    }

    #[must_use]
    pub fn is_parenthesized_call(self) -> bool {
        self.loc_is(LocKey::Begin, "(")
    }

    #[must_use]
    pub fn has_splat_argument(self) -> bool {
        self.arguments()
            .iter()
            .any(|arg| arg.is_any(&[Kind::Splat, Kind::Restarg]))
    }

    #[must_use]
    pub fn has_block_argument(self) -> bool {
        self.last_argument()
            .is_some_and(|arg| arg.is_any(&[Kind::BlockPass, Kind::Blockarg]))
    }

    #[must_use]
    pub fn selector(self) -> Option<Range<'a>> {
        self.loc_keyword().or_else(|| self.loc_selector())
    }

    #[must_use]
    pub fn send_node(self) -> Option<Node<'a>> {
        self.is_any_block().then(|| self.node(0)).flatten()
    }

    #[must_use]
    pub fn block_node(self) -> Option<Node<'a>> {
        self.parent().filter(|_| self.is_block_literal())
    }

    #[must_use]
    pub fn is_block_literal(self) -> bool {
        self.parent()
            .is_some_and(|p| p.is_any_block() && p.send_node().is_some_and(|s| s.same(self)))
    }

    #[must_use]
    pub fn in_macro_scope(self) -> bool {
        let Some(parent) = self.parent() else {
            return true;
        };
        match parent.kind() {
            Kind::Sclass | Kind::Class | Kind::Module => return true,
            _ if parent.is_class_constructor() => return true,
            Kind::Kwbegin | Kind::Begin | Kind::Block | Kind::Numblock | Kind::Itblock => {}
            Kind::If if self.sibling_index() != Some(0) => {}
            _ => return false,
        }
        parent.in_macro_scope()
    }

    #[must_use]
    pub fn is_macro(self) -> bool {
        self.is_dispatch() && self.receiver().is_none() && self.in_macro_scope()
    }

    #[must_use]
    pub fn is_bare_access_modifier_declaration(self) -> bool {
        self.is(Kind::Send)
            && self.child_count() == 2
            && self.receiver().is_none()
            && self.is_method_in(ACCESS_MODIFIERS)
    }

    #[must_use]
    pub fn is_non_bare_access_modifier_declaration(self) -> bool {
        self.is(Kind::Send)
            && self.child_count() > 2
            && self.receiver().is_none()
            && self.is_method_in(ACCESS_MODIFIERS)
    }

    #[must_use]
    pub fn is_bare_access_modifier(self) -> bool {
        self.is_bare_access_modifier_declaration() && self.is_macro()
    }

    #[must_use]
    pub fn is_non_bare_access_modifier(self) -> bool {
        self.is_non_bare_access_modifier_declaration() && self.is_macro()
    }

    #[must_use]
    pub fn is_access_modifier(self) -> bool {
        self.is_bare_access_modifier() || self.is_non_bare_access_modifier()
    }

    #[must_use]
    pub fn is_special_modifier(self) -> bool {
        self.is_bare_access_modifier() && ["private", "protected"].contains(&self.source())
    }

    #[must_use]
    pub fn is_command(self, name: &str) -> bool {
        self.receiver().is_none() && self.is_method(name)
    }

    #[must_use]
    pub fn is_command_call(self) -> bool {
        self.has_arguments()
            && !self.is_parenthesized()
            && !self.is_operator_method()
            && !self.is_setter_method()
    }

    #[must_use]
    pub fn is_setter_method(self) -> bool {
        self.loc_operator().is_some()
    }

    #[must_use]
    pub fn is_dot(self) -> bool {
        self.loc_is(LocKey::Dot, ".")
    }
    #[must_use]
    pub fn is_double_colon(self) -> bool {
        self.loc_is(LocKey::Dot, "::")
    }
    #[must_use]
    pub fn is_safe_navigation(self) -> bool {
        self.loc_is(LocKey::Dot, "&.")
    }
    #[must_use]
    pub fn is_self_receiver(self) -> bool {
        self.receiver().is_some_and(|r| r.is(Kind::Self_))
    }
    #[must_use]
    pub fn is_const_receiver(self) -> bool {
        self.receiver().is_some_and(|r| r.is(Kind::Const))
    }
    #[must_use]
    pub fn is_implicit_call(self) -> bool {
        self.is_method("call") && self.selector().is_none()
    }
    #[must_use]
    pub fn is_arithmetic_operation(self) -> bool {
        self.is_method_in(&["+", "-", "*", "/", "%", "**"])
    }

    #[must_use]
    pub fn def_modifier(self) -> Option<Node<'a>> {
        if !self.is(Kind::Send) || self.receiver().is_some() {
            return None;
        }
        let arg = self.node(2)?;
        if arg.is_any_def() {
            Some(arg)
        } else {
            arg.def_modifier()
        }
    }

    #[must_use]
    pub fn is_adjacent_def_modifier(self) -> bool {
        self.is(Kind::Send)
            && self.child_count() == 3
            && self.receiver().is_none()
            && self.node(2).is_some_and(Node::is_any_def)
    }

    #[must_use]
    pub fn is_lambda_literal(self) -> bool {
        self.source() == "->" && self.is_block_literal()
    }

    #[must_use]
    pub fn is_lambda(self) -> bool {
        match self.send_node() {
            Some(send) => send.is_method("lambda"),
            None => self.is_dispatch() && self.is_block_literal() && self.is_command("lambda"),
        }
    }

    #[must_use]
    pub fn is_proc(self) -> bool {
        let new_proc = |node: Node<'a>| {
            node.is(Kind::Send)
                && node.child_count() == 2
                && node.is_method("new")
                && node.receiver().is_some_and(|r| r.is_global_const("Proc"))
        };
        match self.kind() {
            Kind::Send => new_proc(self),
            Kind::Block => self.send_node().is_some_and(|s| {
                new_proc(s) || (s.is(Kind::Send) && s.child_count() == 2 && s.is_command("proc"))
            }),
            _ => false,
        }
    }

    #[must_use]
    pub fn is_lambda_or_proc(self) -> bool {
        self.is_lambda() || self.is_proc()
    }

    #[must_use]
    pub fn is_unary_operation(self) -> bool {
        self.is_operator_method()
            && self
                .selector()
                .is_some_and(|s| s.begin_pos() == self.begin_pos())
    }

    #[must_use]
    pub fn is_binary_operation(self) -> bool {
        self.is_operator_method()
            && self
                .selector()
                .is_some_and(|s| s.begin_pos() != self.begin_pos())
    }

    #[must_use]
    pub fn is_operator_method(self) -> bool {
        self.is_method_in(OPERATOR_METHODS)
    }
    #[must_use]
    pub fn is_comparison_method(self) -> bool {
        self.is_method_in(COMPARISON_OPERATORS)
    }
    #[must_use]
    pub fn is_assignment_method(self) -> bool {
        !self.is_comparison_method() && self.method_name().ends_with('=')
    }
    #[must_use]
    pub fn is_enumerator_method(self) -> bool {
        self.is_method_in(ENUMERATOR_METHODS) || self.method_name().starts_with("each_")
    }
    #[must_use]
    pub fn is_predicate_method(self) -> bool {
        self.method_name().ends_with('?')
    }
    #[must_use]
    pub fn is_bang_method(self) -> bool {
        self.method_name().ends_with('!')
    }
    #[must_use]
    pub fn is_camel_case_method(self) -> bool {
        self.method_name()
            .starts_with(|c: char| c.is_ascii_uppercase())
    }
    #[must_use]
    pub fn is_negation_method(self) -> bool {
        self.receiver().is_some() && self.is_method("!")
    }
    #[must_use]
    pub fn is_prefix_not(self) -> bool {
        self.is_negation_method() && self.loc_is(LocKey::Selector, "not")
    }
    #[must_use]
    pub fn is_prefix_bang(self) -> bool {
        self.is_negation_method() && self.loc_is(LocKey::Selector, "!")
    }

    #[must_use]
    pub fn is_chained(self) -> bool {
        self.parent()
            .is_some_and(|p| p.is_call() && p.receiver().is_some_and(|r| r.same(self)))
    }

    #[must_use]
    pub fn is_argument(self) -> bool {
        self.parent()
            .is_some_and(|p| p.is(Kind::Send) && self.sibling_index().is_some_and(|i| i >= 2))
    }

    #[must_use]
    pub fn first_part_of_call_chain(self) -> Option<Node<'a>> {
        let mut node = Some(self);
        while let Some(current) = node {
            node = if current.is_call() {
                current.receiver()
            } else if current.is_any_block() {
                current.send_node()
            } else {
                return node;
            };
        }
        node
    }

    #[must_use]
    pub fn body(self) -> Option<Node<'a>> {
        match self.kind() {
            Kind::Block
            | Kind::Numblock
            | Kind::Itblock
            | Kind::Class
            | Kind::Def
            | Kind::Defs
            | Kind::When
            | Kind::InPattern
            | Kind::For
            | Kind::Resbody => self.last_child().node(),
            Kind::Module
            | Kind::Sclass
            | Kind::While
            | Kind::Until
            | Kind::WhilePost
            | Kind::UntilPost => self.node(1),
            Kind::If => self.if_branch(),
            Kind::Rescue => self.node(0),
            Kind::Kwbegin => {
                if let Some(rescue) = self.rescue_node() {
                    rescue.body()
                } else if let Some(ensure) = self.ensure_node() {
                    ensure.node(0)
                } else {
                    match self.child_count() {
                        0 => None,
                        1 => self.node(0),
                        _ => Some(self),
                    }
                }
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn ensure_node(self) -> Option<Node<'a>> {
        self.node(0).filter(|n| n.is(Kind::Ensure))
    }

    #[must_use]
    pub fn rescue_node(self) -> Option<Node<'a>> {
        self.node(0).and_then(|first| {
            if first.is(Kind::Ensure) && self.is(Kind::Kwbegin) {
                first.node(0).filter(|n| n.is(Kind::Rescue))
            } else {
                Some(first).filter(|n| n.is(Kind::Rescue))
            }
        })
    }

    #[must_use]
    pub fn is_endless(self) -> bool {
        self.loc_end().is_none()
    }

    #[must_use]
    pub fn is_argument_forwarding(self) -> bool {
        self.arguments()
            .iter()
            .any(|arg| arg.is_any(&[Kind::ForwardArgs, Kind::ForwardArg]))
    }

    #[must_use]
    pub fn is_void_context(self) -> bool {
        match self.kind() {
            Kind::Def => self.is_method("initialize") || self.is_assignment_method(),
            Kind::Defs => self.is_assignment_method(),
            Kind::Block | Kind::Numblock | Kind::Itblock => self.is_method_in(&["each", "tap"]),
            Kind::For | Kind::Ensure => true,
            _ => false,
        }
    }

    #[must_use]
    pub fn is_braces(self) -> bool {
        self.loc_is(LocKey::End, "}")
    }

    #[must_use]
    pub fn is_keywords(self) -> bool {
        self.loc_is(LocKey::End, "end")
    }

    #[must_use]
    pub fn is_square_brackets(self) -> bool {
        self.loc_is(LocKey::Begin, "[")
    }

    #[must_use]
    pub fn is_percent_literal(self) -> bool {
        self.loc_begin()
            .is_some_and(|b| b.source().starts_with('%'))
    }

    #[must_use]
    pub fn is_percent_literal_of(self, letters: &str) -> bool {
        self.loc_begin().is_some_and(|b| {
            let mut chars = b.source().chars();
            chars.next() == Some('%') && chars.next().is_some_and(|c| letters.contains(c))
        })
    }

    #[must_use]
    pub fn is_bracketed(self) -> bool {
        self.is_square_brackets() || self.is_percent_literal()
    }

    #[must_use]
    pub fn is_heredoc(self) -> bool {
        self.loc(LocKey::HeredocBody).is_some()
    }
    #[must_use]
    pub fn is_single_quoted(self) -> bool {
        self.loc_is(LocKey::Begin, "'")
    }
    #[must_use]
    pub fn is_double_quoted(self) -> bool {
        self.loc_is(LocKey::Begin, "\"")
    }
    #[must_use]
    pub fn is_character_literal(self) -> bool {
        self.loc_is(LocKey::Begin, "?")
    }

    #[must_use]
    pub fn str_value(self) -> Option<&'a str> {
        self.child(0).str()
    }

    #[must_use]
    pub fn dstr_value(self) -> Option<String> {
        self.child_nodes()
            .map(|child| match child.kind() {
                Kind::Str => child.str_value().map(str::to_owned),
                Kind::Dstr => child.dstr_value(),
                _ => Some(child.source().to_owned()),
            })
            .collect()
    }

    #[must_use]
    pub fn condition(self) -> Option<Node<'a>> {
        self.node(0)
    }

    #[must_use]
    pub fn is_ternary(self) -> bool {
        self.loc(LocKey::Question).is_some()
    }

    #[must_use]
    pub fn keyword(self) -> &'a str {
        match self.kind() {
            Kind::While | Kind::WhilePost => "while",
            Kind::Until | Kind::UntilPost => "until",
            Kind::Case | Kind::CaseMatch => "case",
            Kind::For => "for",
            _ if self.is_ternary() => "",
            _ => self.loc_keyword().map_or("", Range::source),
        }
    }

    #[must_use]
    pub fn is_if(self) -> bool {
        self.is(Kind::If) && self.keyword() == "if"
    }
    #[must_use]
    pub fn is_unless(self) -> bool {
        self.is(Kind::If) && self.keyword() == "unless"
    }
    #[must_use]
    pub fn is_elsif(self) -> bool {
        self.is(Kind::If) && self.keyword() == "elsif"
    }
    #[must_use]
    pub fn is_then(self) -> bool {
        self.loc_is(LocKey::Begin, "then")
    }
    #[must_use]
    pub fn is_do(self) -> bool {
        self.loc_is(LocKey::Begin, "do")
    }
    #[must_use]
    pub fn has_else(self) -> bool {
        self.loc_else().is_some()
    }

    #[must_use]
    pub fn inverse_keyword(self) -> &'static str {
        match self.keyword() {
            "if" => "unless",
            "unless" => "if",
            "while" => "until",
            "until" => "while",
            _ => "",
        }
    }

    #[must_use]
    pub fn is_modifier_form(self) -> bool {
        match self.kind() {
            Kind::If => (self.is_if() || self.is_unless()) && self.loc_end().is_none(),
            Kind::While | Kind::Until | Kind::WhilePost | Kind::UntilPost => {
                self.loc_end().is_none()
            }
            _ => false,
        }
    }

    #[must_use]
    pub fn if_branch(self) -> Option<Node<'a>> {
        self.node(if self.is_unless() { 2 } else { 1 })
    }

    #[must_use]
    pub fn else_branch(self) -> Option<Node<'a>> {
        match self.kind() {
            Kind::If => self.node(if self.is_unless() { 1 } else { 2 }),
            _ => self.last_child().node(),
        }
    }

    #[must_use]
    pub fn is_elsif_conditional(self) -> bool {
        self.else_branch().is_some_and(Node::is_elsif)
    }

    #[must_use]
    pub fn is_nested_conditional(self) -> bool {
        [self.if_branch(), self.else_branch()]
            .into_iter()
            .flatten()
            .any(|branch| branch.each_node().any(|n| n.is(Kind::If) && !n.is_elsif()))
    }

    #[must_use]
    pub fn branches(self) -> Vec<Option<Node<'a>>> {
        match self.kind() {
            Kind::If => {
                let mut out = vec![self.if_branch()];
                if self.is_ternary() {
                    out.push(self.else_branch());
                } else if self.has_else() {
                    match self.else_branch() {
                        Some(branch) if branch.is_elsif() => out.extend(branch.branches()),
                        branch => out.push(branch),
                    }
                }
                out
            }
            Kind::Case | Kind::CaseMatch | Kind::Rescue => {
                let mut out: Vec<_> = self.middle_branches().into_iter().map(Node::body).collect();
                if self.has_else() {
                    out.push(self.else_branch().filter(|n| !n.is(Kind::EmptyElse)));
                }
                out
            }
            _ => Vec::new(),
        }
    }

    fn middle_branches(self) -> Vec<Node<'a>> {
        let count = self.child_count();
        self.children()
            .take(count.saturating_sub(1))
            .skip(1)
            .filter_map(Child::node)
            .collect()
    }

    #[must_use]
    pub fn when_branches(self) -> Vec<Node<'a>> {
        self.middle_branches()
    }
    #[must_use]
    pub fn in_pattern_branches(self) -> Vec<Node<'a>> {
        self.middle_branches()
    }
    #[must_use]
    pub fn resbody_branches(self) -> Vec<Node<'a>> {
        self.middle_branches()
    }

    #[must_use]
    pub fn conditions(self) -> Vec<Node<'a>> {
        match self.kind() {
            Kind::When => self
                .children()
                .take(self.child_count().saturating_sub(1))
                .filter_map(Child::node)
                .collect(),
            Kind::And | Kind::Or => {
                let mut out = Vec::new();
                for side in self.child_nodes() {
                    let side = if side.is(Kind::Begin) {
                        side.node(0)
                    } else {
                        Some(side)
                    };
                    if let Some(side) = side {
                        if side.kind().is_operator_keyword() {
                            out.extend(side.conditions());
                        } else {
                            out.push(side);
                        }
                    }
                }
                out
            }
            _ => Vec::new(),
        }
    }

    #[must_use]
    pub fn exceptions(self) -> Vec<Node<'a>> {
        match self.node(0) {
            None => Vec::new(),
            Some(list) if list.is(Kind::Array) => list.child_nodes().collect(),
            Some(node) => vec![node],
        }
    }

    #[must_use]
    pub fn lhs(self) -> Option<Node<'a>> {
        self.node(0)
    }

    #[must_use]
    pub fn rhs(self) -> Option<Node<'a>> {
        match self.kind() {
            Kind::And | Kind::Or => self.node(1),
            _ => self.expression(),
        }
    }

    #[must_use]
    pub fn expression(self) -> Option<Node<'a>> {
        match self.kind() {
            Kind::Casgn => self.node(2),
            Kind::Lvasgn | Kind::Ivasgn | Kind::Cvasgn | Kind::Gvasgn | Kind::Masgn => self.node(1),
            Kind::OpAsgn | Kind::OrAsgn | Kind::AndAsgn => self.last_child().node(),
            _ => None,
        }
    }

    #[must_use]
    pub fn operator_text(self) -> &'a str {
        self.loc_operator().map_or("", Range::source)
    }

    #[must_use]
    pub fn is_logical_operator(self) -> bool {
        matches!(self.operator_text(), "&&" | "||")
    }

    #[must_use]
    pub fn is_semantic_operator(self) -> bool {
        matches!(self.operator_text(), "and" | "or")
    }

    #[must_use]
    pub fn pairs(self) -> Vec<Node<'a>> {
        self.child_nodes().filter(|n| n.is(Kind::Pair)).collect()
    }

    #[must_use]
    pub fn key(self) -> Option<Node<'a>> {
        match self.kind() {
            Kind::Kwsplat | Kind::ForwardedKwrestarg => Some(self),
            _ => self.node(0),
        }
    }

    #[must_use]
    pub fn value(self) -> Option<Node<'a>> {
        match self.kind() {
            Kind::Kwsplat | Kind::ForwardedKwrestarg => Some(self),
            _ => self.node(1),
        }
    }

    #[must_use]
    pub fn is_hash_rocket(self) -> bool {
        self.is(Kind::Pair) && self.loc_is(LocKey::Operator, "=>")
    }
    #[must_use]
    pub fn is_colon(self) -> bool {
        self.is(Kind::Pair) && self.loc_is(LocKey::Operator, ":")
    }
    #[must_use]
    pub fn delimiter(self) -> &'static str {
        if self.is_hash_rocket() { "=>" } else { ":" }
    }
    #[must_use]
    pub fn is_value_omission(self) -> bool {
        self.source().ends_with(':')
    }
    #[must_use]
    pub fn is_value_on_new_line(self) -> bool {
        self.key().map(Node::first_line) != self.value().map(Node::first_line)
    }

    #[must_use]
    pub fn same_line_as(self, other: Node<'a>) -> bool {
        self.last_line() == other.first_line() || self.first_line() == other.last_line()
    }

    #[must_use]
    pub fn is_kwsplat_like(self) -> bool {
        self.is_any(&[Kind::Kwsplat, Kind::ForwardedKwrestarg])
    }

    #[must_use]
    pub fn key_delta(self, other: Node<'a>, align: Align) -> i64 {
        let splat = self.is_kwsplat_like() || other.is_kwsplat_like();
        if self.same_line_as(other) || (splat && align == Align::Right) {
            return 0;
        }
        match (self.key(), other.key()) {
            (Some(first), Some(second)) => match align {
                Align::Left => signed(first.column()) - signed(second.column()),
                Align::Right => {
                    signed(first.range().last_column()) - signed(second.range().last_column())
                }
            },
            _ => 0,
        }
    }

    #[must_use]
    pub fn value_delta(self, other: Node<'a>) -> i64 {
        if self.same_line_as(other) || self.is_kwsplat_like() || other.is_kwsplat_like() {
            return 0;
        }
        match (self.value(), other.value()) {
            (Some(first), Some(second)) => signed(first.column()) - signed(second.column()),
            _ => 0,
        }
    }

    #[must_use]
    pub fn delimiter_delta(self, other: Node<'a>) -> i64 {
        if self.same_line_as(other)
            || self.is_kwsplat_like() != other.is_kwsplat_like()
            || self.delimiter() != other.delimiter()
        {
            return 0;
        }
        match (self.loc_operator(), other.loc_operator()) {
            (Some(first), Some(second)) => signed(first.column()) - signed(second.column()),
            _ => 0,
        }
    }

    #[must_use]
    pub fn is_pairs_on_same_line(self) -> bool {
        self.pairs().windows(2).any(|w| w[0].same_line_as(w[1]))
    }

    #[must_use]
    pub fn is_mixed_delimiters(self) -> bool {
        let pairs = self.pairs();
        pairs
            .windows(2)
            .any(|w| w[0].delimiter() != w[1].delimiter())
    }

    #[must_use]
    pub fn masgn_assignments(self) -> Vec<Node<'a>> {
        let mlhs = if self.is(Kind::Masgn) {
            self.node(0)
        } else {
            Some(self)
        };
        mlhs.into_iter()
            .flat_map(Node::child_nodes)
            .flat_map(|node| match node.kind() {
                Kind::Splat => vec![node.node(0).unwrap_or(node)],
                Kind::Mlhs => node.masgn_assignments(),
                _ => vec![node],
            })
            .collect()
    }

    #[must_use]
    pub fn regexp_content(self) -> String {
        let mut bytes = Vec::new();
        for child in self.child_nodes().filter(|n| n.is(Kind::Str)) {
            bytes.extend_from_slice(child.child(0).bytes().unwrap_or_default());
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }

    #[must_use]
    pub fn has_regexp_option(self, option: &str) -> bool {
        self.last_child()
            .node()
            .is_some_and(|opts| opts.children().any(|c| c.sym() == Some(option)))
    }

    #[must_use]
    pub fn is_slash_literal(self) -> bool {
        self.loc_is(LocKey::Begin, "/")
    }

    #[must_use]
    pub fn is_interpolation(self) -> bool {
        self.child_nodes().any(|n| n.is(Kind::Begin))
    }

    #[must_use]
    pub fn namespace(self) -> Option<Node<'a>> {
        self.node(0)
    }

    #[must_use]
    pub fn short_name(self) -> &'a str {
        self.sym(1).unwrap_or_default()
    }

    #[must_use]
    pub fn const_name(self) -> Option<String> {
        if !self.is_any(&[Kind::Const, Kind::Casgn]) {
            return None;
        }
        Some(match self.namespace() {
            Some(space) if !space.is(Kind::Cbase) => {
                format!(
                    "{}::{}",
                    space.const_name().unwrap_or_default(),
                    self.short_name()
                )
            }
            _ => self.short_name().to_owned(),
        })
    }

    #[must_use]
    pub fn is_absolute_const(self) -> bool {
        let mut node = self;
        while let Some(space) = node.namespace() {
            if !space.is(Kind::Const) {
                return space.is(Kind::Cbase);
            }
            node = space;
        }
        false
    }

    #[must_use]
    pub fn is_global_const(self, name: &str) -> bool {
        self.is(Kind::Const)
            && self.sym(1) == Some(name)
            && self.node(0).is_none_or(|n| n.is(Kind::Cbase))
    }

    fn is_global_const_in(self, names: &[&str]) -> bool {
        names.iter().any(|name| self.is_global_const(name))
    }

    #[must_use]
    pub fn is_class_constructor(self) -> bool {
        let send = if self.is_any_block() {
            self.send_node()
        } else {
            Some(self)
        };
        send.filter(|s| s.is(Kind::Send)).is_some_and(|s| {
            s.receiver().is_some_and(|r| match s.method_name() {
                "new" => r.is_global_const_in(&["Class", "Module", "Struct"]),
                "define" => r.is_global_const("Data"),
                _ => false,
            })
        })
    }

    fn constructor_block_body(self, names: &[&str]) -> Option<Option<Node<'a>>> {
        let send = self.send_node().filter(|s| s.is(Kind::Send))?;
        (send.is_method("new") && send.receiver()?.is_global_const_in(names)).then(|| self.node(2))
    }

    #[must_use]
    pub fn struct_constructor(self) -> Option<Option<Node<'a>>> {
        self.constructor_block_body(&["Struct"])
    }

    #[must_use]
    pub fn class_definition(self) -> Option<Option<Node<'a>>> {
        match self.kind() {
            Kind::Class => Some(self.node(2)),
            Kind::Sclass => Some(self.node(1)),
            _ => self.constructor_block_body(&["Struct", "Class"]),
        }
    }

    #[must_use]
    pub fn module_definition(self) -> Option<Option<Node<'a>>> {
        match self.kind() {
            Kind::Module => Some(self.node(1)),
            _ => self.constructor_block_body(&["Module"]),
        }
    }

    #[must_use]
    pub fn defined_module_name(self) -> Option<String> {
        match self.kind() {
            Kind::Class | Kind::Module => self.node(0)?.const_name(),
            Kind::Casgn => {
                let value = self.node(2)?;
                let send = if value.is(Kind::Block) {
                    value.send_node()?
                } else {
                    value
                };
                (send.is(Kind::Send)
                    && send.is_method("new")
                    && send.receiver()?.is_global_const_in(&["Class", "Module"]))
                .then(|| self.const_name())
                .flatten()
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn parent_module_name(self) -> Option<String> {
        let mut parts = Vec::new();
        for ancestor in self.ancestors() {
            match ancestor.kind() {
                Kind::Class | Kind::Module | Kind::Casgn => {
                    parts.extend(ancestor.defined_module_name());
                }
                Kind::Sclass => {
                    let subject = ancestor.node(0)?;
                    if subject.is(Kind::Const) {
                        parts.push(format!("#<Class:{}>", subject.const_name()?));
                    } else if subject.is(Kind::Self_) {
                        let name = ancestor.parent_module_name().unwrap_or_default();
                        parts.push(format!("#<Class:{name}>"));
                    } else {
                        return None;
                    }
                }
                Kind::Block => {
                    if ancestor.is_method("class_eval") {
                        if let Some(receiver) = ancestor.receiver() {
                            parts.push(receiver.const_name()?);
                        }
                    } else if !ancestor.is_new_class_or_module_block() {
                        return None;
                    }
                }
                _ => {}
            }
        }
        if parts.is_empty() {
            return Some("Object".to_owned());
        }
        parts.reverse();
        Some(parts.join("::"))
    }

    fn is_new_class_or_module_block(self) -> bool {
        self.parent().is_some_and(|p| {
            p.is(Kind::Casgn)
                && p.child_count() == 3
                && p.node(2).is_some_and(|value| {
                    value.is(Kind::Block)
                        && value.send_node().is_some_and(|s| {
                            s.is(Kind::Send)
                                && s.child_count() == 2
                                && s.is_method("new")
                                && s.receiver().is_some_and(|r| {
                                    r.is(Kind::Const)
                                        && matches!(r.sym(1), Some("Class" | "Module"))
                                })
                        })
                })
        })
    }

    #[must_use]
    pub fn line_count(self) -> usize {
        self.expr()
            .map_or(0, |range| range.last_line() - range.line() + 1)
    }

    #[must_use]
    pub fn is_multiline(self) -> bool {
        !self.is_single_line()
    }

    #[must_use]
    pub fn is_single_line(self) -> bool {
        if self.is_any_block()
            && let (Some(begin), Some(end)) = (self.loc_begin(), self.loc_end())
        {
            return begin.same_line(end);
        }
        self.line_count() == 1
    }

    #[must_use]
    pub fn nonempty_line_count(self) -> usize {
        self.source().lines().filter(|l| !l.is_blank()).count()
    }

    #[must_use]
    pub fn is_guard_clause(self) -> bool {
        let node = if self.kind().is_operator_keyword() {
            self.node(1)
        } else {
            Some(self)
        };
        node.is_some_and(|n| n.match_guard_clause().is_some())
    }

    #[must_use]
    pub fn match_guard_clause(self) -> Option<Node<'a>> {
        let matched = match self.kind() {
            Kind::Send => self.receiver().is_none() && self.is_method_in(&["raise", "fail"]),
            Kind::Return | Kind::Break | Kind::Next => true,
            _ => false,
        };
        (matched && self.is_single_line()).then_some(self)
    }

    #[must_use]
    pub fn is_special_keyword(self) -> bool {
        self.is_any(&[Kind::Str, Kind::Sym, Kind::Int, Kind::Const])
            && ["__FILE__", "__LINE__", "__ENCODING__"].contains(&self.source())
    }

    #[must_use]
    pub fn is_keyword(self) -> bool {
        if self.is_special_keyword() || (self.is(Kind::Send) && self.is_prefix_not()) {
            return true;
        }
        self.is_any(KEYWORD_KINDS)
            && (!self.kind().is_operator_keyword() || self.is_semantic_operator())
    }

    #[must_use]
    pub fn is_literal(self) -> bool {
        self.kind().is_literal()
    }
    #[must_use]
    pub fn is_basic_literal(self) -> bool {
        self.kind().is_basic_literal()
    }
    #[must_use]
    pub fn is_assignment(self) -> bool {
        if self.is_dispatch() {
            self.is_setter_method()
        } else {
            self.kind().is_assignment()
        }
    }
    #[must_use]
    pub fn is_assignment_or_similar(self) -> bool {
        self.is_assignment() || (self.is(Kind::Send) && self.is_method("<<"))
    }

    #[must_use]
    pub fn is_recursive_literal(self) -> bool {
        self.recursive_literal(Kind::is_literal)
    }

    #[must_use]
    pub fn is_recursive_basic_literal(self) -> bool {
        self.recursive_literal(Kind::is_basic_literal)
    }

    fn recursive_literal(self, check: fn(Kind) -> bool) -> bool {
        match self.kind() {
            Kind::Send => {
                (self.is_comparison_method() || self.is_method_in(&["*", "!", "<=>"]))
                    && self.receiver().is_some_and(|r| r.recursive_literal(check))
                    && self.arguments().iter().all(|a| a.recursive_literal(check))
            }
            kind if kind.is_operator_keyword()
                || kind.is_composite_literal()
                || matches!(kind, Kind::Begin | Kind::Pair) =>
            {
                self.child_nodes().all(|c| c.recursive_literal(check))
            }
            kind => check(kind),
        }
    }

    #[must_use]
    pub fn is_value_used(self) -> bool {
        let Some(parent) = self.parent() else {
            return false;
        };
        let index = self.sibling_index().unwrap_or(0);
        match parent.kind() {
            Kind::Array
            | Kind::Defined
            | Kind::Dstr
            | Kind::Dsym
            | Kind::Eflipflop
            | Kind::Erange
            | Kind::Float
            | Kind::Hash
            | Kind::Iflipflop
            | Kind::Irange
            | Kind::Not
            | Kind::Pair
            | Kind::Regexp
            | Kind::Str
            | Kind::Sym
            | Kind::When
            | Kind::Xstr => parent.is_value_used(),
            Kind::Begin | Kind::Kwbegin => {
                index + 1 == parent.child_count() && parent.is_value_used()
            }
            Kind::For => index != 2 || parent.is_value_used(),
            Kind::Case | Kind::If => index == 0 || parent.is_value_used(),
            Kind::While | Kind::Until | Kind::WhilePost | Kind::UntilPost => index == 0,
            _ => true,
        }
    }

    #[must_use]
    pub fn is_pure(self) -> bool {
        match self.kind() {
            Kind::Const
            | Kind::Cvar
            | Kind::Defined
            | Kind::False
            | Kind::Float
            | Kind::Gvar
            | Kind::Int
            | Kind::Ivar
            | Kind::Lvar
            | Kind::Nil
            | Kind::Str
            | Kind::Sym
            | Kind::True
            | Kind::Regopt => true,
            Kind::And
            | Kind::Array
            | Kind::Begin
            | Kind::Case
            | Kind::Dstr
            | Kind::Dsym
            | Kind::Eflipflop
            | Kind::Ensure
            | Kind::Erange
            | Kind::For
            | Kind::Hash
            | Kind::If
            | Kind::Iflipflop
            | Kind::Irange
            | Kind::Kwbegin
            | Kind::Not
            | Kind::Or
            | Kind::Pair
            | Kind::Regexp
            | Kind::Until
            | Kind::UntilPost
            | Kind::When
            | Kind::While
            | Kind::WhilePost => self.child_nodes().all(Node::is_pure),
            _ => false,
        }
    }

    #[must_use]
    pub fn ancestor_of(self, kinds: &[Kind]) -> Option<Node<'a>> {
        self.ancestors().find(|n| n.is_any(kinds))
    }

    pub fn descendants_of(self, kinds: &'static [Kind]) -> impl Iterator<Item = Node<'a>> {
        let nodes: Descendants<'a> = self.descendants();
        nodes.filter(move |n| n.is_any(kinds))
    }
}
