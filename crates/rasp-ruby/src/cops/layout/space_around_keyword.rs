use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::{Range, is_space};

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Send,
        Kind::Zsuper,
        Kind::Defined,
        Kind::IfGuard,
        Kind::UnlessGuard,
        Kind::Preexe,
        Kind::Postexe,
        Kind::While,
        Kind::Until,
        Kind::Super,
        Kind::Yield,
        Kind::Or,
        Kind::And,
        Kind::Kwbegin,
        Kind::Return,
        Kind::Break,
        Kind::Next,
        Kind::Case,
        Kind::Rescue,
        Kind::Resbody,
        Kind::Ensure,
        Kind::For,
        Kind::When,
        Kind::CaseMatch,
        Kind::InPattern,
        Kind::MatchPattern,
        Kind::MatchPatternP,
        Kind::If,
        Kind::Block,
    ],
    methods: &["!"],
    autocorrect: true,
    make: |_| Box::new(SpaceAroundKeyword),
    ..CopDef::new("Layout/SpaceAroundKeyword")
};

struct SpaceAroundKeyword;

fn locations(node: Node<'_>, cx: &Cx<'_>) -> &'static [LocKey] {
    match node.kind() {
        Kind::And | Kind::Or if !node.is_semantic_operator() => &[],
        Kind::MatchPattern if cx.ruby >= 30 => &[],
        Kind::Send if !node.is_prefix_not() => &[],
        Kind::Send => &[LocKey::Selector],
        Kind::And | Kind::Or | Kind::MatchPattern | Kind::MatchPatternP => &[LocKey::Operator],
        Kind::Case | Kind::CaseMatch => &[LocKey::Keyword, LocKey::Else],
        Kind::If => &[LocKey::Keyword, LocKey::Else, LocKey::Begin, LocKey::End],
        Kind::Rescue => &[LocKey::Else],
        Kind::While | Kind::Until => &[LocKey::Begin, LocKey::End, LocKey::Keyword],
        Kind::Block | Kind::Numblock | Kind::Itblock | Kind::For | Kind::Kwbegin => {
            &[LocKey::Begin, LocKey::End]
        }
        _ => &[LocKey::Keyword],
    }
}

fn is_space_before_missing(range: Range<'_>) -> bool {
    range
        .src
        .char_before(range.begin_pos())
        .is_some_and(|c| !is_space(c) && !"(|{[;,*=".contains(c))
}

fn is_space_after_missing(range: Range<'_>) -> bool {
    let rest = range.src.from(range.end_pos());
    let Some(next) = rest.chars().next() else {
        return false;
    };
    let accepted = match range.source() {
        "super" => next == '[' || next == '(' || rest.starts_with("::"),
        "yield" => next == '[' || next == '(',
        "break" | "defined?" | "next" | "not" | "rescue" => next == '(',
        _ => false,
    };
    !accepted && !rest.starts_with("&.") && !is_space(next) && !";,#\\)}].".contains(next)
}

fn is_preceded_by_operator(node: Node<'_>) -> bool {
    for ancestor in node.ancestors() {
        match ancestor.kind() {
            Kind::And | Kind::Or | Kind::Irange | Kind::Erange => return true,
            Kind::Send if ancestor.is_operator_method() => return true,
            Kind::Send => {}
            _ => return false,
        }
    }
    false
}

fn is_tight_block_brace(cx: &Cx<'_>, node: Node<'_>, range: Range<'_>) -> bool {
    let config = cx.all.for_cop("Layout/SpaceBeforeBlockBraces");
    node.parent().is_some_and(|parent| {
        parent.is_any_block()
            && parent
                .loc_begin()
                .is_some_and(|begin| begin.begin_pos() == range.end_pos())
    }) && config.bool("Enabled") != Some(false)
        && config.str("EnforcedStyle") == Some("no_space")
}

fn require_before<'a>(cx: &Cx<'a>, range: Range<'a>) {
    let message = format!("Space before keyword `{}` is missing.", range.source());
    cx.add(range, message, |fix| fix.insert_before(range, " "));
}

fn check_keyword<'a>(cx: &Cx<'a>, node: Node<'a>, range: Range<'a>) {
    if is_space_before_missing(range) && !is_preceded_by_operator(node) {
        require_before(cx, range);
    }
    if is_space_after_missing(range) && !is_tight_block_brace(cx, node, range) {
        let message = format!("Space after keyword `{}` is missing.", range.source());
        cx.add(range, message, |fix| fix.insert_after(range, " "));
    }
}

impl<'a> Cop<'a> for SpaceAroundKeyword {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let begin_keyword = match node.kind() {
            Kind::If => Some("then"),
            Kind::Kwbegin => None,
            _ => Some("do"),
        };
        for &key in locations(node, cx) {
            let Some(range) = node.loc(key) else {
                continue;
            };
            let applies = match key {
                LocKey::Begin => begin_keyword.is_none_or(|keyword| range.is(keyword)),
                LocKey::End => begin_keyword != Some("do") || node.loc_is(LocKey::Begin, "do"),
                _ => true,
            };
            if !applies {
                continue;
            }
            if key != LocKey::End {
                check_keyword(cx, node, range);
            } else if is_space_before_missing(range) {
                require_before(cx, range);
            }
        }
    }
}
