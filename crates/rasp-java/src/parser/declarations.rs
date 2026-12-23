use super::tag::Tag;
use super::{Parse, Parser};
use crate::ast::{Class, ClassKind, Data, Flags, Id, Method, Variable};
use crate::token::Keyword;

const fn modifier_flag(keyword: Keyword) -> Option<Flags> {
    Some(match keyword {
        Keyword::Public => Flags::PUBLIC,
        Keyword::Protected => Flags::PROTECTED,
        Keyword::Private => Flags::PRIVATE,
        Keyword::Abstract => Flags::ABSTRACT,
        Keyword::Default => Flags::DEFAULT,
        Keyword::Static => Flags::STATIC,
        Keyword::Final => Flags::FINAL,
        Keyword::Transient => Flags::TRANSIENT,
        Keyword::Volatile => Flags::VOLATILE,
        Keyword::Synchronized => Flags::SYNCHRONIZED,
        Keyword::Native => Flags::NATIVE,
        Keyword::Strictfp => Flags::STRICTFP,
        _ => return None,
    })
}

#[derive(Clone, Copy)]
struct Owner<'s> {
    kind: ClassKind,
    name: &'s str,
}

struct Header<'s> {
    start: u32,
    modifiers: Id,
    doc: Option<u32>,
    name: &'s str,
    type_params: Vec<Id>,
}

