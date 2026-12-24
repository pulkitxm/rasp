use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;

const OMIT: &str = "Omit the hash value.";
const INCLUDE: &str = "Include the hash value.";
const DO_NOT_MIX_OMIT: &str = "Do not mix explicit and implicit hash values. Omit the hash value.";
const DO_NOT_MIX_INCLUDE: &str =
    "Do not mix explicit and implicit hash values. Include the hash value.";

const KEYWORDS: &[&str] = &[
    "__ENCODING__",
    "__FILE__",
    "__LINE__",
    "BEGIN",
    "END",
    "alias",
    "and",
    "begin",
    "break",
    "case",
    "class",
    "def",
    "do",
    "else",
    "elsif",
    "end",
    "ensure",
    "false",
    "for",
    "if",
    "in",
    "module",
    "next",
    "nil",
    "not",
    "or",
    "redo",
    "rescue",
    "retry",
    "return",
    "self",
    "super",
    "then",
    "true",
    "undef",
    "unless",
    "until",
    "when",
    "while",
    "yield",
];

crate::regexes! {
    ALNUM_ENDING = r#"[\p{Alnum}"']\z"#;
    WORD_SYMBOL = r"\A[_a-z]\w*[?!]?\z", "i";
}

#[derive(Debug)]
pub struct HashKeys {
    use_rockets_with_symbol_values: bool,
    prefer_rockets_for_non_alnum: bool,
    quoted_symbols: bool,
}

impl HashKeys {
    #[must_use]
    pub fn new(cx: &Cx<'_>) -> Self {
        Self {
            use_rockets_with_symbol_values: cx.config.truthy("UseHashRocketsWithSymbolValues"),
            prefer_rockets_for_non_alnum: cx
                .config
                .truthy("PreferHashRocketsForNonAlnumEndingSymbols"),
            quoted_symbols: cx.ruby > 21,
        }
    }

    #[must_use]
    pub fn is_rockets_forced(&self, pairs: &[Node<'_>]) -> bool {
        self.use_rockets_with_symbol_values
            && pairs
                .iter()
                .any(|pair| pair.value().is_some_and(|value| value.is(Kind::Sym)))
    }

    #[must_use]
    pub fn is_symbols(&self, pairs: &[Node<'_>]) -> bool {
        pairs.iter().all(|pair| {
            pair.key().is_some_and(|key| {
                key.kind().is_any_sym() && self.is_acceptable_symbol(key.source())
            })
        })
    }

    fn is_acceptable_symbol(&self, source: &str) -> bool {
        let name = source.strip_prefix(':').unwrap_or(source);
        if self.prefer_rockets_for_non_alnum && !ALNUM_ENDING.is_match(name) {
            return false;
        }
        let is_quoted = |quote| name.starts_with(quote) && name.ends_with(quote);
        WORD_SYMBOL.is_match(name) || (self.quoted_symbols && (is_quoted('\'') || is_quoted('"')))
    }

    fn is_rockets_enforced(&self, cx: &Cx<'_>, pairs: &[Node<'_>]) -> bool {
        self.is_rockets_forced(pairs)
            || match cx.style() {
                "hash_rockets" => true,
                "no_mixed_keys" => {
                    !self.is_symbols(pairs)
                        || pairs.first().is_some_and(|pair| pair.is_hash_rocket())
                }
                "ruby19_no_mixed_keys" => !self.is_symbols(pairs),
                _ => false,
            }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Value {
    Omitted,
    Needed,
    Omittable,
}

fn enforced_shorthand<'a>(cx: &Cx<'a>) -> &'a str {
    cx.config.str("EnforcedShorthandSyntax").unwrap_or("always")
}

fn key_source(pair: Node<'_>) -> &str {
    pair.key().map_or("", Node::source)
}

#[must_use]
pub fn is_keyword_value(pair: Node<'_>) -> bool {
    pair.key()
        .filter(|key| key.is(Kind::Sym))
        .and_then(|key| key.sym(0))
        .is_some_and(|name| KEYWORDS.contains(&name))
}

fn dispatch_ancestor(pair: Node<'_>) -> Option<Node<'_>> {
    pair.parent()?.parent().filter(|ancestor| {
        ancestor.is_any(&[Kind::Send, Kind::Csend, Kind::Super, Kind::Yield])
            && !ancestor.is_method_in(&["[]", "[]="])
    })
}

fn is_value_needed(pair: Node<'_>) -> bool {
    let (Some(key), Some(value)) = (pair.key(), pair.value()) else {
        return true;
    };
    !key.is(Kind::Sym)
        || is_value_needed_around_literal(pair)
        || !value.is_any(&[Kind::Send, Kind::Lvar])
        || key.source() != value.source()
        || key.source().ends_with(['!', '?'])
}

fn is_value_needed_around_literal(pair: Node<'_>) -> bool {
    let (Some(hash), Some(dispatch)) = (pair.parent(), dispatch_ancestor(pair)) else {
        return false;
    };
    let is_receiver = dispatch.is(Kind::Send) && dispatch.receiver() == Some(hash);
    !hash.is_braces()
        && !is_receiver
        && !dispatch.is_parenthesized()
        && dispatch.ancestors().any(Node::is_modifier_form)
}

fn is_last_expression(node: Node<'_>) -> bool {
    if !node.right_sibling().is_none() {
        return false;
    }
    let Some(assignment) = node.ancestors().find(|ancestor| ancestor.is_assignment()) else {
        return true;
    };
    match assignment.parent().filter(|parent| parent.is_assignment()) {
        Some(outer) => is_last_expression(outer),
        None => assignment.right_sibling().is_none(),
    }
}

fn is_parentheses_context(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        parent.is_any(&[
            Kind::Send,
            Kind::Csend,
            Kind::If,
            Kind::Super,
            Kind::Until,
            Kind::While,
            Kind::Yield,
        ])
    })
}

