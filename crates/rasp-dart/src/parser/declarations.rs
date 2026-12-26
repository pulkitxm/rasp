use super::Parser;
use super::functions::ParameterOwner;
use super::kinds::{is_identifier, is_modifier_keyword, is_top_level_keyword};
use super::lookahead::TypeBase;
use super::members::Owner;
use super::modifiers::Modifiers;
use crate::Result;
use crate::ast::{
    Annotation, BlockClassBody, BlockEnumBody, ClassDeclaration, ClassTypeAlias, CompilationUnit,
    Configuration, ConstructorSelector, EmptyClassBody, EmptyEnumBody, EnumConstantArguments,
    EnumConstantDeclaration, EnumDeclaration, ExportDirective, ExtendsClause, ExtensionDeclaration,
    ExtensionOnClause, ExtensionTypeDeclaration, FunctionTypeAlias, GenericTypeAlias,
    HideCombinator, ImplementsClause, ImportDirective, LibraryDirective, MixinDeclaration,
    MixinOnClause, NameWithTypeParameters, NativeClause, Node, NodeId, NodeList, PartDirective,
    PartOfDirective, PrefixedIdentifier, PrimaryConstructorDeclaration, PrimaryConstructorName,
    ScriptTag, ShowCombinator, WithClause,
};
use crate::token::{TokenId, TokenKind};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Section {
    Unknown,
    Library,
    Imports,
    Parts,
    PartOf,
    Declarations,
}

struct Order {
    section: Section,
    is_part: bool,
    has_script_tag: bool,
}

struct ClassStart {
    metadata: NodeList,
    modifiers: Modifiers,
    special: Option<TokenId>,
    mixin_keyword: Option<TokenId>,
    class_keyword: TokenId,
}

struct DeclarationStart {
    metadata: NodeList,
    modifiers: Modifiers,
    keyword: TokenId,
}

const NEVER_AT_TOP_LEVEL: [TokenKind; 7] = [
    TokenKind::KwConst,
    TokenKind::KwExternal,
    TokenKind::KwCovariant,
    TokenKind::KwLate,
    TokenKind::KwRequired,
    TokenKind::KwStatic,
    TokenKind::KwVar,
];

impl Parser {
    pub(super) fn unit(&mut self) -> Result<NodeId> {
        let script_tag = self.eat(TokenKind::ScriptTag);
        let mut order = Order {
            section: Section::Unknown,
            is_part: false,
            has_script_tag: script_tag.is_some(),
        };
        let script_tag = script_tag.map(|script_tag| self.add(ScriptTag { script_tag }));
        let mut directives = Vec::new();
        let mut declarations = Vec::new();
        while !self.at(TokenKind::Eof) {
            let metadata = self.metadata()?;
            match self.directive(metadata, &mut order)? {
                Some(directive) => directives.push(directive),
                None => {
                    if order.section != Section::PartOf || self.features.enhanced_parts {
                        order.section = Section::Declarations;
                    }
                    declarations.push(self.declaration(metadata)?);
                }
            }
        }
        let directives = self.ast.list(&directives);
        let declarations = self.ast.list(&declarations);
        let eof = self.cursor;
        Ok(self.add(CompilationUnit {
            script_tag,
            directives,
            declarations,
            eof,
        }))
    }

    fn directive(&mut self, metadata: NodeList, order: &mut Order) -> Result<Option<NodeId>> {
        use TokenKind as T;
        let kind = self.kind();
        if !matches!(kind, T::KwImport | T::KwExport | T::KwPart | T::KwLibrary)
            || matches!(self.next_kind(), T::OpenParen | T::Period | T::Lt)
        {
            return Ok(None);
        }
        self.check_directive(kind, order)?;
        let directive = match kind {
            T::KwImport => self.import(metadata),
            T::KwExport => self.export(metadata),
            T::KwPart => self.part(metadata),
            _ => self.library(metadata),
        }?;
        Ok(Some(directive))
    }

