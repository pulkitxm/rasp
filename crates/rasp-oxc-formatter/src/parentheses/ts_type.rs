use oxc_allocator::ArenaVec;
use oxc_ast::ast::*;
use oxc_span::{GetSpan, Span};

use super::NeedsParentheses;
use crate::{
    ast_nodes::{AstNode, AstNodeKind, AstNodes},
    formatter::JsFormatter,
};

/// Looks through single-member `TSUnionType` and `TSIntersectionType` to find the effective parent.
///
/// In Prettier's AST (Babel), single-member unions/intersections (e.g., from leading `|` in
/// `(| number)[]`) don't exist — the parser unwraps them. In oxc's AST, they do exist, so inner
/// types need to "see through" them when checking `needs_parentheses` to get the correct parent
/// context.
pub fn effective_parent<'b, 'a>(parent: &'b AstNodes<'b, 'a>) -> &'b AstNodes<'b, 'a> {
    match parent {
        AstNodes::TSUnionType(union) if union.types.len() <= 1 => effective_parent(union.parent()),
        AstNodes::TSIntersectionType(intersection) if intersection.types.len() <= 1 => {
            effective_parent(intersection.parent())
        }
        other => other,
    }
}

impl NeedsParentheses<'_> for AstNode<'_, '_, TSType<'_>> {
    fn needs_parentheses(&self, f: &JsFormatter<'_, '_>) -> bool {
        match self.as_kind() {
            AstNodeKind::TSFunctionType(it) => it.needs_parentheses(f),
            AstNodeKind::TSInferType(it) => it.needs_parentheses(f),
            AstNodeKind::TSConstructorType(it) => it.needs_parentheses(f),
            AstNodeKind::TSUnionType(it) => it.needs_parentheses(f),
            AstNodeKind::TSIntersectionType(it) => it.needs_parentheses(f),
            AstNodeKind::TSConditionalType(it) => it.needs_parentheses(f),
            AstNodeKind::TSTypeOperator(it) => it.needs_parentheses(f),
            AstNodeKind::TSTypeQuery(it) => it.needs_parentheses(f),
            _ => {
                // TODO: incomplete
                false
            }
        }
    }
}

impl NeedsParentheses<'_> for AstNode<'_, '_, TSFunctionType<'_>> {
    #[inline]
    fn needs_parentheses(&self, f: &JsFormatter<'_, '_>) -> bool {
        let parent = effective_parent(self.parent());

        // TSFunctionType needs parens when used as an arrow function's return type
        // to resolve syntactic ambiguity: `(): () => void => ...` is ambiguous without parens.
        // TSConstructorType does NOT need this — the `new` keyword is unambiguous.
        //
        // https://github.com/prettier/prettier/blob/812a4d0071270f61a7aa549d625b618be7e09d71/src/language-js/parentheses/needs-parentheses.js#L514-L525
        if let AstNodes::TSTypeAnnotation(type_annotation) = parent
            && matches!(type_annotation.parent(), AstNodes::ArrowFunctionExpression(_))
        {
            return true;
        }

        // A generic function type after these `<`s would print `<<`, which TypeScript reads as a left shift;
        // only these owners' type arguments are parsed without splitting it back (`tryParseTypeArguments`).
        // Containment, since `parent` looks through a single-member union.
        // (DIVERGENCES.md#generic-function-type-after-lt-parens)
        if self.type_parameters.is_some()
            && match parent {
                AstNodes::TSTypeAssertion(_) => true,
                AstNodes::TSTypeParameterInstantiation(args) => {
                    matches!(
                        args.parent(),
                        AstNodes::Class(_)
                            | AstNodes::TSClassImplements(_)
                            | AstNodes::TSInterfaceHeritage(_)
                            | AstNodes::TSTypeQuery(_)
                            | AstNodes::JSXOpeningElement(_)
                    ) && args.params[0].span().contains_inclusive(self.span)
                }
                _ => false,
            }
        {
            return true;
        }

        function_like_type_needs_parentheses(self.span(), parent)
            || FunctionLike::from(self.as_ref()).needs_parentheses_behind_extends(
                self.span(),
                parent,
                f,
            )
    }
}

impl NeedsParentheses<'_> for AstNode<'_, '_, TSInferType<'_>> {
    fn needs_parentheses(&self, _f: &JsFormatter<'_, '_>) -> bool {
        let parent = effective_parent(self.parent());
        match parent {
            AstNodes::TSIntersectionType(_) | AstNodes::TSUnionType(_) => {
                self.type_parameter.constraint.is_some()
            }
            AstNodes::TSRestType(_) => false,
            _ => operator_type_or_higher_needs_parens(self.span, parent),
        }
    }
}

impl NeedsParentheses<'_> for AstNode<'_, '_, TSConstructorType<'_>> {
    #[inline]
    fn needs_parentheses(&self, f: &JsFormatter<'_, '_>) -> bool {
        let parent = effective_parent(self.parent());
        function_like_type_needs_parentheses(self.span(), parent)
            || FunctionLike::from(self.as_ref()).needs_parentheses_behind_extends(
                self.span(),
                parent,
                f,
            )
    }
}

impl NeedsParentheses<'_> for AstNode<'_, '_, TSUnionType<'_>> {
    fn needs_parentheses(&self, _f: &JsFormatter<'_, '_>) -> bool {
        // Single-member unions are transparent (formatted as just the member).
        // In Prettier/Babel, these don't exist in the AST.
        if self.types.len() <= 1 {
            return false;
        }
        match effective_parent(self.parent()) {
            AstNodes::TSUnionType(union) => union.types.len() > 1,
            AstNodes::TSIntersectionType(intersection) => intersection.types.len() > 1,
            parent => operator_type_or_higher_needs_parens(self.span(), parent),
        }
    }
}

/// The parts that a function type and a constructor type share
struct FunctionLike<'t, 'a> {
    this_param: Option<&'t TSThisParameter<'a>>,
    params: &'t FormalParameters<'a>,
    type_parameters: Option<&'t TSTypeParameterDeclaration<'a>>,
    returned: &'t TSType<'a>,
}

impl<'t, 'a> From<&'t TSFunctionType<'a>> for FunctionLike<'t, 'a> {
    fn from(function: &'t TSFunctionType<'a>) -> Self {
        Self {
            this_param: function.this_param.as_deref(),
            params: &function.params,
            type_parameters: function.type_parameters.as_deref(),
            returned: &function.return_type.type_annotation,
        }
    }
}

impl<'t, 'a> From<&'t TSConstructorType<'a>> for FunctionLike<'t, 'a> {
    fn from(constructor: &'t TSConstructorType<'a>) -> Self {
        Self {
            this_param: None,
            params: &constructor.params,
            type_parameters: constructor.type_parameters.as_deref(),
            returned: &constructor.return_type.type_annotation,
        }
    }
}

impl FunctionLike<'_, '_> {
    /// TypeScript reads no conditional type behind the `extends` of a conditional type and of an `infer`:
    /// - `A extends ((a: B extends C ? 1 : 2) => D) ? 1 : 2`
    /// - `A extends (() => infer U extends B) ? 1 : 2`, where the `?` would follow the constraint
    fn needs_parentheses_behind_extends(
        &self,
        span: Span,
        parent: &AstNodes<'_, '_>,
        f: &JsFormatter<'_, '_>,
    ) -> bool {
        let (start, is_before_question_mark) = match parent {
            AstNodes::TSConditionalType(conditional) if is_extends_type(span, parent) => {
                (conditional.check_type.span().end, true)
            }
            AstNodes::TSTypeParameter(parameter)
                if parameter
                    .constraint
                    .as_ref()
                    .is_some_and(|constraint| constraint.span().contains_inclusive(span)) =>
            {
                let AstNodes::TSInferType(infer) = parameter.parent() else {
                    return false;
                };
                (infer.span.start, is_extends_type(infer.span, effective_parent(infer.parent())))
            }
            _ => return false,
        };
        let needs_parentheses = |is_verbatim| {
            self.holds_bare_conditional(is_verbatim)
                || (is_before_question_mark && ends_in_constraint(self.returned, is_verbatim))
        };
        needs_parentheses(false)
            || (holds_ignore_comment(start, span, f) && needs_parentheses(true))
    }

    /// Whether a conditional type stands right in the parameters, or in those of a function type that is
    /// the type of a parameter itself.
    fn holds_bare_conditional(&self, is_verbatim: bool) -> bool {
        let is_annotated = |annotation: Option<&TSTypeAnnotation<'_>>| {
            annotation.is_some_and(|annotation| {
                reads_bare_conditional(&annotation.type_annotation, is_verbatim)
            })
        };
        self.this_param.is_some_and(|this| is_annotated(this.type_annotation.as_deref()))
            || self.params.items.iter().any(|item| is_annotated(item.type_annotation.as_deref()))
            || self
                .params
                .rest
                .as_ref()
                .is_some_and(|rest| is_annotated(rest.type_annotation.as_deref()))
            || self.type_parameters.is_some_and(|declaration| {
                declaration.params.iter().any(|parameter| {
                    parameter
                        .default
                        .as_ref()
                        .is_some_and(|default| reads_bare_conditional(default, is_verbatim))
                        // A conditional type as the constraint itself prints its own parentheses
                        || parameter.constraint.as_ref().is_some_and(|constraint| {
                            (is_verbatim || !matches!(constraint, TSType::TSConditionalType(_)))
                                && reads_bare_conditional(constraint, is_verbatim)
                        })
                })
            })
    }
}

