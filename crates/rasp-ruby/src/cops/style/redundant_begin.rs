use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};
use crate::util::{Space, by_whole_lines, signed, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Until,
        Kind::If,
        Kind::Kwbegin,
        Kind::Case,
        Kind::CaseMatch,
        Kind::Def,
        Kind::While,
        Kind::Block,
    ],
    autocorrect: true,
    incompatible: &[
        "Style/TrailingCommaInArguments",
        "Style/TrailingCommaInArrayLiteral",
        "Style/TrailingCommaInHashLiteral",
    ],
    make: |_| Box::new(RedundantBegin),
    ..CopDef::new("Style/RedundantBegin")
};

struct RedundantBegin;

const VALUE_PARENTS: &[Kind] = &[
    Kind::Return,
    Kind::Next,
    Kind::Break,
    Kind::Optarg,
    Kind::Kwoptarg,
];

const STATEMENT_CONTAINERS: &[Kind] = &[
    Kind::Begin,
    Kind::Kwbegin,
    Kind::Block,
    Kind::Numblock,
    Kind::Itblock,
    Kind::Def,
    Kind::Defs,
    Kind::Class,
    Kind::Module,
    Kind::Sclass,
    Kind::Rescue,
    Kind::Resbody,
    Kind::Ensure,
];

fn is_same(node: Node<'_>, other: Option<Node<'_>>) -> bool {
    other.is_some_and(|other| other.same(node))
}

fn is_assigned(node: Node<'_>) -> bool {
    node.parent().is_some_and(Node::is_assignment)
}

fn is_low_precedence(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::If | Kind::While | Kind::Until => node.is_modifier_form(),
        Kind::Send => node.is_prefix_not(),
        Kind::And | Kind::Or => node.is_semantic_operator(),
        _ => false,
    }
}

fn has_rescue(node: Node<'_>) -> bool {
    node.node(0)
        .is_some_and(|first| first.is_any(&[Kind::Rescue, Kind::Ensure]))
}

fn is_too_long_when_joined(cx: &Cx<'_>, node: Node<'_>, statement: Node<'_>) -> bool {
    let line_length = cx.all.for_enabled_cop("Layout/LineLength");
    let Some(max) = line_length
        .int("Max")
        .filter(|_| statement.is_single_line())
    else {
        return false;
    };
    let mut length = node.column() + statement.source().char_len();
    if is_low_precedence(statement) {
        length += if has_space_inside_parens(cx) { 4 } else { 2 };
    }
    signed(length) > max
}

fn has_space_inside_parens(cx: &Cx<'_>) -> bool {
    let cop = "Layout/SpaceInsideParens";
    cx.all.cop_enabled(cop)
        && matches!(
            cx.all.for_cop(cop).str("EnforcedStyle"),
            Some("space" | "compact")
        )
}

fn is_valid_assignment(cx: &Cx<'_>, node: Node<'_>, parent: Node<'_>) -> bool {
    let Some(statement) = node.node(0).filter(|_| parent.is_assignment()) else {
        return false;
    };
    node.child_count() != 1
        || is_too_long_when_joined(cx, node, statement)
        || (parent.is(Kind::OrAsgn)
            && cx.all.cop_enabled("Style/MultilineMemoization")
            && statement.is_multiline()
            && is_low_precedence(statement))
}

fn is_operand_of_ternary(node: Node<'_>) -> bool {
    node.parent().is_some_and(Node::is_ternary)
        && (node.child_count() != 1 || node.node(0).is_some_and(is_low_precedence))
}

fn is_allowed(cx: &Cx<'_>, node: Node<'_>) -> bool {
    node.child_count() == 0
        || has_rescue(node)
        || is_operand_of_ternary(node)
        || node.parent().is_some_and(|parent| {
            node.child_count() >= 2
                || is_valid_assignment(cx, node, parent)
                || parent.kind().is_post_condition_loop()
                || parent.is(Kind::Send)
                || parent.kind().is_operator_keyword()
        })
}

fn modifier_condition(node: Node<'_>) -> Option<Range<'_>> {
    let parent = node.parent().filter(|parent| {
        node.is_multiline()
            && parent.is(Kind::If)
            && parent.is_modifier_form()
            && !is_same(node, parent.condition())
    })?;
    Some(
        parent
            .loc_keyword()?
            .with_end(parent.condition()?.end_pos()),
    )
}

fn rest_of_line(range: Range<'_>) -> &str {
    range
        .src
        .slice(range.end_pos(), range.src.line_end(range.last_line()))
}

fn is_command(node: Node<'_>) -> bool {
    let node = node.send_node().unwrap_or(node);
    node.is_any(&[Kind::Send, Kind::Csend, Kind::Super, Kind::Yield]) && node.is_command_call()
}

fn is_in_statement_position(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return true;
    };
    match parent.kind() {
        Kind::When | Kind::InPattern | Kind::For => is_same(node, parent.body()),
        Kind::If if parent.is_ternary() => false,
        Kind::If | Kind::While | Kind::Until | Kind::Case | Kind::CaseMatch => {
            !is_same(node, parent.condition())
        }
        _ => parent.is_any(STATEMENT_CONTAINERS),
    }
}

fn needs_parentheses(statement: Node<'_>, parent: Node<'_>) -> bool {
    if is_low_precedence(statement) {
        return true;
    }
    if !is_command(statement) {
        return false;
    }
    if !parent.is_assignment() {
        return parent.is_any(&[Kind::Optarg, Kind::Kwoptarg]);
    }
    let mut outermost = parent;
    while let Some(parent) = outermost.parent().filter(|parent| parent.is_assignment()) {
        outermost = parent;
    }
    !is_in_statement_position(outermost)
}

