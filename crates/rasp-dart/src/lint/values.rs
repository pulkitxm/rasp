use std::collections::{HashMap, HashSet};

use super::Linter;
use super::inheritance::Supertype;
use super::libraries::{Answer, CORE_TYPES, LOWER};
use super::references::is_private;
use super::scope::Declaration;
use crate::ast::{Node, NodeId, NodeList, VariableDeclaration};
use crate::options::Version;
use crate::token::{TokenId, TokenKind};

const FIELD_PROMOTION: Version = Version::new(3, 2);
const MOST_STEPS: u32 = 100;
const COLLECTIONS: [&str; 6] = ["Iterable", "List", "Map", "Set", "String", "StringBuffer"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Value<'a> {
    pub(super) name: &'a str,
    pub(super) is_nullable: bool,
    pub(super) class: Option<NodeId>,
}

impl<'a> Value<'a> {
    fn new(name: &'a str) -> Self {
        Self {
            name,
            is_nullable: false,
            class: None,
        }
    }

    pub(super) fn is_core(self, name: &str) -> bool {
        self.name == name && self.class.is_none()
    }

    pub(super) fn is(self, name: &str) -> bool {
        self.is_core(name) && !self.is_nullable
    }

    fn is_open(self) -> bool {
        self.is_nullable || ["Object", "num", "Null"].iter().any(|name| self.is(name))
    }

    fn is_number(self) -> bool {
        self.is("int") || self.is("double") || self.is("num")
    }
}

fn arithmetic<'a>(left: Value<'a>, operator: TokenKind, right: Value<'a>) -> Option<Value<'a>> {
    let are_both = |name| left.is(name) && right.is(name);
    match operator {
        TokenKind::Lt | TokenKind::Gt | TokenKind::LtEq | TokenKind::GtEq if left.is_number() => {
            Some(Value::new("bool"))
        }
        TokenKind::TildeSlash if left.is_number() => Some(Value::new("int")),
        TokenKind::Slash if left.is_number() => Some(Value::new("double")),
        TokenKind::Plus | TokenKind::Star if left.is("String") => Some(left),
        TokenKind::Plus | TokenKind::Minus | TokenKind::Star | TokenKind::Percent => {
            if are_both("int") {
                Some(left)
            } else if left.is("double") && right.is_number()
                || left.is_number() && right.is("double")
            {
                Some(Value::new("double"))
            } else if left.is_number() && right.is_number() {
                Some(Value::new("num"))
            } else {
                None
            }
        }
        TokenKind::Amp | TokenKind::Bar | TokenKind::Caret
            if are_both("bool") || are_both("int") =>
        {
            Some(left)
        }
        TokenKind::LtLt | TokenKind::GtGt | TokenKind::GtGtGt if left.is("int") => Some(left),
        _ => None,
    }
}

