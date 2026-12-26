use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::local_names::{calls_assigned_name, can_reorder};
use crate::cops::shared::reparse::is_correction_valid;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::ruby_regex::Regexp;
use crate::source::{Range, RubyStr};
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Send,
        Kind::Masgn,
        Kind::OrAsgn,
        Kind::AndAsgn,
        Kind::Case,
        Kind::CaseMatch,
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Casgn,
        Kind::Gvasgn,
        Kind::Cvasgn,
        Kind::OpAsgn,
        Kind::If,
    ],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    make: |_| Box::new(ConditionalAssignment),
    ..CopDef::new("Style/ConditionalAssignment")
};

const CONDITIONALS: &[Kind] = &[Kind::If, Kind::Case, Kind::CaseMatch];

struct ConditionalAssignment;

fn is_assignment_type(node: Node<'_>) -> bool {
    node.kind().is_assignment()
        || (node.is(Kind::Send)
            && (node.method_name().ends_with('=')
                || node.is_method_in(&["<<", "=~", "!~", "<=>", "<", ">"])))
}

fn tail(branch: Node<'_>) -> Option<Node<'_>> {
    if branch.is(Kind::Begin) {
        branch.last_child().node()
    } else {
        Some(branch)
    }
}

fn is_only_begin_child(node: Node<'_>) -> bool {
    node.is(Kind::Begin) && node.child_count() == 1
}

fn left_hand_side(node: Node<'_>) -> String {
    let name = node.method_name();
    match node.kind() {
        Kind::Send => {
            let receiver = node.receiver().map_or("", Node::source);
            if name == "[]=" {
                let mut indices: Vec<_> = node.arguments().iter().map(|n| n.source()).collect();
                indices.pop();
                format!("{receiver}[{}] = ", indices.join(", "))
            } else if let Some(name) = name.strip_suffix('=').filter(|_| node.is_setter_method()) {
                format!("{receiver}.{name} = ")
            } else {
                format!("{receiver} {name} ")
            }
        }
        Kind::OpAsgn | Kind::AndAsgn | Kind::OrAsgn => {
            let operator = match node.kind() {
                Kind::AndAsgn => "&&",
                Kind::OrAsgn => "||",
                _ => node.sym(1).unwrap_or_default(),
            };
            format!("{} {operator}= ", node.node(0).map_or("", Node::source))
        }
        Kind::Casgn => {
            let cbase = node.namespace().filter(|space| space.is(Kind::Cbase));
            format!(
                "{}{} = ",
                cbase.map_or("", |_| "::"),
                node.const_name().unwrap_or_default()
            )
        }
        Kind::Lvasgn | Kind::Ivasgn | Kind::Cvasgn | Kind::Gvasgn => {
            format!("{} = ", node.sym(0).unwrap_or_default())
        }
        _ => node.source().to_owned(),
    }
}

fn assigned(node: Node<'_>) -> Option<Node<'_>> {
    if node.is(Kind::Send) {
        node.last_argument()
    } else {
        node.expression()
    }
}

fn assigned_conditional<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Node<'a>> {
    let value = assigned(node)?;
    if node.parent().is_some_and(|parent| parent.is(Kind::For)) {
        return None;
    }
    let value = if is_only_begin_child(value) {
        value.node(0)?
    } else {
        value
    };
    (value.is_any(CONDITIONALS) && !is_allowed_ternary(cx, value)).then_some(value)
}

fn is_allowed_ternary(cx: &Cx<'_>, node: Node<'_>) -> bool {
    node.is(Kind::If) && node.is_ternary() && !cx.config.truthy("IncludeTernaryExpressions")
}

fn is_single_line_only(cx: &Cx<'_>) -> bool {
    cx.config.truthy("SingleLineConditionsOnly")
}

fn all_branches(node: Node<'_>) -> Option<Vec<Node<'_>>> {
    if !node.is(Kind::If) {
        let mut branches: Option<Vec<_>> =
            node.when_branches().into_iter().map(Node::body).collect();
        branches.as_mut()?.push(node.else_branch()?);
        return branches;
    }
    let mut branches = vec![node.if_branch()?];
    let mut last = node.else_branch()?;
    while last.is_elsif() {
        branches.push(last.if_branch()?);
        last = last.else_branch()?;
    }
    branches.push(last);
    Some(branches)
}

fn is_same_assignment(branches: &[Node<'_>]) -> bool {
    let statements: Vec<_> = branches.iter().filter_map(|branch| tail(*branch)).collect();
    let Some((first, rest)) = statements.split_first() else {
        return false;
    };
    if !is_assignment_type(*first)
        || first.is(Kind::Masgn)
        || rest
            .iter()
            .any(|statement| statement.kind() != first.kind())
    {
        return false;
    }
    let lhs = left_hand_side(*first);
    rest.iter()
        .all(|statement| left_hand_side(*statement) == lhs)
}

fn exceeds_line_limit(cx: &Cx<'_>, node: Node<'_>, assignment: &str) -> bool {
    let Some(max) = cx.max_line_length() else {
        return false;
    };
    let pattern: String = assignment
        .chars()
        .map(|c| {
            if c == ' ' {
                r"\s*".to_owned()
            } else {
                fancy_regex::escape(&c.to_string()).into_owned()
            }
        })
        .collect();
    let Ok(pattern) = Regexp::compile(&format!(r"\s*{pattern}"), "") else {
        return false;
    };
    let longest = node
        .source()
        .split('\n')
        .map(|line| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            let removed = pattern
                .find(line)
                .map_or(0, |found| found.as_str().char_len());
            line.char_len() - removed
        })
        .max();
    assignment.char_len() + longest.unwrap_or(0) > max
}

struct Mover<'c, 'a> {
    cx: &'c Cx<'a>,
    fix: &'c mut Corrector<'a>,
}

fn assigned_value(branch: Node<'_>) -> Option<Node<'_>> {
    branch
        .last_child()
        .node()
        .filter(|_| branch.child_count() > 1)
}

fn is_statement(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return true;
    };
    match parent.kind() {
        Kind::Begin => !parent.is_parenthesized(),
        Kind::Kwbegin | Kind::Ensure | Kind::Resbody | Kind::Rescue | Kind::When => true,
        Kind::If => !parent.is_ternary() && !parent.condition().is_some_and(|c| c.same(node)),
        Kind::Def | Kind::Defs => parent.loc_end().is_some(),
        kind => kind.is_any_block(),
    }
}

fn binds_tightly(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Begin => node.is_parenthesized(),
        Kind::Array => node.is_bracketed(),
        Kind::Hash => node.is_braces(),
        Kind::Const | Kind::Self_ => true,
        Kind::Send | Kind::Csend => {
            node.is_method("[]")
                || (!node.is_operator_method()
                    && !node.is_prefix_not()
                    && !node.is_assignment()
                    && (node.is_parenthesized() || !node.has_arguments()))
        }
        kind => kind.is_variable() || kind.is_basic_literal(),
    }
}

fn is_assignable(node: Node<'_>) -> bool {
    let is_word = |operator: Range<'_>| operator.is("and") || operator.is("or");
    !(node.is_any(&[
        Kind::Alias,
        Kind::Break,
        Kind::Masgn,
        Kind::MatchPattern,
        Kind::MatchPatternP,
        Kind::Next,
        Kind::Redo,
        Kind::Rescue,
        Kind::Retry,
        Kind::Return,
        Kind::Undef,
    ]) || node.is_modifier_form()
        || (node.is_call() && node.is_prefix_not())
        || (node.is_any(&[Kind::And, Kind::Or]) && node.loc_operator().is_some_and(is_word)))
}

fn results(conditional: Node<'_>) -> Vec<Option<Node<'_>>> {
    let bodies = match conditional.kind() {
        Kind::If => vec![conditional.if_branch(), conditional.else_branch()],
        _ => conditional
            .when_branches()
            .into_iter()
            .map(Node::body)
            .chain([conditional.else_branch()])
            .collect(),
    };
    bodies
        .into_iter()
        .flat_map(|body| match body.filter(|body| body.is_elsif()) {
            Some(elsif) => results(elsif),
            None => vec![body.and_then(tail)],
        })
        .collect()
}

fn can_move_inside(node: Node<'_>, value: Node<'_>) -> bool {
    let conditional = if is_only_begin_child(value) {
        value.node(0).unwrap_or(value)
    } else {
        value
    };
    let is_plain = node.is_assignment();
    is_statement(node)
        && can_reorder(node, Some(node), conditional.condition())
        && results(conditional).into_iter().flatten().all(|result| {
            if is_plain {
                is_assignable(result)
            } else {
                binds_tightly(result)
            }
        })
}

fn wrapped_array(value: Node<'_>) -> String {
    if value.is(Kind::Array) && !value.is_bracketed() {
        format!("[{}]", value.source())
    } else {
        value.source().to_owned()
    }
}

fn merged_ternary(node: Node<'_>) -> Option<String> {
    let (first, second) = (node.if_branch()?, node.else_branch()?);
    let expression = format!(
        "{} ? {} : {}",
        node.condition()?.source(),
        assigned_value(first)?.source(),
        assigned_value(second)?.source()
    );
    let lhs = left_hand_side(first);
    Some(if first.is(Kind::Send) && !first.is_method("[]=") {
        format!("{lhs}({expression})")
    } else {
        format!("{lhs}{expression}")
    })
}

fn is_ternary_condition(value: Node<'_>) -> bool {
    [Some(value), value.node(0)]
        .into_iter()
        .flatten()
        .any(|n| n.is(Kind::If) && n.is_ternary())
}

impl<'a> Mover<'_, 'a> {
    fn correct(&mut self, node: Node<'a>) -> Option<()> {
        if is_assignment_type(node) {
            self.move_inside(node)
        } else {
            self.move_outside(node)
        }
    }

    fn move_outside(&mut self, node: Node<'a>) -> Option<()> {
        if self.cx.keeps_code() && calls_assigned_name(node) {
            return Some(());
        }
        if node.is_ternary() {
            self.fix.replace(node, merged_ternary(node)?);
            return Some(());
        }
        let branches = all_branches(node)?;
        let branches: Vec<_> = branches.into_iter().map(tail).collect::<Option<_>>()?;
        let (last, others) = branches.split_last()?;
        let source_of_lhs = if node.is(Kind::If) {
            others.first()?
        } else {
            last
        };
        let lhs = left_hand_side(*source_of_lhs);
        self.fix.insert_before(node, &lhs);
        for (index, branch) in others.iter().enumerate() {
            let value = assigned_value(*branch)?;
            let is_first = index == 0 && node.is(Kind::If);
            self.fix.replace(
                *branch,
                if is_first {
                    wrapped_array(value)
                } else {
                    value.source().to_owned()
                },
            );
        }
        self.fix
            .replace(*last, wrapped_array(assigned_value(*last)?));
        let end_style = self.cx.all.for_cop("Layout/EndAlignment");
        if end_style.str("EnforcedStyleAlignWith") == Some("keyword") {
            self.fix
                .insert_before(node.loc_end()?, spaces(lhs.char_len()));
        }
        Some(())
    }

    fn move_inside(&mut self, node: Node<'a>) -> Option<()> {
        let value = assigned(node)?;
        if self.cx.keeps_code() && !can_move_inside(node, value) {
            return Some(());
        }
        let assignment = self.cx.range(node.begin_pos(), value.begin_pos());
        if is_ternary_condition(value) {
            return self.move_inside_ternary(value, assignment);
        }
        if !value.is_any(CONDITIONALS) {
            return Some(());
        }
        let branches = if value.is(Kind::If) {
            value.branches()
        } else {
            let bodies = value.when_branches().into_iter().map(Node::body);
            bodies.chain([value.else_branch()]).collect()
        };
        self.fix.remove(assignment);
        for branch in branches {
            let branch = branch?;
            self.fix.insert_before(tail(branch)?, assignment.source());
            self.dedent_branch(branch, value, node.column())?;
            let parent = branch.parent()?;
            let keyword = if value.is(Kind::If) {
                parent.loc_else()
            } else {
                Some(parent.loc_keyword()?)
            };
            if let Some(keyword) = keyword.filter(|k| k.line() != value.first_line()) {
                self.dedent(keyword, node.column())?;
            }
        }
        Some(())
    }

    fn move_inside_ternary(&mut self, value: Node<'a>, assignment: Range<'a>) -> Option<()> {
        let conditional = if is_only_begin_child(value) {
            value.node(0)?
        } else {
            value
        };
        if let Some(end) = value.loc_end().filter(|end| end.is(")")) {
            self.fix.remove(value.loc_begin()?);
            self.fix.remove(end);
        }
        self.fix.remove(assignment);
        for index in [1, 2] {
            self.fix
                .insert_before(conditional.node(index)?, assignment.source());
        }
        Some(())
    }

    fn dedent(&mut self, range: Range<'a>, column: usize) -> Option<()> {
        self.fix
            .remove_preceding(range, range.column().checked_sub(column)?);
        Some(())
    }

    fn dedent_branch(
        &mut self,
        branch: Node<'a>,
        conditional: Node<'a>,
        column: usize,
    ) -> Option<()> {
        for node in branch.each_node() {
            let Some(range) = node.expr() else { continue };
            if node.parent()?.is(Kind::Dstr) {
                continue;
            }
            if let Some(size) = range.column().checked_sub(column + 2) {
                let space = self.cx.range(range.begin_pos() - size, range.begin_pos());
                if space.source().strip_ws().is_empty() {
                    self.fix.remove(space);
                }
            }
        }
        let line_of = |node: Option<Node<'a>>| node.map(Node::first_line);
        if let Some(otherwise) = conditional.loc_else()
            && line_of(conditional.else_branch()) != Some(conditional.first_line())
        {
            self.dedent(otherwise, column)?;
        }
        if let Some(end) = conditional.loc_end() {
            let last = conditional.branches().last().copied()??.parent()?;
            let otherwise = last.is_any(CONDITIONALS).then(|| last.else_branch())?;
            if line_of(otherwise) != Some(end.line()) {
                self.dedent(end, column)?;
            }
        }
        Some(())
    }
}

fn correct<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) -> Option<()> {
    Mover { cx, fix }.correct(node)
}