/// Whether a part of the type at `span` can print as the source has it, without the parentheses that the formatter adds.
/// `start` is where the comments in front of the type can start.
fn holds_ignore_comment(start: u32, span: Span, f: &JsFormatter<'_, '_>) -> bool {
    let comments = f.context().comments();
    comments
        .all_comments_in_range(start, span.end)
        .any(|comment| comments.is_suppression_comment(comment))
        || comments.has_any_trailing_suppression_comment(span.end)
}

fn reads_bare_conditional(ty: &TSType<'_>, is_verbatim: bool) -> bool {
    match without_lone_operator(ty) {
        TSType::TSConditionalType(_) => true,
        TSType::TSFunctionType(function) => {
            FunctionLike::from(&**function).holds_bare_conditional(is_verbatim)
        }
        TSType::TSConstructorType(constructor) => {
            FunctionLike::from(&**constructor).holds_bare_conditional(is_verbatim)
        }
        _ => false,
    }
}

/// Whether the last type that `returned` prints is an `infer U extends X` without parentheses,
/// also behind `x is` and in the function types that it returns.
/// The `?` of a conditional type can't follow it.
fn ends_in_constraint(mut returned: &TSType<'_>, is_verbatim: bool) -> bool {
    loop {
        returned = match without_lone_operator(returned) {
            TSType::TSInferType(infer) => return infer.type_parameter.constraint.is_some(),
            TSType::TSConditionalType(conditional) => &conditional.false_type,
            TSType::TSFunctionType(function) => &function.return_type.type_annotation,
            TSType::TSConstructorType(constructor) => &constructor.return_type.type_annotation,
            TSType::TSTypePredicate(predicate) => match &predicate.type_annotation {
                Some(named) => &named.type_annotation,
                None => return false,
            },
            // The formatter puts parentheses around an `infer` with a constraint in these
            TSType::TSUnionType(union) if is_verbatim => &union.types[union.types.len() - 1],
            TSType::TSIntersectionType(intersection) if is_verbatim => {
                &intersection.types[intersection.types.len() - 1]
            }
            TSType::TSTypeOperatorType(operator) if is_verbatim => &operator.type_annotation,
            _ => return false,
        };
    }
}

