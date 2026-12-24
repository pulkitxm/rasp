use super::table::{Associativity, PrecedenceGroup, infix_precedence_group};
use crate::arena::Arena;
use crate::syntax::{
    AwaitExprSyntax, BinaryOperatorExprSyntax, Kinds, Raw, SequenceExprSyntax, Syntax, SyntaxKind,
    TryExprSyntax, TypeExprSyntax, UnsafeExprSyntax,
};

pub fn fold_all(node: Syntax<'_>) -> Syntax<'_> {
    let arena = node.arena();
    let folded = SequenceFolder { arena }.visit(node.raw());
    if std::ptr::eq(folded, node.raw()) {
        node
    } else {
        arena.root(folded)
    }
}

#[derive(Clone, Copy)]
struct PrecedenceBound {
    group: Option<PrecedenceGroup>,
    is_strict: bool,
}

impl PrecedenceBound {
    fn should_consider_operator(self, group: Option<PrecedenceGroup>) -> bool {
        match (self.group, group) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some(bound), Some(group)) => group > bound || (group == bound && !self.is_strict),
        }
    }
}

struct SequenceFolder<'a> {
    arena: &'a Arena,
}

impl<'a> SequenceFolder<'a> {
    fn visit(&self, node: Raw<'a>) -> Raw<'a> {
        if !node.kinds.may_share(Kinds::one(SyntaxKind::SequenceExpr)) {
            return node;
        }
        let mut layout: Option<Vec<_>> = None;
        for (index, child) in node.children().iter().enumerate() {
            let Some(child) = child else { continue };
            let folded = self.visit(child);
            if !std::ptr::eq(folded, *child) {
                let layout = layout.get_or_insert_with(|| node.children().to_vec());
                self.arena.set_child(layout, index, Some(folded));
            }
        }
        let node = layout.map_or(node, |children| self.arena.raw_layout(node.kind, &children));
        if node.kind == SyntaxKind::SequenceExpr {
            self.fold_single(node).unwrap_or_else(|| {
                self.arena.report_broken_tree();
                node
            })
        } else {
            node
        }
    }

    fn fold_single(&self, sequence: Raw<'a>) -> Option<Raw<'a>> {
        let elements: Vec<_> = required(sequence, SequenceExprSyntax::ELEMENTS)?
            .children()
            .iter()
            .copied()
            .collect::<Option<_>>()?;
        let bound = PrecedenceBound {
            group: None,
            is_strict: false,
        };
        let (first, mut rest) = elements.split_first()?;
        self.fold(first, &mut rest, bound)
    }

    fn fold(&self, lhs: Raw<'a>, rest: &mut &[Raw<'a>], bound: PrecedenceBound) -> Option<Raw<'a>> {
        let mut lhs = lhs;
        let Some((mut op1, mut op1_group)) = next_operator(rest, bound) else {
            return Some(lhs);
        };
        let mut rhs = take_first(rest)?;
        while let Some(op2) = rest.first().copied() {
            if is_unresolved_explicit_cast(op1) {
                lhs = self.make_binary_operation_expr(lhs, op1, rhs)?;
                let Some(next) = next_operator(rest, bound) else {
                    return Some(lhs);
                };
                (op1, op1_group) = next;
                rhs = take_first(rest)?;
                continue;
            }
            let op2_group = lookup_precedence(op2);
            if !bound.should_consider_operator(op2_group) {
                break;
            }
            match associativity(op1_group, op2_group) {
                Associativity::Left => {
                    lhs = self.make_binary_operation_expr(lhs, op1, rhs)?;
                    (op1, op1_group) = (take_first(rest)?, op2_group);
                    rhs = take_first(rest)?;
                }
                Associativity::Right if op1_group != op2_group => {
                    let bound = PrecedenceBound {
                        group: op1_group,
                        is_strict: true,
                    };
                    rhs = self.fold(rhs, rest, bound)?;
                }
                Associativity::Right => {
                    let rhs_bound = PrecedenceBound {
                        group: op1_group,
                        is_strict: false,
                    };
                    rhs = self.fold(rhs, rest, rhs_bound)?;
                    lhs = self.make_binary_operation_expr(lhs, op1, rhs)?;
                    return self.fold(lhs, rest, bound);
                }
                Associativity::None => {
                    lhs = self.make_binary_operation_expr(lhs, op1, rhs)?;
                    return self.fold(lhs, rest, bound);
                }
            }
        }
        self.make_binary_operation_expr(lhs, op1, rhs)
    }