impl<'a> Linter<'a> {
    pub(super) fn value(&self, node: NodeId) -> Option<Value<'a>> {
        let mut steps = MOST_STEPS;
        self.value_of(node, &mut steps)
    }

    pub(super) fn written(&self, ty: NodeId) -> Option<Value<'a>> {
        let ast = self.ast;
        let (ty, is_nullable) = self.expanded(ty);
        match ast.node(ty) {
            Node::NamedType(named) => {
                let name = ast.lexeme(named.name);
                let class = if named.import_prefix.is_some() {
                    self.is_of_prefixed_core(named).then_some(None)?
                } else {
                    match self.resolve(ty, name) {
                        Some(Declaration::TopLevel(declaration, _)) => Some(declaration),
                        Some(_) => return None,
                        None => None,
                    }
                };
                let is_known = match class.map(|class| ast.node(class)) {
                    Some(Node::GenericTypeAlias(_) | Node::FunctionTypeAlias(_)) => false,
                    Some(_) => true,
                    None if named.import_prefix.is_some() => CORE_TYPES.contains_key(name),
                    None => {
                        name == "void"
                            || matches!(name, "dynamic" | "Never")
                            || self.core_type(name).is_some()
                    }
                };
                is_known.then_some(Value {
                    name,
                    is_nullable: is_nullable || class.is_none() && name == "dynamic",
                    class,
                })
            }
            Node::GenericFunctionType(_) => Some(Value {
                is_nullable,
                ..Value::new("Function")
            }),
            Node::RecordTypeAnnotation(_) => Some(Value {
                is_nullable,
                ..Value::new("Record")
            }),
            _ => None,
        }
    }

    pub(super) fn is_string(&self, node: NodeId) -> Option<bool> {
        let value = self.value(node).filter(|value| !value.name.is_empty())?;
        Some(value.is_core("String"))
    }

    pub(super) fn is_core_value(&self, node: NodeId) -> bool {
        self.value(node).is_some_and(|value| {
            ["String", "bool", "double", "int", "num"]
                .iter()
                .any(|name| value.is(name))
        })
    }

    fn may_be_promoted(&self, name: TokenId) -> bool {
        if let Some(&known) = self.promoted.borrow().get(&name) {
            return known;
        }
        let bindings = self.bindings();
        let is_promoted = bindings.is_changed(name)
            || bindings
                .uses(name)
                .iter()
                .any(|&identifier| self.can_promote(identifier));
        _ = self.promoted.borrow_mut().insert(name, is_promoted);
        is_promoted
    }

    fn can_promote(&self, node: NodeId) -> bool {
        let ast = self.ast;
        let mut node = node;
        while let Some(parent) = ast.parent(node) {
            match ast.node(parent) {
                Node::ParenthesizedExpression(_) => node = parent,
                Node::BinaryExpression(binary) => {
                    return matches!(
                        ast.kind(binary.operator),
                        TokenKind::EqEq | TokenKind::BangEq
                    ) && (self.is_null(binary.left_operand)
                        || self.is_null(binary.right_operand));
                }
                Node::PostfixExpression(_)
                | Node::IsExpression(_)
                | Node::AsExpression(_)
                | Node::IfStatement(_)
                | Node::IfElement(_)
                | Node::SwitchStatement(_)
                | Node::SwitchExpression(_) => return true,
                _ => return false,
            }
        }
        false
    }

    fn variable(
        &self,
        name: TokenId,
        ty: Option<NodeId>,
        initializer: Option<NodeId>,
        steps: &mut u32,
    ) -> Option<Value<'a>> {
        let value = match (ty, initializer) {
            (Some(ty), _) => self.written(ty)?,
            (None, Some(initializer)) => self.value_of(initializer, steps)?,
            (None, None) => return None,
        };
        (!value.is_open() || !self.may_be_promoted(name)).then_some(value)
    }

    fn listed_variable(&self, list: NodeId, name: TokenId, steps: &mut u32) -> Option<Value<'a>> {
        let ast = self.ast;
        let Node::VariableDeclarationList(list) = ast.node(list) else {
            return None;
        };
        let variable = self.variable_named(name)?;
        self.variable(name, list.ty, variable.initializer, steps)
    }

    fn variable_named(&self, name: TokenId) -> Option<&'a VariableDeclaration> {
        match self.ast.node(self.bindings().variable(name)?) {
            Node::VariableDeclaration(variable) => Some(variable),
            _ => None,
        }
    }

    fn initializer_of(&self, name: TokenId) -> Option<NodeId> {
        self.variable_named(name)?.initializer
    }

    fn local(&self, name: TokenId, steps: &mut u32) -> Option<Value<'a>> {
        let ast = self.ast;
        let declaration = self.bindings().declaration(name)?;
        match ast.node(declaration) {
            Node::VariableDeclarationList(list) => {
                let value = self.listed_variable(declaration, name, steps)?;
                let is_promoted_by_its_value =
                    value.is_nullable && list.ty.is_some() && self.initializer_of(name).is_some();
                (!is_promoted_by_its_value).then_some(value)
            }
            Node::RegularFormalParameter(formal) if formal.function_typed_suffix.is_none() => {
                self.variable(name, Some(formal.ty?), None, steps)
            }
            Node::DeclaredIdentifier(variable) => {
                self.variable(name, Some(variable.ty?), None, steps)
            }
            Node::DeclaredVariablePattern(variable) => {
                self.variable(name, Some(variable.ty?), None, steps)
            }
            _ => None,
        }
    }

    fn returned(&self, function: NodeId, is_call: bool) -> Option<Value<'a>> {
        let ast = self.ast;
        let (ty, keyword) = match ast.node(function) {
            Node::FunctionDeclaration(function) => {
                (function.return_type, function.property_keyword)
            }
            Node::MethodDeclaration(method) => (method.return_type, method.property_keyword),
            _ => return None,
        };
        let is_getter = keyword.is_some_and(|keyword| ast.kind(keyword) == TokenKind::KwGet);
        if is_getter != is_call {
            self.written(ty?)
        } else {
            None
        }
    }

    fn named(&self, node: NodeId, is_call: bool, steps: &mut u32) -> Option<Value<'a>> {
        let ast = self.ast;
        let text = ast.text(node);
        if let Some(name) = self.bindings().target(node) {
            return if is_call {
                None
            } else {
                self.local(name, steps)
            };
        }
        match self.resolve(node, text)? {
            Declaration::Member(member, name) => match ast.node(member) {
                Node::FieldDeclaration(_) | Node::RegularFormalParameter(_) if !is_call => {
                    self.field_value(node, member, name, steps)
                }
                _ => self.returned(member, is_call),
            },
            Declaration::TopLevel(declaration, name) => match ast.node(declaration) {
                Node::VariableDeclaration(_) if !is_call => {
                    self.listed_variable(ast.parent(declaration)?, name, steps)
                }
                Node::VariableDeclaration(_) | Node::FunctionDeclaration(_) => {
                    self.returned(declaration, is_call)
                }
                _ if is_call => self.instance(declaration, None),
                _ => None,
            },
            _ => None,
        }
    }

    fn instance(&self, declaration: NodeId, constructor: Option<&str>) -> Option<Value<'a>> {
        let Supertype::Class(class) = self.followed(declaration) else {
            return None;
        };
        let is_class = matches!(
            self.ast.node(class),
            Node::ClassDeclaration(_) | Node::ExtensionTypeDeclaration(_)
        );
        let is_created =
            is_class && constructor.is_none_or(|name| self.has_constructor(class, name));
        let name = self.ast.lexeme(self.type_name_of(class)?);
        is_created.then_some(Value {
            class: Some(class),
            ..Value::new(name)
        })
    }

    fn of_type(
        &self,
        class: NodeId,
        name: &str,
        is_call: bool,
        steps: &mut u32,
    ) -> Option<Value<'a>> {
        let ast = self.ast;
        let mut found = None;
        let mut seen = HashSet::new();
        let mut open = vec![class];
        while let Some(class) = open.pop() {
            *steps = steps.checked_sub(1)?;
            if !seen.insert(class) {
                continue;
            }
            let of_class =
                self.members_named(class, name)
                    .iter()
                    .copied()
                    .find(|&member| match ast.node(member) {
                        Node::FieldDeclaration(_) => true,
                        Node::MethodDeclaration(method) => !self.is_setter(method.property_keyword),
                        _ => false,
                    });
            match (of_class, found) {
                (Some(member), None) => found = Some(member),
                (Some(_), Some(_)) => return None,
                (None, _) => {
                    for ty in self.supertypes(class) {
                        let Node::NamedType(named) = ast.node(ty) else {
                            return None;
                        };
                        let superclass = self.top_level(ast.lexeme(named.name))?;
                        match self.followed(superclass) {
                            Supertype::Class(class) if named.import_prefix.is_none() => {
                                open.push(class);
                            }
                            _ => return None,
                        }
                    }
                }
            }
        }
        let member = found?;
        match ast.node(member) {
            Node::FieldDeclaration(field) if !is_call => {
                let token = self
                    .variable_names(field.fields)
                    .into_iter()
                    .find(|&token| ast.lexeme(token) == name)?;
                self.field_value_of(member, token, steps)
            }
            _ => self.returned(member, is_call),
        }
    }

    fn accessed(
        &self,
        target: Option<NodeId>,
        operator: Option<TokenId>,
        name: NodeId,
        is_call: bool,
        steps: &mut u32,
    ) -> Option<Value<'a>> {
        let ast = self.ast;
        if operator.is_some_and(|operator| ast.kind(operator) == TokenKind::QuestionPeriod)
            || target.is_some_and(|target| self.is_shortened(target))
        {
            return Some(Value {
                is_nullable: true,
                ..Value::new("")
            });
        }
        let text = ast.text(name);
        let is_prefix = target.is_some_and(|target| {
            matches!(ast.node(target), Node::SimpleIdentifier(_))
                && self.resolve(target, ast.text(target)) == Some(Declaration::Prefix)
        });
        if is_prefix {
            return None;
        }
        match (text, is_call) {
            ("hashCode", false) => return Some(Value::new("int")),
            ("toString", true) => return Some(Value::new("String")),
            _ => {}
        }
        let target = target?;
        if matches!(ast.node(target), Node::ThisExpression(_)) {
            return match self.resolve(target, text)? {
                Declaration::Member(..) => self.named_member(target, name, is_call, steps),
                _ => None,
            };
        }
        if matches!(ast.node(target), Node::SimpleIdentifier(_))
            && self.bindings().target(target).is_none()
            && let Some(Declaration::TopLevel(declaration, _)) =
                self.resolve(target, ast.text(target))
            && !matches!(
                ast.node(declaration),
                Node::VariableDeclaration(_) | Node::FunctionDeclaration(_)
            )
        {
            if is_call && let Some(value) = self.instance(declaration, Some(text)) {
                return Some(value);
            }
            let Supertype::Class(class) = self.followed(declaration) else {
                return None;
            };
            let member = self.member_named(class, text)?;
            return match ast.node(member) {
                Node::MethodDeclaration(_) => self.returned(member, is_call),
                _ => None,
            };
        }
        let on = self.value_of(target, steps).filter(|on| !on.is_nullable)?;
        if let Some(class) = on.class {
            return self.of_type(class, text, is_call, steps);
        }
        let is_own = CORE_TYPES.get(on.name)?.contains(text);
        if !is_own {
            return None;
        }
        let ty = match (text, is_call) {
            (
                "isEmpty" | "isNotEmpty" | "isEven" | "isOdd" | "isNegative" | "isNaN" | "isFinite"
                | "isInfinite",
                false,
            )
            | (
                "contains" | "containsKey" | "containsValue" | "startsWith" | "endsWith" | "any"
                | "every" | "hasMatch",
                true,
            ) if on.name != "Stream" => "bool",
            ("length", false) if COLLECTIONS.contains(&on.name) => "int",
            ("indexOf" | "lastIndexOf" | "codeUnitAt", true) if on.name != "Stream" => "int",
            ("round" | "floor" | "ceil" | "toInt" | "truncate", true) if on.is_number() => "int",
            (
                "substring" | "toLowerCase" | "toUpperCase" | "trim" | "trimLeft" | "trimRight"
                | "padLeft" | "padRight" | "replaceAll" | "replaceFirst",
                true,
            ) => "String",
            ("join", true) if on.name != "Stream" => "String",
            ("toStringAsFixed" | "toRadixString" | "toStringAsPrecision", true) => "String",
            _ => return None,
        };
        Some(Value::new(ty))
    }

    fn named_member(
        &self,
        target: NodeId,
        name: NodeId,
        is_call: bool,
        steps: &mut u32,
    ) -> Option<Value<'a>> {
        match self.resolve(target, self.ast.text(name))? {
            Declaration::Member(member, token) => match self.ast.node(member) {
                Node::FieldDeclaration(_) | Node::RegularFormalParameter(_) if !is_call => {
                    self.field_value(name, member, token, steps)
                }
                _ => self.returned(member, is_call),
            },
            _ => None,
        }
    }

    fn field_value(
        &self,
        node: NodeId,
        member: NodeId,
        name: TokenId,
        steps: &mut u32,
    ) -> Option<Value<'a>> {
        let ast = self.ast;
        let (value, keyword) = match ast.node(member) {
            Node::FieldDeclaration(field) => {
                let Node::VariableDeclarationList(list) = ast.node(field.fields) else {
                    return None;
                };
                let keyword = list.keyword.filter(|_| field.static_keyword.is_none());
                (self.listed_variable(field.fields, name, steps)?, keyword)
            }
            Node::RegularFormalParameter(formal) => {
                (self.written(formal.ty?)?, formal.const_final_or_var_keyword)
            }
            _ => return None,
        };
        let can_be_promoted = value.is_open()
            && is_private(ast.lexeme(name))
            && self.is_final(keyword)
            && self.language_version >= FIELD_PROMOTION;
        (!can_be_promoted || !self.is_promoted_before(node)).then_some(value)
    }

    fn field_value_of(&self, member: NodeId, name: TokenId, steps: &mut u32) -> Option<Value<'a>> {
        let Node::FieldDeclaration(field) = self.ast.node(member) else {
            return None;
        };
        let is_private = is_private(self.ast.lexeme(name));
        self.listed_variable(field.fields, name, steps)
            .filter(|value| !is_private || !value.is_open())
    }

    fn is_promoted_before(&self, node: NodeId) -> bool {
        let ast = self.ast;
        let is_member = |&ancestor: &NodeId| {
            matches!(
                ast.node(ancestor),
                Node::MethodDeclaration(_)
                    | Node::ConstructorDeclaration(_)
                    | Node::PrimaryConstructorBody(_)
                    | Node::FieldDeclaration(_)
                    | Node::FunctionDeclaration(_)
            )
        };
        let Some(member) = self.ancestors(node).find(is_member) else {
            return false;
        };
        let name = ast.text(node);
        let first = self.promotions().get(&(member, name));
        first.is_some_and(|&first| first < ast.offset(node))
    }

    fn promotions(&self) -> &HashMap<(NodeId, &'a str), u32> {
        self.promotions.get_or_init(|| {
            let ast = self.ast;
            let mut found = HashMap::new();
            let mut open = vec![(ast.root, ast.root)];
            while let Some((node, member)) = open.pop() {
                let is_name = matches!(ast.node(node), Node::SimpleIdentifier(_))
                    && is_private(ast.text(node));
                if is_name && self.can_promote(self.whole_access(node)) {
                    let at = ast.offset(node);
                    let first = found.entry((member, ast.text(node))).or_insert(at);
                    *first = at.min(*first);
                }
                let is_member = matches!(
                    ast.node(node),
                    Node::MethodDeclaration(_)
                        | Node::ConstructorDeclaration(_)
                        | Node::PrimaryConstructorBody(_)
                        | Node::FieldDeclaration(_)
                        | Node::FunctionDeclaration(_)
                );
                let member = if is_member { node } else { member };
                ast.for_each_child(node, &mut |child| open.push((child, member)));
            }
            found
        })
    }

    fn whole_access(&self, node: NodeId) -> NodeId {
        let parent = self.ast.parent(node);
        parent
            .filter(|&parent| match self.ast.node(parent) {
                Node::PropertyAccess(access) => access.property_name == node,
                Node::PrefixedIdentifier(access) => access.identifier == node,
                _ => false,
            })
            .unwrap_or(node)
    }

    fn is_shortened(&self, node: NodeId) -> bool {
        let ast = self.ast;
        let mut node = node;
        loop {
            let (target, operator) = match ast.node(node) {
                Node::PropertyAccess(access) => (access.target, Some(access.operator)),
                Node::MethodInvocation(call) => (call.target, call.operator),
                Node::IndexExpression(index) if index.question.is_some() => return true,
                Node::IndexExpression(index) => (index.target, None),
                Node::PostfixExpression(postfix)
                    if ast.kind(postfix.operator) == TokenKind::Bang =>
                {
                    (Some(postfix.operand), None)
                }
                _ => return false,
            };
            if operator.is_some_and(|operator| ast.kind(operator) == TokenKind::QuestionPeriod) {
                return true;
            }
            let Some(target) = target else {
                return false;
            };
            node = target;
        }
    }

    fn value_of(&self, node: NodeId, steps: &mut u32) -> Option<Value<'a>> {
        *steps = steps.checked_sub(1)?;
        let ast = self.ast;
        let core = |name| Some(Value::new(name));
        match ast.node(node) {
            Node::ParenthesizedExpression(inner) => self.value_of(inner.expression, steps),
            Node::BooleanLiteral(_) | Node::IsExpression(_) => core("bool"),
            Node::IntegerLiteral(_) => core("int"),
            Node::DoubleLiteral(_) => core("double"),
            Node::NullLiteral(_) => Some(Value {
                is_nullable: true,
                ..Value::new("Null")
            }),
            Node::ListLiteral(_) => core("List"),
            Node::FunctionExpression(_) => core("Function"),
            Node::RecordLiteral(_) => core("Record"),
            Node::SymbolLiteral(_) => core("Symbol"),
            _ if ast.is_string_literal(node) => core("String"),
            Node::AsExpression(cast) => self.written(cast.ty),
            Node::PrefixExpression(prefix) => match ast.kind(prefix.operator) {
                TokenKind::Bang => core("bool"),
                _ => self
                    .value_of(prefix.operand, steps)
                    .filter(|value| value.is_number()),
            },
            Node::PostfixExpression(postfix) => match ast.kind(postfix.operator) {
                TokenKind::Bang => self
                    .value_of(postfix.operand, steps)
                    .filter(|value| !matches!(value.name, "" | "dynamic" | "Null"))
                    .map(|value| Value {
                        is_nullable: false,
                        ..value
                    }),
                _ => self
                    .value_of(postfix.operand, steps)
                    .filter(|value| value.is_number()),
            },
            Node::BinaryExpression(binary) => {
                let operator = ast.kind(binary.operator);
                match operator {
                    TokenKind::EqEq | TokenKind::BangEq | TokenKind::AmpAmp | TokenKind::BarBar => {
                        return core("bool");
                    }
                    TokenKind::QuestionQuestion => {
                        let right = self.value_of(binary.right_operand, steps)?;
                        let left = self.value_of(binary.left_operand, steps)?;
                        let is_same = (left.name, left.class) == (right.name, right.class);
                        return is_same.then_some(right);
                    }
                    _ => {}
                }
                let left = self.value_of(binary.left_operand, steps)?;
                if let Some(class) = left.class {
                    let operator = ast.lexeme(binary.operator);
                    let is_minus = operator == "-";
                    return (!left.is_nullable && !is_minus)
                        .then(|| self.of_type(class, operator, true, steps))?;
                }
                let right = self.value_of(binary.right_operand, steps);
                arithmetic(left, operator, right.unwrap_or(Value::new("")))
            }
            Node::ConditionalExpression(conditional) => {
                let then = self.value_of(conditional.then_expression, steps)?;
                let other = self.value_of(conditional.else_expression, steps)?;
                (then == other).then_some(then)
            }
            Node::AssignmentExpression(assignment)
                if ast.kind(assignment.operator) == TokenKind::Eq =>
            {
                self.value_of(assignment.right_hand_side, steps)
            }
            Node::SimpleIdentifier(_) => self.named(node, false, steps),
            Node::PrefixedIdentifier(access) => {
                self.accessed(Some(access.prefix), None, access.identifier, false, steps)
            }
            Node::PropertyAccess(access) => self.accessed(
                access.target,
                Some(access.operator),
                access.property_name,
                false,
                steps,
            ),
            Node::MethodInvocation(call) => match call.target {
                None if call.operator.is_none() => self.named(call.method_name, true, steps),
                target => self.accessed(target, call.operator, call.method_name, true, steps),
            },
            _ => None,
        }
    }

    fn is_constant_call(&self, arguments: NodeId) -> Option<bool> {
        let Node::ArgumentList(list) = self.ast.node(arguments) else {
            return None;
        };
        self.are_constants(list.arguments)
    }

    fn are_constants(&self, nodes: NodeList) -> Option<bool> {
        let nodes = self.ast.list(nodes).iter();
        self.all_constant(nodes.copied())
    }

    fn all_constant(&self, nodes: impl IntoIterator<Item = NodeId>) -> Option<bool> {
        let mut answer = Some(true);
        for node in nodes {
            match self.is_constant(node) {
                Some(true) => {}
                Some(false) => return Some(false),
                None => answer = None,
            }
        }
        answer
    }

    fn is_constant_variable(&self, list: NodeId) -> bool {
        matches!(self.ast.node(list), Node::VariableDeclarationList(list)
            if list.keyword.is_some_and(|keyword| self.ast.kind(keyword) == TokenKind::KwConst))
    }

    fn is_constant_name(&self, node: NodeId) -> Option<bool> {
        let ast = self.ast;
        if let Some(name) = self.bindings().target(node) {
            let declaration = self.bindings().declaration(name);
            return Some(declaration.is_some_and(|list| self.is_constant_variable(list)));
        }
        let text = ast.text(node);
        match self.resolve(node, text) {
            Some(Declaration::Member(member, _)) => Some(self.is_constant_member(member)),
            Some(Declaration::TopLevel(declaration, _)) => Some(match ast.node(declaration) {
                Node::VariableDeclaration(_) => self.is_constant_variable(ast.parent(declaration)?),
                Node::FunctionDeclaration(function) => function.property_keyword.is_none(),
                Node::ExtensionDeclaration(_) => false,
                _ => true,
            }),
            Some(_) => Some(false),
            None => (self.core_type(text).is_some()
                || matches!(text, "identical" | "print" | "dynamic"))
            .then_some(true),
        }
    }

    fn is_constant_member(&self, member: NodeId) -> bool {
        match self.ast.node(member) {
            Node::FieldDeclaration(field) => self.is_constant_variable(field.fields),
            Node::MethodDeclaration(method) => {
                method.modifier_keyword.is_some() && method.property_keyword.is_none()
            }
            Node::EnumConstantDeclaration(_) => true,
            _ => false,
        }
    }

    fn is_constant_access(&self, target: NodeId, name: NodeId) -> Option<bool> {
        const OF_MATH: [&str; 8] = [
            "e", "ln10", "ln2", "log10e", "log2e", "pi", "sqrt1_2", "sqrt2",
        ];
        let ast = self.ast;
        let text = ast.text(name);
        if text == "new" || matches!(ast.node(target), Node::FunctionReference(_)) {
            return Some(true);
        }
        if matches!(ast.node(target), Node::SimpleIdentifier(_)) {
            let on = ast.text(target);
            match self.resolve(target, on) {
                _ if self.bindings().target(target).is_some() => {}
                Some(Declaration::Prefix) => {
                    return (OF_MATH.contains(&text) && self.is_import(on, "dart:math"))
                        .then_some(true);
                }
                Some(Declaration::TopLevel(declaration, _)) => {
                    let declaration = match self.followed(declaration) {
                        Supertype::Class(declaration) => declaration,
                        _ => return None,
                    };
                    let is_type = self.type_name_of(declaration).is_some()
                        || matches!(ast.node(declaration), Node::ExtensionDeclaration(_));
                    if is_type {
                        return match self.member_named(declaration, text) {
                            Some(member) => Some(self.is_constant_member(member)),
                            None => self.is_other_static(declaration, text),
                        };
                    }
                }
                Some(_) => {}
                None if matches!(on, "bool" | "double" | "Duration" | "int" | "num") => {
                    return (!self.is_replaced(on)).then_some(true);
                }
                None if on.starts_with(|c: char| c.is_uppercase() || c == '_') => return None,
                None if text == "length" => return None,
                None => {
                    let may_be_class = matches!(self.imports(LOWER), Ok(Answer::Yes));
                    return (!may_be_class).then_some(false);
                }
            }
        }
        if text != "length" {
            return self.is_static_of_import(target);
        }
        match (self.value(target), self.is_constant(target)) {
            (_, Some(false)) => Some(false),
            (Some(value), known) if value.is("String") => known,
            (Some(_), _) => Some(false),
            _ => None,
        }
    }

    fn is_static_of_import(&self, target: NodeId) -> Option<bool> {
        let ast = self.ast;
        match ast.node(target) {
            Node::PrefixedIdentifier(access)
                if matches!(
                    self.resolve(target, ast.text(access.prefix)),
                    Some(Declaration::Prefix)
                ) =>
            {
                None
            }
            _ => Some(false),
        }
    }

    fn is_other_static(&self, declaration: NodeId, name: &str) -> Option<bool> {
        let ast = self.ast;
        if name == "new" {
            return Some(true);
        }
        let constants = match ast.node(declaration) {
            Node::EnumDeclaration(declaration) => match ast.node(declaration.body) {
                Node::BlockEnumBody(body) => ast.list(body.constants),
                _ => &[],
            },
            _ => &[],
        };
        let is_enum = !constants.is_empty();
        let is_constructor = self.is_constructor(declaration, name);
        if is_constructor {
            return Some(true);
        }
        is_enum.then(|| {
            name == "values"
                || constants.iter().any(|&constant| {
                    matches!(ast.node(constant), Node::EnumConstantDeclaration(constant)
                        if ast.lexeme(constant.name) == name)
                })
        })
    }

    pub(super) fn is_constant(&self, node: NodeId) -> Option<bool> {
        let ast = self.ast;
        let is_const = |keyword: Option<TokenId>| {
            keyword.is_some_and(|keyword| ast.kind(keyword) == TokenKind::KwConst)
        };
        match ast.node(node) {
            Node::ParenthesizedExpression(inner) => self.is_constant(inner.expression),
            Node::NamedArgument(argument) => self.is_constant(argument.argument_expression),
            Node::RecordLiteralNamedField(field) => self.is_constant(field.field_expression),
            Node::BooleanLiteral(_)
            | Node::IntegerLiteral(_)
            | Node::DoubleLiteral(_)
            | Node::NullLiteral(_)
            | Node::SimpleStringLiteral(_)
            | Node::SymbolLiteral(_) => Some(true),
            Node::AdjacentStrings(strings) => self.are_constants(strings.strings),
            Node::StringInterpolation(string) => {
                let mut answer = Some(true);
                for &element in ast.list(string.elements) {
                    let Node::InterpolationExpression(part) = ast.node(element) else {
                        continue;
                    };
                    match self.is_constant(part.expression) {
                        Some(false) => return Some(false),
                        Some(true) => match self.value(part.expression) {
                            Some(value)
                                if ["int", "double", "bool", "String"]
                                    .iter()
                                    .any(|name| value.is_core(name)) => {}
                            _ => answer = None,
                        },
                        None => answer = None,
                    }
                }
                answer
            }
            Node::InstanceCreationExpression(creation) => Some(is_const(creation.keyword)),
            Node::DotShorthandConstructorInvocation(creation) => {
                Some(creation.const_keyword.is_some())
            }
            Node::ListLiteral(literal) => Some(is_const(literal.const_keyword)),
            Node::SetOrMapLiteral(literal) => Some(is_const(literal.const_keyword)),
            Node::RecordLiteral(literal) => {
                if literal.const_keyword.is_some() {
                    Some(true)
                } else {
                    self.are_constants(literal.fields)
                }
            }
            Node::SimpleIdentifier(_) => self.is_constant_name(node),
            Node::PrefixedIdentifier(access) => {
                self.is_constant_access(access.prefix, access.identifier)
            }
            Node::PropertyAccess(access) => {
                self.is_constant_access(access.target?, access.property_name)
            }
            Node::DotShorthandPropertyAccess(_) => None,
            Node::TypeLiteral(literal) => Some(!self.has_type_parameter(literal.ty)),
            Node::FunctionReference(reference) => {
                let has_parameters = reference
                    .type_arguments
                    .is_some_and(|list| self.has_type_parameter(list));
                if has_parameters {
                    Some(false)
                } else {
                    self.is_constant(reference.function)
                }
            }
            Node::ConstructorReference(_) => Some(true),
            Node::PrefixExpression(prefix) => match ast.kind(prefix.operator) {
                TokenKind::PlusPlus | TokenKind::MinusMinus => Some(false),
                TokenKind::Bang => self.operands([prefix.operand], &["bool"]),
                TokenKind::Tilde => self.operands([prefix.operand], &["int"]),
                _ => self.operands([prefix.operand], &["int", "double", "num"]),
            },
            Node::BinaryExpression(binary) => {
                let both = [binary.left_operand, binary.right_operand];
                match ast.kind(binary.operator) {
                    TokenKind::AmpAmp | TokenKind::BarBar => self.operands(both, &["bool"]),
                    TokenKind::EqEq | TokenKind::BangEq => {
                        self.operands(both, &["int", "bool", "String", "Null"])
                    }
                    TokenKind::QuestionQuestion => {
                        self.all_constant(both).filter(|is_constant| !is_constant)
                    }
                    TokenKind::TildeSlash | TokenKind::Percent => self
                        .operands(both, &["int", "double", "num"])
                        .filter(|is_constant| !is_constant),
                    TokenKind::LtLt | TokenKind::GtGt | TokenKind::GtGtGt => {
                        match self.operands(both, &["int"]) {
                            Some(true) => {
                                let mut steps = MOST_STEPS;
                                let by = self.integer_value(binary.right_operand, &mut steps)?;
                                Some(by >= 0)
                            }
                            answer => answer,
                        }
                    }
                    TokenKind::Plus => match self.value(binary.left_operand) {
                        Some(value) if value.is("String") => self.operands(both, &["String"]),
                        _ => self.operands(both, &["int", "double", "num"]),
                    },
                    _ => self.operands(both, &["int", "double", "num"]),
                }
            }
            Node::ConditionalExpression(conditional) => self.all_constant([
                conditional.condition,
                conditional.then_expression,
                conditional.else_expression,
            ]),
            Node::AsExpression(cast) => self
                .is_constant(cast.expression)
                .filter(|is_constant| !is_constant),
            Node::IsExpression(is) => self
                .is_constant(is.expression)
                .filter(|is_constant| !is_constant),
            Node::MethodInvocation(call)
                if call.target.is_none() && self.is_core_name(call.method_name, "identical") =>
            {
                self.is_constant_call(call.argument_list)
            }
            _ => Some(false),
        }
    }

    fn integer_value(&self, node: NodeId, steps: &mut u32) -> Option<i64> {
        let ast = self.ast;
        *steps = steps.checked_sub(1)?;
        match ast.node(node) {
            Node::ParenthesizedExpression(inner) => self.integer_value(inner.expression, steps),
            Node::IntegerLiteral(_) => i64::try_from(self.integer(node)?).ok(),
            Node::PrefixExpression(prefix) if ast.kind(prefix.operator) == TokenKind::Minus => {
                self.integer_value(prefix.operand, steps)?.checked_neg()
            }
            Node::BinaryExpression(binary) => {
                let left = self.integer_value(binary.left_operand, steps)?;
                let right = self.integer_value(binary.right_operand, steps)?;
                match ast.kind(binary.operator) {
                    TokenKind::Plus => left.checked_add(right),
                    TokenKind::Minus => left.checked_sub(right),
                    TokenKind::Star => left.checked_mul(right),
                    _ => None,
                }
            }
            Node::SimpleIdentifier(_) => {
                let token = match self.bindings().target(node) {
                    Some(name) => name,
                    None => match self.resolve(node, ast.text(node))? {
                        Declaration::Member(_, name) | Declaration::TopLevel(_, name) => name,
                        _ => return None,
                    },
                };
                self.integer_value(self.initializer_of(token)?, steps)
            }
            _ => None,
        }
    }

    fn operands<const N: usize>(&self, nodes: [NodeId; N], types: &[&str]) -> Option<bool> {
        let are_constant = self.all_constant(nodes)?;
        if !are_constant {
            return Some(false);
        }
        for node in nodes {
            let value = self.value(node)?;
            if !types.iter().any(|name| value.is_core(name))
                || value.is_nullable && value.name != "Null"
            {
                return None;
            }
        }
        Some(true)
    }
}
