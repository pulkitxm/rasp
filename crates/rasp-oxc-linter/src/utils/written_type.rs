use std::cell::Cell;

use oxc_ast::{
    AstKind, StaticPropertyName,
    ast::{
        BindingPattern, CallExpression, ClassElement, Expression, IdentifierReference, TSLiteral,
        TSSignature, TSType, TSTypeName, TSTypeReference,
    },
};
use oxc_semantic::SymbolId;
use oxc_str::JSStr;
use oxc_syntax::{node::NodeId, operator::BinaryOperator};

use super::find_initialized_binding;
use crate::{ast_util::get_symbol_id_of_variable, context::LintContext};

const STEPS: u8 = 100;

const TEXT_TYPES: [&str; 5] = ["Capitalize", "Lowercase", "String", "Uncapitalize", "Uppercase"];

const TEXT_METHODS: [&str; 20] = [
    "charAt",
    "normalize",
    "padEnd",
    "padStart",
    "repeat",
    "replace",
    "replaceAll",
    "substr",
    "substring",
    "toFixed",
    "toISOString",
    "toLocaleLowerCase",
    "toLocaleString",
    "toLocaleUpperCase",
    "toLowerCase",
    "toString",
    "toUpperCase",
    "trim",
    "trimEnd",
    "trimStart",
];

const BYTES_AND_ITERATORS: [&str; 25] = [
    "ArrayBuffer",
    "ArrayBufferLike",
    "ArrayIterator",
    "BigInt64Array",
    "BigUint64Array",
    "Blob",
    "Buffer",
    "File",
    "Float16Array",
    "Float32Array",
    "Float64Array",
    "Generator",
    "Int16Array",
    "Int32Array",
    "Int8Array",
    "IterableIterator",
    "Iterator",
    "IteratorObject",
    "MapIterator",
    "SetIterator",
    "SharedArrayBuffer",
    "Uint16Array",
    "Uint32Array",
    "Uint8Array",
    "Uint8ClampedArray",
];

const METHODS_THAT_KEEP_THE_KIND: [&str; 14] = [
    "concat",
    "copyWithin",
    "drop",
    "fill",
    "filter",
    "flatMap",
    "map",
    "reverse",
    "slice",
    "subarray",
    "take",
    "toReversed",
    "toSorted",
    "with",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sought {
    Text,
    AnythingButAnArray,
}

pub fn may_be_text<'a>(expr: &Expression<'a>, ctx: &LintContext<'a>) -> bool {
    Search::new(ctx, Sought::Text).value(expr)
}

pub fn may_be_no_array<'a>(expr: &Expression<'a>, ctx: &LintContext<'a>) -> bool {
    Search::new(ctx, Sought::AnythingButAnArray).value(expr)
}

struct Search<'c, 'a> {
    ctx: &'c LintContext<'a>,
    sought: Sought,
    steps: Cell<u8>,
}

impl<'c, 'a> Search<'c, 'a> {
    fn new(ctx: &'c LintContext<'a>, sought: Sought) -> Self {
        Self { ctx, sought, steps: Cell::new(STEPS) }
    }

    fn step(&self) -> bool {
        let left = self.steps.get();
        self.steps.set(left.saturating_sub(1));
        left > 0
    }

    fn is_sought_name(&self, name: &str) -> bool {
        TEXT_TYPES.contains(&name)
            || (self.sought == Sought::AnythingButAnArray && BYTES_AND_ITERATORS.contains(&name))
    }

    fn value(&self, expr: &Expression<'a>) -> bool {
        if !self.step() {
            return false;
        }
        if let Some(written) = self.written(expr) {
            return self.matches(written);
        }
        match expr {
            Expression::StringLiteral(_) | Expression::TemplateLiteral(_) => true,
            Expression::ParenthesizedExpression(inner) => self.value(&inner.expression),
            Expression::TSNonNullExpression(inner) => self.value(&inner.expression),
            Expression::TSSatisfiesExpression(inner) => self.value(&inner.expression),
            Expression::TSAsExpression(inner) => {
                inner.type_annotation.is_const_type_reference() && self.value(&inner.expression)
            }
            Expression::BinaryExpression(binary) => {
                binary.operator == BinaryOperator::Addition
                    && (self.value(&binary.left) || self.value(&binary.right))
            }
            Expression::LogicalExpression(logical) => {
                self.value(&logical.left) || self.value(&logical.right)
            }
            Expression::ConditionalExpression(cond) => {
                self.value(&cond.consequent) || self.value(&cond.alternate)
            }
            Expression::SequenceExpression(sequence) => {
                sequence.expressions.last().is_some_and(|last| self.value(last))
            }
            Expression::NewExpression(new) => new
                .callee
                .get_identifier_reference()
                .is_some_and(|callee| self.is_sought_name(callee.name.as_str())),
            Expression::CallExpression(call) => self.result(call),
            Expression::Identifier(ident) => self.first_value(ident),
            _ => false,
        }
    }

