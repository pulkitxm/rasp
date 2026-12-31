use oxc_allocator::ArenaVec;
use oxc_ast::ast::*;
use oxc_span::{GetSpan, Span};

use super::NeedsParentheses;
use crate::{
    ast_nodes::{AstNode, AstNodeKind, AstNodes},
    formatter::JsFormatter,
    options::Semicolons,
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
            AstNodeKind::TSTypePredicate(it) => it.needs_parentheses(f),
            AstNodeKind::JSDocNullableType(it) => it.needs_parentheses(f),
            _ => {
                // TODO: incomplete
                false
            }
        }
    }
}

fn flow_ends_a_nullable_function(parent: &AstNodes<'_, '_>) -> bool {
    match parent {
        AstNodes::TSUnionType(_)
        | AstNodes::TSIntersectionType(_)
        | AstNodes::TSArrayType(_)
        | AstNodes::JSDocNullableType(_) => false,
        AstNodes::TSTypeAnnotation(annotation) => {
            !matches!(annotation.parent(), AstNodes::ArrowFunctionExpression(_))
        }
        _ => true,
    }
}

impl NeedsParentheses<'_> for AstNode<'_, '_, TSFunctionType<'_>> {
    #[inline]
    fn needs_parentheses(&self, f: &JsFormatter<'_, '_>) -> bool {
        let parent = effective_parent(self.parent());
        if f.options().flow_types
            && let AstNodes::JSDocNullableType(nullable) = parent
        {
            return !flow_ends_a_nullable_function(effective_parent(nullable.parent()));
        }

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
    fn needs_parentheses(&self, f: &JsFormatter<'_, '_>) -> bool {
        let parent = effective_parent(self.parent());
        match parent {
            AstNodes::TSIntersectionType(_) | AstNodes::TSUnionType(_) => {
                self.type_parameter.constraint.is_some()
            }
            AstNodes::TSRestType(_) => false,
            AstNodes::TSConditionalType(conditional)
                if conditional.check_type.span().contains_inclusive(self.span) =>
            {
                self.type_parameter.constraint.as_ref().is_some_and(|constraint| {
                    takes_a_following_extends(constraint, false)
                        || (holds_ignore_comment(self.span.start, self.span, f)
                            && takes_a_following_extends(constraint, true))
                })
            }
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

impl NeedsParentheses<'_> for AstNode<'_, '_, JSDocNullableType<'_>> {
    fn needs_parentheses(&self, f: &JsFormatter<'_, '_>) -> bool {
        if self.postfix {
            let end = OpenEnd::QuestionMark(&self.type_annotation);
            return end.meets_other_syntax(self.span, self.parent(), f);
        }
        (!f.options().flow_types
            && matches!(effective_parent(self.parent()), AstNodes::JSDocNullableType(_)))
            || OpenEnd::Nullable(&self.type_annotation).meets_other_syntax(
                self.span,
                self.parent(),
                f,
            )
    }
}

impl NeedsParentheses<'_> for AstNode<'_, '_, TSTypePredicate<'_>> {
    fn needs_parentheses(&self, f: &JsFormatter<'_, '_>) -> bool {
        self.type_annotation.as_ref().is_some_and(|annotation| {
            OpenEnd::Predicate(&annotation.type_annotation).meets_other_syntax(
                self.span,
                self.parent(),
                f,
            )
        })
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
        let Some((start, is_before_question_mark)) = place_behind_extends(span, parent) else {
            return false;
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
                            (is_verbatim || !matches!(without_lone_operator(constraint), TSType::TSConditionalType(_)))
                                && reads_bare_conditional(constraint, is_verbatim)
                        })
                })
            })
    }
}

fn place_behind_extends(span: Span, parent: &AstNodes<'_, '_>) -> Option<(u32, bool)> {
    match parent {
        AstNodes::TSConditionalType(conditional) if is_extends_type(span, parent) => {
            Some((conditional.check_type.span().end, true))
        }
        AstNodes::TSTypeParameter(parameter) => {
            let infer = infer_constrained_by(span, parameter)?;
            let (mut outermost, mut parent) = (infer, effective_parent(infer.parent()));
            while let AstNodes::TSTypeParameter(parameter) = parent
                && let Some(infer) = infer_constrained_by(outermost.span, parameter)
            {
                (outermost, parent) = (infer, effective_parent(infer.parent()));
            }
            Some((infer.span.start, is_extends_type(outermost.span, parent)))
        }
        _ => None,
    }
}

