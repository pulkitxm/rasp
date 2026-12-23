use super::rbs_comment::annotation_after;
use super::replacement::replaced;
use super::scope::is_statically_scoped;
use super::unwrapped_let::unwrap;
use super::version::is_sorbet_at_least;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::file::Comment;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Casgn],
    autocorrect: true,
    make: |cx| {
        Box::new(RedundantTLetForLiteral {
            infers_collections: is_sorbet_at_least(cx, "0.6.13304"),
        })
    },
    ..CopDef::new("Sorbet/RedundantTLetForLiteral")
};

crate::patterns! {
    ASSERTION = r"(casgn _ _ $(send (const {nil? cbase} :T) :let $_ $_))";
    CLASS = r"(const nil? $_)";
}

crate::regexes! {
    SPACES = r"\s+";
    TRAILING_COMMA = r",([)\]}])";
    RBS_ARRAY = r"\AArray\[(?:.+)\]\z";
    RBS_ARRAY_OF_TUPLES = r"\AArray\[\[.*\]\]\z";
}

struct RedundantTLetForLiteral {
    infers_collections: bool,
}

fn element_class(node: Node<'_>) -> Option<&'static str> {
    Some(match node.kind() {
        Kind::Str | Kind::Dstr => "String",
        Kind::Sym | Kind::Dsym => "Symbol",
        Kind::Float => "Float",
        Kind::Int => "Integer",
        _ => return None,
    })
}

fn literal_class(node: Node<'_>) -> Option<&'static str> {
    if node.is(Kind::Regexp) {
        Some("Regexp")
    } else {
        element_class(node)
    }
}

fn frozen(node: Node<'_>) -> Option<Node<'_>> {
    let is_frozen = node.is(Kind::Send) && node.is_method("freeze");
    node.receiver().filter(|_| is_frozen)
}

fn is_inferable_array(node: Node<'_>) -> bool {
    let is_inferable = |element: Node<'_>| {
        element_class(element).is_some()
            || element.is_any(&[Kind::True, Kind::False, Kind::Nil])
            || is_inferable_array(element)
    };
    node.is(Kind::Array) && node.child_count() > 0 && node.child_nodes().all(is_inferable)
}

fn inferred_array_type(node: Node<'_>) -> Option<String> {
    let mut classes = node.child_nodes().map(element_class);
    let first = classes.next()??;
    classes
        .all(|class| class == Some(first))
        .then(|| format!("Array[{first}]"))
}

fn is_array_type(kind: Node<'_>) -> bool {
    kind.is(Kind::Send)
        && kind.is_method("[]")
        && kind
            .receiver()
            .is_some_and(|receiver| absolute(receiver.source()) == "T::Array")
}

fn absolute(source: &str) -> &str {
    source.strip_prefix("::").unwrap_or(source)
}

fn normalized(source: &str) -> String {
    replaced(&replaced(source, &SPACES, ""), &TRAILING_COMMA, "")
}

fn is_redundant_array_type(value: Node<'_>, kind: Node<'_>) -> bool {
    let array = frozen(value).unwrap_or(value);
    let arguments = kind.arguments();
    let is_of_tuples = is_array_type(kind) && arguments.len() == 1 && arguments[0].is(Kind::Array);
    if !is_inferable_array(array) || is_of_tuples {
        return false;
    }
    if !array.same(value) {
        return is_array_type(kind);
    }
    let kind = normalized(kind.source());
    inferred_array_type(array)
        .is_some_and(|inferred| absolute(&kind).strip_prefix("T::") == Some(inferred.as_str()))
}

impl RedundantTLetForLiteral {
    fn inferable_literal<'a>(&self, value: Node<'a>) -> Option<Node<'a>> {
        if value.is(Kind::Send) {
            frozen(value).filter(|literal| self.infers_collections && literal.is(Kind::Regexp))
        } else {
            Some(value)
        }
    }

    fn redundant_type(&self, value: Node<'_>, kind: Node<'_>) -> Option<&'static str> {
        let class = CLASS.captures(kind);
        let literal = self.inferable_literal(value).and_then(literal_class);
        if let Some(literal) = literal
            && class.is_some_and(|class| class[0].sym() == literal)
        {
            return Some(literal);
        }
        (self.infers_collections && is_redundant_array_type(value, kind)).then_some("Array")
    }

    fn redundant_annotation(&self, value: Node<'_>, annotation: &str) -> Option<&'static str> {
        let annotation = normalized(annotation);
        let kind = absolute(&annotation);
        if let Some(literal) = self.inferable_literal(value).and_then(literal_class) {
            return (literal == kind).then_some(literal);
        }
        let array = frozen(value).unwrap_or(value);
        if !self.infers_collections
            || !is_inferable_array(array)
            || RBS_ARRAY_OF_TUPLES.is_match(kind)
        {
            return None;
        }
        let is_redundant = if array.same(value) {
            inferred_array_type(array).as_deref() == Some(kind)
        } else {
            RBS_ARRAY.is_match(kind)
        };
        is_redundant.then_some("Array")
    }
}

fn message(annotation: &str, kind: &str) -> String {
    format!("Redundant {annotation} for {kind} literal. Sorbet can infer this type automatically.")
}

fn remove_annotation<'a>(cx: &Cx<'a>, node: Node<'a>, comment: Comment<'a>, kind: &str) {
    cx.add(comment, message("RBS annotation", kind), |fix| {
        fix.remove(comment.range.with_begin(node.end_pos()));
    });
}

impl<'a> Cop<'a> for RedundantTLetForLiteral {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(assigned) = node.expression().filter(|_| is_statically_scoped(node)) else {
            return;
        };
        let assertion = ASSERTION.captures(node);
        let parts = assertion.and_then(|found| Some((found[1].node()?, found[2].node()?)));
        if let Some((value, kind)) = parts
            && let Some(class) = self.redundant_type(value, kind)
        {
            cx.add(assigned, message("`T.let`", class), |fix| {
                unwrap(cx, fix, assigned, value);
            });
        }
        if let Some((comment, annotation)) = annotation_after(cx, node)
            && let Some(kind) = self.redundant_annotation(assigned, annotation)
        {
            remove_annotation(cx, node, comment, kind);
        }
    }
}