/// A union or an intersection of one member prints only the member
fn without_lone_operator<'t, 'a>(mut ty: &'t TSType<'a>) -> &'t TSType<'a> {
    loop {
        ty = match ty {
            TSType::TSUnionType(union) if union.types.len() == 1 => &union.types[0],
            TSType::TSIntersectionType(intersection) if intersection.types.len() == 1 => {
                &intersection.types[0]
            }
            _ => return ty,
        };
    }
}

fn is_extends_type(span: Span, parent: &AstNodes<'_, '_>) -> bool {
    matches!(parent, AstNodes::TSConditionalType(conditional)
        if conditional.extends_type.span().contains_inclusive(span))
}

/// Returns `true` if a function-like TS type (TSFunctionType, TSConstructorType)
/// needs parentheses based on their parent context.
///
/// Note: The arrow-function-return-type case is handled separately by each caller,
/// because only `TSFunctionType` needs parens there (syntactic ambiguity with `=>`),
/// while `TSConstructorType` does not (the `new` keyword is unambiguous).
///
/// Ported from Biome's function_like_type_needs_parentheses
fn function_like_type_needs_parentheses<'a>(span: Span, parent: &'a AstNodes<'_, 'a>) -> bool {
    match parent {
        // The operand in front of `extends`, see [`FunctionLike`] for the one behind it
        AstNodes::TSConditionalType(conditional) => {
            conditional.check_type().span().contains_inclusive(span)
        }
        AstNodes::TSUnionType(union) => union.types.len() > 1,
        AstNodes::TSIntersectionType(intersection) => intersection.types.len() > 1,
        _ => operator_type_or_higher_needs_parens(span, parent),
    }
}

/// Returns `true` if a TS primary type needs parentheses
/// This is for types that have higher precedence operators as parents
fn operator_type_or_higher_needs_parens(span: Span, parent: &AstNodes) -> bool {
    match parent {
        // These parent types always require parentheses for their operands
        AstNodes::TSArrayType(_)
        | AstNodes::TSTypeOperator(_)
        | AstNodes::TSRestType(_)
        | AstNodes::TSOptionalType(_) => true,
        // `[A | (infer B)?]`, where the last member of a union takes the `?`
        AstNodes::JSDocNullableType(nullable) => nullable.postfix,
        // Indexed access requires parens if this is the object type
        AstNodes::TSIndexedAccessType(indexed) => {
            indexed.object_type.span().contains_inclusive(span)
        }
        _ => false,
    }
}