    fn make_binary_operation_expr(
        &self,
        lhs: Raw<'a>,
        op: Raw<'a>,
        rhs: Raw<'a>,
    ) -> Option<Raw<'a>> {
        let hoisted = match lhs.kind {
            SyntaxKind::TryExpr => Some(TryExprSyntax::EXPRESSION),
            SyntaxKind::AwaitExpr => Some(AwaitExprSyntax::EXPRESSION),
            SyntaxKind::UnsafeExpr => Some(UnsafeExprSyntax::EXPRESSION),
            _ => None,
        };
        if let Some(index) = hoisted {
            let expression = self.make_binary_operation_expr(required(lhs, index)?, op, rhs)?;
            let mut children = lhs.children().to_vec();
            self.arena.set_child(&mut children, index, Some(expression));
            return Some(self.arena.raw_layout(lhs.kind, &children));
        }
        Some(match op.kind {
            SyntaxKind::UnresolvedTernaryExpr => {
                let &[question_mark, then_expression, colon] = op.children() else {
                    return None;
                };
                self.arena.raw_layout(
                    SyntaxKind::TernaryExpr,
                    &[Some(lhs), question_mark, then_expression, colon, Some(rhs)],
                )
            }
            SyntaxKind::UnresolvedIsExpr => {
                let &[is_keyword] = op.children() else {
                    return None;
                };
                let children = [Some(lhs), is_keyword, Some(cast_type(rhs)?)];
                self.arena.raw_layout(SyntaxKind::IsExpr, &children)
            }
            SyntaxKind::UnresolvedAsExpr => {
                let &[as_keyword, mark] = op.children() else {
                    return None;
                };
                let children = [Some(lhs), as_keyword, mark, Some(cast_type(rhs)?)];
                self.arena.raw_layout(SyntaxKind::AsExpr, &children)
            }
            _ => self.arena.raw_layout(
                SyntaxKind::InfixOperatorExpr,
                &[Some(lhs), Some(op), Some(rhs)],
            ),
        })
    }
}

fn required(node: Raw<'_>, index: usize) -> Option<Raw<'_>> {
    node.children().get(index).copied().flatten()
}

fn cast_type(rhs: Raw<'_>) -> Option<Raw<'_>> {
    (rhs.kind == SyntaxKind::TypeExpr)
        .then(|| required(rhs, TypeExprSyntax::TYPE))
        .flatten()
}

fn take_first<'a>(rest: &mut &[Raw<'a>]) -> Option<Raw<'a>> {
    let (first, others) = rest.split_first()?;
    *rest = others;
    Some(first)
}

fn next_operator<'a>(
    rest: &mut &[Raw<'a>],
    bound: PrecedenceBound,
) -> Option<(Raw<'a>, Option<PrecedenceGroup>)> {
    let op = rest.first().copied()?;
    let group = lookup_precedence(op);
    if !bound.should_consider_operator(group) {
        return None;
    }
    Some((take_first(rest)?, group))
}

const fn is_unresolved_explicit_cast(op: Raw<'_>) -> bool {
    matches!(
        op.kind,
        SyntaxKind::UnresolvedIsExpr | SyntaxKind::UnresolvedAsExpr
    )
}

fn lookup_precedence(op: Raw<'_>) -> Option<PrecedenceGroup> {
    match op.kind {
        SyntaxKind::BinaryOperatorExpr => {
            let operator = required(op, BinaryOperatorExprSyntax::OPERATOR)?.token()?;
            infix_precedence_group(operator.text)
        }
        SyntaxKind::UnresolvedTernaryExpr => Some(PrecedenceGroup::Ternary),
        SyntaxKind::AssignmentExpr => Some(PrecedenceGroup::Assignment),
        SyntaxKind::UnresolvedIsExpr | SyntaxKind::UnresolvedAsExpr => {
            Some(PrecedenceGroup::Casting)
        }
        SyntaxKind::ArrowExpr => Some(PrecedenceGroup::FunctionArrow),
        _ => None,
    }
}

