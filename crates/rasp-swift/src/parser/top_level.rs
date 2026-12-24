use super::expressions::{ExprFlavor, PatternContext};
use super::look::LoopProgress;
use super::modifiers::DECLARATION_MODIFIERS;
use super::recovery::TokenPrecedence;
use super::validate::{contains_editor_placeholder, validate};
use super::{
    INCOMPLETE_TREE, LanguageMode, MAXIMUM_TREE_DEPTH, NESTED_TOO_DEEPLY, PResult, ParseError,
    Parser,
};
use crate::arena::Arena;
use crate::syntax::{Keyword, Raw, RawToken, SourceFileSyntax, SyntaxKind, SyntaxNode, TokenKind};

pub fn parse_source_file<'a>(
    arena: &'a Arena,
    source: &'a str,
    language_mode: LanguageMode,
) -> PResult<SourceFileSyntax<'a>> {
    finished(arena, source, Parser::new(arena, source, language_mode))
}

pub fn parse_source_file_despite_warnings<'a>(
    arena: &'a Arena,
    source: &'a str,
    language_mode: LanguageMode,
) -> PResult<SourceFileSyntax<'a>> {
    let parser = Parser::new(arena, source, language_mode);
    finished(arena, source, parser.ignoring_warnings())
}

fn finished<'a>(
    arena: &'a Arena,
    source: &str,
    mut parser: Parser<'a>,
) -> PResult<SourceFileSyntax<'a>> {
    let source_file = parser.parse_source_file()?;
    parser.finish()?;
    if arena.has_broken_tree() || source_file.byte_len as usize != source.len() {
        return Err(ParseError {
            offset: 0,
            message: INCOMPLETE_TREE.to_owned(),
        });
    }
    let source_file = SourceFileSyntax::cast_unchecked(arena.root(source_file));
    validate(source_file)?;
    Ok(source_file)
}