fn call_requiring_parentheses(pair: Node<'_>) -> Option<Node<'_>> {
    let last = pair.parent()?.pairs().pop()?;
    let call = dispatch_ancestor(pair)?;
    let is_required = key_source(last) == last.value().map_or("", Node::source)
        && !call.is_assignment_method()
        && !call.is_parenthesized()
        && !call.parent().is_some_and(Node::is_parenthesized)
        && (!is_last_expression(call) || is_parentheses_context(call));
    (is_required && call.has_arguments()).then_some(call)
}

fn register<'a>(cx: &Cx<'a>, pair: Node<'a>, message: &str, replacement: &str) {
    let Some(value) = pair.value() else {
        return;
    };
    cx.add(value, message, |fix| {
        fix.replace(pair, replacement);
        if pair.is_value_omission() {
            return;
        }
        let Some(call) = call_requiring_parentheses(pair) else {
            return;
        };
        if let Some(last) = call.last_argument().filter(|last| last.is(Kind::Hash))
            && let Some(selector) = call.loc_selector().or_else(|| call.loc_keyword())
            && let Some(first) = call.first_argument()
            && !pair.parent().is_some_and(Node::is_braces)
        {
            fix.replace(cx.range(selector.end_pos(), first.begin_pos()), "(");
            if last.pairs().last() == Some(&pair) {
                fix.insert_after(last, ")");
            }
        }
    });
}

fn omit<'a>(cx: &Cx<'a>, pair: Node<'a>, message: &str) {
    register(cx, pair, message, &format!("{}:", key_source(pair)));
}

fn include<'a>(cx: &Cx<'a>, pair: Node<'a>, message: &str) {
    let key = key_source(pair);
    register(cx, pair, message, &format!("{key}: {key}"));
}

pub fn check_pair<'a>(cx: &Cx<'a>, keys: &HashKeys, pair: Node<'a>) {
    let shorthand = enforced_shorthand(cx);
    if cx.ruby <= 30
        || ["either", "consistent", "either_consistent"].contains(&shorthand)
        || !pair
            .parent()
            .is_some_and(|hash| hash.is(Kind::Hash) && !keys.is_rockets_enforced(cx, &hash.pairs()))
    {
        return;
    }
    if shorthand == "always" {
        if !pair.is_value_omission() && !is_value_needed(pair) {
            omit(cx, pair, OMIT);
        }
    } else if pair.is_value_omission() && !is_keyword_value(pair) {
        include(cx, pair, INCLUDE);
    }
}

pub fn check_hash<'a>(cx: &Cx<'a>, keys: &HashKeys, hash: Node<'a>) {
    let shorthand = enforced_shorthand(cx);
    let pairs = hash.pairs();
    if cx.ruby <= 30
        || !["consistent", "either_consistent"].contains(&shorthand)
        || keys.is_rockets_enforced(cx, &pairs)
    {
        return;
    }
    let values: Vec<_> = pairs
        .into_iter()
        .map(|pair| {
            let value = if pair.is_value_omission() {
                Value::Omitted
            } else if is_value_needed(pair) {
                Value::Needed
            } else {
                Value::Omittable
            };
            (pair, value)
        })
        .collect();
    let of = |wanted: Value| {
        values
            .iter()
            .filter(move |(_, value)| *value == wanted)
            .map(|(pair, _)| *pair)
    };
    let is_mixed = values.windows(2).any(|pair| pair[0].1 != pair[1].1);
    if of(Value::Needed).next().is_some() {
        for pair in of(Value::Omitted).filter(|pair| !is_keyword_value(*pair)) {
            include(cx, pair, DO_NOT_MIX_INCLUDE);
        }
    } else if is_mixed {
        for pair in of(Value::Omittable) {
            omit(cx, pair, DO_NOT_MIX_OMIT);
        }
    } else if shorthand != "either_consistent" {
        for pair in of(Value::Omittable) {
            omit(cx, pair, OMIT);
        }
    }
}
