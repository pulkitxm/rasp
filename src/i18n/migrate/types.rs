use oxc_ast::AstKind;
use oxc_ast::ast::{Program, Statement, TSSignature};
use oxc_semantic::{NodeId, SymbolId};
use oxc_span::{GetSpan as _, Span};

use super::Source;
use super::code::{Mover, is_next_intl};
use super::value::{plain, with_code};

pub(super) fn names_locale(sources: &[Source]) -> bool {
    sources.iter().any(|source| {
        source.text.contains("AppConfig")
            && with_code(&source.path, &source.text, |semantic, _| {
                semantic.nodes().iter().any(|node| {
                    matches!(node.kind(), AstKind::TSInterfaceDeclaration(each)
                        if each.id.name == "AppConfig" && each.body.body.iter().any(is_locale))
                })
            })
            .unwrap_or(false)
    })
}

fn is_locale(signature: &TSSignature<'_>) -> bool {
    matches!(signature, TSSignature::TSPropertySignature(each)
        if each.key.is_specific_static_name("Locale"))
}

impl<'a> Mover<'_, 'a> {
    pub(super) fn types(&mut self, program: &Program<'a>) {
        for statement in &program.body {
            match statement {
                Statement::TSExternalModuleDeclaration(module)
                    if is_next_intl(&plain(module.id.value)) =>
                {
                    self.moved.is_typed |= self.text_of(module.span).contains("Messages");
                    self.drop_statement(module.span);
                }
                Statement::TSInterfaceDeclaration(each) if each.id.name == "IntlMessages" => {
                    self.moved.is_typed = true;
                    self.drop_statement(each.span);
                }
                Statement::TSGlobalDeclaration(global) => {
                    let mut inside = global.body.body.iter();
                    let types = inside.clone().find(|each| {
                        matches!(each, Statement::TSInterfaceDeclaration(each) if each.id.name == "IntlMessages")
                    });
                    let Some(types) = types.map(GetSpan::span) else {
                        continue;
                    };
                    self.moved.is_typed = true;
                    let is_only = inside.all(|each| each.span() == types);
                    self.drop_statement(if is_only { global.span } else { types });
                }
                _ => {}
            }
        }
    }

    pub(super) fn written_types(&mut self) {
        let quote = self.quote();
        let modes = ["always", "as-needed", "never"].map(|mode| format!("{quote}{mode}{quote}"));
        let nodes = self.semantic.nodes();
        let parts: Vec<(Span, SymbolId)> = self
            .imports
            .iter()
            .flat_map(|import| &import.parts)
            .filter(|part| part.name == "LocalePrefixMode")
            .filter_map(|part| Some((part.span, part.symbol?)))
            .collect();
        for (part, symbol) in parts {
            let places: Vec<NodeId> = self
                .semantic
                .symbol_references(symbol)
                .map(|each| nodes.parent_id(each.node_id()))
                .collect();
            let is_plain = |id: &NodeId| {
                matches!(nodes.kind(*id), AstKind::TSTypeReference(_))
                    && matches!(
                        nodes.parent_kind(*id),
                        AstKind::TSTypeAnnotation(_) | AstKind::TSTypeAliasDeclaration(_)
                    )
            };
            if !places.iter().all(is_plain) {
                continue;
            }
            for place in places {
                self.replace(nodes.kind(place).span(), modes.join(" | "));
            }
            self.dropped.push(part);
        }
    }

    pub(super) fn plain_locale(&mut self) {
        if self.names_locale {
            return;
        }
        let parts: Vec<(Span, Option<SymbolId>)> = self
            .imports
            .iter()
            .filter(|import| import.package == "next-intl")
            .flat_map(|import| &import.parts)
            .filter(|part| part.name == "Locale")
            .map(|part| (part.span, part.symbol))
            .collect();
        for (part, symbol) in parts {
            self.dropped.push(part);
            let Some(symbol) = symbol else {
                continue;
            };
            if self.semantic.symbol_references(symbol).next().is_some() {
                let name = self.semantic.scoping().symbol_name(symbol).to_owned();
                self.texts.push(name);
            }
        }
        for node in self.semantic.nodes().iter() {
            if let AstKind::TSImportType(import) = node.kind()
                && plain(import.source.value) == "next-intl"
                && self.text_of(import.span).trim_end().ends_with(").Locale")
            {
                self.dropped.push(import.span);
                self.replace(import.span, "string");
            }
        }
    }

    pub(super) fn write_types(&mut self, program: &Program<'a>) {
        if self.texts.is_empty() {
            return;
        }
        let is_module = self.has_imports
            || program.body.iter().any(|statement| {
                let is_gone = self.dropped.contains(&statement.span());
                let is_import = matches!(statement, Statement::ImportDeclaration(import)
                    if is_next_intl(&plain(import.source.value)));
                !is_gone && !is_import && statement.is_module_declaration()
            });
        let keyword = if is_module { "type" } else { "export type" };
        let end = self.end;
        let lines: Vec<String> = std::mem::take(&mut self.texts)
            .iter()
            .map(|name| format!("{keyword} {name} = string{end}"))
            .collect();
        let text = lines.join("\n");
        let mut imports = program
            .body
            .iter()
            .filter(|each| matches!(each, Statement::ImportDeclaration(_)))
            .map(|each| each.span());
        let count = imports.clone().count();
        let Some(last) = imports.next_back() else {
            return;
        };
        let (start, end) = (last.start as usize, last.end as usize);
        let bytes = self.text.as_bytes();
        let whole = self
            .edits
            .iter_mut()
            .find(|(from, to, _)| *from <= start && end <= *to);
        match whole {
            Some((_, to, written)) if written.is_empty() => {
                let before = if count > 1 { "\n" } else { "" };
                let ends_line = *to > end && bytes.get(*to - 1) == Some(&b'\n');
                let after = if ends_line { "\n" } else { "" };
                *written = format!("{before}{text}{after}");
            }
            Some((_, _, written)) => *written = format!("{written}\n\n{text}"),
            None => self.edits.push((end, end, format!("\n\n{text}"))),
        }
    }
}
