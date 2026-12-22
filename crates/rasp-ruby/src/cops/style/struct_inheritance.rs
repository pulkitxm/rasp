use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr, is_space};
use crate::util::{Space, by_whole_lines, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    make: |_| Box::new(StructInheritance),
    ..CopDef::new("Style/StructInheritance")
};

struct StructInheritance;

const MESSAGE: &str = "Don't extend an instance initialized by `Struct.new`. Use a block to \
                       customize the struct.";

fn is_struct_constructor(node: Node<'_>) -> bool {
    let send = if node.is(Kind::Block) {
        node.send_node()
    } else {
        Some(node)
    };
    send.is_some_and(|send| {
        send.is(Kind::Send)
            && send.is_method("new")
            && send
                .receiver()
                .is_some_and(|receiver| receiver.is_global_const("Struct"))
    })
}

fn is_same(node: Option<Node<'_>>, other: Node<'_>) -> bool {
    node.is_some_and(|node| node.same(other))
}

fn is_left_operand(class: Node<'_>) -> bool {
    let Some(parent) = class.parent() else {
        return false;
    };
    match parent.kind() {
        Kind::Send
        | Kind::Csend
        | Kind::And
        | Kind::Or
        | Kind::Irange
        | Kind::Erange
        | Kind::MatchPattern
        | Kind::MatchPatternP => is_same(parent.node(0), class),
        Kind::If => parent.is_ternary() && is_same(parent.condition(), class),
        _ => false,
    }
}

fn is_statement(class: Node<'_>) -> bool {
    let Some(parent) = class.parent() else {
        return true;
    };
    let child = match parent.kind() {
        Kind::Begin | Kind::Kwbegin | Kind::Rescue | Kind::Ensure => return true,
        Kind::While | Kind::Until => return !is_same(parent.condition(), class),
        Kind::If => return !parent.is_ternary() && !is_same(parent.condition(), class),
        Kind::Def | Kind::Defs if parent.is_endless() => return false,
        Kind::Lvasgn
        | Kind::Ivasgn
        | Kind::Cvasgn
        | Kind::Gvasgn
        | Kind::Casgn
        | Kind::OpAsgn
        | Kind::OrAsgn
        | Kind::AndAsgn => parent.expression(),
        Kind::Case | Kind::CaseMatch => parent.else_branch(),
        Kind::Module
        | Kind::Class
        | Kind::Sclass
        | Kind::Def
        | Kind::Defs
        | Kind::Block
        | Kind::Numblock
        | Kind::Itblock
        | Kind::When
        | Kind::InPattern
        | Kind::Resbody
        | Kind::For => parent.body(),
        _ => return false,
    };
    is_same(child, class)
}

fn empty_body_range<'a>(class: Node<'a>, parent: Node<'a>) -> Option<Range<'a>> {
    if class.body().is_some() {
        return None;
    }
    let range = class.range().with_begin(parent.end_pos());
    let rest = range
        .source()
        .trim_start_matches(|c| is_space(c) || c == ';');
    if rest == "end" {
        return Some(range);
    }
    let end = class
        .loc_end()
        .filter(|end| !is_left_operand(class) && end.source_line().strip_ws() == "end")?;
    Some(by_whole_lines(end, true))
}

fn replace_opening_brace<'a>(fix: &mut Corrector<'a>, open: Range<'a>, close: Range<'a>) {
    let range = with_surrounding_space(open, Space::RIGHT.no_newlines());
    let is_content_following = range.end_pos() != close.begin_pos()
        && range.last_column() < range.source_line().char_len();
    if is_content_following {
        fix.replace(range, "do ");
    } else {
        fix.replace(open, "do");
    }
}

fn parenthesize_arguments<'a>(fix: &mut Corrector<'a>, send: Node<'a>) {
    let (Some(first), Some(last), Some(selector)) = (
        send.first_argument(),
        send.last_argument(),
        send.loc_selector(),
    ) else {
        return;
    };
    if !send.is_parenthesized() {
        fix.replace(selector.end().join(first.range().begin()), "(");
        fix.insert_after(last, ")");
    }
}

fn correct_parent<'a>(fix: &mut Corrector<'a>, class: Node<'a>, parent: Node<'a>) {
    if parent.is(Kind::Block) {
        let (Some(open), Some(close)) = (parent.loc_begin(), parent.loc_end()) else {
            return;
        };
        if parent.is_braces() {
            replace_opening_brace(fix, open, close);
        }
        fix.remove(with_surrounding_space(close, Space::BOTH.no_newlines()));
    } else if let Some(range) = empty_body_range(class, parent) {
        fix.remove(range);
        if !is_statement(class) {
            parenthesize_arguments(fix, parent);
        }
    } else {
        parenthesize_arguments(fix, parent);
        fix.insert_after(parent, " do");
    }
}

impl<'a> Cop<'a> for StructInheritance {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(parent) = node.node(1).filter(|parent| is_struct_constructor(*parent)) else {
            return;
        };
        let defines_constants = node.body().is_some_and(|body| {
            body.each_node()
                .any(|child| child.is_any(&[Kind::Casgn, Kind::Class, Kind::Module]))
        });
        let (Some(keyword), Some(operator)) = (node.loc_keyword(), node.loc_operator()) else {
            return;
        };
        if defines_constants {
            return;
        }
        cx.add(parent, MESSAGE, |fix| {
            let keyword = with_surrounding_space(keyword, Space::RIGHT.no_newlines());
            fix.remove(keyword);
            fix.replace(operator, "=");
            correct_parent(fix, node, parent);
            if is_left_operand(node) {
                fix.insert_before(keyword, "(");
                fix.insert_after(node.range().end(), ")");
            }
        });
    }
}
