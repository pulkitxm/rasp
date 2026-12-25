use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;

const SUBSET_METHODS: &[&str] = &["==", "!=", "eql?", "include?"];
const ACTIVE_SUPPORT_SUBSET_METHODS: &[&str] = &["in?", "exclude?"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Subset {
    Except,
    Slice,
}

struct Filter<'a> {
    key_name: &'a str,
    value_name: Option<&'a str>,
    test: Node<'a>,
    is_negated: bool,
}

fn is_negation(node: Node<'_>) -> bool {
    node.is(Kind::Send) && node.child_count() == 2 && node.is_method("!")
}

fn is_variable(node: Option<Node<'_>>, name: Option<&str>) -> bool {
    node.is_some_and(|node| node.is(Kind::Lvar) && node.sym(0) == name)
}

fn filter<'a>(block: Node<'a>) -> Option<Filter<'a>> {
    let call = block.send_node().filter(|_| block.is(Kind::Block))?;
    let [key, value] = *block.arguments() else {
        return None;
    };
    let is_plain =
        call.is_call() && call.child_count() == 2 && key.is(Kind::Arg) && value.is(Kind::Arg);
    let body = block.body().filter(|_| is_plain)?;
    let is_negated = is_negation(body);
    let test = if is_negated { body.receiver()? } else { body };
    let key_name = key.sym(0)?;
    let compares_key = test.is(Kind::Send)
        && test.child_count() == 3
        && (is_variable(test.node(0), Some(key_name)) || is_variable(test.node(2), Some(key_name)));
    compares_key.then_some(Filter {
        key_name,
        value_name: value.sym(0),
        test,
        is_negated,
    })
}

fn is_range_receiver(cx: &Cx<'_>, test: Node<'_>) -> bool {
    let mut receiver = test.receiver();
    while let Some(node) = receiver.filter(|node| node.is(Kind::Begin)) {
        receiver = node.child_nodes().next();
    }
    if receiver.is_none() {
        cx.abort();
    }
    receiver.is_none_or(|node| node.kind().is_range())
}

fn is_subset_test(cx: &Cx<'_>, filter: &Filter<'_>) -> bool {
    let test = filter.test;
    let method = test.method_name();
    let is_supported = SUBSET_METHODS.contains(&method)
        || (ACTIVE_SUPPORT_SUBSET_METHODS.contains(&method)
            && cx.all.active_support_extensions_enabled());
    if !is_supported
        || test
            .first_argument()
            .is_some_and(|argument| argument.kind().is_range())
        || is_range_receiver(cx, test)
    {
        return false;
    }
    let tested = match method {
        "include?" | "exclude?" => test.first_argument(),
        "in?" => test.receiver(),
        _ => return true,
    };
    !is_variable(test.receiver(), filter.value_name)
        && !is_variable(test.first_argument(), filter.value_name)
        && tested.is_some_and(|tested| tested.source() == filter.key_name)
}

fn subset_of(node: Node<'_>, filter: &Filter<'_>) -> Subset {
    let method = filter.test.method_name();
    let is_included = |is_negated: bool| {
        if is_negated {
            method == "exclude?"
        } else {
            matches!(method, "include?" | "in?")
        }
    };
    let is_except = if node.is_method("reject") {
        matches!(method, "==" | "eql?") || is_included(filter.is_negated)
    } else {
        method == "!=" || is_included(!filter.is_negated)
    };
    if is_except {
        Subset::Except
    } else {
        Subset::Slice
    }
}

fn decorated_source(value: Node<'_>) -> String {
    let source = value.source();
    match value.kind() {
        Kind::Dsym => format!(":\"{source}\""),
        Kind::Dstr => format!("\"{source}\""),
        Kind::Sym => format!(":{source}"),
        Kind::Str => {
            let text = value.str_value().unwrap_or_default();
            format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
        }
        _ => format!("'{source}'"),
    }
}

fn key_source(key: Node<'_>) -> String {
    if key.is(Kind::Array) {
        let is_percent_literal = key.is_percent_literal();
        let sources: Vec<_> = key
            .child_nodes()
            .map(|value| {
                if is_percent_literal {
                    decorated_source(value)
                } else {
                    value.source().to_owned()
                }
            })
            .collect();
        return sources.join(", ");
    }
    let splat = if key.is_literal() { "" } else { "*" };
    format!("{splat}{}", key.source())
}

pub fn check_hash_subset<'a>(cx: &Cx<'a>, node: Node<'a>, wanted: Subset) {
    let Some((block, filter)) = node
        .parent()
        .and_then(|block| Some((block, filter(block)?)))
    else {
        return;
    };
    let test = filter.test;
    if !is_subset_test(cx, &filter) {
        return;
    }
    let Some((left, right)) = test.node(0).zip(test.node(2)) else {
        return;
    };
    let key = if left.source() == filter.key_name {
        right
    } else {
        left
    };
    let is_equality = test.is_method_in(&["==", "!="]);
    if (is_equality && !key.is_any(&[Kind::Sym, Kind::Str])) || subset_of(node, &filter) != wanted {
        return;
    }
    let Some((selector, end)) = node.loc_selector().zip(block.loc_end()) else {
        return;
    };
    let name = match wanted {
        Subset::Except => "except",
        Subset::Slice => "slice",
    };
    let preferred = format!("{name}({})", key_source(key));
    let range = selector.join(end);
    cx.add(range, format!("Use `{preferred}` instead."), |fix| {
        fix.replace(range, &preferred);
    });
}