    fn check_directive(&self, kind: TokenKind, order: &mut Order) -> Result<()> {
        let enhanced = self.features.enhanced_parts;
        let section = order.section;
        let (allowed, following) = match kind {
            TokenKind::KwLibrary => (section == Section::Unknown, Section::Library),
            TokenKind::KwPart if self.next_kind() == TokenKind::KwOf => {
                order.is_part = true;
                (
                    section == Section::Unknown && !order.has_script_tag,
                    Section::PartOf,
                )
            }
            TokenKind::KwPart => (
                section <= Section::Parts || (section == Section::PartOf && enhanced),
                Section::Parts,
            ),
            _ => (
                section <= Section::Imports || (section == Section::PartOf && enhanced),
                Section::Imports,
            ),
        };
        if !allowed {
            let message = if section == Section::Declarations {
                "directives must appear before any declarations"
            } else if order.is_part {
                "the part-of directive must be the only directive in a part"
            } else {
                "this directive can't be used after the directives before it"
            };
            return self.fail(message);
        }
        order.section = following;
        Ok(())
    }

    fn uri(&mut self) -> Result<NodeId> {
        if !self.at(TokenKind::String) {
            return self.fail("expected a string literal");
        }
        self.strings()
    }

    fn configurations(&mut self) -> Result<NodeList> {
        let mark = self.mark();
        while let Some(if_keyword) = self.eat(TokenKind::KwIf) {
            let left_parenthesis = self.expect(TokenKind::OpenParen)?;
            let name = self.configuration_name()?;
            let equal_token = self.eat(TokenKind::EqEq);
            let value = match equal_token {
                Some(_) => Some(self.uri()?),
                None => None,
            };
            if let Some(value) = value
                && matches!(self.ast.node(value), Node::StringInterpolation(_))
            {
                return self.fail("can't use string interpolation in a URI");
            }
            let right_parenthesis = self.expect(TokenKind::CloseParen)?;
            let uri = self.uri()?;
            let configuration = self.add(Configuration {
                if_keyword,
                left_parenthesis,
                name,
                equal_token,
                value,
                right_parenthesis,
                uri,
            });
            self.stack.push(configuration);
        }
        Ok(self.finish_list(mark))
    }

    fn combinators(&mut self) -> Result<NodeList> {
        let mark = self.mark();
        while matches!(self.kind(), TokenKind::KwShow | TokenKind::KwHide) {
            let keyword = self.bump();
            let first = self.mark();
            loop {
                let name = self.combinator_name()?;
                self.stack.push(name);
                if self.eat(TokenKind::Comma).is_none() {
                    break;
                }
            }
            let names = self.finish_list(first);
            let combinator = if self.kind_of(keyword) == TokenKind::KwShow {
                self.add(ShowCombinator { keyword, names })
            } else {
                self.add(HideCombinator { keyword, names })
            };
            self.stack.push(combinator);
        }
        Ok(self.finish_list(mark))
    }

    fn import(&mut self, metadata: NodeList) -> Result<NodeId> {
        let import_keyword = self.bump();
        let uri = self.uri()?;
        let configurations = self.configurations()?;
        let deferred_keyword = self.eat(TokenKind::KwDeferred);
        let as_keyword = if deferred_keyword.is_some() {
            Some(self.expect(TokenKind::KwAs)?)
        } else {
            self.eat(TokenKind::KwAs)
        };
        let prefix = match as_keyword {
            Some(_) => Some(self.import_prefix()?),
            None => None,
        };
        let combinators = self.combinators()?;
        let semicolon = self.semicolon()?;
        Ok(self.add(ImportDirective {
            metadata,
            import_keyword,
            uri,
            configurations,
            deferred_keyword,
            as_keyword,
            prefix,
            combinators,
            semicolon,
        }))
    }

    fn export(&mut self, metadata: NodeList) -> Result<NodeId> {
        let export_keyword = self.bump();
        let uri = self.uri()?;
        let configurations = self.configurations()?;
        let combinators = self.combinators()?;
        let semicolon = self.semicolon()?;
        Ok(self.add(ExportDirective {
            metadata,
            export_keyword,
            uri,
            configurations,
            combinators,
            semicolon,
        }))
    }

