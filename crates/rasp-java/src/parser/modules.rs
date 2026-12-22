use super::tag::Tag;
use super::{Parse, Parser};
use crate::ast::{Data, Id};
use crate::token::Keyword;

impl Parser<'_, '_> {
    pub fn module(&mut self, annotations: Vec<Id>, at: usize) -> Parse<Id> {
        let doc = self.doc_before(at);
        let open = self.eat_word("open");
        let start = if annotations.is_empty() {
            self.start()
        } else {
            self.tok(at).start
        };
        if !self.eat_word("module") {
            let message = format!("expected 'module', found {}", self.found());
            return self.fail(&message);
        }
        let name = self.qualified_name()?;
        self.expect(Tag::LeftBrace)?;
        let mut directives = Vec::new();
        while !self.eat(Tag::RightBrace) {
            directives.push(self.directive()?);
        }
        let module = self.node(
            start,
            Data::Module {
                annotations,
                open,
                name,
                directives,
                doc,
            },
        );
        self.expect(Tag::Eof)?;
        Ok(module)
    }

    fn directive(&mut self) -> Parse<Id> {
        let start = self.start();
        let keyword = if self.tag() == Tag::Identifier {
            self.text()
        } else {
            ""
        };
        if !matches!(
            keyword,
            "requires" | "exports" | "opens" | "uses" | "provides"
        ) {
            let message = format!("expected a module directive, found {}", self.found());
            return self.fail(&message);
        }
        self.advance();
        let data = match keyword {
            "requires" => {
                self.requires_modifiers()?;
                let name = self.qualified_name()?;
                Data::Requires { name }
            }
            "uses" => {
                let name = self.qualified_name()?;
                Data::Uses { name }
            }
            "provides" => {
                let name = self.qualified_name()?;
                if !self.eat_word("with") {
                    let message = format!("expected 'with', found {}", self.found());
                    return self.fail(&message);
                }
                let implementations = self.names()?;
                Data::Provides {
                    name,
                    implementations,
                }
            }
            _ => {
                let name = self.qualified_name()?;
                let targets = if self.eat_word("to") {
                    Some(self.names()?)
                } else {
                    None
                };
                if keyword == "exports" {
                    Data::Exports { name, targets }
                } else {
                    Data::Opens { name, targets }
                }
            }
        };
        self.expect(Tag::Semicolon)?;
        Ok(self.node(start, data))
    }

    fn requires_modifiers(&mut self) -> Parse<()> {
        let mut is_static = false;
        let mut transitive = false;
        loop {
            let seen = if self.tag() == Tag::Key(Keyword::Static) {
                &mut is_static
            } else if self.word("transitive") && !matches!(self.peek(1), Tag::Semicolon | Tag::Dot)
            {
                &mut transitive
            } else {
                return Ok(());
            };
            if std::mem::replace(seen, true) {
                return self.fail("repeated modifier");
            }
            self.advance();
        }
    }

    fn names(&mut self) -> Parse<Vec<Id>> {
        let mut names = vec![self.qualified_name()?];
        while self.eat(Tag::Comma) {
            names.push(self.qualified_name()?);
        }
        Ok(names)
    }
}
