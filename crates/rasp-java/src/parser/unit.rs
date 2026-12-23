use super::tag::Tag;
use super::{Parse, Parser};
use crate::ast::{Class, ClassKind, Data, Id};
use crate::token::Keyword;

impl Parser<'_, '_> {
    pub(super) fn compilation_unit(&mut self) -> Parse<Id> {
        let package = self.package()?;
        let imports = self.imports()?;
        let mut types = Vec::new();
        if self.at == 0 && self.tag() == Tag::Semicolon {
            self.first_doc = Some(self.doc_before(0));
        }
        let mut members = false;
        let mut module = None;
        while self.tag() != Tag::Eof {
            let start = self.start();
            if self.eat(Tag::Semicolon) {
                types.push(self.node(start, Data::EmptyStatement));
                continue;
            }
            let at = self.at;
            let modifiers = self.modifiers()?;
            if self.tag() == Tag::Identifier && !types.is_empty() && self.only_semicolons(&types) {
                return self.fail("extraneous semicolon");
            }
            if self.starts_class() {
                types.push(self.class_declaration(modifiers, Some(at))?);
                continue;
            }
            if types.is_empty() && self.starts_module() {
                let annotations = self.module_annotations(modifiers)?;
                module = Some(self.module(annotations, at)?);
                break;
            }
            if self.tag() == Tag::LeftBrace || package.is_some() {
                let message = format!(
                    "expected a class, interface, enum or record, found {}",
                    self.found()
                );
                return self.fail(&message);
            }
            members = true;
            self.top_level_member(modifiers, at, &mut types)?;
        }
        if members {
            types = vec![self.implicit_class(types)];
        } else if self.only_semicolons(&types) {
            types.clear();
        }
        Ok(self.node(
            0,
            Data::CompilationUnit {
                package,
                imports,
                types,
                module,
            },
        ))
    }

    fn package(&mut self) -> Parse<Option<Id>> {
        let after = self.skip_annotations(self.at).unwrap_or(self.at);
        if self.tag_at(after) != Tag::Key(Keyword::Package) {
            return Ok(None);
        }
        let start = self.start();
        let doc = self.doc_before(self.at);
        let annotations = self.annotations(false)?;
        self.advance();
        let name = self.qualified_name()?;
        self.expect(Tag::Semicolon)?;
        Ok(Some(self.node(
            start,
            Data::Package {
                annotations,
                name,
                doc,
            },
        )))
    }

    fn imports(&mut self) -> Parse<Vec<Id>> {
        let mut imports = Vec::new();
        loop {
            let mut at = self.at;
            while self.tag_at(at) == Tag::Semicolon {
                at += 1;
            }
            if self.tag_at(at) != Tag::Key(Keyword::Import) {
                return Ok(imports);
            }
            if at != self.at && !self.is_lenient {
                return self.fail("extraneous semicolon");
            }
            while self.at < at {
                let start = self.start();
                self.advance();
                imports.push(self.node(start, Data::EmptyStatement));
            }
            imports.push(self.import()?);
        }
    }

    fn import(&mut self) -> Parse<Id> {
        let start = self.start();
        self.advance();
        let is_module = self.word("module") && self.peek(1) == Tag::Identifier;
        if is_module {
            self.advance();
            let name = self.qualified_name()?;
            self.expect(Tag::Semicolon)?;
            return Ok(self.node(
                start,
                Data::Import {
                    is_static: false,
                    is_module,
                    name,
                },
            ));
        }
        let is_static = self.eat(Tag::Key(Keyword::Static));
        let mut name = self.ident()?;
        loop {
            self.expect(Tag::Dot)?;
            if self.tag() == Tag::Binary(crate::ast::BinaryOp::Multiply) {
                let star = self.text();
                self.advance();
                let start = self.start_of(name);
                name = self.node(
                    start,
                    Data::MemberSelect {
                        expr: name,
                        name: star,
                    },
                );
                break;
            }
            name = self.select_name(name)?;
            if self.tag() != Tag::Dot {
                break;
            }
        }
        self.expect(Tag::Semicolon)?;
        Ok(self.node(
            start,
            Data::Import {
                is_static,
                is_module,
                name,
            },
        ))
    }

    fn starts_module(&self) -> bool {
        self.tag() == Tag::Identifier && matches!(self.text(), "open" | "module")
    }

    fn only_semicolons(&self, types: &[Id]) -> bool {
        types
            .iter()
            .all(|&id| matches!(self.ast[id].data, Data::EmptyStatement))
    }

    fn module_annotations(&mut self, modifiers: Id) -> Parse<Vec<Id>> {
        match &mut self.ast[modifiers].data {
            Data::Modifiers { flags, annotations } if flags.is_empty() => {
                Ok(std::mem::take(annotations))
            }
            _ => self.fail("modifiers are not allowed on modules"),
        }
    }

    fn implicit_class(&mut self, types: Vec<Id>) -> Id {
        let members: Vec<Id> = types
            .into_iter()
            .filter(|&id| !matches!(self.ast[id].data, Data::EmptyStatement))
            .collect();
        let start = members.first().map_or(0, |&id| self.start_of(id));
        let modifiers = self.ast.push(
            start,
            start,
            Data::Modifiers {
                flags: crate::ast::Flags::default(),
                annotations: Vec::new(),
            },
        );
        self.node(
            start,
            Data::Class(Box::new(Class {
                kind: ClassKind::Implicit,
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
        )
    }
}
