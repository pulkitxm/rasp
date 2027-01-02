use std::cell::OnceCell;

use rustc_hash::FxHashMap;

use super::last_match::{LastMatch, is_last_match, scope_of};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::regexp_captures::regexp_captures;
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If, Kind::Case],
    min_ruby: 24,
    autocorrect: true,
    incompatible: &["Performance/ConstantRegexp"],
    make: |_| Box::new(RegexpMatch::default()),
    ..CopDef::new("Performance/RegexpMatch")
};

crate::patterns! {
    METHOD = r"{(send _ :match {regexp str sym}) (send {regexp str sym} :match _) (send _ :match _ int)}";
    OPERATOR = r"{(send !nil? {:=~ :!~} !nil?) (send (regexp (str _) {(regopt) (regopt _)}) :=== !nil?)}";
}

const LITERALS: &[Kind] = &[Kind::Const, Kind::Regexp, Kind::Str, Kind::Sym];

#[derive(Default)]
struct RegexpMatch {
    scopes: OnceCell<FxHashMap<Option<u32>, Scope>>,
    last_match: LastMatch,
}

#[derive(Default)]
struct Scope {
    matches: Vec<(usize, usize)>,
    uses: Vec<usize>,
}

fn is_match_without_names(node: Node<'_>) -> bool {
    node.is(Kind::MatchWithLvasgn)
        && node
            .node(0)
            .is_some_and(|regexp| regexp_captures(regexp).named == 0)
}

fn is_match(node: Node<'_>) -> bool {
    if node.is(Kind::Send) {
        METHOD.matches(node) || OPERATOR.matches(node)
    } else {
        is_match_without_names(node)
    }
}

fn position(node: Node<'_>) -> usize {
    node.parent()
        .filter(|parent| parent.is(Kind::If) && parent.is_modifier_form())
        .and_then(Node::if_branch)
        .unwrap_or(node)
        .begin_pos()
}

fn scopes(root: Option<Node<'_>>) -> FxHashMap<Option<u32>, Scope> {
    let mut scopes: FxHashMap<_, Scope> = FxHashMap::default();
    for node in root.into_iter().flat_map(Node::each_node) {
        if is_match(node) {
            let scope = scopes.entry(scope_of(node)).or_default();
            scope.matches.push((position(node), node.begin_pos()));
        } else if is_last_match(node) {
            let scope = scopes.entry(scope_of(node)).or_default();
            scope.uses.push(node.begin_pos());
        }
    }
    for scope in scopes.values_mut() {
        scope.matches.sort_unstable();
        scope.uses.sort_unstable();
    }
    scopes
}

impl Scope {
    fn is_match_used(&self, at: usize) -> bool {
        let next = self
            .matches
            .partition_point(|(position, _)| *position <= at);
        let end = self
            .matches
            .get(next)
            .map_or(usize::MAX, |(_, begin)| *begin);
        let first = self.uses.partition_point(|begin| *begin < at);
        self.uses.get(first).is_some_and(|begin| *begin <= end)
    }
}

fn keeps_meaning(node: Node<'_>, cx: &Cx<'_>) -> bool {
    let is_regexp = |side: Option<Node<'_>>| side.is_some_and(|side| side.is(Kind::Regexp));
    if METHOD.matches(node) {
        let is_plain = is_regexp(node.receiver()) || is_regexp(node.first_argument());
        return is_plain && node.receiver().is_some();
    }
    if node.is(Kind::MatchWithLvasgn) {
        return true;
    }
    let every_object_matches = cx.ruby < 32;
    !node.is_method("===")
        && (is_regexp(node.receiver())
            || (is_regexp(node.first_argument())
                && !node.first_argument().is_some_and(Node::is_interpolation)
                && !every_object_matches
                && !node
                    .receiver()
                    .is_some_and(|receiver| receiver.is(Kind::Const))))
}

fn correct<'a>(fix: &mut Corrector<'a>, node: Node<'a>) -> Option<()> {
    if METHOD.matches(node) {
        fix.replace(node.loc_selector()?, "match?");
        return Some(());
    }
    let (receiver, argument) = if node.is(Kind::Send) {
        (node.receiver()?, node.first_argument()?)
    } else {
        (node.node(0)?, node.node(1)?)
    };
    let operator = receiver.range().end().with_end(argument.begin_pos());
    if receiver.is_any(LITERALS) {
        fix.replace(operator, ".match?(");
    } else if argument.is_any(LITERALS) {
        fix.replace(operator, ".match?(");
        fix.replace(receiver, argument.source());
        fix.replace(argument, receiver.source());
    } else {
        fix.replace(operator, "&.match?(");
    }
    if !operator.source().ends_with('(') {
        fix.insert_after(argument, ")");
    }
    if node.is(Kind::Send) && node.is_method("!~") {
        fix.insert_before(receiver, "!");
    }
    Some(())
}

impl RegexpMatch {
    fn check<'a>(&self, condition: Node<'a>, cx: &Cx<'a>) {
        if !is_match(condition) {
            return;
        }
        let scopes = self.scopes.get_or_init(|| scopes(cx.root));
        let scope = scopes.get(&scope_of(condition));
        if scope.is_some_and(|scope| scope.is_match_used(position(condition))) {
            return;
        }
        let current = condition
            .loc_selector()
            .map_or("=~", |selector| selector.source());
        let bang = if current == "!~" { "!" } else { "" };
        let message =
            format!("Use `{bang}match?` instead of `{current}` when `MatchData` is not used.");
        let is_needed = || self.last_match.may_be_read(condition, cx);
        cx.add(condition, message, |fix| {
            if cx.keeps_code() && (is_needed() || !keeps_meaning(condition, cx)) {
                return;
            }
            if correct(fix, condition).is_none() {
                cx.abort();
            }
        });
    }
}

impl<'a> Cop<'a> for RegexpMatch {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::If) {
            if let Some(condition) = node.condition() {
                self.check(condition, cx);
            }
        } else if node.condition().is_none() {
            for condition in node.when_branches().into_iter().flat_map(Node::conditions) {
                self.check(condition, cx);
            }
        }
    }
}
