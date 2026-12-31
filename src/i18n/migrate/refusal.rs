use std::collections::HashMap;

use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrowFunctionBody, AssignmentTarget, BindingPattern, CallExpression, Expression,
    FormalParameters, IdentifierReference, ObjectExpression, ObjectPattern, Statement,
};
use oxc_semantic::{Semantic, SymbolId};
use oxc_span::{GetSpan as _, Span};
use serde_json::{Value, json};

use super::value::{Held, Place, plain, source_of, symbol};

const UNKNOWN: &str = "zz-unknown";
const DEEPEST: usize = 8;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Refusal {
    #[default]
    Never,
    Always,
    Unread,
}

enum End {
    Refused,
    Failed,
    Unread,
    Returned(Option<Value>),
}

type Read = Result<Option<Value>, End>;

struct Run<'r, 'a> {
    place: Place<'r>,
    semantic: &'r Semantic<'a>,
    asked: Value,
    is_version_3: bool,
    given: Option<SymbolId>,
    held: HashMap<SymbolId, Option<Value>>,
    depth: usize,
}

pub(super) fn of(
    place: &Place<'_>,
    semantic: &Semantic<'_>,
    main: Span,
    is_version_3: bool,
) -> Refusal {
    let ends = [json!(UNKNOWN), Value::Null].map(|asked| {
        let mut run = Run {
            place: *place,
            semantic,
            asked,
            is_version_3,
            given: None,
            held: HashMap::new(),
            depth: 0,
        };
        run.main(main)
    });
    let is_refused = ends.iter().any(|end| matches!(end, End::Refused));
    if ends.iter().any(|end| matches!(end, End::Unread)) {
        Refusal::Unread
    } else if !is_refused {
        Refusal::Never
    } else if ends.iter().any(|end| matches!(end, End::Returned(_))) {
        Refusal::Unread
    } else {
        Refusal::Always
    }
}

pub(super) fn first_exit(place: &Place<'_>, semantic: &Semantic<'_>) -> Option<usize> {
    let names = semantic.nodes().iter().filter_map(|node| match node.kind() {
        AstKind::IdentifierReference(name) => Some(name),
        _ => None,
    });
    let mut exits = names.filter(|name| exit(semantic, name).is_some());
    exits.next().map(|name| place.line(name.span.start))
}

fn exit(semantic: &Semantic<'_>, name: &IdentifierReference<'_>) -> Option<bool> {
    let id = symbol(semantic, name)?;
    (source_of(semantic, id)? == "next/navigation").then(|| {
        matches!(semantic.symbol_declaration(id).kind(), AstKind::ImportSpecifier(specifier)
            if specifier.imported.name() == "notFound")
    })
}

fn truth(value: Option<&Value>) -> Option<bool> {
    value.map(|value| match value {
        Value::Null => false,
        Value::Bool(is_true) => *is_true,
        Value::String(text) => !text.is_empty(),
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::Array(_) | Value::Object(_) => true,
    })
}

fn holds(list: Option<&Value>, wanted: Option<&Value>) -> Option<Value> {
    let list = list?.as_array()?;
    Some(json!(list.contains(wanted?)))
}

fn is_inside(outer: Span, inner: Span) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