    fn part(&mut self, metadata: NodeList) -> Result<NodeId> {
        let part_keyword = self.bump();
        let Some(of_keyword) = self.eat(TokenKind::KwOf) else {
            let uri = self.uri()?;
            let configurations = NodeList::default();
            let semicolon = self.semicolon()?;
            return Ok(self.add(PartDirective {
                metadata,
                part_keyword,
                uri,
                configurations,
                semicolon,
            }));
        };
        let (uri, library_name) = if self.is_identifier() {
            if self.features.enhanced_parts {
                return self.fail("the part-of directive can't use a name");
            }
            (None, Some(self.library_name()?))
        } else {
            (Some(self.uri()?), None)
        };
        let semicolon = self.semicolon()?;
        Ok(self.add(PartOfDirective {
            metadata,
            part_keyword,
            of_keyword,
            uri,
            library_name,
            semicolon,
        }))
    }

    fn library(&mut self, metadata: NodeList) -> Result<NodeId> {
        let library_keyword = self.bump();
        let name = if self.at(TokenKind::Semicolon) {
            self.require(
                self.features.unnamed_libraries,
                library_keyword,
                "unnamed-libraries",
            )?;
            None
        } else {
            Some(self.library_name()?)
        };
        let semicolon = self.semicolon()?;
        Ok(self.add(LibraryDirective {
            metadata,
            library_keyword,
            name,
            semicolon,
        }))
    }

    pub(super) fn metadata(&mut self) -> Result<NodeList> {
        if !self.at(TokenKind::At) {
            return Ok(NodeList::default());
        }
        let mark = self.mark();
        while self.at(TokenKind::At) {
            let annotation = self.with_functions(true, Self::annotation)?;
            self.stack.push(annotation);
        }
        Ok(self.finish_list(mark))
    }

    fn annotation(&mut self) -> Result<NodeId> {
        let at_sign = self.bump();
        let mut name = self.scoped_identifier()?;
        if let Some(period) = self.eat(TokenKind::Period) {
            let prefix = name;
            let identifier = self.constructor_name()?;
            name = self.add(PrefixedIdentifier {
                prefix,
                period,
                identifier,
            });
        }
        let angle = self.at(TokenKind::Lt).then_some(self.cursor);
        let type_arguments = self.type_arguments()?;
        if let (Some(_), Some(angle)) = (type_arguments, angle) {
            self.require(self.features.generic_metadata, angle, "generic-metadata")?;
        }
        let period = self.eat(TokenKind::Period);
        let constructor_name = match period {
            Some(_) => Some(self.constructor_name()?),
            None => None,
        };
        let arguments = if self.takes_annotation_arguments(type_arguments.is_some())? {
            Some(self.arguments()?)
        } else {
            None
        };
        Ok(self.add(Annotation {
            at_sign,
            name,
            type_arguments,
            period,
            constructor_name,
            arguments,
        }))
    }

    fn takes_annotation_arguments(&self, generic: bool) -> Result<bool> {
        if !self.at(TokenKind::OpenParen) {
            if generic {
                return self.fail("an annotation with type arguments must have an argument list");
            }
            return Ok(false);
        }
        let open = self.token(self.cursor);
        if self.token(open.previous).end == open.offset {
            return Ok(true);
        }
        let after = self.kind_of(self.after_group(self.cursor));
        if generic || matches!(after, TokenKind::KwClass | TokenKind::KwEnum) {
            return self.fail("annotations can't have spaces or comments before the parenthesis");
        }
        Ok(false)
    }

    fn special_modifier(&self, token: TokenId) -> bool {
        matches!(
            self.kind_of(token),
            TokenKind::KwSealed | TokenKind::KwBase | TokenKind::KwInterface
        ) && matches!(
            self.kind_after(token),
            TokenKind::KwClass | TokenKind::KwMixin | TokenKind::KwEnum
        )
    }