impl NeedsParentheses<'_> for AstNode<'_, '_, TSIntersectionType<'_>> {
    fn needs_parentheses(&self, _f: &JsFormatter<'_, '_>) -> bool {
        // Single-member intersections are transparent (formatted as just the member).
        if self.types.len() <= 1 {
            return false;
        }
        match effective_parent(self.parent()) {
            AstNodes::TSUnionType(union) => union.types.len() > 1,
            AstNodes::TSIntersectionType(intersection) => intersection.types.len() > 1,
            parent => operator_type_or_higher_needs_parens(self.span(), parent),
        }
    }
}

/// Whether a suppressed type needs parentheses.
/// A union of one member keeps its `|` when it prints verbatim, so it is not transparent there:
/// `X | (| Y)` and `(| keyof A)[]` keep the parentheses that they have in the source.
pub fn suppressed_type_needs_parentheses(
    ty: &AstNode<'_, '_, TSType<'_>>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    match ty.as_kind() {
        AstNodeKind::TSUnionType(union) => suppressed_union_needs_parentheses(&union, f),
        AstNodeKind::TSIntersectionType(intersection) => {
            suppressed_intersection_needs_parentheses(&intersection, f)
        }
        _ => ty.needs_parentheses(f),
    }
}

/// See [`suppressed_type_needs_parentheses`].
pub fn suppressed_union_needs_parentheses(
    union: &AstNode<'_, '_, TSUnionType<'_>>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    if union.types.len() != 1 {
        return union.needs_parentheses(f);
    }
    matches!(effective_parent(union.parent()), AstNodes::TSUnionType(_))
        || sole_member_needs_parentheses(&union.types(), union.span, union.parent(), f)
}

/// See [`suppressed_type_needs_parentheses`].
pub fn suppressed_intersection_needs_parentheses(
    intersection: &AstNode<'_, '_, TSIntersectionType<'_>>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    if intersection.types.len() != 1 {
        return intersection.needs_parentheses(f);
    }
    let types = intersection.types();
    sole_member_needs_parentheses(&types, intersection.span, intersection.parent(), f)
}

fn sole_member_needs_parentheses(
    types: &AstNode<'_, '_, ArenaVec<'_, TSType<'_>>>,
    span: Span,
    parent: &AstNodes<'_, '_>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    match effective_parent(parent) {
        AstNodes::TSIntersectionType(_) => true,
        AstNodes::TSRestType(_) => false,
        parent => {
            operator_type_or_higher_needs_parens(span, parent)
                || types.iter().any(|member| {
                    member.span().end == span.end && suppressed_type_needs_parentheses(&member, f)
                })
        }
    }
}

impl NeedsParentheses<'_> for AstNode<'_, '_, TSConditionalType<'_>> {
    fn needs_parentheses(&self, _f: &JsFormatter<'_, '_>) -> bool {
        let parent = effective_parent(self.parent());
        match parent {
            AstNodes::TSConditionalType(ty) => {
                ty.extends_type().span().contains_inclusive(self.span())
                    || ty.check_type().span().contains_inclusive(self.span())
            }
            // A conditional type is not allowed bare in a type parameter's constraint position:
            // `<T extends (A extends B ? C : D)>` requires the parentheses.
            // The default position (`= ...`) does not.
            AstNodes::TSTypeParameter(param) => {
                param.constraint().is_some_and(|c| c.span().contains_inclusive(self.span()))
            }
            AstNodes::TSUnionType(union) => union.types.len() > 1,
            AstNodes::TSIntersectionType(intersection) => intersection.types.len() > 1,
            _ => operator_type_or_higher_needs_parens(self.span, parent),
        }
    }
}

impl NeedsParentheses<'_> for AstNode<'_, '_, TSTypeOperator<'_>> {
    fn needs_parentheses(&self, _f: &JsFormatter<'_, '_>) -> bool {
        operator_type_or_higher_needs_parens(self.span(), effective_parent(self.parent()))
    }
}

impl NeedsParentheses<'_> for AstNode<'_, '_, TSTypeQuery<'_>> {
    fn needs_parentheses(&self, _f: &JsFormatter<'_, '_>) -> bool {
        match effective_parent(self.parent()) {
            AstNodes::TSArrayType(_) => true,
            // Typeof operators are parenthesized when used as an object type in an indexed access
            // to avoid ambiguity of precedence, as it's higher than the JS equivalent:
            // ```typescript
            // const array = [1, 2, 3]
            // type T = typeof array[0]; // => number
            // type T2 = (typeof array)[0]; // => number
            // const J1 = typeof array[0]; // => 'number'
            // const J2 = (typeof array)[0]; // => 'o', because `typeof array` is 'object'
            // ```
            AstNodes::TSIndexedAccessType(indexed) => {
                // The typeof operator only needs parens if it's the object of the indexed access.
                // If it's the index_type, then the braces already act as the visual precedence.
                indexed.object_type().span().contains_inclusive(self.span())
            }
            _ => false,
        }
    }
}