fn infer_constrained_by<'b, 'a>(
    span: Span,
    parameter: &AstNode<'b, 'a, TSTypeParameter<'a>>,
) -> Option<&'b AstNode<'b, 'a, TSInferType<'a>>> {
    let constraint = parameter.constraint.as_ref()?;
    match parameter.parent() {
        AstNodes::TSInferType(infer) if constraint.span().contains_inclusive(span) => Some(infer),
        _ => None,
    }
}

/// Whether a part of the type at `span` can print as the source has it, without the parentheses that the formatter adds.
/// `start` is where the comments in front of the type can start.
fn holds_ignore_comment(start: u32, span: Span, f: &JsFormatter<'_, '_>) -> bool {
    let comments = f.context().comments();
    comments
        .all_comments_in_range(start, span.end)
        .any(|comment| comments.is_suppression_comment(comment))
        || comments.has_trailing_suppression_comment(span.end)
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
            TSType::JSDocNullableType(nullable)
                if !nullable.postfix
                    && (is_verbatim
                        || matches!(
                            without_lone_operator(&nullable.type_annotation),
                            TSType::TSTypePredicate(_)
                        )) =>
            {
                &nullable.type_annotation
            }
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

fn takes_a_following_extends(mut ty: &TSType<'_>, is_verbatim: bool) -> bool {
    loop {
        ty = match without_lone_operator(ty) {
            TSType::TSInferType(infer) => match &infer.type_parameter.constraint {
                Some(constraint) => constraint,
                None => return true,
            },
            TSType::TSFunctionType(_) | TSType::TSConstructorType(_) => return true,
            TSType::JSDocNullableType(nullable) => return is_verbatim && !nullable.postfix,
            TSType::TSTypePredicate(predicate) => {
                return is_verbatim && predicate.type_annotation.is_some();
            }
            TSType::TSTypeOperatorType(operator) if is_verbatim => &operator.type_annotation,
            TSType::TSUnionType(union) => {
                let last = &union.types[union.types.len() - 1];
                if !is_verbatim {
                    return is_bare_infer(last);
                }
                last
            }
            TSType::TSIntersectionType(intersection) => {
                let last = &intersection.types[intersection.types.len() - 1];
                if !is_verbatim {
                    return is_bare_infer(last);
                }
                last
            }
            _ => return false,
        };
    }
}

fn is_bare_infer(ty: &TSType<'_>) -> bool {
    matches!(without_lone_operator(ty), TSType::TSInferType(infer)
        if infer.type_parameter.constraint.is_none())
}

fn is_last_member(span: Span, types: &[TSType<'_>]) -> bool {
    types.last().is_some_and(|last| last.span().contains_inclusive(span))
}

pub fn reads_as_optional_parameter(ty: &TSType<'_>) -> bool {
    match without_lone_operator(ty) {
        TSType::TSTypeReference(reference) => {
            reference.type_arguments.is_none()
                && matches!(reference.type_name, TSTypeName::IdentifierReference(_))
        }
        TSType::TSThisType(_)
        | TSType::TSTupleType(_)
        | TSType::TSTypeLiteral(_)
        | TSType::TSMappedType(_) => true,
        ty => is_keyword_named_like_a_parameter(ty),
    }
}

#[derive(Clone, Copy)]
enum OpenEnd<'t, 'a> {
    Nullable(&'t TSType<'a>),
    Predicate(&'t TSType<'a>),
    QuestionMark(&'t TSType<'a>),
}

impl OpenEnd<'_, '_> {
    fn meets_other_syntax(
        self,
        span: Span,
        parent: &AstNodes<'_, '_>,
        f: &JsFormatter<'_, '_>,
    ) -> bool {
        let is_question_mark = matches!(self, Self::QuestionMark(_));
        let (mut end, mut parent) = (span, parent);
        let mut is_leading = true;
        loop {
            let (is_closed, outer, outer_parent) = match parent {
                AstNodes::TSUnionType(union) => {
                    if !is_last_member(end, &union.types) {
                        return true;
                    }
                    (union.needs_parentheses(f), union.span, union.parent())
                }
                AstNodes::TSIntersectionType(intersection) => {
                    if !is_last_member(end, &intersection.types) {
                        return true;
                    }
                    (intersection.needs_parentheses(f), intersection.span, intersection.parent())
                }
                AstNodes::TSTypeOperator(operator) => {
                    let is_closed = operator.needs_parentheses(f);
                    let starts_a_type = match effective_parent(operator.parent()) {
                        AstNodes::TSTypeOperator(_) => false,
                        AstNodes::JSDocNonNullableType(operand) => operand.postfix,
                        _ => true,
                    };
                    let is_readonly = operator.operator == TSTypeOperatorOperator::Readonly;
                    let reads_as_parameter = match self {
                        Self::Nullable(_) => is_leading || is_readonly,
                        Self::Predicate(_) => false,
                        Self::QuestionMark(_) => is_readonly,
                    };
                    if is_closed && starts_a_type && reads_as_parameter {
                        return true;
                    }
                    (is_closed, operator.span, operator.parent())
                }
                AstNodes::JSDocNullableType(nullable) => {
                    if nullable.postfix {
                        return true;
                    }
                    let is_closed = !is_question_mark || nullable.needs_parentheses(f);
                    (is_closed, nullable.span, nullable.parent())
                }
                AstNodes::JSDocNonNullableType(operand) => {
                    if operand.postfix || is_question_mark {
                        return true;
                    }
                    (false, operand.span, operand.parent())
                }
                AstNodes::TSTypePredicate(predicate) => {
                    let is_closed = !is_question_mark || predicate.needs_parentheses(f);
                    (is_closed, predicate.span, predicate.parent())
                }
                AstNodes::TSTypeParameter(parameter) => {
                    let Some(infer) = infer_constrained_by(end, parameter) else {
                        return false;
                    };
                    (infer.needs_parentheses(f), infer.span, infer.parent())
                }
                AstNodes::TSConditionalType(conditional) => {
                    if conditional.check_type.span().contains_inclusive(end) {
                        return match self {
                            Self::Nullable(_) | Self::Predicate(_) => true,
                            Self::QuestionMark(operand) => {
                                is_leading
                                    && reads_as_optional_parameter(operand)
                                    && is_first_in_parentheses(conditional, f)
                            }
                        };
                    }
                    if is_extends_type(end, parent) {
                        return self.takes_the_question_mark(
                            conditional.check_type.span().end,
                            span,
                            f,
                        );
                    }
                    if conditional.true_type.span().contains_inclusive(end) {
                        return false;
                    }
                    (conditional.needs_parentheses(f), conditional.span, conditional.parent())
                }
                AstNodes::TSFunctionType(function) if is_question_mark => {
                    (function.needs_parentheses(f), function.span, function.parent())
                }
                AstNodes::TSConstructorType(constructor) if is_question_mark => {
                    (constructor.needs_parentheses(f), constructor.span, constructor.parent())
                }
                AstNodes::TSTypeAnnotation(annotation) if is_question_mark => {
                    match annotation.parent() {
                        AstNodes::TSFunctionType(_)
                        | AstNodes::TSConstructorType(_)
                        | AstNodes::TSTypePredicate(_) => {
                            (false, annotation.span, annotation.parent())
                        }
                        AstNodes::Function(_) => return true,
                        AstNodes::ArrowFunctionExpression(_) | AstNodes::FormalParameter(_) => {
                            return false;
                        }
                        _ => return matches!(f.options().semicolons, Semicolons::AsNeeded),
                    }
                }
                AstNodes::TSTypeAliasDeclaration(_)
                | AstNodes::TSAsExpression(_)
                | AstNodes::TSSatisfiesExpression(_) => {
                    return is_question_mark
                        && matches!(f.options().semicolons, Semicolons::AsNeeded);
                }
                AstNodes::TSMappedType(mapped) => {
                    return is_question_mark
                        && mapped.name_type.is_some()
                        && mapped.constraint.span().contains_inclusive(end);
                }
                AstNodes::TSArrayType(_) | AstNodes::TSOptionalType(_) => return true,
                AstNodes::TSIndexedAccessType(indexed) => {
                    return indexed.object_type.span().contains_inclusive(end);
                }
                _ => return false,
            };
            if is_closed {
                return false;
            }
            is_leading &= prints_nothing_or_a_modifier(parent);
            (end, parent) = (outer, outer_parent);
        }
    }

    fn takes_the_question_mark(self, start: u32, span: Span, f: &JsFormatter<'_, '_>) -> bool {
        let (ty, is_closed) = match self {
            Self::QuestionMark(_) => return true,
            Self::Predicate(ty) => (ty, false),
            Self::Nullable(ty) => {
                (ty, !matches!(without_lone_operator(ty), TSType::TSTypePredicate(_)))
            }
        };
        (!is_closed && ends_in_constraint(ty, false))
            || (holds_ignore_comment(start, span, f) && ends_in_constraint(ty, true))
    }
}

fn prints_nothing_or_a_modifier(parent: &AstNodes<'_, '_>) -> bool {
    match parent {
        AstNodes::TSUnionType(union) => union.types.len() == 1,
        AstNodes::TSIntersectionType(intersection) => intersection.types.len() == 1,
        AstNodes::TSTypeOperator(operator) => operator.operator == TSTypeOperatorOperator::Readonly,
        _ => false,
    }
}

fn is_first_in_parentheses(
    conditional: &AstNode<'_, '_, TSConditionalType<'_>>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    conditional.needs_parentheses(f)
        || matches!(effective_parent(conditional.parent()), AstNodes::TSConditionalType(outer)
            if outer.true_type.span().contains_inclusive(conditional.span))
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
        | AstNodes::TSOptionalType(_)
        | AstNodes::JSDocNullableType(_)
        | AstNodes::JSDocNonNullableType(_) => true,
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
            AstNodes::TSTypeAssertion(_) => reads_as_generic_arrow_function(self.as_ref()),
            _ => operator_type_or_higher_needs_parens(self.span, parent),
        }
    }
}