    fn result(&self, call: &CallExpression<'a>) -> bool {
        let Some(member) = call.callee.get_member_expr() else {
            return call
                .callee
                .get_identifier_reference()
                .is_some_and(|callee| callee.name == "String");
        };
        let Some(method) = member.static_property_name().and_then(JSStr::as_str) else {
            return false;
        };
        TEXT_METHODS.contains(&method)
            || (method == "join" && call.arguments.len() < 2)
            || member
                .object()
                .get_identifier_reference()
                .is_some_and(|object| self.is_sought_name(object.name.as_str()))
            || (METHODS_THAT_KEEP_THE_KIND.contains(&method) && self.value(member.object()))
    }

    fn first_value(&self, ident: &IdentifierReference<'a>) -> bool {
        let Some((symbol, declaration)) = self.declaration(ident) else {
            return false;
        };
        let (pattern, whole) = match declaration {
            AstKind::VariableDeclarator(variable) => (&variable.id, variable.init.as_ref()),
            AstKind::FormalParameter(parameter) => {
                (&parameter.pattern, parameter.initializer.as_deref())
            }
            _ => return false,
        };
        let first = if matches!(pattern, BindingPattern::BindingIdentifier(_)) {
            whole
        } else {
            find_initialized_binding(pattern, symbol).map(|(_, value)| value)
        };
        first.is_some_and(|value| self.value(value))
    }

    fn declaration(&self, ident: &IdentifierReference<'a>) -> Option<(SymbolId, AstKind<'a>)> {
        let symbol = get_symbol_id_of_variable(ident, self.ctx)?;
        let node = self.ctx.scoping().symbol_declaration(symbol);
        Some((symbol, self.ctx.nodes().kind(node)))
    }

    fn written<'e>(&self, expr: &'e Expression<'a>) -> Option<&'e TSType<'a>>
    where
        'a: 'e,
    {
        match expr {
            Expression::TSAsExpression(cast) if !cast.type_annotation.is_const_type_reference() => {
                Some(&cast.type_annotation)
            }
            Expression::TSTypeAssertion(cast)
                if !cast.type_annotation.is_const_type_reference() =>
            {
                Some(&cast.type_annotation)
            }
            Expression::ParenthesizedExpression(inner) => self.written(&inner.expression),
            Expression::TSNonNullExpression(inner) => self.written(&inner.expression),
            Expression::Identifier(ident) => self.type_of_variable(ident),
            Expression::StaticMemberExpression(member) => {
                let name = member.property.name.as_str();
                if let Expression::ThisExpression(this) = &member.object {
                    return self.type_of_field(this.node_id(), name);
                }
                self.type_of_member(self.written(&member.object)?, name)
            }
            Expression::CallExpression(call) => {
                self.type_of_result(call.callee.get_identifier_reference()?)
            }
            _ => None,
        }
    }

    fn type_of_variable(&self, ident: &IdentifierReference<'a>) -> Option<&'a TSType<'a>> {
        let (symbol, declaration) = self.declaration(ident)?;
        let (pattern, annotation) = match declaration {
            AstKind::VariableDeclarator(variable) => (&variable.id, &variable.type_annotation),
            AstKind::FormalParameter(parameter) => (&parameter.pattern, &parameter.type_annotation),
            _ => return None,
        };
        self.type_in_pattern(pattern, &annotation.as_ref()?.type_annotation, symbol)
    }

    fn type_in_pattern(
        &self,
        pattern: &'a BindingPattern<'a>,
        written: &'a TSType<'a>,
        symbol: SymbolId,
    ) -> Option<&'a TSType<'a>> {
        match pattern {
            BindingPattern::BindingIdentifier(ident) => {
                (ident.symbol_id() == symbol).then_some(written)
            }
            BindingPattern::AssignmentPattern(assignment) => {
                self.type_in_pattern(&assignment.left, written, symbol)
            }
            BindingPattern::ObjectPattern(object) => {
                object.properties.iter().find_map(|property| {
                    let name =
                        property.key.static_name().and_then(StaticPropertyName::into_cow_str)?;
                    let member = self.type_of_member(written, &name)?;
                    self.type_in_pattern(&property.value, member, symbol)
                })
            }
            BindingPattern::ArrayPattern(_) => None,
        }
    }