impl<'s> Parser<'s, '_> {
    pub(super) fn empty_modifiers(&mut self) -> Id {
        let start = self.start();
        let data = Data::Modifiers {
            flags: Flags::default(),
            annotations: Vec::new(),
        };
        self.ast.push(start, start, data)
    }

    pub(super) fn starts_non_sealed(&self, at: usize) -> bool {
        self.word_at(at, "non")
            && self.word_at(at + 2, "sealed")
            && self.tok(at).end + 1 == self.tok(at + 2).start
            && self
                .source
                .get(self.tok(at).end as usize..)
                .is_some_and(|rest| rest.starts_with('-'))
    }

    fn sealed_modifier(&self) -> Option<(Flags, usize)> {
        let (flag, length) = if self.word("sealed") {
            (Flags::SEALED, 1)
        } else if self.starts_non_sealed(self.at) {
            (Flags::NON_SEALED, 3)
        } else {
            return None;
        };
        let next = self.at + length;
        let modifies = match self.tag_at(next) {
            Tag::Key(Keyword::Class | Keyword::Interface | Keyword::Enum) => true,
            Tag::At => length == 3 || self.tag_at(next + 1) != Tag::Key(Keyword::Interface),
            Tag::Key(keyword) => matches!(
                keyword,
                Keyword::Public
                    | Keyword::Protected
                    | Keyword::Private
                    | Keyword::Static
                    | Keyword::Abstract
                    | Keyword::Final
                    | Keyword::Strictfp
            ),
            Tag::Identifier => self.word_at(next, "sealed") || self.starts_non_sealed(next),
            _ => false,
        };
        modifies.then_some((flag, length))
    }

    pub(super) fn modifiers(&mut self) -> Parse<Id> {
        let start = self.start();
        let mut flags = Flags::default();
        let mut annotations = Vec::new();
        let before = self.at;
        loop {
            let (flag, length) = match self.tag() {
                Tag::At if self.peek(1) != Tag::Key(Keyword::Interface) => {
                    annotations.push(self.annotation(false)?);
                    continue;
                }
                Tag::Key(keyword) => match modifier_flag(keyword) {
                    Some(flag) => (flag, 1),
                    None => break,
                },
                Tag::Identifier => match self.sealed_modifier() {
                    Some(modifier) => modifier,
                    None => break,
                },
                _ => break,
            };
            if flags.contains(flag) {
                return self.fail("repeated modifier");
            }
            flags = flags.with(flag);
            for _ in 0..length {
                self.advance();
            }
        }
        let end = if self.at == before {
            start
        } else {
            self.previous_end
        };
        Ok(self
            .ast
            .push(start, end, Data::Modifiers { flags, annotations }))
    }

    pub(super) fn modifiers_are_empty(&self, modifiers: Id) -> bool {
        self.ast[modifiers].start == self.ast[modifiers].end
    }

    fn flags_of(&self, modifiers: Id) -> Flags {
        match self.ast[modifiers].data {
            Data::Modifiers { flags, .. } => flags,
            _ => Flags::default(),
        }
    }

    pub(super) fn require_only_final(&mut self, modifiers: Id) -> Parse<()> {
        if Flags::FINAL.contains(self.flags_of(modifiers)) {
            return Ok(());
        }
        self.fail_at(
            self.start_of(modifiers),
            "this modifier is not allowed here",
        )
    }

    pub(super) fn annotation(&mut self, type_annotation: bool) -> Parse<Id> {
        self.nested(|parser| {
            let start = parser.start();
            parser.expect(Tag::At)?;
            let ty = parser.qualified_name()?;
            let mut args = Vec::new();
            if parser.eat(Tag::LeftParen) && !parser.eat(Tag::RightParen) {
                loop {
                    args.push(parser.annotation_argument()?);
                    if !parser.eat(Tag::Comma) {
                        break;
                    }
                }
                parser.expect(Tag::RightParen)?;
            }
            Ok(parser.node(
                start,
                Data::Annotation {
                    ty,
                    args,
                    type_annotation,
                },
            ))
        })
    }

    fn annotation_argument(&mut self) -> Parse<Id> {
        if self.tag() != Tag::Identifier || self.peek(1) != Tag::Assign {
            return self.annotation_value();
        }
        let start = self.start();
        let target = self.ident()?;
        self.advance();
        let value = self.annotation_value()?;
        Ok(self.node(start, Data::Assignment { target, value }))
    }

    fn annotation_value(&mut self) -> Parse<Id> {
        match self.tag() {
            Tag::At => self.annotation(false),
            Tag::LeftBrace => {
                let start = self.start();
                let initializers = self.braced(Self::annotation_value)?;
                Ok(self.node(
                    start,
                    Data::NewArray {
                        ty: None,
                        dimensions: Vec::new(),
                        annotations: Vec::new(),
                        dim_annotations: Vec::new(),
                        initializers: Some(initializers),
                    },
                ))
            }
            _ => self.nested(Self::conditional),
        }
    }

    pub(super) fn starts_record(&self, at: usize) -> bool {
        self.word_at(at, "record") && self.tag_at(at + 1) == Tag::Identifier
    }

    pub(super) fn starts_class(&self) -> bool {
        match self.tag() {
            Tag::Key(Keyword::Class | Keyword::Interface | Keyword::Enum) => true,
            Tag::At => self.peek(1) == Tag::Key(Keyword::Interface),
            Tag::Identifier => self.starts_record(self.at),
            _ => false,
        }
    }

    fn declaration_start(&self, modifiers: Id) -> u32 {
        if self.modifiers_are_empty(modifiers) {
            self.start()
        } else {
            self.start_of(modifiers)
        }
    }

    pub(super) fn class_declaration(&mut self, modifiers: Id, first: Option<usize>) -> Parse<Id> {
        let start = self.declaration_start(modifiers);
        let first = first.unwrap_or_else(|| self.toks.partition_point(|tok| tok.start < start));
        let doc = self
            .first_doc
            .take()
            .unwrap_or_else(|| self.doc_before(first));
        let kind = match self.tag() {
            Tag::Key(Keyword::Class) => ClassKind::Class,
            Tag::Key(Keyword::Interface) => ClassKind::Interface,
            Tag::Key(Keyword::Enum) => ClassKind::Enum,
            Tag::At => {
                self.advance();
                if self.ast[modifiers].end > start {
                    self.extend(modifiers);
                }
                ClassKind::Annotation
            }
            _ => ClassKind::Record,
        };
        self.advance();
        let name = self.type_name()?;
        if kind == ClassKind::Enum && self.tag() == Tag::LESS {
            return self.fail("enums cannot have type parameters");
        }
        let type_params = self.type_parameters()?;
        let record_components = if kind == ClassKind::Record {
            self.record_components()?
        } else {
            Vec::new()
        };
        let mut class = Class {
            kind,
            modifiers,
            name,
            type_params,
            extends: None,
            implements: Vec::new(),
            permits: Vec::new(),
            record_components,
            members: Vec::new(),
            doc,
        };
        self.supertypes(&mut class)?;
        class.members = self.nested(|parser| parser.class_body(Owner { kind, name }))?;
        Ok(self.node(start, Data::Class(Box::new(class))))
    }

    fn supertypes(&mut self, class: &mut Class<'s>) -> Parse<()> {
        let interface = matches!(class.kind, ClassKind::Interface | ClassKind::Annotation);
        if interface {
            if self.eat(Tag::Key(Keyword::Extends)) {
                class.implements = self.type_list()?;
            }
        } else {
            if class.kind == ClassKind::Class && self.eat(Tag::Key(Keyword::Extends)) {
                class.extends = Some(self.parse_type()?);
            }
            if self.eat(Tag::Key(Keyword::Implements)) {
                class.implements = self.type_list()?;
            }
        }
        if (interface || class.kind == ClassKind::Class) && self.word("permits") {
            if !self.flags_of(class.modifiers).contains(Flags::SEALED) {
                return self.fail("'permits' is only allowed on sealed classes");
            }
            self.advance();
            class.permits = self.type_list()?;
        }
        Ok(())
    }

    fn record_components(&mut self) -> Parse<Vec<Id>> {
        self.expect(Tag::LeftParen)?;
        let mut components = Vec::new();
        if self.eat(Tag::RightParen) {
            return Ok(components);
        }
        loop {
            let start = self.start();
            let modifiers = self.modifiers()?;
            if !self.flags_of(modifiers).is_empty() {
                return self.fail_at(start, "record components cannot have modifiers");
            }
            let ty = self.parse_type()?;
            let (ty, varargs) = self.varargs(ty)?;
            let name = self.identifier()?;
            if self.starts_dimension() {
                return self.fail("record components cannot use C-style array brackets");
            }
            components.push(self.plain_variable(start, modifiers, name, ty));
            if !self.eat(Tag::Comma) {
                break;
            }
            if varargs {
                return self.fail_at(start, "the variable arity parameter must be last");
            }
        }
        self.expect(Tag::RightParen)?;
        Ok(components)
    }

    fn plain_variable(&mut self, start: u32, modifiers: Id, name: &'s str, ty: Id) -> Id {
        self.node(
            start,
            Data::Variable(Box::new(Variable {
                modifiers,
                name,
                ty: Some(ty),
                is_var: false,
                receiver_name: None,
                init: None,
                enum_constant: false,
                doc: None,
            })),
        )
    }

    fn varargs(&mut self, ty: Id) -> Parse<(Id, bool)> {
        let annotations = match self.tag() {
            Tag::At => self.annotations(true)?,
            _ => Vec::new(),
        };
        if self.tag() != Tag::Ellipsis {
            if annotations.is_empty() {
                return Ok((ty, false));
            }
            let message = format!("expected '...', found {}", self.found());
            return self.fail(&message);
        }
        let annotations_end = (!annotations.is_empty()).then_some(self.previous_end);
        self.advance();
        let ellipsis_end = self.previous_end;
        let innermost = self.innermost_array(ty, annotations_end);
        let Some(array) = innermost else {
            if let Some(end) = annotations_end {
                self.ast[ty].end = end;
            }
            return Ok((self.wrap_dimensions(ty, vec![annotations]), true));
        };
        if let Data::ArrayType { element } = self.ast[array].data {
            let element = self.wrap_dimensions(element, vec![annotations]);
            self.ast[array].data = Data::ArrayType { element };
        }
        self.ast[ty].end = ellipsis_end;
        Ok((ty, true))
    }

    fn innermost_array(&mut self, ty: Id, end: Option<u32>) -> Option<Id> {
        let mut innermost = None;
        let mut current = ty;
        loop {
            let inner = match self.ast[current].data {
                Data::ArrayType { element } => {
                    innermost = Some(current);
                    element
                }
                Data::AnnotatedType { ty, .. }
                    if matches!(self.ast[ty].data, Data::ArrayType { .. }) =>
                {
                    ty
                }
                _ => return innermost,
            };
            if let Some(end) = end {
                self.ast[current].end = end;
            }
            current = inner;
        }
    }

    pub(super) fn anonymous_body(&mut self) -> Parse<Id> {
        let start = self.start();
        self.unnamed_class(start, ClassKind::Class)
    }

    fn unnamed_class(&mut self, start: u32, kind: ClassKind) -> Parse<Id> {
        let modifiers = self.empty_modifiers();
        let owner = Owner { kind, name: "" };
        let body = |parser: &mut Self| {
            parser.expect(Tag::LeftBrace)?;
            parser.members(Owner {
                kind: ClassKind::Class,
                ..owner
            })
        };
        let members = self.with_lambdas_refused(false, |parser| parser.nested(body))?;
        Ok(self.node(
            start,
            Data::Class(Box::new(Class {
                kind,
                modifiers,
                name: "",
                type_params: Vec::new(),
                extends: None,
                implements: Vec::new(),
                permits: Vec::new(),
                record_components: Vec::new(),
                members,
                doc: None,
            })),
        ))
    }

    fn class_body(&mut self, owner: Owner<'s>) -> Parse<Vec<Id>> {
        self.expect(Tag::LeftBrace)?;
        if owner.kind != ClassKind::Enum {
            return self.members(owner);
        }
        let mut constants = Vec::new();
        self.enum_constants(owner.name, &mut constants)?;
        if self.eat(Tag::Semicolon) {
            constants.extend(self.members(owner)?);
            return Ok(constants);
        }
        self.expect(Tag::RightBrace)?;
        Ok(constants)
    }

    fn enum_constants(&mut self, name: &'s str, constants: &mut Vec<Id>) -> Parse<()> {
        if self.eat(Tag::Comma) {
            return Ok(());
        }
        while !matches!(self.tag(), Tag::RightBrace | Tag::Semicolon) {
            constants.push(self.enum_constant(name)?);
            if !self.eat(Tag::Comma) {
                break;
            }
        }
        if matches!(self.tag(), Tag::RightBrace | Tag::Semicolon) {
            return Ok(());
        }
        let message = format!("expected ',', '}}' or ';', found {}", self.found());
        self.fail(&message)
    }

    fn enum_constant(&mut self, enum_name: &'s str) -> Parse<Id> {
        let doc = self.doc_before(self.at);
        let start = self.start();
        let annotations = self.annotations(false)?;
        let modifiers = if annotations.is_empty() {
            self.empty_modifiers()
        } else {
            let flags = Flags::default();
            self.node(start, Data::Modifiers { flags, annotations })
        };
        let name_start = self.start();
        let name = self.identifier()?;
        let ty = self.node(name_start, Data::Identifier { name: enum_name });
        let creation_start = match self.tag() {
            Tag::LeftParen | Tag::LeftBrace => self.start(),
            _ => name_start,
        };
        let args = if self.tag() == Tag::LeftParen {
            self.arguments()?
        } else {
            Vec::new()
        };
        let body = if self.tag() == Tag::LeftBrace {
            Some(self.unnamed_class(name_start, ClassKind::Enum)?)
        } else {
            None
        };
        let creation_start = if args.is_empty() && body.is_none() {
            name_start
        } else {
            creation_start
        };
        let init = self.node(
            creation_start,
            Data::NewClass {
                enclosing: None,
                type_args: Vec::new(),
                ty,
                args,
                body,
            },
        );
        Ok(self.node(
            start,
            Data::Variable(Box::new(Variable {
                modifiers,
                name,
                ty: None,
                is_var: false,
                receiver_name: None,
                init: Some(init),
                enum_constant: true,
                doc,
            })),
        ))
    }

    fn members(&mut self, owner: Owner<'s>) -> Parse<Vec<Id>> {
        let mut members = Vec::new();
        while !self.eat(Tag::RightBrace) {
            if self.tag() == Tag::Eof {
                return self.fail("reached the end of the file while parsing");
            }
            if !self.eat(Tag::Semicolon) {
                self.member(owner, &mut members)?;
            }
        }
        Ok(members)
    }

    pub(super) fn top_level_member(
        &mut self,
        modifiers: Id,
        at: usize,
        members: &mut Vec<Id>,
    ) -> Parse<()> {
        let owner = Owner {
            kind: ClassKind::Implicit,
            name: "",
        };
        let declared = match self.skip_type(self.at) {
            Some(name) if self.tag_at(name) == Tag::Underscore => false,
            Some(name) if self.tag_at(name) == Tag::Identifier => matches!(
                self.tag_at(name + 1),
                Tag::LeftParen | Tag::Assign | Tag::Semicolon
            ),
            _ => true,
        };
        if !declared {
            return self.fail("expected a class, interface, enum or record");
        }
        self.member_after_modifiers(owner, modifiers, at, members)
    }

    fn member(&mut self, owner: Owner<'s>, members: &mut Vec<Id>) -> Parse<()> {
        let at = self.at;
        let modifiers = self.modifiers()?;
        if self.starts_class() {
            members.push(self.class_declaration(modifiers, Some(at))?);
            return Ok(());
        }
        if self.tag() == Tag::LeftBrace {
            members.push(self.initializer(owner, modifiers, at)?);
            return Ok(());
        }
        self.member_after_modifiers(owner, modifiers, at, members)
    }

    fn initializer(&mut self, owner: Owner<'s>, modifiers: Id, at: usize) -> Parse<Id> {
        let is_static = self.flags_of(modifiers) == Flags::STATIC;
        let modifiers_length = self.at - at;
        if modifiers_length > usize::from(is_static) {
            return self.fail("an initializer cannot have modifiers or annotations");
        }
        match owner.kind {
            ClassKind::Interface | ClassKind::Annotation => {
                return self.fail("initializers are not allowed in interfaces");
            }
            ClassKind::Record if !is_static => {
                return self.fail("instance initializers are not allowed in records");
            }
            _ => {}
        }
        let start = self.tok(at).start;
        self.nested(|parser| parser.block_from(start, is_static))
    }

    fn member_after_modifiers(
        &mut self,
        owner: Owner<'s>,
        modifiers: Id,
        at: usize,
        members: &mut Vec<Id>,
    ) -> Parse<()> {
        let start = self.tok(at).start;
        let doc = self
            .first_doc
            .take()
            .flatten()
            .or_else(|| self.doc_before(at));
        let type_params = self.type_parameters()?;
        let unnamed = self.tag() == Tag::Identifier;
        if !type_params.is_empty() {
            let mut late = self.annotations(false)?;
            if let Data::Modifiers { annotations, .. } = &mut self.ast[modifiers].data {
                annotations.append(&mut late);
            }
        }
        let header = |name, type_params| Header {
            start,
            modifiers,
            doc,
            name,
            type_params,
        };
        if unnamed && self.peek(1) == Tag::LeftParen {
            if matches!(owner.kind, ClassKind::Interface | ClassKind::Annotation) {
                return self.fail("a method needs a return type");
            }
            if owner.kind != ClassKind::Implicit {
                self.refuse_restricted(self.at)?;
            }
            if owner.kind == ClassKind::Enum && self.at == at && self.text() != owner.name {
                return self.fail("enum constants must come before the other members");
            }
            let name = self.identifier()?;
            members.push(self.method(header(name, type_params), None)?);
            return Ok(());
        }
        if unnamed
            && owner.kind == ClassKind::Record
            && type_params.is_empty()
            && self.peek(1) == Tag::LeftBrace
        {
            let name = self.type_name()?;
            members.push(self.compact_constructor(header(name, type_params))?);
            return Ok(());
        }
        let is_void = self.tag() == Tag::Key(Keyword::Void);
        let mut ty = self.parse_type()?;
        if self.tag() == Tag::Dot && !is_void {
            ty = self.type_rest(ty)?;
            ty = self.dimensions(ty)?;
        }
        if self.tag() == Tag::Identifier && self.peek(1) == Tag::LeftParen {
            let name = self.identifier()?;
            members.push(self.method(header(name, type_params), Some(ty))?);
            return Ok(());
        }
        if is_void || !type_params.is_empty() {
            _ = self.identifier()?;
            return self.expect(Tag::LeftParen);
        }
        if owner.kind == ClassKind::Record && !self.flags_of(modifiers).contains(Flags::STATIC) {
            return self.fail("records cannot declare instance fields");
        }
        self.fields(owner, ty, header("", type_params), members)
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the signature is shared with other callbacks"
    )]
    fn fields(
        &mut self,
        owner: Owner<'s>,
        ty: Id,
        header: Header<'s>,
        members: &mut Vec<Id>,
    ) -> Parse<()> {
        let constant = matches!(owner.kind, ClassKind::Interface | ClassKind::Annotation);
        loop {
            let name = self.identifier()?;
            let field = self.declarator(header.start, header.modifiers, name, Some(ty))?;
            if let Data::Variable(variable) = &mut self.ast[field].data {
                variable.doc = header.doc;
                if constant && variable.init.is_none() {
                    let message = format!("expected '=', found {}", self.found());
                    return self.fail(&message);
                }
            }
            members.push(field);
            let more = self.eat(Tag::Comma);
            if !more {
                self.expect(Tag::Semicolon)?;
            }
            self.extend(field);
            if !more {
                return Ok(());
            }
        }
    }

    fn declarator(
        &mut self,
        start: u32,
        modifiers: Id,
        name: &'s str,
        ty: Option<Id>,
    ) -> Parse<Id> {
        let ty = match ty {
            Some(ty) => Some(self.dimensions(ty)?),
            None => None,
        };
        let init = if self.eat(Tag::Assign) {
            Some(self.variable_initializer()?)
        } else {
            None
        };
        Ok(self.node(
            start,
            Data::Variable(Box::new(Variable {
                modifiers,
                name,
                ty,
                is_var: ty.is_none(),
                receiver_name: None,
                init,
                enum_constant: false,
                doc: None,
            })),
        ))
    }

    fn compact_constructor(&mut self, header: Header<'s>) -> Parse<Id> {
        let body = self.nested(Self::block)?;
        Ok(self.node(
            header.start,
            Data::Method(Box::new(Method {
                modifiers: header.modifiers,
                name: header.name,
                constructor: true,
                compact: true,
                type_params: header.type_params,
                return_type: None,
                receiver: None,
                params: Vec::new(),
                throws: Vec::new(),
                body: Some(body),
                default_value: None,
                doc: header.doc,
            })),
        ))
    }

    fn method(&mut self, header: Header<'s>, return_type: Option<Id>) -> Parse<Id> {
        let (receiver, params) = self.parameters()?;
        let is_void = return_type.is_some_and(
            |ty| matches!(self.ast[ty].data, Data::PrimitiveType { name } if name == "void"),
        );
        let return_type = match return_type {
            Some(ty) if !is_void => Some(self.dimensions(ty)?),
            other => other,
        };
        let throws = if self.eat(Tag::Key(Keyword::Throws)) {
            self.thrown()?
        } else {
            Vec::new()
        };
        let mut body = None;
        let mut default_value = None;
        if self.tag() == Tag::LeftBrace {
            body = Some(self.nested(Self::block)?);
        } else {
            if self.eat(Tag::Key(Keyword::Default)) {
                default_value = Some(self.annotation_value()?);
            }
            if !self.eat(Tag::Semicolon) {
                let message = format!("expected '{{' or ';', found {}", self.found());
                return self.fail(&message);
            }
        }
        Ok(self.node(
            header.start,
            Data::Method(Box::new(Method {
                modifiers: header.modifiers,
                name: header.name,
                constructor: return_type.is_none(),
                compact: false,
                type_params: header.type_params,
                return_type,
                receiver,
                params,
                throws,
                body,
                default_value,
                doc: header.doc,
            })),
        ))
    }

    fn thrown(&mut self) -> Parse<Vec<Id>> {
        let mut thrown = Vec::new();
        loop {
            let annotations = self.annotations(true)?;
            let name = self.ident()?;
            let mut ty = self.annotated(annotations, name);
            while self.eat(Tag::Dot) {
                let annotations = self.annotations(true)?;
                let selected = self.select_name(ty)?;
                ty = self.annotated(annotations, selected);
            }
            thrown.push(ty);
            if !self.eat(Tag::Comma) {
                return Ok(thrown);
            }
        }
    }

    fn parameters(&mut self) -> Parse<(Option<Id>, Vec<Id>)> {
        self.expect(Tag::LeftParen)?;
        let mut receiver = None;
        let mut params = Vec::new();
        if self.eat(Tag::RightParen) {
            return Ok((receiver, params));
        }
        loop {
            let start = self.start();
            let modifiers = self.modifiers()?;
            self.require_only_final(modifiers)?;
            let ty = self.parse_type()?;
            if self.starts_receiver() {
                if receiver.is_some() || !params.is_empty() {
                    return self.fail("'this' is only allowed as the first parameter");
                }
                receiver = Some(self.receiver(start, modifiers, ty)?);
            } else {
                let (ty, varargs) = self.varargs(ty)?;
                let name = self.identifier()?;
                params.push(self.parameter(start, modifiers, name, (ty, varargs))?);
                if varargs && self.tag() == Tag::Comma {
                    return self.fail_at(start, "the variable arity parameter must be last");
                }
            }
            if !self.eat(Tag::Comma) {
                break;
            }
        }
        self.expect(Tag::RightParen)?;
        Ok((receiver, params))
    }

    fn parameter(
        &mut self,
        start: u32,
        modifiers: Id,
        name: &'s str,
        (ty, varargs): (Id, bool),
    ) -> Parse<Id> {
        if varargs && self.starts_dimension() {
            return self.fail("a variable arity parameter cannot use C-style array brackets");
        }
        let ty = self.dimensions(ty)?;
        Ok(self.plain_variable(start, modifiers, name, ty))
    }

    fn starts_receiver(&self) -> bool {
        let mut at = self.at;
        while self.tag_at(at) == Tag::Identifier && self.tag_at(at + 1) == Tag::Dot {
            at += 2;
        }
        self.tag_at(at) == Tag::Key(Keyword::This)
    }

    fn receiver(&mut self, start: u32, modifiers: Id, ty: Id) -> Parse<Id> {
        let name_start = self.start();
        let mut path = None;
        while self.tag() == Tag::Identifier {
            path = Some(match path {
                Some(expr) => self.select_name(expr)?,
                None => self.ident()?,
            });
            self.expect(Tag::Dot)?;
        }
        let name = self.text();
        self.advance();
        let data = path.map_or(Data::Identifier { name }, |expr| Data::MemberSelect {
            expr,
            name,
        });
        let receiver_name = self.node(name_start, data);
        let variable = self.plain_variable(start, modifiers, name, ty);
        if let Data::Variable(variable) = &mut self.ast[variable].data {
            variable.receiver_name = Some(receiver_name);
        }
        Ok(variable)
    }

    pub(super) fn lambda_parameter(&mut self) -> Parse<Id> {
        let start = self.start();
        let modifiers = self.modifiers()?;
        self.require_only_final(modifiers)?;
        let var_start = self.start();
        let (ty, is_var) = self.variable_type()?;
        let Some(ty) = ty else {
            let start = var_start;
            let name = self.variable_name()?;
            if self.starts_dimension() {
                return self.fail("'var' is not allowed as an element type of an array");
            }
            return Ok(self.node(
                start,
                Data::Variable(Box::new(Variable {
                    modifiers,
                    name,
                    ty: None,
                    is_var,
                    receiver_name: None,
                    init: None,
                    enum_constant: false,
                    doc: None,
                })),
            ));
        };
        let (ty, varargs) = self.varargs(ty)?;
        let name = self.variable_name()?;
        if varargs && self.tag() == Tag::Comma {
            return self.fail_at(start, "the variable arity parameter must be last");
        }
        self.refuse_unnamed_array(name)?;
        self.parameter(start, modifiers, name, (ty, varargs))
    }

    fn refuse_unnamed_array(&mut self, name: &str) -> Parse<()> {
        if name == "_" && self.starts_dimension() {
            return self.fail("'_' cannot be declared as an array");
        }
        Ok(())
    }

    pub(super) fn variable_name(&mut self) -> Parse<&'s str> {
        if self.tag() == Tag::Underscore {
            let name = self.text();
            self.advance();
            return Ok(name);
        }
        self.identifier()
    }

    pub(super) fn variable_type(&mut self) -> Parse<(Option<Id>, bool)> {
        if self.word("var") && self.peek(1).is_name() {
            self.advance();
            return Ok((None, true));
        }
        Ok((Some(self.parse_type()?), false))
    }

    pub(super) fn variable_declarators(
        &mut self,
        modifiers: Id,
        variables: &mut Vec<Id>,
    ) -> Parse<()> {
        let start = self.declaration_start(modifiers);
        let (ty, is_var) = self.variable_type()?;
        let mut first = true;
        loop {
            let unnamed = self.tag() == Tag::Underscore;
            let name = self.variable_name()?;
            if (unnamed || is_var) && self.starts_dimension() {
                return self.fail("array brackets are not allowed here");
            }
            let variable = self.declarator(start, modifiers, name, ty)?;
            if unnamed && self.tag() != Tag::Colon && self.previous_end == self.name_end(variable) {
                return self.fail("an unnamed variable needs an initializer");
            }
            variables.push(variable);
            if is_var && !first {
                return self.fail_at(start, "'var' is not allowed in a compound declaration");
            }
            first = false;
            if !self.eat(Tag::Comma) {
                return Ok(());
            }
            self.extend(variable);
        }
    }

    fn name_end(&self, variable: Id) -> u32 {
        match &self.ast[variable].data {
            Data::Variable(v) if v.init.is_none() => self.previous_end,
            _ => 0,
        }
    }

    pub(super) fn resource_variable(&mut self, modifiers: Id) -> Parse<Id> {
        let start = self.declaration_start(modifiers);
        let (ty, is_var) = self.variable_type()?;
        let name = self.variable_name()?;
        let ty = match ty {
            Some(ty) => Some(self.dimensions(ty)?),
            None => None,
        };
        self.expect(Tag::Assign)?;
        let init = Some(self.variable_initializer()?);
        Ok(self.node(
            start,
            Data::Variable(Box::new(Variable {
                modifiers,
                name,
                ty,
                is_var,
                receiver_name: None,
                init,
                enum_constant: false,
                doc: None,
            })),
        ))
    }

    pub(super) fn catch_parameter(&mut self) -> Parse<Id> {
        let start = self.start();
        let modifiers = self.modifiers()?;
        self.require_only_final(modifiers)?;
        let first = self.parse_type()?;
        let ty = if self.tag() == Tag::OR {
            let mut alternatives = vec![first];
            while self.eat(Tag::OR) {
                alternatives.push(self.parse_type()?);
            }
            let start = self.start_of(first);
            self.node(start, Data::UnionType { alternatives })
        } else {
            first
        };
        let name = self.variable_name()?;
        self.refuse_unnamed_array(name)?;
        let ty = self.dimensions(ty)?;
        Ok(self.plain_variable(start, modifiers, name, ty))
    }
}
