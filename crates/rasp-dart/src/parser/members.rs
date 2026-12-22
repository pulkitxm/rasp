use super::Parser;
use super::functions::{BodyUse, ParameterOwner};
use super::kinds::{is_definable_operator, is_identifier, is_modifier_keyword};
use super::lookahead::TypeShape;
use super::modifiers::Modifiers;
use crate::Result;
use crate::ast::{
    AssertInitializer, ConstructorDeclaration, ConstructorFieldInitializer, EmptyFunctionBody,
    FieldDeclaration, FunctionDeclaration, FunctionExpression, MethodDeclaration, Node, NodeId,
    NodeList, ParameterKind, PrimaryConstructorBody, RedirectingConstructorInvocation,
    SimpleIdentifier, SuperConstructorInvocation, TopLevelVariableDeclaration,
    VariableDeclarationList,
};
use crate::token::{TokenId, TokenKind};

#[derive(Clone, Copy)]
pub(super) struct Owner {
    name: Option<TokenId>,
    has_constructors: bool,
    has_covariant: bool,
}

impl Owner {
    pub(super) const fn class_like(name: TokenId) -> Self {
        Self {
            name: Some(name),
            has_constructors: true,
            has_covariant: true,
        }
    }

    pub(super) const fn mixin(name: TokenId) -> Self {
        Self {
            name: Some(name),
            has_constructors: false,
            has_covariant: true,
        }
    }

    pub(super) const fn extension(name: Option<TokenId>) -> Self {
        Self {
            name,
            has_constructors: false,
            has_covariant: false,
        }
    }

    pub(super) const fn extension_type(name: TokenId) -> Self {
        Self {
            name: Some(name),
            has_constructors: true,
            has_covariant: false,
        }
    }
}

struct MemberStart {
    owner: Owner,
    metadata: NodeList,
    modifiers: Modifiers,
    shape: TypeShape,
}

struct Initializers {
    separator: Option<TokenId>,
    list: NodeList,
}

fn follows_function_name(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::OpenParen
            | TokenKind::OpenBrace
            | TokenKind::Lt
            | TokenKind::Period
            | TokenKind::Arrow
    )
}

const VARIABLE_KEYWORDS: [TokenKind; 3] =
    [TokenKind::KwVar, TokenKind::KwFinal, TokenKind::KwConst];

impl Parser {
    fn at_accessor(&self, token: TokenId) -> bool {
        matches!(self.kind_of(token), TokenKind::KwGet | TokenKind::KwSet)
            && is_identifier(self.kind_after(token))
    }

    fn check_variable_type(&self, modifiers: &Modifiers, shape: &TypeShape) -> Result<()> {
        if shape.exists() {
            return self.refuse(modifiers, &[TokenKind::KwVar]);
        }
        if modifiers.variable_keyword().is_none() {
            return self
                .fail("variables must be declared using 'const', 'final', 'var' or a type name");
        }
        Ok(())
    }

    fn refuse_pair(
        &self,
        modifiers: &Modifiers,
        first: TokenKind,
        second: TokenKind,
    ) -> Result<()> {
        if modifiers.has(second) {
            self.refuse(modifiers, &[first])
        } else {
            Ok(())
        }
    }

    pub(super) fn top_level_member(&mut self, metadata: NodeList) -> Result<NodeId> {
        use TokenKind as T;
        let modifiers = self.modifiers()?;
        self.refuse(
            &modifiers,
            &[T::KwCovariant, T::KwRequired, T::KwStatic, T::KwAbstract],
        )?;
        let shape = self.declared_type_here();
        let name = shape.end.token;
        if self.at_accessor(name) || follows_function_name(self.kind_after(name)) {
            self.refuse(&modifiers, &VARIABLE_KEYWORDS)?;
            self.refuse(&modifiers, &[T::KwLate])?;
            return self.top_level_function(metadata, &modifiers, &shape);
        }
        self.check_variable_type(&modifiers, &shape)?;
        self.refuse_pair(&modifiers, T::KwExternal, T::KwLate)?;
        let ty = self.optional_type(&shape)?;
        let variables = self.variable_list(&modifiers, ty, None)?;
        let semicolon = self.semicolon()?;
        Ok(self.add(TopLevelVariableDeclaration {
            metadata,
            augment_keyword: modifiers.get(T::KwAugment),
            external_keyword: modifiers.get(T::KwExternal),
            variables,
            semicolon,
        }))
    }