fn reads_as_generic_arrow_function(conditional: &TSConditionalType<'_>) -> bool {
    let starts_parameters = |ty| match without_lone_operator(ty) {
        TSType::TSFunctionType(function) => function.type_parameters.is_none(),
        TSType::TSConditionalType(conditional) => reads_as_generic_arrow_function(conditional),
        _ => false,
    };
    reads_as_type_parameter(&conditional.check_type)
        && (starts_parameters(&conditional.true_type)
            || (reads_as_type_parameter(&conditional.true_type)
                && starts_parameters(&conditional.false_type)))
}

fn reads_as_type_parameter(ty: &TSType<'_>) -> bool {
    match without_lone_operator(ty) {
        TSType::TSTypeReference(reference) => reference.type_arguments.is_none(),
        TSType::TSTypeOperatorType(operator) => reads_as_type_parameter(&operator.type_annotation),
        TSType::TSInferType(_) => true,
        ty => is_keyword_named_like_a_parameter(ty),
    }
}

fn is_keyword_named_like_a_parameter(ty: &TSType<'_>) -> bool {
    matches!(
        ty,
        TSType::TSAnyKeyword(_)
            | TSType::TSBigIntKeyword(_)
            | TSType::TSBooleanKeyword(_)
            | TSType::TSIntrinsicKeyword(_)
            | TSType::TSNeverKeyword(_)
            | TSType::TSNumberKeyword(_)
            | TSType::TSObjectKeyword(_)
            | TSType::TSStringKeyword(_)
            | TSType::TSSymbolKeyword(_)
            | TSType::TSUndefinedKeyword(_)
            | TSType::TSUnknownKeyword(_)
    )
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
