use oxc_ast::ast::{ArrayPatternElement, BindingIdentifier, BindingPattern, VariableDeclarator};
use oxc_ecmascript::BoundNames;
use oxc_semantic::SymbolId;
use oxc_span::{GetSpan, Span};

/// Returns whether an initializer on `decl`, or the `for-in`/`for-of` loop it heads,
/// assigns to `symbol_id`.
///
/// A declarator's identifiers carry the bindings they assign. That is usually the declared
/// binding, but in `catch (e) { var e = 1 }` the identifier carries the catch parameter:
/// the `var` declares a separate enclosing binding (see `Scoping::catch_var_binding`),
/// while `= 1` assigns to `e` in the catch.
///
/// `span` is where `symbol_id` is declared. The identifier there answers for almost every
/// symbol, so a long pattern is not searched once for each of its symbols.
pub fn declarator_initializes(decl: &VariableDeclarator, symbol_id: SymbolId, span: Span) -> bool {
    if binding_identifier_at(&decl.id, span).is_some_and(|ident| ident.symbol_id() == symbol_id) {
        return true;
    }
    let mut initializes = false;
    decl.id.bound_names(&mut |ident| initializes |= ident.symbol_id() == symbol_id);
    initializes
}

/// The identifier that `pattern` binds at `span`.
fn binding_identifier_at<'a, 'b>(
    pattern: &'b BindingPattern<'a>,
    span: Span,
) -> Option<&'b BindingIdentifier<'a>> {
    let mut pattern = pattern;
    loop {
        pattern = match pattern {
            BindingPattern::BindingIdentifier(ident) => {
                return (ident.span == span).then_some(ident);
            }
            BindingPattern::AssignmentPattern(assignment) => &assignment.left,
            BindingPattern::ObjectPattern(obj) => {
                match position_containing(&obj.properties, span) {
                    Some(position) => &obj.properties[position].value,
                    None => &obj.rest.as_ref()?.argument,
                }
            }
            BindingPattern::ArrayPattern(arr) => match position_containing(&arr.elements, span) {
                Some(position) => ArrayPatternElement::as_binding_pattern(&arr.elements[position])?,
                None => &arr.rest.as_ref()?.argument,
            },
        };
    }
}

/// The position of the element of `list` that contains `span`. The elements are in source order.
pub fn position_containing<T: GetSpan>(list: &[T], span: Span) -> Option<usize> {
    let position = list.partition_point(|element| element.span().end < span.end);
    list.get(position)
        .is_some_and(|element| element.span().contains_inclusive(span))
        .then_some(position)
}