    fn variable_list(
        &mut self,
        modifiers: &Modifiers,
        ty: Option<NodeId>,
        owner: Option<Owner>,
    ) -> Result<NodeId> {
        let mark = self.mark();
        loop {
            let name = match owner {
                Some(owner) => {
                    let name = self.declared_name()?;
                    self.check_member_name(owner, name)?;
                    name
                }
                None => self.top_level_variable_name()?,
            };
            self.variable(name)?;
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        let variables = self.finish_list(mark);
        Ok(self.add(VariableDeclarationList {
            metadata: NodeList::default(),
            late_keyword: modifiers.get(TokenKind::KwLate),
            keyword: modifiers.variable_keyword(),
            ty,
            variables,
        }))
    }

    fn top_level_function(
        &mut self,
        metadata: NodeList,
        modifiers: &Modifiers,
        shape: &TypeShape,
    ) -> Result<NodeId> {
        let return_type = self.optional_type(shape)?;
        let property_keyword = self.at_accessor(self.cursor).then(|| self.bump());
        let name = self.top_level_function_name()?;
        let type_parameters = match property_keyword {
            Some(_) => None,
            None => self.type_parameters(false)?,
        };
        let parameters =
            self.member_parameters(property_keyword, ParameterOwner::WithoutCovariant)?;
        let external_keyword = modifiers.get(TokenKind::KwExternal);
        let may_be_abstract = external_keyword.is_some() || self.features.augmentations;
        let body = self.member_body(may_be_abstract)?;
        let function_expression = self.add(FunctionExpression {
            type_parameters,
            parameters,
            body,
        });
        Ok(self.add(FunctionDeclaration {
            metadata,
            augment_keyword: modifiers.get(TokenKind::KwAugment),
            external_keyword,
            return_type,
            property_keyword,
            name,
            function_expression,
        }))
    }

    fn member_body(&mut self, may_be_abstract: bool) -> Result<NodeId> {
        self.function_body(if may_be_abstract {
            BodyUse::Abstract
        } else {
            BodyUse::Concrete
        })
    }

    fn member_parameters(
        &mut self,
        property_keyword: Option<TokenId>,
        owner: ParameterOwner,
    ) -> Result<Option<NodeId>> {
        let accessor = property_keyword.map(|keyword| self.kind_of(keyword));
        if accessor == Some(TokenKind::KwGet) {
            if self.at(TokenKind::OpenParen) {
                return self.fail("getters must be declared without a parameter list");
            }
            return Ok(None);
        }
        let start = self.cursor;
        let parameters = self.formal_parameters(owner)?;
        if accessor == Some(TokenKind::KwSet) && !self.is_single_required(parameters) {
            return self.fail_at(
                start,
                "setters must declare exactly one required positional parameter",
            );
        }
        Ok(Some(parameters))
    }

    fn parameter_nodes(&self, parameters: NodeId) -> &[NodeId] {
        let Node::FormalParameterList(list) = self.ast.node(parameters) else {
            return &[];
        };
        let start = list.parameters.start as usize;
        &self.ast.children[start..start + list.parameters.len()]
    }

    fn is_single_required(&self, parameters: NodeId) -> bool {
        let [parameter] = self.parameter_nodes(parameters) else {
            return false;
        };
        let kind = match self.ast.node(*parameter) {
            Node::RegularFormalParameter(node) => node.kind,
            Node::FieldFormalParameter(node) => node.kind,
            Node::SuperFormalParameter(node) => node.kind,
            _ => return false,
        };
        kind == ParameterKind::RequiredPositional
    }

    pub(super) fn members(&mut self, owner: Owner) -> Result<NodeList> {
        let mark = self.mark();
        while !self.at(TokenKind::CloseBrace) {
            let member = self.nested(|parser| parser.member(owner))?;
            self.stack.push(member);
        }
        Ok(self.finish_list(mark))
    }

    fn member(&mut self, owner: Owner) -> Result<NodeId> {
        use TokenKind as T;
        let metadata = self.metadata()?;
        let modifiers = self.modifiers()?;
        self.refuse(&modifiers, &[T::KwRequired])?;
        if self.at(T::KwThis) && self.is_primary_constructor_body() {
            return self.primary_constructor_body(metadata, &modifiers);
        }
        let shape = self.declared_type_here();
        let start = MemberStart {
            owner,
            metadata,
            modifiers,
            shape,
        };
        let name = shape.end.token;
        let next = self.next_of(name);
        let next_kind = self.kind_of(next);
        match self.kind_of(name) {
            T::KwNew => return self.new_constructor(&start),
            T::KwFactory if self.starts_factory(&start, next_kind) => {
                return self.factory(&start);
            }
            T::KwOperator
                if is_definable_operator(next_kind)
                    && self
                        .type_arguments_at(super::lookahead::place(next))
                        .is_none() =>
            {
                return self.method(&start);
            }
            kind if !is_identifier(kind) => return self.unexpected_at(name),
            _ => {}
        }
        if self.at_accessor(name) {
            return self.method(&start);
        }
        if !follows_function_name(next_kind) {
            return self.field(&start);
        }
        if self.is_constructor(owner, name) {
            return self.constructor(&start);
        }
        self.method(&start)
    }

    fn is_primary_constructor_body(&self) -> bool {
        matches!(
            self.next_kind(),
            TokenKind::Colon
                | TokenKind::Semicolon
                | TokenKind::OpenBrace
                | TokenKind::Arrow
                | TokenKind::KwAsync
                | TokenKind::KwSync
        )
    }

    fn primary_constructor_body(
        &mut self,
        metadata: NodeList,
        modifiers: &Modifiers,
    ) -> Result<NodeId> {
        self.require(
            self.features.primary_constructors,
            self.cursor,
            "primary-constructors",
        )?;
        let augment_keyword = modifiers.get(TokenKind::KwAugment);
        if let Some(modifier) = modifiers.any()
            && Some(modifier) != augment_keyword
        {
            return self.refuse_modifier(modifier);
        }
        let this_keyword = self.bump();
        let initializers = self.initializers()?;
        if matches!(self.kind(), TokenKind::KwAsync | TokenKind::KwSync) {
            return self.fail("the body of a primary constructor can't be 'async' or 'sync*'");
        }
        let body = self.member_body(true)?;
        Ok(self.add(PrimaryConstructorBody {
            metadata,
            augment_keyword,
            this_keyword,
            colon: initializers.separator,
            initializers: initializers.list,
            body,
        }))
    }

    fn is_owner_name(&self, owner: Owner, name: TokenId) -> bool {
        owner
            .name
            .is_some_and(|known| self.lexeme(known) == self.lexeme(name))
    }

    fn check_member_name(&self, owner: Owner, name: TokenId) -> Result<()> {
        if self.is_owner_name(owner, name) {
            return self.fail_at(
                name,
                "a class member can't have the same name as the enclosing class",
            );
        }
        Ok(())
    }

    fn is_constructor(&self, owner: Owner, name: TokenId) -> bool {
        let mut after = self.next_of(name);
        if self.kind_of(after) == TokenKind::Period || self.is_owner_name(owner, name) {
            return true;
        }
        if self.kind_of(after) == TokenKind::Lt {
            after = self.after_group(after);
        }
        self.kind_of(after) == TokenKind::OpenParen
            && self.kind_of(self.after_group(after)) == TokenKind::Colon
    }

    fn field(&mut self, start: &MemberStart) -> Result<NodeId> {
        use TokenKind as T;
        let modifiers = &start.modifiers;
        self.check_variable_type(modifiers, &start.shape)?;
        self.refuse_pair(modifiers, T::KwAbstract, T::KwExternal)?;
        self.refuse_pair(modifiers, T::KwAbstract, T::KwLate)?;
        self.refuse_pair(modifiers, T::KwExternal, T::KwLate)?;
        if !self.features.augmentations {
            self.refuse_pair(modifiers, T::KwAbstract, T::KwStatic)?;
        }
        let covariant_final = modifiers.has(T::KwCovariant) && modifiers.has(T::KwFinal);
        if covariant_final && !modifiers.has(T::KwLate) {
            self.refuse(modifiers, &[T::KwCovariant])?;
        }
        let ty = self.optional_type(&start.shape)?;
        if covariant_final && self.next_kind() == T::Eq {
            self.refuse(modifiers, &[T::KwCovariant])?;
        }
        let fields = self.variable_list(modifiers, ty, Some(start.owner))?;
        let semicolon = self.semicolon()?;
        Ok(self.add(FieldDeclaration {
            metadata: start.metadata,
            augment_keyword: modifiers.get(T::KwAugment),
            external_keyword: modifiers.get(T::KwExternal),
            static_keyword: modifiers.get(T::KwStatic),
            abstract_keyword: modifiers.get(T::KwAbstract),
            covariant_keyword: modifiers.get(T::KwCovariant),
            fields,
            semicolon,
        }))
    }

    fn parameter_owner(&self, start: &MemberStart) -> ParameterOwner {
        if start.owner.has_covariant && !start.modifiers.has(TokenKind::KwStatic) {
            ParameterOwner::Other
        } else {
            ParameterOwner::WithoutCovariant
        }
    }

    fn method(&mut self, start: &MemberStart) -> Result<NodeId> {
        use TokenKind as T;
        let modifiers = &start.modifiers;
        self.refuse(modifiers, &[T::KwAbstract, T::KwLate])?;
        self.refuse(modifiers, &VARIABLE_KEYWORDS)?;
        let return_type = self.optional_type(&start.shape)?;
        let property_keyword = self.at_accessor(self.cursor).then(|| self.bump());
        if property_keyword.is_none_or(|keyword| self.kind_of(keyword) != T::KwSet) {
            self.refuse(modifiers, &[T::KwCovariant])?;
        }
        let operator_keyword = (property_keyword.is_none()
            && self.at(T::KwOperator)
            && is_definable_operator(self.next_kind())
            && self.type_arguments_at(self.past(self.here())).is_none())
        .then(|| self.bump());
        let name = if operator_keyword.is_some() {
            self.refuse(modifiers, &[T::KwStatic])?;
            self.bump()
        } else {
            self.declared_name()?
        };
        if property_keyword.is_some() {
            self.check_member_name(start.owner, name)?;
        }
        let type_parameters = if property_keyword.is_some() || operator_keyword.is_some() {
            None
        } else {
            self.type_parameters(false)?
        };
        let parameters = self.member_parameters(property_keyword, self.parameter_owner(start))?;
        if let Some(covariant_keyword) = modifiers.get(T::KwCovariant) {
            return self.unsupported(covariant_keyword, "a setter can't be marked 'covariant'");
        }
        let external_keyword = modifiers.get(T::KwExternal);
        let modifier_keyword = modifiers.get(T::KwStatic);
        let may_be_abstract =
            modifier_keyword.is_none() || external_keyword.is_some() || self.features.augmentations;
        let body = self.member_body(may_be_abstract)?;
        Ok(self.add(MethodDeclaration {
            metadata: start.metadata,
            augment_keyword: modifiers.get(T::KwAugment),
            external_keyword,
            modifier_keyword,
            return_type,
            property_keyword,
            operator_keyword,
            name,
            type_parameters,
            parameters,
            body,
        }))
    }

    fn check_constructor(&self, start: &MemberStart) -> Result<()> {
        use TokenKind as T;
        if !start.owner.has_constructors {
            return self.fail("this declaration can't have constructors");
        }
        if start.shape.exists() {
            return self.fail("constructors can't have a return type");
        }
        self.refuse(
            &start.modifiers,
            &[
                T::KwAbstract,
                T::KwLate,
                T::KwStatic,
                T::KwCovariant,
                T::KwVar,
                T::KwFinal,
            ],
        )
    }

    fn new_constructor(&mut self, start: &MemberStart) -> Result<NodeId> {
        self.require(
            self.features.primary_constructors,
            self.cursor,
            "primary-constructors",
        )?;
        self.check_constructor(start)?;
        let new_keyword = Some(self.bump());
        let name = self.is_identifier().then(|| self.bump());
        self.constructor_rest(start, new_keyword, (None, None, name))
    }

    fn constructor(&mut self, start: &MemberStart) -> Result<NodeId> {
        self.check_constructor(start)?;
        if !self.is_owner_name(start.owner, self.cursor) {
            return self
                .fail("the name of a constructor must match the name of the enclosing class");
        }
        let token = self.declared_name()?;
        let type_name = Some(self.add(SimpleIdentifier { token }));
        let period = self.eat(TokenKind::Period);
        let name = match period {
            Some(_) => Some(self.member_name_or_new()?),
            None => None,
        };
        self.constructor_rest(start, None, (type_name, period, name))
    }

    fn constructor_rest(
        &mut self,
        start: &MemberStart,
        new_keyword: Option<TokenId>,
        (type_name, period, name): (Option<NodeId>, Option<TokenId>, Option<TokenId>),
    ) -> Result<NodeId> {
        let parameters = self.formal_parameters(self.parameter_owner(start))?;
        let modifiers = &start.modifiers;
        let external_keyword = modifiers.get(TokenKind::KwExternal);
        if external_keyword.is_some() {
            if self.at(TokenKind::Colon) {
                return self.fail("an external constructor can't have any initializers");
            }
            self.check_external_parameters(parameters)?;
        }
        let initializers = self.initializers()?;
        let body = self.member_body(true)?;
        Ok(self.add(ConstructorDeclaration {
            metadata: start.metadata,
            augment_keyword: modifiers.get(TokenKind::KwAugment),
            external_keyword,
            const_keyword: modifiers.get(TokenKind::KwConst),
            factory_keyword: None,
            new_keyword,
            type_name,
            period,
            name,
            parameters,
            separator: initializers.separator,
            initializers: initializers.list,
            redirected_constructor: None,
            body,
        }))
    }

    fn check_external_parameters(&self, parameters: NodeId) -> Result<()> {
        for &parameter in self.parameter_nodes(parameters) {
            if let Node::FieldFormalParameter(node) = self.ast.node(parameter) {
                return self.fail_at(
                    node.this_keyword,
                    "an external constructor can't initialize fields",
                );
            }
        }
        Ok(())
    }

    fn starts_factory(&self, start: &MemberStart, next: TokenKind) -> bool {
        use TokenKind as T;
        if is_identifier(next) || is_modifier_keyword(next) || next == T::KwNew {
            return true;
        }
        self.features.primary_constructors
            && next == T::OpenParen
            && start.shape.is_missing()
            && start
                .modifiers
                .first(&[
                    T::KwCovariant,
                    T::KwLate,
                    T::KwStatic,
                    T::KwVar,
                    T::KwFinal,
                    T::KwAbstract,
                ])
                .is_none()
    }

    fn factory(&mut self, start: &MemberStart) -> Result<NodeId> {
        self.check_constructor(start)?;
        let factory_keyword = Some(self.bump());
        if self.at(TokenKind::KwFactory) && self.next_kind() != TokenKind::Period {
            return self.fail("the modifier 'factory' was already specified");
        }
        let (type_name, period, name) = self.factory_name(start.owner)?;
        let parameters = self.formal_parameters(ParameterOwner::Other)?;
        let external_keyword = start.modifiers.get(TokenKind::KwExternal);
        let mut separator = None;
        let mut redirected_constructor = None;
        let body = if self.at(TokenKind::Eq) {
            if external_keyword.is_some() {
                return self.fail("a redirecting factory can't be external");
            }
            separator = Some(self.bump());
            redirected_constructor = Some(self.constructor_reference()?);
            let semicolon = self.semicolon()?;
            self.add(EmptyFunctionBody { semicolon })
        } else {
            self.member_body(external_keyword.is_some() || self.features.augmentations)?
        };
        Ok(self.add(ConstructorDeclaration {
            metadata: start.metadata,
            augment_keyword: start.modifiers.get(TokenKind::KwAugment),
            external_keyword,
            const_keyword: start.modifiers.get(TokenKind::KwConst),
            factory_keyword,
            new_keyword: None,
            type_name,
            period,
            name,
            parameters,
            separator,
            initializers: NodeList::default(),
            redirected_constructor,
            body,
        }))
    }

    fn factory_name(
        &mut self,
        owner: Owner,
    ) -> Result<(Option<NodeId>, Option<TokenId>, Option<TokenId>)> {
        if self.at(TokenKind::OpenParen) {
            return Ok((None, None, None));
        }
        let token = self.declared_name()?;
        let period = self.eat(TokenKind::Period);
        if period.is_none()
            && self.features.primary_constructors
            && !self.is_owner_name(owner, token)
        {
            return Ok((None, None, Some(token)));
        }
        let type_name = Some(self.add(SimpleIdentifier { token }));
        let name = match period {
            Some(_) => Some(self.member_name_or_new()?),
            None => None,
        };
        Ok((type_name, period, name))
    }

    fn initializers(&mut self) -> Result<Initializers> {
        let separator = self.eat(TokenKind::Colon);
        if separator.is_none() {
            return Ok(Initializers {
                separator,
                list: NodeList::default(),
            });
        }
        let mark = self.mark();
        self.with_functions(false, |parser| {
            loop {
                let initializer = parser.initializer()?;
                parser.stack.push(initializer);
                if parser.eat(TokenKind::Comma).is_none() {
                    return Ok(());
                }
            }
        })?;
        Ok(Initializers {
            separator,
            list: self.finish_list(mark),
        })
    }

    fn initializer(&mut self) -> Result<NodeId> {
        match self.kind() {
            TokenKind::KwAssert => {
                let assert_keyword = self.bump();
                let arguments = self.assert_arguments()?;
                Ok(self.add(AssertInitializer {
                    assert_keyword,
                    left_parenthesis: arguments.left_parenthesis,
                    condition: arguments.condition,
                    comma: arguments.comma,
                    message: arguments.message,
                    right_parenthesis: arguments.right_parenthesis,
                }))
            }
            TokenKind::KwSuper => {
                let super_keyword = self.bump();
                let (period, constructor_name) = self.invoked_name()?;
                let argument_list = self.arguments()?;
                Ok(self.add(SuperConstructorInvocation {
                    super_keyword,
                    period,
                    constructor_name,
                    argument_list,
                }))
            }
            TokenKind::KwThis => {
                let this_keyword = self.bump();
                if self.at(TokenKind::Period)
                    && self.kind_after(self.next_of(self.cursor)) == TokenKind::Eq
                {
                    let period = Some(self.bump());
                    return self.field_initializer(Some(this_keyword), period);
                }
                let (period, constructor_name) = self.invoked_name()?;
                let argument_list = self.arguments()?;
                Ok(self.add(RedirectingConstructorInvocation {
                    this_keyword,
                    period,
                    constructor_name,
                    argument_list,
                }))
            }
            _ => self.field_initializer(None, None),
        }
    }

    fn invoked_name(&mut self) -> Result<(Option<TokenId>, Option<NodeId>)> {
        let period = self.eat(TokenKind::Period);
        let name = match period {
            Some(_) => Some(self.constructor_name()?),
            None => None,
        };
        Ok((period, name))
    }

    fn field_initializer(
        &mut self,
        this_keyword: Option<TokenId>,
        period: Option<TokenId>,
    ) -> Result<NodeId> {
        let field_name = self.scoped_identifier()?;
        let equals = self.expect(TokenKind::Eq)?;
        let expression = self.value()?;
        Ok(self.add(ConstructorFieldInitializer {
            this_keyword,
            period,
            field_name,
            equals,
            expression,
        }))
    }
}
