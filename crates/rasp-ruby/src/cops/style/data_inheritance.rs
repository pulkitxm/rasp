use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr, is_space};
use crate::util::{Space, by_whole_lines, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class],
    min_ruby: 32,
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    make: |_| Box::new(DataInheritance),
    ..CopDef::new("Style/DataInheritance")
};

struct DataInheritance;

const LEFT_OPERAND_PARENTS: &[Kind] = &[
    Kind::And,
    Kind::Or,
    Kind::Irange,
    Kind::Erange,
    Kind::MatchPattern,
    Kind::MatchPatternP,
];

const SEQUENCES: &[Kind] = &[Kind::Begin, Kind::Kwbegin, Kind::Rescue, Kind::Ensure];

const BODY_PARENTS: &[Kind] = &[
    Kind::Module,
    Kind::Class,
    Kind::Sclass,
    Kind::Def,
    Kind::Defs,
    Kind::Block,
    Kind::Numblock,
    Kind::Itblock,
    Kind::When,
    Kind::InPattern,
    Kind::Resbody,
    Kind::For,
];

fn is_data_define(node: Node<'_>) -> bool {
    let call = if node.is(Kind::Block) {
        node.send_node()
    } else {
        Some(node)
    };
    call.is_some_and(|call| {
        call.is(Kind::Send)
            && call.is_method("define")
            && call.receiver().is_some_and(|r| r.is_global_const("Data"))
    })
}

fn is_same(node: Node<'_>, other: Option<Node<'_>>) -> bool {
    other.is_some_and(|other| other.same(node))
}

fn is_left_operand(class: Node<'_>) -> bool {
    class.parent().is_some_and(|parent| {
        let is_operand = parent.is_call()
            || (parent.is(Kind::If) && parent.is_ternary())
            || parent.is_any(LEFT_OPERAND_PARENTS);
        is_operand && is_same(class, parent.node(0))
    })
}

fn is_statement(class: Node<'_>) -> bool {
    let Some(parent) = class.parent().filter(|parent| !parent.is_any(SEQUENCES)) else {
        return true;
    };
    let is_conditional =
        parent.is_any(&[Kind::While, Kind::Until]) || (parent.is(Kind::If) && !parent.is_ternary());
    if is_conditional {
        return !is_same(class, parent.condition());
    }
    let child = match parent.kind() {
        Kind::Case | Kind::CaseMatch => parent.else_branch(),
        Kind::Def | Kind::Defs if parent.is_endless() => None,
        Kind::Masgn => None,
        kind if kind.is_assignment() => parent.expression(),
        _ if parent.is_any(BODY_PARENTS) => parent.body(),
        _ => None,
    };
    is_same(class, child)
}

fn empty_body_range<'a>(class: Node<'a>, parent: Node<'a>) -> Option<Range<'a>> {
    if class.body().is_some() {
        return None;
    }
    let range = parent.range().end().with_end(class.end_pos());
    let is_joined = range
        .source()
        .strip_suffix("end")
        .is_some_and(|rest| rest.chars().all(|c| c == ';' || is_space(c)));
    if is_joined {
        return Some(range);
    }
    let end = class.loc_end()?;
    let is_end_line_kept = is_left_operand(class) || end.source_line().strip_ws() != "end";
    (!is_end_line_kept).then(|| by_whole_lines(end, true))
}

fn parenthesize_arguments<'a>(fix: &mut Corrector<'a>, call: Node<'a>) {
    let (Some(first), Some(last), Some(selector)) = (
        call.first_argument(),
        call.last_argument(),
        call.loc_selector(),
    ) else {
        return;
    };
    if !call.is_parenthesized() {
        fix.replace(selector.end().with_end(first.begin_pos()), "(");
        fix.insert_after(last, ")");
    }
}

fn correct_parent<'a>(fix: &mut Corrector<'a>, class: Node<'a>, parent: Node<'a>) -> Option<()> {
    if parent.is(Kind::Block) {
        if parent.is_braces() {
            fix.replace(parent.loc_begin()?, "do");
        }
        let end = with_surrounding_space(parent.loc_end()?, Space::BOTH.no_newlines());
        fix.remove(end);
    } else if let Some(range) = empty_body_range(class, parent) {
        fix.remove(range);
        if !is_statement(class) {
            parenthesize_arguments(fix, parent);
        }
    } else {
        parenthesize_arguments(fix, parent);
        fix.insert_after(parent, " do");
    }
    Some(())
}

fn correct<'a>(fix: &mut Corrector<'a>, class: Node<'a>, parent: Node<'a>) -> Option<()> {
    let keyword = with_surrounding_space(class.loc_keyword()?, Space::RIGHT.no_newlines());
    fix.remove(keyword);
    fix.replace(class.loc_operator()?, "=");
    correct_parent(fix, class, parent)?;
    if is_left_operand(class) {
        fix.insert_before(keyword, "(");
        fix.insert_after(class.range().end(), ")");
    }
    Some(())
}

impl<'a> Cop<'a> for DataInheritance {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(parent) = node.node(1).filter(|parent| is_data_define(*parent)) else {
            return;
        };
        let defines_constants = node.body().is_some_and(|body| {
            body.each_node()
                .any(|n| n.is_any(&[Kind::Casgn, Kind::Class, Kind::Module]))
        });
        if defines_constants {
            return;
        }
        cx.add(
            parent,
            "Don't extend an instance initialized by `Data.define`. Use a block to customize the class.",
            |fix| {
                if correct(fix, node, parent).is_none() {
                    cx.abort();
                }
            },
        );
    }
}
