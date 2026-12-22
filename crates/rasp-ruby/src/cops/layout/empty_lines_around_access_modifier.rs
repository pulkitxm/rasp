use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_lines::{
    first_char, is_blank_line, previous_line_ignoring_comments,
};
use crate::kind::Kind;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Module,
        Kind::Sclass,
        Kind::Itblock,
        Kind::Numblock,
        Kind::Send,
        Kind::Class,
        Kind::Block,
    ],
    methods: &["public", "protected", "private", "module_function"],
    autocorrect: true,
    make: |_| Box::new(EmptyLinesAroundAccessModifier::default()),
    ..CopDef::new("Layout/EmptyLinesAroundAccessModifier")
};

#[derive(Default)]
struct EmptyLinesAroundAccessModifier {
    definition: Option<(usize, usize)>,
    block_line: Option<usize>,
}

fn block_body_style<'a>(cx: &Cx<'a>) -> Option<&'a str> {
    cx.all
        .for_enabled_cop("Layout/EmptyLinesAroundBlockBody")
        .str("EnforcedStyle")
}

fn is_inside_block(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        parent.is_any_block()
            || (parent.is(Kind::Begin) && parent.parent().is_some_and(Node::is_any_block))
    })
}

fn is_next_line_blank_and_exists(cx: &Cx<'_>, line: usize) -> bool {
    is_blank_line(cx, line + 1)
        && (line + 1..=cx.line_count()).any(|number| !is_blank_line(cx, number))
}

fn has_removable_blank_line_after<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let next = node.right_sibling().node();
    let is_last_in_block =
        next.is_none() && is_inside_block(node) && block_body_style(cx) == Some("empty_lines");
    !next.is_some_and(Node::is_bare_access_modifier)
        && !is_last_in_block
        && is_next_line_blank_and_exists(cx, node.last_line())
}

fn is_wrapper_on_same_line(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::If => node.is_modifier_form() || node.is_ternary(),
        Kind::Begin | Kind::Kwbegin => node.loc_begin().is_some() && node.is_single_line(),
        _ => false,
    }
}

fn statement_of(node: Node<'_>) -> Node<'_> {
    let mut node = node;
    while let Some(parent) = node.parent().filter(|&p| is_wrapper_on_same_line(p)) {
        node = parent;
    }
    node
}

impl EmptyLinesAroundAccessModifier {
    fn is_previous_line_empty(&self, cx: &Cx<'_>, line: usize) -> bool {
        let before = if line > 1 { line } else { cx.line_count() + 1 };
        previous_line_ignoring_comments(cx, before)
            .is_none_or(|previous| self.is_body_start(line) || is_blank_line(cx, previous))
    }

    fn is_body_start(&self, line: usize) -> bool {
        self.block_line.is_some_and(|first| line == first + 1)
            || self.definition.is_some_and(|(first, _)| line == first + 1)
    }

    fn is_next_line_empty(&self, cx: &Cx<'_>, line: usize) -> bool {
        self.definition.is_some_and(|(_, last)| line + 1 == last) || is_blank_line(cx, line + 1)
    }

    fn is_line_wanted_before<'a>(&self, cx: &Cx<'a>, node: Node<'a>) -> bool {
        if self.is_previous_line_empty(cx, node.first_line()) {
            return false;
        }
        let statement = statement_of(node);
        let Some(parent) = statement
            .parent()
            .filter(|_| is_free_in_block(cx, statement))
        else {
            return true;
        };
        !parent.is(Kind::Begin) || parent.node(0) != Some(statement)
    }

    fn check<'a>(&self, cx: &Cx<'a>, node: Node<'a>) {
        let (first, last) = (node.first_line(), node.last_line());
        let is_around = cx.is_style("around");
        let is_removable = !is_around && has_removable_blank_line_after(cx, node);
        let is_expected = if is_around {
            self.is_previous_line_empty(cx, first) && self.is_next_line_empty(cx, last)
        } else {
            !(is_removable && node.is_special_modifier()) && self.is_previous_line_empty(cx, first)
        };
        if is_expected {
            return;
        }
        let verb = match (is_around, is_removable) {
            (true, _) if self.is_body_start(first) => "Keep a blank line after",
            (true, _) => "Keep a blank line before and after",
            (false, true) => "Remove a blank line after",
            (false, false) => "Keep a blank line before",
        };
        cx.add(node, format!("{verb} `{}`.", node.method_name()), |fix| {
            let line = by_whole_lines(node, false);
            if self.is_line_wanted_before(cx, node) {
                fix.insert_before(line, "\n");
            }
            let statement = statement_of(node);
            let is_last_in_block = is_free_in_block(cx, statement)
                && statement.parent().and_then(|p| p.last_child().node()) == Some(statement);
            if is_last_in_block {
                return;
            }
            if is_removable {
                fix.remove(first_char(cx, last + 1));
            } else if is_around && !self.is_next_line_empty(cx, last) {
                fix.insert_after(line, "\n");
            }
        });
    }
}

fn is_free_in_block<'a>(cx: &Cx<'a>, statement: Node<'a>) -> bool {
    is_inside_block(statement) && block_body_style(cx) == Some("no_empty_lines")
}

impl<'a> Cop<'a> for EmptyLinesAroundAccessModifier {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        match node.kind() {
            Kind::Class | Kind::Module | Kind::Sclass => {
                let head = match node.kind() {
                    Kind::Class => node.node(1),
                    Kind::Sclass => node.node(0),
                    _ => None,
                };
                self.definition = Some((head.unwrap_or(node).first_line(), node.last_line()));
            }
            Kind::Send => {
                let next = node.right_sibling().node();
                if node.is_bare_access_modifier()
                    && !node.is_block_literal()
                    && next.is_none_or(|next| next.first_line() != node.first_line())
                {
                    self.check(cx, node);
                }
            }
            _ => self.block_line = Some(node.first_line()),
        }
    }
}