impl<'a> Parser<'a> {
    fn parse_source_file(&mut self) -> PResult<Raw<'a>> {
        let shebang = self.consume_if(TokenKind::Shebang);
        let statements = self.parse_top_level_code_block_items()?;
        if statements.depth > MAXIMUM_TREE_DEPTH {
            return self.error(NESTED_TOO_DEEPLY);
        }
        let end_of_file = self.expect(TokenKind::EndOfFile, "end of file")?;
        Ok(self.layout(
            SyntaxKind::SourceFile,
            &[shebang, Some(statements), Some(end_of_file)],
        ))
    }

    fn parse_top_level_code_block_items(&mut self) -> PResult<Raw<'a>> {
        self.parse_code_block_item_list(true, |_| false)
    }

    pub(super) fn at_end_of_code_block(&self) -> bool {
        self.at(TokenKind::RightBrace) || self.at_end_of_if_config_clause_body()
    }

    pub(super) fn parse_code_block_item_list(
        &mut self,
        allow_init_decl: bool,
        stop_condition: impl Fn(&Self) -> bool,
    ) -> PResult<Raw<'a>> {
        let mut elements = Vec::new();
        let mut progress = LoopProgress::default();
        while !stop_condition(self)
            && !self.at(TokenKind::EndOfFile)
            && self.has_progressed(&mut progress)
        {
            self.separate_from_previous_item(&mut elements)?;
            elements.push(self.parse_code_block_item(allow_init_decl)?);
        }
        Ok(self.collection(SyntaxKind::CodeBlockItemList, &elements))
    }

    pub(super) fn separate_from_previous_item(&self, items: &mut [Raw<'a>]) -> PResult<()> {
        let Some(previous) = items.last_mut() else {
            return Ok(());
        };
        let [Some(content), None] = previous.children() else {
            return Ok(());
        };
        if self.at_start_of_line() {
            return Ok(());
        }
        if !contains_editor_placeholder(content) {
            return self
                .error("consecutive statements on a line must be separated by newline or ';'");
        }
        let missing_semicolon = self.arena.raw_token(RawToken {
            kind: TokenKind::Semicolon,
            keyword: None,
            present: false,
            text: ";",
            leading: &[],
            trailing: &[],
        });
        *previous = self.layout(previous.kind, &[Some(content), Some(missing_semicolon)]);
        Ok(())
    }

    pub(super) fn parse_optional_code_block(
        &mut self,
        allow_init_decl: bool,
    ) -> PResult<Option<Raw<'a>>> {
        if self.at(TokenKind::LeftBrace) {
            return self.parse_code_block(allow_init_decl).map(Some);
        }
        if self.can_recover_past_tokens_on_same_line(
            TokenKind::LeftBrace.into(),
            TokenPrecedence::OpeningBrace,
        ) {
            return self.error("unexpected code before code block");
        }
        Ok(None)
    }

    pub(super) fn parse_code_block(&mut self, allow_init_decl: bool) -> PResult<Raw<'a>> {
        let left_brace = self.expect(TokenKind::LeftBrace, "'{'")?;
        let statements = self
            .parse_code_block_item_list(allow_init_decl, |parser| parser.at_end_of_code_block())?;
        let right_brace = self.expect(TokenKind::RightBrace, "'}'")?;
        Ok(self.layout(
            SyntaxKind::CodeBlock,
            &[Some(left_brace), Some(statements), Some(right_brace)],
        ))
    }

    fn parse_code_block_item(&mut self, allow_init_decl: bool) -> PResult<Raw<'a>> {
        self.check_nesting()?;
        let mut attach_semicolon = true;
        let item = if self.at(TokenKind::PoundIf) && !self.at_if_config_of_attributes() {
            attach_semicolon = false;
            self.parse_pound_if_directive(|parser| {
                parser
                    .parse_code_block_item_list(allow_init_decl, |parser| {
                        parser.at_end_of_if_config_clause_body()
                    })
                    .map(Some)
            })?
        } else if self.at(TokenKind::PoundSourceLocation) {
            attach_semicolon = false;
            self.parse_pound_source_location_directive()?
        } else if self.at_start_of_declaration(allow_init_decl, false) {
            self.parse_declaration(
                super::declarations::DeclarationParseContext::TopLevelOrCodeBlock,
            )?
        } else if self.at_start_of_statement(false) {
            self.parse_statement_item()?
        } else if self.at_start_of_expression() {
            self.parse_expression(ExprFlavor::Basic, PatternContext::None)?
        } else if self.at_start_of_switch_case() {
            return self.error("'case' can only appear inside a 'switch' statement or 'enum'");
        } else if (self.at(TokenKind::AtSign) && self.peek_at(TokenKind::Identifier))
            || self.at(DECLARATION_MODIFIERS)
        {
            self.parse_declaration(
                super::declarations::DeclarationParseContext::TopLevelOrCodeBlock,
            )?
        } else {
            return self.error("unexpected code");
        };
        let semicolon = if attach_semicolon {
            self.consume_if(TokenKind::Semicolon)
        } else {
            None
        };
        if self.at(TokenKind::Semicolon) {
            return self.error("standalone ';' statements are not allowed");
        }
        Ok(self.layout(SyntaxKind::CodeBlockItem, &[Some(item), semicolon]))
    }

    fn parse_statement_item(&mut self) -> PResult<Raw<'a>> {
        let statement = self.parse_statement()?;
        match (statement.kind, statement.children()) {
            (SyntaxKind::ExpressionStmt, [Some(expression)])
                if matches!(
                    expression.kind,
                    SyntaxKind::DoExpr | SyntaxKind::IfExpr | SyntaxKind::SwitchExpr
                ) && self.at(Keyword::As) =>
            {
                let (operator, right) = self.parse_unresolved_as_expr(Keyword::As.into())?;
                let elements =
                    self.collection(SyntaxKind::ExprList, &[expression, operator, right]);
                Ok(self.layout(SyntaxKind::SequenceExpr, &[Some(elements)]))
            }
            _ => Ok(statement),
        }
    }
}