    fn declaration_keyword(&self) -> Option<TokenId> {
        use TokenKind as T;
        let kind = self.kind();
        let mut token = self.cursor;
        if is_modifier_keyword(kind) {
            let next = self.next_kind();
            let variable = match kind {
                T::KwVar | T::KwLate => true,
                T::KwFinal => !matches!(next, T::KwClass | T::KwMixin | T::KwEnum),
                T::KwConst => next != T::KwClass,
                _ => false,
            };
            if variable {
                return None;
            }
            while is_modifier_keyword(self.kind_of(token)) {
                token = self.next_of(token);
            }
        }
        if self.special_modifier(token) {
            token = self.next_of(token);
        }
        is_top_level_keyword(self.kind_of(token)).then_some(token)
    }

    fn is_typedef_with_record(&self, keyword: TokenId) -> bool {
        let open = self.next_of(keyword);
        if self.kind_of(keyword) != TokenKind::KwTypedef {
            return false;
        }
        let mut after = self.after_group(open);
        if self.kind_of(after) == TokenKind::Question {
            after = self.next_of(after);
        }
        let shape = self.type_at(super::lookahead::place(open), false);
        is_identifier(self.kind_of(after)) && shape.base == TypeBase::Record
    }

    fn is_member_named_like_keyword(&self, keyword: TokenId) -> bool {
        use TokenKind as T;
        let kind = self.kind_of(keyword);
        if matches!(kind, T::KwClass | T::KwEnum) {
            return false;
        }
        match self.kind_after(keyword) {
            T::OpenParen => !self.is_typedef_with_record(keyword),
            T::Period => true,
            T::Lt => {
                let after = self.kind_of(self.after_group(self.next_of(keyword)));
                !matches!(
                    (kind, after),
                    (T::KwExtension, T::KwOn) | (T::KwTypedef, T::Eq)
                )
            }
            _ => false,
        }
    }

    fn declaration(&mut self, metadata: NodeList) -> Result<NodeId> {
        use TokenKind as T;
        let keyword = match self.declaration_keyword() {
            Some(keyword) if !self.is_member_named_like_keyword(keyword) => keyword,
            _ => return self.top_level_member(metadata),
        };
        let modifiers = self.modifiers()?;
        self.refuse(&modifiers, &NEVER_AT_TOP_LEVEL)?;
        let special = (self.cursor != keyword).then(|| self.bump());
        if self.cursor != keyword {
            return self.unexpected();
        }
        _ = self.bump();
        let kind = self.kind_of(keyword);
        let class_like = kind == T::KwClass || (kind == T::KwMixin && self.at(T::KwClass));
        if class_like {
            let mixin_keyword = (kind == T::KwMixin).then_some(keyword);
            let class_keyword = if mixin_keyword.is_some() {
                self.bump()
            } else {
                keyword
            };
            return self.class(&ClassStart {
                metadata,
                modifiers,
                special,
                mixin_keyword,
                class_keyword,
            });
        }
        self.refuse(&modifiers, &[T::KwAbstract, T::KwFinal])?;
        if let Some(special) = special
            && (kind != T::KwMixin || self.kind_of(special) != T::KwBase)
        {
            return self.refuse_modifier(special);
        }
        let start = DeclarationStart {
            metadata,
            modifiers,
            keyword,
        };
        match kind {
            T::KwEnum => self.enumeration(&start),
            T::KwMixin => self.mixin(&start, special),
            T::KwExtension => self.extension(&start),
            T::KwTypedef => {
                self.refuse(&modifiers, &[T::KwAugment])?;
                self.typedef(&start)
            }
            _ => self.unexpected_at(keyword),
        }
    }