struct Redundant<'a> {
    node: Node<'a>,
    begin: Range<'a>,
    end: Range<'a>,
    closing: Range<'a>,
    condition: Option<Range<'a>>,
}

impl<'a> Redundant<'a> {
    fn new(node: Node<'a>) -> Option<Self> {
        let (begin, end) = node.loc_begin().zip(node.loc_end())?;
        let condition = modifier_condition(node);
        Some(Self {
            node,
            begin,
            end,
            closing: condition.map_or(end, |condition| end.join(condition)),
            condition,
        })
    }

    fn has_code_after_own_line_end(&self) -> bool {
        let rest = rest_of_line(self.closing).lstrip();
        self.end.begins_its_line() && !rest.is_empty() && !rest.starts_with('#')
    }

    fn end_with_line_break(&self) -> Range<'a> {
        with_surrounding_space(self.end, Space::LEFT)
    }

    fn is_end_joined(&self) -> bool {
        let last = self.node.last_child().node();
        self.end_with_line_break().begin_pos()
            == last.map_or_else(|| self.begin.end_pos(), Node::end_pos)
    }

    fn correct(&self, cx: &Cx<'a>, fix: &mut Corrector<'a>) {
        if is_assigned(self.node)
            || self
                .node
                .parent()
                .is_some_and(|parent| parent.is_any(VALUE_PARENTS))
        {
            self.replace_begin(cx, fix);
        } else {
            self.remove_begin(fix);
        }
        self.correct_end(cx, fix);
    }

    fn replace_begin(&self, cx: &Cx<'a>, fix: &mut Corrector<'a>) {
        let Some((statement, parent)) = self.node.node(0).zip(self.node.parent()) else {
            cx.abort();
            return;
        };
        if needs_parentheses(statement, parent) {
            fix.replace(self.begin, format!("({})", statement.source()));
        } else {
            fix.replace(self.begin, statement.source());
        }
        let after = self.begin.end();
        fix.remove(after.with_end(statement.end_pos()));
        let comments = after.with_end(statement.begin_pos()).source();
        if !comments.is_blank() {
            fix.insert_before(parent, comments);
        }
    }

    fn remove_begin(&self, fix: &mut Corrector<'a>) {
        let is_endless = self
            .node
            .parent()
            .is_some_and(|parent| parent.is_any_def() && parent.is_endless());
        if is_endless {
            fix.remove(with_surrounding_space(self.begin, Space::BOTH));
        } else {
            fix.remove(self.begin);
        }
    }

    fn correct_end(&self, cx: &Cx<'a>, fix: &mut Corrector<'a>) {
        if let Some(condition) = self.condition {
            let Some(statement) = self.node.node(0) else {
                cx.abort();
                return;
            };
            fix.insert_after(statement, format!(" {}", condition.source()));
            fix.remove(self.closing_with_space());
        } else if self.has_code_after_own_line_end() {
            fix.remove(self.end_with_line_break());
        } else {
            fix.remove(self.end);
        }
    }

    fn closing_with_space(&self) -> Range<'a> {
        if self.is_end_joined() {
            with_surrounding_space(self.closing, Space::LEFT)
        } else if rest_of_line(self.closing).is_blank() {
            by_whole_lines(self.closing, true)
        } else {
            with_surrounding_space(self.closing, Space::RIGHT.no_newlines())
        }
    }
}

fn register<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let Some(redundant) = Redundant::new(node) else {
        return;
    };
    if redundant.has_code_after_own_line_end() && !redundant.is_end_joined() {
        return;
    }
    cx.add(
        redundant.begin,
        "Redundant `begin` block detected.",
        |fix| {
            redundant.correct(cx, fix);
        },
    );
}

fn register_branches<'a>(cx: &Cx<'a>, node: Node<'a>) {
    for branch in node.branches().into_iter().flatten() {
        if branch.is(Kind::Kwbegin) && !has_rescue(branch) && !is_operand_of_ternary(branch) {
            register(cx, branch);
        }
    }
}

fn register_body<'a>(cx: &Cx<'a>, node: Node<'a>) {
    if let Some(body) = node.body().filter(|body| body.is(Kind::Kwbegin)) {
        register(cx, body);
    }
}

impl<'a> Cop<'a> for RedundantBegin {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        match node.kind() {
            Kind::Kwbegin => {
                let redundant = node
                    .each_node()
                    .filter(|n| n.is(Kind::Kwbegin) && !is_allowed(cx, *n))
                    .last();
                if let Some(redundant) = redundant {
                    register(cx, redundant);
                }
            }
            Kind::Def | Kind::Defs if !node.is_endless() => register_body(cx, node),
            Kind::Case | Kind::CaseMatch => register_branches(cx, node),
            Kind::If if !node.is_modifier_form() => register_branches(cx, node),
            Kind::While | Kind::Until
                if !node.is_modifier_form() && !node.body().is_some_and(has_rescue) =>
            {
                register_body(cx, node);
            }
            Kind::Block | Kind::Numblock | Kind::Itblock
                if cx.ruby >= 25
                    && !node.is_braces()
                    && !node.send_node().is_some_and(Node::is_lambda_literal) =>
            {
                register_body(cx, node);
            }
            _ => {}
        }
    }
}
