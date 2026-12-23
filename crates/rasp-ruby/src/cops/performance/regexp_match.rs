use std::cell::OnceCell;
use std::collections::HashMap;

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
    LAST_MATCH = r"{(send (const {nil? cbase} :Regexp) :last_match _?) ({back_ref nth_ref} _) (gvar {:$~ :$MATCH :$PREMATCH :$POSTMATCH :$LAST_PAREN_MATCH :$LAST_MATCH_INFO})}";
}

const SCOPES: &[Kind] = &[Kind::Def, Kind::Defs, Kind::Class, Kind::Module];
const LITERALS: &[Kind] = &[Kind::Const, Kind::Regexp, Kind::Str, Kind::Sym];

#[derive(Default)]
struct RegexpMatch {
    scopes: OnceCell<HashMap<Option<u32>, Scope>>,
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

fn scope_of(node: Node<'_>) -> Option<u32> {
    node.ancestor_of(SCOPES).map(Node::id)
}

fn scopes(root: Option<Node<'_>>) -> HashMap<Option<u32>, Scope> {
    let mut scopes: HashMap<_, Scope> = HashMap::new();
    for node in root.into_iter().flat_map(Node::each_node) {
        if is_match(node) {
            let scope = scopes.entry(scope_of(node)).or_default();
            scope.matches.push((position(node), node.begin_pos()));
        } else if LAST_MATCH.matches(node) {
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
        cx.add(condition, message, |fix| {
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