    fn check_class_modifiers(&self, start: &ClassStart) -> Result<()> {
        let final_keyword = start.modifiers.get(TokenKind::KwFinal);
        let special = start.special.map(|token| (token, self.kind_of(token)));
        if let Some((sealed, TokenKind::KwSealed)) = special {
            self.require(self.features.sealed_class, sealed, "sealed-class")?;
            if start.modifiers.has(TokenKind::KwAbstract) {
                return self.fail_at(sealed, "a class can't be both 'abstract' and 'sealed'");
            }
        }
        let modifier = special
            .filter(|(_, kind)| *kind != TokenKind::KwSealed)
            .map(|(token, _)| token)
            .or(final_keyword)
            .or(start.mixin_keyword);
        if let Some(modifier) = modifier {
            self.require(self.features.class_modifiers, modifier, "class-modifiers")?;
        }
        if let (Some(_), Some((token, _))) = (final_keyword, special)
            && start.modifiers.has(TokenKind::KwAbstract)
        {
            return self.fail_at(token, "a class can't have these modifiers together");
        }
        if start.mixin_keyword.is_some() {
            self.refuse(&start.modifiers, &[TokenKind::KwFinal])?;
            if let Some((token, TokenKind::KwSealed | TokenKind::KwInterface)) = special {
                return self.refuse_modifier(token);
            }
        }
        Ok(())
    }

    fn special_of(&self, start: &ClassStart, kind: TokenKind) -> Option<TokenId> {
        start.special.filter(|&token| self.kind_of(token) == kind)
    }

    fn class(&mut self, start: &ClassStart) -> Result<NodeId> {
        self.check_class_modifiers(start)?;
        let const_keyword = self.eat(TokenKind::KwConst);
        let name = self.class_name()?;
        let type_parameters = self.type_parameters(true)?;
        if self.at(TokenKind::Eq) {
            if let Some(token) = const_keyword {
                return self.refuse_modifier(token);
            }
            self.refuse(&start.modifiers, &[TokenKind::KwAugment])?;
            return self.mixin_application(start, name, type_parameters);
        }
        let name_part = self.name_part(const_keyword, name, type_parameters, false)?;
        let extends_clause = match self.eat(TokenKind::KwExtends) {
            Some(extends_keyword) => {
                let superclass = self.header_type()?;
                Some(self.add(ExtendsClause {
                    extends_keyword,
                    superclass,
                }))
            }
            None => None,
        };
        let with_clause = self.with_clause()?;
        let implements_clause = self.implements_clause()?;
        let native_clause = self.native_clause()?;
        let body = self.class_body(Owner::class_like(name))?;
        Ok(self.add(ClassDeclaration {
            metadata: start.metadata,
            augment_keyword: start.modifiers.get(TokenKind::KwAugment),
            abstract_keyword: start.modifiers.get(TokenKind::KwAbstract),
            sealed_keyword: self.special_of(start, TokenKind::KwSealed),
            base_keyword: self.special_of(start, TokenKind::KwBase),
            interface_keyword: self.special_of(start, TokenKind::KwInterface),
            final_keyword: start.modifiers.get(TokenKind::KwFinal),
            mixin_keyword: start.mixin_keyword,
            class_keyword: start.class_keyword,
            name_part,
            extends_clause,
            with_clause,
            implements_clause,
            native_clause,
            body,
        }))
    }

    fn mixin_application(
        &mut self,
        start: &ClassStart,
        name: TokenId,
        type_parameters: Option<NodeId>,
    ) -> Result<NodeId> {
        let equals = self.bump();
        let superclass = self.header_type()?;
        let Some(with_clause) = self.with_clause()? else {
            return self.fail("expected to find 'with'");
        };
        let implements_clause = self.implements_clause()?;
        let semicolon = self.semicolon()?;
        Ok(self.add(ClassTypeAlias {
            metadata: start.metadata,
            augment_keyword: None,
            abstract_keyword: start.modifiers.get(TokenKind::KwAbstract),
            sealed_keyword: self.special_of(start, TokenKind::KwSealed),
            base_keyword: self.special_of(start, TokenKind::KwBase),
            interface_keyword: self.special_of(start, TokenKind::KwInterface),
            final_keyword: start.modifiers.get(TokenKind::KwFinal),
            mixin_keyword: start.mixin_keyword,
            typedef_keyword: start.class_keyword,
            name,
            type_parameters,
            equals,
            superclass,
            with_clause,
            implements_clause,
            semicolon,
        }))
    }