fn report<'a>(cx: &Cx<'a>, node: Node<'a>, message: &str) {
    if is_correction_valid(cx, |fix| correct(cx, fix, node)) {
        cx.add(node, message, |fix| {
            if correct(cx, fix, node).is_none() {
                cx.abort();
            }
        });
    }
}

fn check_assignment<'a>(cx: &Cx<'a>, node: Node<'a>) {
    if !node.is(Kind::Send)
        && (cx.is_part_of_ignored_node(node)
            || node
                .parent()
                .is_some_and(|parent| parent.kind().is_shorthand_asgn()))
    {
        return;
    }
    let is_target = node
        .parent()
        .is_some_and(|parent| parent.is_any(&[Kind::Mlhs, Kind::Resbody]));
    if is_target {
        return;
    }
    cx.ignore_node(node);
    let Some(conditional) = assigned_conditional(cx, node) else {
        return;
    };
    let has_multiple_statements = || {
        let mut branches = conditional.children().skip(1);
        branches.any(|branch| branch.node().is_some_and(|n| n.is(Kind::Begin)))
    };
    if conditional.else_branch().is_none() || (is_single_line_only(cx) && has_multiple_statements())
    {
        return;
    }
    report(cx, node, "Assign variables inside of conditionals.");
}

fn check_conditional<'a>(cx: &Cx<'a>, node: Node<'a>) {
    if node.is_elsif() || is_allowed_ternary(cx, node) {
        return;
    }
    let Some(branches) = all_branches(node) else {
        return;
    };
    if !is_same_assignment(&branches)
        || (is_single_line_only(cx) && branches.iter().any(|branch| branch.is(Kind::Begin)))
    {
        return;
    }
    let assignment = branches
        .first()
        .and_then(|branch| tail(*branch))
        .map(left_hand_side);
    if assignment.is_none_or(|assignment| exceeds_line_limit(cx, node, &assignment)) {
        return;
    }
    report(
        cx,
        node,
        "Use the return of the conditional for variable assignment and comparison.",
    );
}

impl<'a> Cop<'a> for ConditionalAssignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_conditional = node.is_any(CONDITIONALS);
        if is_conditional && cx.is_style("assign_to_condition") {
            check_conditional(cx, node);
        } else if !is_conditional
            && cx.is_style("assign_inside_condition")
            && is_assignment_type(node)
        {
            check_assignment(cx, node);
        }
    }
}