    fn type_of_field(&self, this: NodeId, name: &str) -> Option<&'a TSType<'a>> {
        let class = self.ctx.nodes().ancestors(this).find_map(|node| match node.kind() {
            AstKind::Class(class) => Some(class),
            _ => None,
        })?;
        class.body.body.iter().find_map(|element| match element {
            ClassElement::PropertyDefinition(field)
                if field.key.static_name().is_some_and(|key| key == name) =>
            {
                Some(&field.type_annotation.as_ref()?.type_annotation)
            }
            _ => None,
        })
    }

    fn type_of_result(&self, callee: &IdentifierReference<'a>) -> Option<&'a TSType<'a>> {
        let annotation = match self.declaration(callee)?.1 {
            AstKind::Function(function) => function.return_type.as_ref(),
            AstKind::VariableDeclarator(variable) => match variable.init.as_ref()? {
                Expression::ArrowFunctionExpression(function) => function.return_type.as_ref(),
                Expression::FunctionExpression(function) => function.return_type.as_ref(),
                _ => None,
            },
            _ => None,
        };
        Some(&annotation?.type_annotation)
    }

    fn type_of_member<'e>(&self, object: &'e TSType<'a>, name: &str) -> Option<&'e TSType<'a>>
    where
        'a: 'e,
    {
        if !self.step() {
            return None;
        }
        match object {
            TSType::TSParenthesizedType(inner) => self.type_of_member(&inner.type_annotation, name),
            TSType::TSTypeLiteral(literal) => signature(&literal.members, name),
            TSType::TSUnionType(union) => {
                let mut found =
                    union.types.iter().filter_map(|member| self.type_of_member(member, name));
                let first = found.next()?;
                if self.matches(first) {
                    return Some(first);
                }
                Some(found.find(|other| self.matches(other)).unwrap_or(first))
            }
            TSType::TSIntersectionType(all) => {
                all.types.iter().find_map(|member| self.type_of_member(member, name))
            }
            TSType::TSTypeReference(reference) => match self.type_declaration(reference)? {
                AstKind::TSInterfaceDeclaration(interface) => signature(&interface.body.body, name),
                AstKind::TSTypeAliasDeclaration(alias) => {
                    self.type_of_member(&alias.type_annotation, name)
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn type_declaration(&self, reference: &TSTypeReference<'a>) -> Option<AstKind<'a>> {
        let TSTypeName::IdentifierReference(ident) = &reference.type_name else {
            return None;
        };
        Some(self.declaration(ident)?.1)
    }

    fn matches(&self, written: &TSType<'a>) -> bool {
        if !self.step() {
            return false;
        }
        match written {
            TSType::TSStringKeyword(_) | TSType::TSTemplateLiteralType(_) => true,
            TSType::TSLiteralType(literal) => {
                matches!(
                    literal.literal,
                    TSLiteral::StringLiteral(_) | TSLiteral::TemplateLiteral(_)
                )
            }
            TSType::TSParenthesizedType(inner) => self.matches(&inner.type_annotation),
            TSType::TSUnionType(union) => union.types.iter().any(|member| self.matches(member)),
            TSType::TSIntersectionType(all) => all.types.iter().any(|member| self.matches(member)),
            TSType::TSTypeReference(reference) => self.matches_reference(reference),
            _ => false,
        }
    }

    fn matches_reference(&self, reference: &TSTypeReference<'a>) -> bool {
        match self.type_declaration(reference) {
            Some(AstKind::TSTypeAliasDeclaration(alias)) => {
                return self.matches(&alias.type_annotation);
            }
            Some(AstKind::TSTypeParameter(parameter)) => {
                return parameter.constraint.as_ref().is_some_and(|bound| self.matches(bound));
            }
            _ => {}
        }
        let TSTypeName::IdentifierReference(ident) = &reference.type_name else {
            return false;
        };
        if ident.name == "NonNullable" {
            return reference
                .type_arguments
                .as_ref()
                .and_then(|arguments| arguments.params.first())
                .is_some_and(|inner| self.matches(inner));
        }
        self.is_sought_name(ident.name.as_str())
    }
}

fn signature<'e, 'a>(members: &'e [TSSignature<'a>], name: &str) -> Option<&'e TSType<'a>> {
    members.iter().find_map(|member| match member {
        TSSignature::TSPropertySignature(property)
            if property.key.static_name().is_some_and(|key| key == name) =>
        {
            Some(&property.type_annotation.as_ref()?.type_annotation)
        }
        _ => None,
    })
}
