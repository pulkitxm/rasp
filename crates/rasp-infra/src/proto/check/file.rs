/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::keyword::Keyword;
use super::super::noun::Noun;
use super::super::text::string_value;
use super::super::token::TokenKind;
use super::super::tree::{Decl, Expr, Import, Package, Syntax as SyntaxDecl};
use super::path::Limits;
use super::{Checker, Parent, Syntax};

impl<'f> Checker<'f> {
    pub(super) fn file(&mut self, decls: &'f [Decl]) {
        let mut seen = false;
        for (index, decl) in decls.iter().enumerate() {
            if let Decl::Syntax(syntax) = decl {
                self.syntax_decl(syntax, index == 0, seen);
                seen = true;
            }
        }
        let syntax_first = matches!(decls.first(), Some(Decl::Syntax(_)));
        let parent = Parent {
            noun: Noun::TopLevel,
            def: None,
        };
        let mut packaged = false;
        for (index, decl) in decls.iter().enumerate() {
            match decl {
                Decl::Syntax(_) => {}
                Decl::Package(package) if packaged => {
                    let what = Noun::Package;
                    self.error(package.span(self.tokens), format!("unexpected {what}"));
                }
                Decl::Package(package) => {
                    if index == 0 || (index == 1 && syntax_first) {
                        packaged = true;
                        self.package(package);
                    }
                }
                _ => self.decl(parent, decl),
            }
        }
    }

    fn syntax_decl(&mut self, decl: &SyntaxDecl, first: bool, seen: bool) {
        let edition = decl.is_edition(self.tokens);
        let what = if edition { Noun::Edition } else { Noun::Syntax };
        if seen || !first {
            self.error(decl.span(self.tokens), format!("unexpected {what}"));
            return;
        }
        if let Some(options) = &decl.options {
            self.has_options(what, options.span(self.tokens));
        }
        let Some(value) = &decl.value else { return };
        let span = value.span(self.tokens);
        let quoted = self.is_string(value);
        let name = match value {
            Expr::Literal(token) if quoted => self.string(*token),
            Expr::Literal(_) | Expr::Path(_) => self.tokens.slice(span).as_bytes().to_vec(),
            _ => {
                let got = Noun::of_expr(self.tokens, value);
                self.unexpected(span, got, what.within());
                return;
            }
        };
        let Some(syntax) = Syntax::from_name(&name) else {
            self.other(span, format!("unrecognized {what} value"));
            return;
        };
        let keyword = self.tokens.span(decl.keyword);
        if syntax.is_edition() && !edition {
            self.other(keyword, "editions must use the `edition` keyword");
        }
        if !syntax.is_edition() && edition {
            let literal = self.tokens.slice(span);
            self.other(keyword, format!("{literal} use the `syntax` keyword"));
        }
        if !quoted {
            let message = format!("the value of a {what} must be a string literal");
            self.error(span, message);
        }
        self.syntax = Some(syntax);
    }

    pub(super) fn is_string(&self, expr: &Expr) -> bool {
        matches!(expr, Expr::Literal(token) if self.tokens.kind(*token) == TokenKind::String)
    }

    pub(super) fn string(&self, token: super::TokenId) -> Vec<u8> {
        let (first, last) = self.tokens.ends(token);
        (first.0..=last.0)
            .map(super::TokenId)
            .filter(|token| self.tokens.kind(*token) == TokenKind::String)
            .flat_map(|token| string_value(self.tokens.text(token)))
            .collect()
    }

    fn package(&mut self, package: &Package) {
        if let Some(options) = &package.options {
            self.has_options(Noun::Package, options.span(self.tokens));
        }
        let Some(path) = package.path else {
            let message = format!("missing path in {}", Noun::Package);
            self.error(package.span(self.tokens), message);
            return;
        };
        let limits = Limits {
            max_bytes: 512,
            max_components: 101,
            ..Limits::default()
        };
        self.path(Noun::Package.within(), path, limits);
    }

    pub(super) fn import(&mut self, parent: Parent<'f>, import: &Import) {
        let span = import.span(self.tokens);
        if parent.noun != Noun::TopLevel {
            self.bad_nest(span, Noun::Import, parent.noun);
            return;
        }
        if let Some(options) = &import.options {
            self.has_options(Noun::Import, options.span(self.tokens));
        }
        let Some(path) = &import.path else {
            if import.semicolon.is_some() {
                self.error(span, "missing import path in import");
            }
            return;
        };
        if !self.is_string(path) {
            let got = Noun::of_expr(self.tokens, path);
            self.unexpected(path.span(self.tokens), got, Noun::Import.within());
            return;
        }
        let optional = self.import_modifiers(import);
        if !optional && self.import_option {
            self.other(span, "import after `import option`");
        }
    }

    fn import_modifiers(&mut self, import: &Import) -> bool {
        let mut modifiers = import.modifiers.iter();
        let Some(first) = modifiers.next() else {
            return false;
        };
        let span = self.tokens.span(*first);
        let syntax = self.syntax();
        let mut optional = false;
        match self.tokens.keyword(*first) {
            Some(Keyword::Public) => {}
            Some(Keyword::Weak) => {
                if syntax >= Syntax::Edition2024 {
                    let name = syntax.name();
                    self.other(span, format!("`import weak` is not supported in {name}"));
                }
            }
            Some(Keyword::Option) => {
                self.import_option = true;
                optional = true;
                if syntax < Syntax::Edition2024 {
                    let name = syntax.name();
                    self.other(span, format!("`import option` is not supported in {name}"));
                }
            }
            _ => self.unexpected_modifier(*first, Noun::Import.within()),
        }
        for modifier in modifiers {
            self.unexpected_modifier(*modifier, Noun::Import.within());
        }
        optional
    }
}