fn associativity(first: Option<PrecedenceGroup>, second: Option<PrecedenceGroup>) -> Associativity {
    let (Some(first), Some(second)) = (first, second) else {
        return Associativity::None;
    };
    match first.cmp(&second) {
        std::cmp::Ordering::Equal => first.associativity(),
        std::cmp::Ordering::Greater => Associativity::Left,
        std::cmp::Ordering::Less => Associativity::Right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::{ExprListSyntax, SyntaxNode, TokenKind};

    fn identifier<'a>(arena: &'a Arena, text: &'a str) -> Raw<'a> {
        let token = arena.token(TokenKind::Identifier, text, &[], &[]);
        arena.raw_layout(
            SyntaxKind::DeclReferenceExpr,
            &[Some(token.syntax().raw()), None],
        )
    }

    fn single_token<'a>(
        arena: &'a Arena,
        kind: SyntaxKind,
        text: &'a str,
        width: usize,
    ) -> Raw<'a> {
        let token = arena.token(TokenKind::BinaryOperator, text, &[], &[]);
        let mut children = vec![None; width];
        children[0] = Some(token.syntax().raw());
        arena.raw_layout(kind, &children)
    }

    fn element<'a>(arena: &'a Arena, text: &'a str) -> Raw<'a> {
        match text {
            "=" => single_token(arena, SyntaxKind::AssignmentExpr, text, 1),
            "as" => single_token(arena, SyntaxKind::UnresolvedAsExpr, text, 2),
            "is" => single_token(arena, SyntaxKind::UnresolvedIsExpr, text, 1),
            "?" => {
                let mark = arena.token(TokenKind::InfixQuestionMark, "?", &[], &[]);
                let colon = arena.token(TokenKind::Colon, ":", &[], &[]);
                let middle = identifier(arena, "t");
                arena.raw_layout(
                    SyntaxKind::UnresolvedTernaryExpr,
                    &[
                        Some(mark.syntax().raw()),
                        Some(middle),
                        Some(colon.syntax().raw()),
                    ],
                )
            }
            _ if text.starts_with(|c: char| c.is_uppercase()) => {
                let name = arena.token(TokenKind::Identifier, text, &[], &[]);
                let name = arena.raw_layout(
                    SyntaxKind::IdentifierType,
                    &[None, Some(name.syntax().raw()), None],
                );
                arena.raw_layout(SyntaxKind::TypeExpr, &[Some(name)])
            }
            _ if text.starts_with(char::is_alphabetic) => match text.strip_prefix("try_") {
                Some(name) => {
                    let keyword = arena.token(TokenKind::Keyword, "try ", &[], &[]);
                    arena.raw_layout(
                        SyntaxKind::TryExpr,
                        &[
                            Some(keyword.syntax().raw()),
                            None,
                            Some(identifier(arena, name)),
                        ],
                    )
                }
                None => identifier(arena, text),
            },
            _ => single_token(arena, SyntaxKind::BinaryOperatorExpr, text, 1),
        }
    }

    fn write_folded(node: Raw<'_>, out: &mut String) {
        if let Some(token) = node.token() {
            out.push_str(token.text);
            return;
        }
        let is_operation = matches!(
            node.kind,
            SyntaxKind::InfixOperatorExpr
                | SyntaxKind::TernaryExpr
                | SyntaxKind::AsExpr
                | SyntaxKind::IsExpr
        );
        if is_operation {
            out.push('(');
        }
        for child in node.children().iter().flatten() {
            write_folded(child, out);
        }
        if is_operation {
            out.push(')');
        }
    }

    fn folded(text: &'static str) -> String {
        let arena = Arena::new();
        let elements: Vec<_> = text
            .split(' ')
            .map(|word| Some(element(&arena, word)))
            .collect();
        let list = arena.raw_layout(SyntaxKind::ExprList, &elements);
        let sequence = arena.raw_layout(SyntaxKind::SequenceExpr, &[Some(list)]);
        let mut out = String::new();
        write_folded(fold_all(arena.root(sequence)).raw(), &mut out);
        out
    }

    #[test]
    fn precedence_and_associativity_shape_the_tree() {
        for (text, expected) in [
            ("a + b * c", "(a+(b*c))"),
            ("a * b + c", "((a*b)+c)"),
            ("a - b - c", "((a-b)-c)"),
            ("a ?? b ?? c", "(a??(b??c))"),
            ("a = b = c + d", "(a=(b=(c+d)))"),
            ("a && b || c && d", "((a&&b)||(c&&d))"),
            ("a == b + c << d", "(a==(b+(c<<d)))"),
        ] {
            assert_eq!(folded(text), expected, "{text}");
        }
    }

    #[test]
    fn unordered_operators_fold_from_the_left() {
        for (text, expected) in [
            ("a == b == c", "((a==b)==c)"),
            ("a <> b + c", "((a<>b)+c)"),
            ("a + b <> c", "((a+b)<>c)"),
            ("a = b <> c", "((a=b)<>c)"),
        ] {
            assert_eq!(folded(text), expected, "{text}");
        }
    }

    #[test]
    fn casts_and_ternaries_take_their_place() {
        for (text, expected) in [
            ("a + b as T", "((a+b)asT)"),
            ("a ?? b as T == c", "((a??(basT))==c)"),
            ("a is T && b", "((aisT)&&b)"),
            ("a == b ? c ? d", "((a==b)?t:(c?t:d))"),
            ("x = b as T ? c + d", "(x=((basT)?t:(c+d)))"),
        ] {
            assert_eq!(folded(text), expected, "{text}");
        }
    }

    #[test]
    fn effects_cover_the_rest_of_the_expression() {
        assert_eq!(folded("try_a + b * c"), "try (a+(b*c))");
        assert_eq!(folded("x = try_a + b"), "(x=try (a+b))");
    }

    #[test]
    fn trees_without_sequences_are_kept() {
        let arena = Arena::new();
        let list = arena.raw_layout(SyntaxKind::ExprList, &[Some(identifier(&arena, "a"))]);
        let node = arena.root(list);
        assert!(node.is::<ExprListSyntax>());
        assert_eq!(fold_all(node), node);
    }
}
