use crate::alignment::{correct_with_tabs, line_prefix};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::end_alignment::assignment_base;
use crate::kind::Kind;
use crate::source::{Range, RubyStr};
use crate::util::{column_offset_between, is_within, signed};

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Send,
        Kind::Csend,
        Kind::While,
        Kind::Until,
        Kind::Module,
        Kind::Sclass,
        Kind::Begin,
        Kind::Kwbegin,
        Kind::Case,
        Kind::Rescue,
        Kind::Resbody,
        Kind::Ensure,
        Kind::For,
        Kind::CaseMatch,
        Kind::Class,
        Kind::Def,
        Kind::If,
        Kind::Block,
        Kind::AndAsgn,
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
        Kind::Masgn,
        Kind::Casgn,
        Kind::OpAsgn,
        Kind::OrAsgn,
    ],
    autocorrect: true,
    make: |cx| Box::new(IndentationWidth::new(cx)),
    ..CopDef::new("Layout/IndentationWidth")
};

struct IndentationWidth<'a> {
    width: i64,
    has_indented_methods: bool,
    allowed: AllowedPatterns,
    reported: Vec<Range<'a>>,
}

fn bare_modifier(node: Option<Node<'_>>) -> Option<Node<'_>> {
    node.filter(|n| n.is_bare_access_modifier())
}

fn has_checkable_body(body: Node<'_>) -> bool {
    let rescue = if body.is(Kind::Ensure) {
        match body.node(0) {
            Some(inner) => inner,
            None => return false,
        }
    } else {
        body
    };
    !rescue.is(Kind::Rescue) || rescue.body().is_some()
}

fn is_checkable(base: Range<'_>, body: Node<'_>) -> bool {
    let range = body.range();
    range.line() != base.line()
        && range.begins_its_line()
        && !(body.is(Kind::Begin) && bare_modifier(body.node(0)).is_some())
        && has_checkable_body(body)
}

fn def_modifier_base<'a>(cx: &Cx<'a>, node: Node<'a>, def: Node<'a>) -> Node<'a> {
    let config = cx.all.for_cop("Layout/DefEndAlignment");
    if config.str("EnforcedStyleAlignWith") == Some("def") {
        return def;
    }
    node.ancestors()
        .take_while(|ancestor| ancestor.is(Kind::Send))
        .last()
        .unwrap_or(node)
}

fn block_base<'a>(cx: &Cx<'a>, block: Node<'a>, end: Range<'a>) -> Range<'a> {
    if cx.config.str("EnforcedStyleAlignWith") != Some("relative_to_receiver") {
        return end;
    }
    let Some(send) = block.send_node() else {
        return end;
    };
    let (Some(receiver), Some(dot)) = (send.receiver(), send.loc_dot()) else {
        return end;
    };
    [Some(dot), send.loc_selector()]
        .into_iter()
        .flatten()
        .find(|range| receiver.last_line() < range.line())
        .unwrap_or(end)
}

impl<'a> IndentationWidth<'a> {
    fn new(cx: &Cx<'a>) -> Self {
        Self {
            width: signed(cx.indentation_width()),
            has_indented_methods: cx
                .all
                .for_cop("Layout/IndentationConsistency")
                .str("EnforcedStyle")
                == Some("indented_internal_methods"),
            allowed: AllowedPatterns::new(cx),
            reported: Vec::new(),
        }
    }

    fn visual_column(&self, prefix: &str) -> i64 {
        prefix
            .chars()
            .map(|c| match c {
                '\t' => self.width,
                ' ' => 1,
                _ => 0,
            })
            .sum()
    }

    fn offset(&self, cx: &Cx<'a>, body: Range<'a>, base: Range<'a>) -> i64 {
        let prefixes = [body, base].map(|range| line_prefix(range).source());
        if cx.is_using_tabs() && prefixes.iter().any(|prefix| prefix.contains('\t')) {
            self.visual_column(prefixes[0]) - self.visual_column(prefixes[1])
        } else {
            column_offset_between(body, base)
        }
    }

    fn check(&mut self, cx: &Cx<'a>, base: Option<Range<'a>>, body: Option<Node<'a>>) {
        self.check_named(cx, base, body, "");
    }

    fn check_named(
        &mut self,
        cx: &Cx<'a>,
        base: Option<Range<'a>>,
        body: Option<Node<'a>>,
        name: &str,
    ) {
        let (Some(base), Some(body)) = (base, body) else {
            return;
        };
        if self.allowed.matches(cx, base.source_line()) || !is_checkable(base, body) {
            return;
        }
        let indentation = self.offset(cx, body.range(), base);
        if indentation != self.width {
            self.report(cx, body, indentation, name);
        }
    }

    fn report(&mut self, cx: &Cx<'a>, body: Node<'a>, indentation: i64, name: &str) {
        let body = if body.is(Kind::Begin) && !body.is_parenthesized() {
            body.node(0).unwrap_or(body)
        } else {
            body
        };
        let is_reported = cx.is_correcting() && self.is_reported(body.range());
        let begin = body.begin_pos();
        let (message, other) = if cx.is_using_tabs() {
            if self.width == 0 {
                cx.abort();
                return;
            }
            let tabs = indentation.div_euclid(self.width);
            (
                format!("Use 1 (not {tabs}) tabs for{name} indentation."),
                line_prefix(body.range()).begin_pos(),
            )
        } else {
            let offset = usize::try_from(indentation.unsigned_abs()).unwrap_or(0);
            (
                format!(
                    "Use {} (not {indentation}) spaces for{name} indentation.",
                    self.width
                ),
                if indentation > 0 {
                    begin.saturating_sub(offset)
                } else {
                    begin + offset
                },
            )
        };
        let range = cx.range(begin.min(other), begin.max(other));
        let delta = self.width - indentation;
        cx.add(range, message, |fix| {
            if !is_reported {
                correct_with_tabs(cx, fix, body, delta, true);
            }
        });
    }