    fn header_type(&mut self) -> Result<NodeId> {
        let start = self.cursor;
        let ty = self.required_type()?;
        self.check_header_type(start, ty)
    }

    fn check_header_type(&self, start: TokenId, ty: NodeId) -> Result<NodeId> {
        if matches!(self.ast.node(ty), Node::NamedType(_)) {
            Ok(ty)
        } else {
            self.fail_at(start, "expected a class name")
        }
    }

    fn header_types(&mut self) -> Result<NodeList> {
        let mark = self.mark();
        loop {
            let ty = self.header_type()?;
            self.stack.push(ty);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        Ok(self.finish_list(mark))
    }

    fn with_clause(&mut self) -> Result<Option<NodeId>> {
        let Some(with_keyword) = self.eat(TokenKind::KwWith) else {
            return Ok(None);
        };
        let mark = self.mark();
        loop {
            let start = self.cursor;
            let ty = self.type_or_void()?;
            let ty = self.check_header_type(start, ty)?;
            self.stack.push(ty);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        let mixin_types = self.finish_list(mark);
        Ok(Some(self.add(WithClause {
            with_keyword,
            mixin_types,
        })))
    }

    fn implements_clause(&mut self) -> Result<Option<NodeId>> {
        let Some(implements_keyword) = self.eat(TokenKind::KwImplements) else {
            return Ok(None);
        };
        let interfaces = self.header_types()?;
        Ok(Some(self.add(ImplementsClause {
            implements_keyword,
            interfaces,
        })))
    }

    fn native_clause(&mut self) -> Result<Option<NodeId>> {
        let Some(native_keyword) = self.eat(TokenKind::KwNative) else {
            return Ok(None);
        };
        let name = if self.at(TokenKind::String) {
            Some(self.strings()?)
        } else {
            None
        };
        Ok(Some(self.add(NativeClause {
            native_keyword,
            name,
        })))
    }

    fn name_part(
        &mut self,
        const_keyword: Option<TokenId>,
        type_name: TokenId,
        type_parameters: Option<NodeId>,
        extension_type: bool,
    ) -> Result<NodeId> {
        if !matches!(self.kind(), TokenKind::OpenParen | TokenKind::Period) {
            if let Some(token) = const_keyword {
                return self.refuse_modifier(token);
            }
            return Ok(self.add(NameWithTypeParameters {
                type_name,
                type_parameters,
            }));
        }
        if !extension_type {
            self.require(
                self.features.primary_constructors,
                self.cursor,
                "primary-constructors",
            )?;
        }
        let constructor_name = match self.eat(TokenKind::Period) {
            Some(period) => {
                let name = self.member_name_or_new()?;
                Some(self.add(PrimaryConstructorName { period, name }))
            }
            None => None,
        };
        let formal_parameters = self.formal_parameters(ParameterOwner::Primary)?;
        Ok(self.add(PrimaryConstructorDeclaration {
            const_keyword,
            type_name,
            type_parameters,
            constructor_name,
            formal_parameters,
        }))
    }

    fn empty_body(&mut self) -> Result<Option<TokenId>> {
        if !self.at(TokenKind::Semicolon) {
            return Ok(None);
        }
        self.require(
            self.features.primary_constructors,
            self.cursor,
            "primary-constructors",
        )?;
        Ok(Some(self.bump()))
    }

    fn class_body(&mut self, owner: Owner) -> Result<NodeId> {
        if let Some(semicolon) = self.empty_body()? {
            return Ok(self.add(EmptyClassBody { semicolon }));
        }
        let left_bracket = self.expect(TokenKind::OpenBrace)?;
        let members = self.members(owner)?;
        let right_bracket = self.bump();
        Ok(self.add(BlockClassBody {
            left_bracket,
            members,
            right_bracket,
        }))
    }

    fn mixin(&mut self, start: &DeclarationStart, base_keyword: Option<TokenId>) -> Result<NodeId> {
        if let Some(base) = base_keyword {
            self.require(self.features.class_modifiers, base, "class-modifiers")?;
        }
        let name = self.class_name()?;
        let type_parameters = self.type_parameters(true)?;
        let augment_keyword = start.modifiers.get(TokenKind::KwAugment);
        let on_clause = match self.eat(TokenKind::KwOn) {
            Some(on_keyword) => {
                if augment_keyword.is_some() {
                    return self
                        .fail_at(on_keyword, "a mixin augmentation can't have 'on' clauses");
                }
                let superclass_constraints = self.header_types()?;
                Some(self.add(MixinOnClause {
                    on_keyword,
                    superclass_constraints,
                }))
            }
            None => None,
        };
        let implements_clause = self.implements_clause()?;
        let body = self.class_body(Owner::mixin(name))?;
        Ok(self.add(MixinDeclaration {
            metadata: start.metadata,
            augment_keyword,
            base_keyword,
            mixin_keyword: start.keyword,
            name,
            type_parameters,
            on_clause,
            implements_clause,
            body,
        }))
    }

    fn enumeration(&mut self, start: &DeclarationStart) -> Result<NodeId> {
        let const_keyword = self.eat(TokenKind::KwConst);
        let name = self.enum_name()?;
        let type_parameters = self.type_parameters(true)?;
        let enhanced = type_parameters.is_some();
        let name_part = self.name_part(const_keyword, name, type_parameters, false)?;
        let with_clause = self.with_clause()?;
        let implements_clause = self.implements_clause()?;
        if enhanced || with_clause.is_some() || implements_clause.is_some() {
            self.require(self.features.enhanced_enums, name, "enhanced-enums")?;
        }
        let body = self.enum_body(name)?;
        Ok(self.add(EnumDeclaration {
            metadata: start.metadata,
            augment_keyword: start.modifiers.get(TokenKind::KwAugment),
            enum_keyword: start.keyword,
            name_part,
            with_clause,
            implements_clause,
            body,
        }))
    }

    fn enum_body(&mut self, name: TokenId) -> Result<NodeId> {
        if let Some(semicolon) = self.empty_body()? {
            return Ok(self.add(EmptyEnumBody { semicolon }));
        }
        let left_bracket = self.expect(TokenKind::OpenBrace)?;
        let mark = self.mark();
        while !matches!(self.kind(), TokenKind::CloseBrace | TokenKind::Semicolon) {
            let constant = self.enum_constant()?;
            self.stack.push(constant);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        let constants = self.finish_list(mark);
        let semicolon = self.eat(TokenKind::Semicolon);
        let members = match semicolon {
            Some(semicolon) => {
                self.require(self.features.enhanced_enums, semicolon, "enhanced-enums")?;
                self.members(Owner::class_like(name))?
            }
            None => NodeList::default(),
        };
        let right_bracket = self.expect(TokenKind::CloseBrace)?;
        Ok(self.add(BlockEnumBody {
            left_bracket,
            constants,
            semicolon,
            members,
            right_bracket,
        }))
    }

    fn enum_constant(&mut self) -> Result<NodeId> {
        let metadata = self.metadata()?;
        let augment_keyword = self.eat(TokenKind::KwAugment);
        let name = self.declared_name()?;
        let type_arguments = self.type_arguments()?;
        let constructor_selector = match self.eat(TokenKind::Period) {
            Some(period) => {
                let name = self.constructor_name()?;
                Some(self.add(ConstructorSelector { period, name }))
            }
            None => None,
        };
        let invoked = type_arguments.is_some() || constructor_selector.is_some();
        let arguments = if invoked || self.at(TokenKind::OpenParen) {
            self.require(self.features.enhanced_enums, self.cursor, "enhanced-enums")?;
            let argument_list = self.arguments()?;
            Some(self.add(EnumConstantArguments {
                type_arguments,
                constructor_selector,
                argument_list,
            }))
        } else {
            None
        };
        Ok(self.add(EnumConstantDeclaration {
            metadata,
            augment_keyword,
            name,
            arguments,
        }))
    }

    fn extension(&mut self, start: &DeclarationStart) -> Result<NodeId> {
        if self.at(TokenKind::Identifier) && self.lexeme(self.cursor) == "type" {
            return self.extension_type(start);
        }
        let augment_keyword = start.modifiers.get(TokenKind::KwAugment);
        let name = if self.is_identifier() && !self.at(TokenKind::KwOn) {
            Some(self.bump())
        } else {
            None
        };
        if let (Some(augment), None) = (augment_keyword, name) {
            return self.fail_at(augment, "an extension augmentation must have a name");
        }
        let type_parameters = self.type_parameters(false)?;
        let on_clause = if augment_keyword.is_some() {
            if self.at(TokenKind::KwOn) {
                return self.fail("an extension augmentation can't have an 'on' clause");
            }
            None
        } else {
            let on_keyword = self.expect(TokenKind::KwOn)?;
            let extended_type = self.type_or_void()?;
            Some(self.add(ExtensionOnClause {
                on_keyword,
                extended_type,
            }))
        };
        let body = self.class_body(Owner::extension(name))?;
        Ok(self.add(ExtensionDeclaration {
            metadata: start.metadata,
            augment_keyword,
            extension_keyword: start.keyword,
            type_keyword: None,
            name,
            type_parameters,
            on_clause,
            body,
        }))
    }

    fn extension_type(&mut self, start: &DeclarationStart) -> Result<NodeId> {
        let type_keyword = self.bump();
        self.require(self.features.inline_class, type_keyword, "inline-class")?;
        let const_keyword = self.eat(TokenKind::KwConst);
        let name = self.declared_name()?;
        let type_parameters = self.type_parameters(true)?;
        let augment_keyword = start.modifiers.get(TokenKind::KwAugment);
        let has_constructor = matches!(self.kind(), TokenKind::OpenParen | TokenKind::Period);
        match (augment_keyword, has_constructor) {
            (None, false) => {
                return self.fail("an extension type declaration must have a primary constructor");
            }
            (Some(_), true) => {
                return self
                    .fail("an extension type augmentation can't have a primary constructor");
            }
            _ => {}
        }
        let name_part = self.name_part(const_keyword, name, type_parameters, true)?;
        let implements_clause = self.implements_clause()?;
        let body = self.class_body(Owner::extension_type(name))?;
        Ok(self.add(ExtensionTypeDeclaration {
            metadata: start.metadata,
            augment_keyword,
            extension_keyword: start.keyword,
            type_keyword,
            name_part,
            implements_clause,
            body,
        }))
    }

    fn typedef(&mut self, start: &DeclarationStart) -> Result<NodeId> {
        let shape = self.type_here(false);
        let after_name = self.past(self.here());
        let assigned = self.kind_at(self.past_type_parameters(after_name)) == TokenKind::Eq;
        if shape.is_missing() && assigned {
            return self.type_alias(start);
        }
        let return_type = self.optional_type(&shape)?;
        let name = self.typedef_name()?;
        let type_parameters = self.type_parameters(false)?;
        let parameters = self.formal_parameters(ParameterOwner::Typedef)?;
        let semicolon = self.semicolon()?;
        Ok(self.add(FunctionTypeAlias {
            metadata: start.metadata,
            augment_keyword: None,
            typedef_keyword: start.keyword,
            return_type,
            name,
            type_parameters,
            parameters,
            semicolon,
        }))
    }

    fn type_alias(&mut self, start: &DeclarationStart) -> Result<NodeId> {
        let name = self.typedef_name()?;
        let type_parameters = self.type_parameters(false)?;
        let equals = self.expect(TokenKind::Eq)?;
        let ty = self.type_or_void()?;
        if !matches!(self.ast.node(ty), Node::GenericFunctionType(_)) {
            self.require(
                self.features.nonfunction_type_aliases,
                equals,
                "nonfunction-type-aliases",
            )?;
        }
        let semicolon = self.semicolon()?;
        Ok(self.add(GenericTypeAlias {
            metadata: start.metadata,
            augment_keyword: None,
            typedef_keyword: start.keyword,
            name,
            type_parameters,
            equals,
            ty,
            semicolon,
        }))
    }
}