impl<'a> Run<'_, 'a> {
    fn main(&mut self, main: Span) -> End {
        let function = self.semantic.nodes().iter().find_map(|node| {
            let kind = node.kind();
            let is_function = matches!(
                kind,
                AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
            );
            (is_function && kind.span() == main).then_some(kind)
        });
        let ended = match function {
            Some(AstKind::ArrowFunctionExpression(function)) => self
                .configuration(&function.params)
                .and_then(|()| self.body(&function.body)),
            Some(AstKind::Function(function)) => self
                .configuration(&function.params)
                .and_then(|()| self.every(function.body.as_ref().map(|body| &body.statements[..]))),
            _ => return End::Unread,
        };
        ended.err().unwrap_or(End::Returned(None))
    }

    fn configuration(&mut self, params: &'a FormalParameters<'a>) -> Result<(), End> {
        match params.items.first().map(|first| &first.pattern) {
            Some(BindingPattern::BindingIdentifier(name)) => self.given = name.symbol_id.get(),
            Some(BindingPattern::ObjectPattern(pattern)) => self.taken_apart(pattern)?,
            _ => {}
        }
        Ok(())
    }

    fn setting(&self, name: &str) -> Read {
        match name {
            "requestLocale" => Ok(Some(self.asked.clone())),
            "locale" if !self.is_version_3 => Ok(Some(Value::Null)),
            "locale" if self.asked.is_null() => Err(End::Refused),
            "locale" => Ok(Some(self.asked.clone())),
            _ => Ok(None),
        }
    }

    fn taken_apart(&mut self, pattern: &'a ObjectPattern<'a>) -> Result<(), End> {
        for property in &pattern.properties {
            let name = property.key.static_name();
            let name = name.map_or_else(String::new, |name| plain(name.as_js_str()));
            let value = self.setting(&name)?;
            self.bind(&property.value, value)?;
        }
        Ok(())
    }

    fn bind(
        &mut self,
        pattern: &'a BindingPattern<'a>,
        value: Option<Value>,
    ) -> Result<(), End> {
        match pattern {
            BindingPattern::BindingIdentifier(name) => {
                if let Some(id) = name.symbol_id.get() {
                    drop(self.held.insert(id, value));
                }
            }
            BindingPattern::AssignmentPattern(pattern) => {
                let value = if value == Some(Value::Null) {
                    self.value(&pattern.right)?
                } else {
                    value
                };
                self.bind(&pattern.left, value)?;
            }
            _ => {
                for name in pattern.get_binding_identifiers() {
                    if let Some(id) = name.symbol_id.get() {
                        drop(self.held.insert(id, None));
                    }
                }
            }
        }
        Ok(())
    }

    fn body(&mut self, body: &'a ArrowFunctionBody<'a>) -> Result<(), End> {
        match body {
            ArrowFunctionBody::FunctionBody(body) => self.every(Some(&body.statements)),
            body => match body.as_expression() {
                Some(value) => self.answer(value),
                None => Err(End::Unread),
            },
        }
    }

    fn every(&mut self, statements: Option<&'a [Statement<'a>]>) -> Result<(), End> {
        let mut statements = statements.into_iter().flatten();
        statements.try_for_each(|statement| self.statement(statement))
    }

    fn statement(&mut self, statement: &'a Statement<'a>) -> Result<(), End> {
        match statement {
            Statement::BlockStatement(block) => self.every(Some(&block.body)),
            Statement::ExpressionStatement(statement) => {
                self.value(&statement.expression).map(drop)
            }
            Statement::VariableDeclaration(declaration) => {
                for declarator in &declaration.declarations {
                    let init = declarator.init.as_ref();
                    if let (BindingPattern::ObjectPattern(pattern), Some(init)) =
                        (&declarator.id, init)
                        && self.is_given(init)
                    {
                        self.taken_apart(pattern)?;
                        continue;
                    }
                    let value = init.map_or(Ok(Some(Value::Null)), |init| self.value(init))?;
                    self.bind(&declarator.id, value)?;
                }
                Ok(())
            }
            Statement::IfStatement(choice) => {
                let test = self.value(&choice.test)?;
                match (truth(test.as_ref()), &choice.alternate) {
                    (Some(true), _) => self.statement(&choice.consequent),
                    (Some(false), Some(other)) => self.statement(other),
                    (Some(false), None) => Ok(()),
                    (None, _) => self.skip(choice.span),
                }
            }
            Statement::ReturnStatement(statement) => match &statement.argument {
                Some(value) => self.answer(value),
                None => Err(End::Returned(Some(Value::Null))),
            },
            Statement::ThrowStatement(_) => Err(End::Failed),
            Statement::TryStatement(attempt) => {
                match (self.every(Some(&attempt.block.body)), &attempt.handler) {
                    (Err(End::Failed), Some(handler)) => self.every(Some(&handler.body.body)),
                    (ended, _) => ended,
                }
            }
            Statement::FunctionDeclaration(_)
            | Statement::EmptyStatement(_)
            | Statement::TSTypeAliasDeclaration(_)
            | Statement::TSInterfaceDeclaration(_) => Ok(()),
            other => self.skip(other.span()),
        }
    }

    fn skip(&mut self, span: Span) -> Result<(), End> {
        if self.has_exit(span) {
            return Err(End::Unread);
        }
        let mut leaves = false;
        for node in self.semantic.nodes().iter() {
            if !is_inside(span, node.kind().span()) {
                continue;
            }
            match node.kind() {
                AstKind::ReturnStatement(_) => leaves = true,
                AstKind::AssignmentExpression(assignment) => {
                    if let AssignmentTarget::AssignmentTargetIdentifier(name) = &assignment.left
                        && let Some(id) = symbol(self.semantic, name)
                    {
                        drop(self.held.insert(id, None));
                    }
                }
                _ => {}
            }
        }
        if leaves {
            Err(End::Unread)
        } else {
            Ok(())
        }
    }

    fn has_exit(&self, span: Span) -> bool {
        self.semantic.nodes().iter().any(|node| {
            matches!(node.kind(), AstKind::IdentifierReference(name)
                if is_inside(span, name.span) && exit(self.semantic, name).is_some())
        })
    }

    fn answer(&mut self, value: &'a Expression<'a>) -> Result<(), End> {
        let is_configuration = self.depth == 0;
        if let Expression::ObjectExpression(object) = value.get_inner_expression()
            && is_configuration
        {
            self.other(object.span)?;
            let locale = match locale_of(object) {
                Some(value) => self.value(value)?,
                None => Some(Value::Null),
            };
            if locale != Some(Value::Null) {
                return Err(End::Returned(None));
            }
            return Err(match (self.is_version_3, self.asked.is_null()) {
                (true, true) => End::Refused,
                (true, false) => End::Returned(None),
                (false, _) => End::Failed,
            });
        }
        let value = self.value(value)?;
        Err(End::Returned(value))
    }

    fn is_given(&self, of: &Expression<'_>) -> bool {
        matches!(of.get_inner_expression(), Expression::Identifier(name)
            if self.given.is_some() && symbol(self.semantic, name) == self.given)
    }

    fn value(&mut self, of: &'a Expression<'a>) -> Read {
        match of.get_inner_expression() {
            Expression::AwaitExpression(waited) => self.value(&waited.argument),
            Expression::Identifier(name) => {
                let Some(id) = symbol(self.semantic, name) else {
                    return Ok((name.name == "undefined").then_some(Value::Null));
                };
                match self.held.get(&id) {
                    Some(value) => Ok(value.clone()),
                    None => Ok(self.place.value(self.semantic, of)),
                }
            }
            Expression::StaticMemberExpression(member) if self.is_given(&member.object) => {
                self.setting(member.property.name.as_str())
            }
            Expression::AssignmentExpression(assignment) => {
                let value = self.value(&assignment.right)?;
                let is_plain = assignment.operator.as_str() == "=";
                let value = value.filter(|_| is_plain);
                if let AssignmentTarget::AssignmentTargetIdentifier(name) = &assignment.left
                    && let Some(id) = symbol(self.semantic, name)
                {
                    drop(self.held.insert(id, value.clone()));
                }
                Ok(value)
            }
            Expression::UnaryExpression(unary) if unary.operator.as_str() == "!" => {
                let value = self.value(&unary.argument)?;
                Ok(truth(value.as_ref()).map(|is_true| json!(!is_true)))
            }
            Expression::LogicalExpression(both) => {
                let left = self.value(&both.left)?;
                let goes_on = match both.operator.as_str() {
                    "&&" => truth(left.as_ref()),
                    "||" => truth(left.as_ref()).map(|is_true| !is_true),
                    _ => left.as_ref().map(Value::is_null),
                };
                match goes_on {
                    Some(true) => self.value(&both.right),
                    Some(false) => Ok(left),
                    None => self.other(both.right.span()),
                }
            }
            Expression::ConditionalExpression(choice) => {
                let test = self.value(&choice.test)?;
                match truth(test.as_ref()) {
                    Some(true) => self.value(&choice.consequent),
                    Some(false) => self.value(&choice.alternate),
                    None => self.other(choice.span),
                }
            }
            Expression::BinaryExpression(both) => {
                let left = self.value(&both.left)?;
                let right = self.value(&both.right)?;
                let is_same = left.zip(right).map(|(left, right)| left == right);
                Ok(match both.operator.as_str() {
                    "===" | "==" => is_same.map(|is_same| json!(is_same)),
                    "!==" | "!=" => is_same.map(|is_same| json!(!is_same)),
                    _ => None,
                })
            }
            Expression::CallExpression(call) => self.call(call),
            Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_) => Ok(None),
            of => {
                _ = self.other(of.span())?;
                Ok(self.place.value(self.semantic, of))
            }
        }
    }

    fn call(&mut self, call: &'a CallExpression<'a>) -> Read {
        let mut arguments = Vec::new();
        match &call.callee {
            Expression::Identifier(name) => {
                match exit(self.semantic, name) {
                    Some(true) => return Err(End::Refused),
                    Some(false) => return Err(End::Unread),
                    None => {}
                }
                for argument in &call.arguments {
                    let argument = argument.as_expression();
                    arguments.push(argument.map_or(Ok(None), |argument| self.value(argument))?);
                }
                let Some(id) = symbol(self.semantic, name) else {
                    return self.other(call.span);
                };
                match source_of(self.semantic, id).as_deref() {
                    Some("next/root-params") => Ok(Some(self.asked.clone())),
                    Some("next-intl" | "use-intl") if arguments.len() == 2 => Ok(holds(
                        arguments.first().and_then(Option::as_ref),
                        arguments.get(1).and_then(Option::as_ref),
                    )),
                    _ => self.own(id, &arguments),
                }
            }
            Expression::StaticMemberExpression(member) => {
                if let Expression::Identifier(name) = &member.object
                    && symbol(self.semantic, name)
                        .and_then(|id| source_of(self.semantic, id))
                        .is_some_and(|source| source == "next/root-params")
                {
                    return Ok(Some(self.asked.clone()));
                }
                _ = self.other(call.span)?;
                let first = call.arguments.first().and_then(|first| first.as_expression());
                let Some(first) = first else {
                    return Ok(None);
                };
                let list = self.value(&member.object)?;
                match member.property.name.as_str() {
                    "includes" => {
                        let wanted = self.value(first)?;
                        Ok(holds(list.as_ref(), wanted.as_ref()))
                    }
                    "some" => Ok(self.picked(list, first)?.map(|found| json!(!found.is_null()))),
                    "find" => self.picked(list, first),
                    _ => Ok(None),
                }
            }
            _ => self.other(call.span),
        }
    }

    fn picked(&mut self, list: Option<Value>, by: &'a Expression<'a>) -> Read {
        let Expression::ArrowFunctionExpression(function) = by.get_inner_expression() else {
            return Ok(None);
        };
        let (Some(Value::Array(list)), Some(test), Some(first)) = (
            list,
            function.body.as_expression(),
            function.params.items.first(),
        ) else {
            return Ok(None);
        };
        for each in list {
            self.bind(&first.pattern, Some(each.clone()))?;
            let test = self.value(test)?;
            match truth(test.as_ref()) {
                Some(true) => return Ok(Some(each)),
                Some(false) => {}
                None => return Ok(None),
            }
        }
        Ok(Some(Value::Null))
    }

    fn own(&self, id: SymbolId, arguments: &[Option<Value>]) -> Read {
        if self.depth >= DEEPEST {
            return Err(End::Unread);
        }
        let read = |place: &Place<'_>, semantic: &Semantic<'_>, held: Held<'_>| {
            Some(self.inside(place, semantic, held, arguments))
        };
        match self.place.held(self.semantic, id, &read) {
            None => Ok(None),
            Some(Err(End::Returned(value))) => Ok(value),
            Some(ended) => ended.map(|()| Some(Value::Null)),
        }
    }

    fn inside<'b>(
        &self,
        place: &Place<'_>,
        semantic: &Semantic<'b>,
        held: Held<'b>,
        arguments: &[Option<Value>],
    ) -> Result<(), End> {
        let mut run = Run {
            place: *place,
            semantic,
            asked: self.asked.clone(),
            is_version_3: self.is_version_3,
            given: None,
            held: HashMap::new(),
            depth: self.depth + 1,
        };
        let mut start = |run: &mut Run<'_, 'b>, params: &'b FormalParameters<'b>| {
            let mut arguments = arguments.iter().cloned();
            let mut items = params.items.iter();
            items.try_for_each(|each| {
                let value = arguments.next().unwrap_or(Some(Value::Null));
                run.bind(&each.pattern, value)
            })
        };
        let function = match held {
            Held::Function(function) => function,
            Held::Value(value) => match value.get_inner_expression() {
                Expression::ArrowFunctionExpression(function) => {
                    start(&mut run, &function.params)?;
                    return run.body(&function.body);
                }
                Expression::FunctionExpression(function) => function,
                _ => return Err(End::Returned(None)),
            },
            Held::Enum(_) => return Err(End::Returned(None)),
        };
        start(&mut run, &function.params)?;
        run.every(function.body.as_ref().map(|body| &body.statements[..]))
    }

    fn other(&mut self, span: Span) -> Read {
        if self.has_exit(span) {
            return Err(End::Unread);
        }
        for node in self.semantic.nodes().iter() {
            if !is_inside(span, node.kind().span()) {
                continue;
            }
            match node.kind() {
                AstKind::ImportExpression(import) if self.misses(import.source.span()) => {
                    return Err(End::Failed);
                }
                AstKind::CallExpression(call)
                    if call.span != span && matches!(call.callee, Expression::Identifier(_)) =>
                {
                    _ = self.call(call)?;
                }
                _ => {}
            }
        }
        Ok(None)
    }

    fn misses(&self, source: Span) -> bool {
        self.semantic.nodes().iter().any(|node| {
            let AstKind::IdentifierReference(name) = node.kind() else {
                return false;
            };
            let id = symbol(self.semantic, name).filter(|_| is_inside(source, name.span));
            id.and_then(|id| self.held.get(&id)?.as_ref())
                .is_some_and(|value| value.is_null() || *value == json!(UNKNOWN))
        })
    }
}

fn locale_of<'a>(object: &'a ObjectExpression<'a>) -> Option<&'a Expression<'a>> {
    object.properties.iter().find_map(|property| {
        let property = property.as_property()?;
        property
            .key
            .is_specific_static_name("locale")
            .then_some(&property.value)
    })
}