    fn is_reported(&mut self, range: Range<'a>) -> bool {
        if self.reported.iter().any(|&other| is_within(range, other)) {
            return true;
        }
        self.reported.push(range);
        false
    }

    fn check_members(&mut self, cx: &Cx<'a>, base: Option<Range<'a>>, body: Option<Node<'a>>) {
        let Some(body) = body else {
            return;
        };
        match bare_modifier(body.node(0)) {
            None => self.check(cx, base, Some(body)),
            Some(modifier) => {
                let config = cx.all.for_cop("Layout/AccessModifierIndentation");
                if config.str("EnforcedStyle") != Some("outdent") {
                    self.check(cx, base, Some(modifier));
                }
            }
        }
        if !body.is(Kind::Begin) {
            return;
        }
        let mut previous = None;
        for member in body.child_nodes() {
            if !self.has_indented_methods {
                if !member.is_bare_access_modifier() {
                    self.check(cx, base, Some(member));
                }
            } else if member.is_special_modifier() {
                previous = Some(member.range());
            } else if let Some(modifier) = previous.take() {
                self.check_named(
                    cx,
                    Some(modifier),
                    Some(member),
                    " indented_internal_methods",
                );
            }
        }
    }

    fn check_block(&mut self, cx: &Cx<'a>, block: Node<'a>, end: Range<'a>) {
        let body = block.body();
        self.check(cx, Some(block_base(cx, block, end)), body);
        let has_modifier = body.is_some_and(|body| {
            body.is(Kind::Begin) && body.child_nodes().any(Node::is_bare_access_modifier)
        });
        if self.has_indented_methods && has_modifier {
            self.check_members(cx, Some(end), body);
        }
    }

    fn check_if(&mut self, cx: &Cx<'a>, node: Node<'a>, base: Node<'a>) {
        if cx.is_ignored_node(node) || node.is_ternary() || node.is_modifier_form() {
            return;
        }
        self.check(cx, Some(base.range()), node.if_branch());
        if let Some(branch) = node.else_branch().filter(|branch| !branch.is_elsif()) {
            self.check(cx, node.loc_else(), Some(branch));
        }
    }

    fn check_while(&mut self, cx: &Cx<'a>, node: Node<'a>, base: Node<'a>) {
        let is_single_line_condition = node
            .loc_keyword()
            .zip(node.condition())
            .is_some_and(|(keyword, condition)| keyword.line() == condition.first_line());
        if is_single_line_condition && !cx.is_ignored_node(node) {
            self.check(cx, Some(base.range()), node.body());
        }
    }

    fn check_assignment(&mut self, cx: &Cx<'a>, node: Node<'a>) {
        let Some((rhs, base)) = assignment_base(cx, node) else {
            return;
        };
        match rhs.kind() {
            Kind::If => self.check_if(cx, rhs, base),
            Kind::While | Kind::Until => self.check_while(cx, rhs, base),
            _ => return,
        }
        cx.ignore_node(rhs);
    }

    fn check_case(&mut self, cx: &Cx<'a>, node: Node<'a>) {
        let branches = node.when_branches();
        for branch in &branches {
            self.check(cx, branch.loc_keyword(), branch.body());
        }
        self.check(
            cx,
            branches.last().and_then(|branch| branch.loc_keyword()),
            node.else_branch().filter(|n| !n.is(Kind::EmptyElse)),
        );
    }
}

impl<'a> Cop<'a> for IndentationWidth<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let end = node.loc_end().filter(|end| end.begins_its_line());
        match node.kind() {
            Kind::Rescue => self.check(cx, node.loc_else(), node.else_branch()),
            Kind::Resbody | Kind::For => self.check(cx, node.loc_keyword(), node.body()),
            Kind::Ensure => self.check(cx, node.loc_keyword(), node.node(1)),
            Kind::Kwbegin => self.check(cx, end, node.node(0)),
            Kind::Begin => {
                let start = node
                    .loc_begin()
                    .filter(|_| end.is_some() && node.is_parenthesized())
                    .map(|begin| {
                        let line = line_prefix(begin);
                        let start = line.begin_pos() + begin.source_line().indentation();
                        cx.range(start, start + 1)
                    });
                self.check(cx, start, node.node(0));
            }
            Kind::Block | Kind::Numblock | Kind::Itblock => {
                if let Some(end) = end {
                    self.check_block(cx, node, end);
                }
            }
            Kind::Class | Kind::Sclass | Kind::Module => {
                let keyword = node.loc_keyword();
                if keyword.map(Range::line) != node.body().map(Node::first_line) {
                    self.check_members(cx, keyword, node.body());
                }
            }
            Kind::Def | Kind::Defs => {
                if !cx.is_ignored_node(node) {
                    self.check(cx, node.loc_keyword(), node.body());
                }
            }
            Kind::While | Kind::Until => self.check_while(cx, node, node),
            Kind::Case | Kind::CaseMatch => self.check_case(cx, node),
            Kind::If => self.check_if(cx, node, node),
            _ => {
                self.check_assignment(cx, node);
                if node.is_adjacent_def_modifier()
                    && let Some(def) = node.first_argument()
                {
                    let base = def_modifier_base(cx, node, def);
                    self.check(cx, Some(base.range()), def.body());
                    cx.ignore_node(def);
                }
            }
        }
    }
}
