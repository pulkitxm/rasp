use super::stacking::leftmost_multiline_string_literal;
use super::{CONTINUATION, LAST_RESORT, LOOSE_CLOSE, TokenStreamCreator, drop_last};
use crate::format::convenience::has_any_preceding_comment;
use crate::format::token::{BreakKind, GroupBreakStyle, NewlineBehavior, Token};
use crate::syntax::*;

const HARD_LINE_BREAK: Token<'static> =
    Token::break_newlines(BreakKind::Same, NewlineBehavior::HARD);

pub struct Braced<'a> {
    left_brace: TokenSyntax<'a>,
    has_contents: bool,
    right_brace: TokenSyntax<'a>,
}

impl<'a> Braced<'a> {
    pub fn new(
        left_brace: TokenSyntax<'a>,
        contents: impl SyntaxCollection<'a>,
        right_brace: TokenSyntax<'a>,
    ) -> Self {
        Self {
            left_brace,
            has_contents: !contents.is_empty(),
            right_brace,
        }
    }

    pub fn is_completely_empty(&self) -> bool {
        !self.has_contents && !has_any_preceding_comment(*self.right_brace)
    }
}

impl<'a> From<CodeBlockSyntax<'a>> for Braced<'a> {
    fn from(node: CodeBlockSyntax<'a>) -> Self {
        Self::new(node.left_brace(), node.statements(), node.right_brace())
    }
}

impl<'a> From<MemberBlockSyntax<'a>> for Braced<'a> {
    fn from(node: MemberBlockSyntax<'a>) -> Self {
        Self::new(node.left_brace(), node.members(), node.right_brace())
    }
}

impl<'a> From<ClosureExprSyntax<'a>> for Braced<'a> {
    fn from(node: ClosureExprSyntax<'a>) -> Self {
        Self::new(node.left_brace(), node.statements(), node.right_brace())
    }
}

pub struct ArgumentList<'a> {
    pub left_delimiter: Option<TokenSyntax<'a>>,
    pub arguments: LabeledExprListSyntax<'a>,
    pub right_delimiter: Option<TokenSyntax<'a>>,
    pub forces_break_before_right_delimiter: bool,
}

pub fn is_compact_single_function_call_argument(arguments: LabeledExprListSyntax<'_>) -> bool {
    arguments.only().is_some_and(|argument| {
        matches!(
            argument.expression().kind(),
            SyntaxKind::ArrayExpr | SyntaxKind::DictionaryExpr | SyntaxKind::ClosureExpr
        )
    })
}

fn should_group_around_argument_list(arguments: LabeledExprListSyntax<'_>) -> bool {
    match arguments.len() {
        0 => false,
        1 => !is_compact_single_function_call_argument(arguments),
        _ => true,
    }
}

fn starts_with_open_delimiter(node: Syntax<'_>) -> bool {
    node.first_token().is_some_and(|token| {
        matches!(
            token.token_kind(),
            TokenKind::LeftBrace | TokenKind::LeftParen | TokenKind::LeftSquare
        )
    })
}

const fn consistency(is_consistent: bool) -> GroupBreakStyle {
    if is_consistent {
        GroupBreakStyle::Consistent
    } else {
        GroupBreakStyle::Inconsistent
    }
}

impl<'a> TokenStreamCreator<'a> {
    pub const fn argument_list_consistency(&self) -> GroupBreakStyle {
        consistency(self.config.line_break_before_each_argument)
    }

    pub const fn generic_requirement_list_consistency(&self) -> GroupBreakStyle {
        consistency(self.config.line_break_before_each_generic_requirement)
    }

    pub const fn should_insert_newline(&self, semicolon: Option<TokenSyntax<'a>>) -> bool {
        !self.config.respects_existing_line_breaks || semicolon.is_none()
    }

    pub fn arrange_attribute_list(
        &mut self,
        attributes: AttributeListSyntax<'a>,
        separate_by_line_breaks: bool,
    ) {
        let newlines = if separate_by_line_breaks {
            NewlineBehavior::HARD
        } else {
            NewlineBehavior::ELECTIVE
        };
        let line_break = Token::break_newlines(BreakKind::Same, newlines);
        self.arrange_attributes(attributes, false, &line_break, true);
    }

    pub fn arrange_declaration_attributes(&mut self, attributes: AttributeListSyntax<'a>) {
        let separate = self.config.line_break_between_declaration_attributes;
        self.arrange_attribute_list(attributes, separate);
    }

    pub fn arrange_attributes(
        &mut self,
        attributes: AttributeListSyntax<'a>,
        suppress_final_break: bool,
        line_break: &Token<'a>,
        should_group: bool,
    ) {
        if attributes.is_empty() {
            return;
        }
        if should_group {
            self.before(attributes.first_token(), &[Token::OPEN]);
        }
        let only_if_config = attributes
            .only()
            .and_then(|attribute| attribute.as_::<IfConfigDeclSyntax<'a>>());
        if let Some(if_config) = only_if_config {
            self.arrange_nested_attributes(if_config, line_break, should_group);
        } else {
            for element in drop_last(attributes) {
                match element.as_::<IfConfigDeclSyntax<'a>>() {
                    Some(if_config) => {
                        self.arrange_nested_attributes(if_config, line_break, should_group);
                        self.after(element.last_token(), &[HARD_LINE_BREAK]);
                    }
                    None => self.after(element.last_token(), std::slice::from_ref(line_break)),
                }
            }
        }

        let mut after_attribute_tokens = Vec::with_capacity(2);
        if should_group {
            after_attribute_tokens.push(Token::Close);
        }
        if !suppress_final_break {
            let ends_with_condition = attributes
                .iter()
                .last()
                .is_some_and(|attribute| attribute.is::<IfConfigDeclSyntax<'a>>());
            after_attribute_tokens.push(if ends_with_condition {
                HARD_LINE_BREAK
            } else {
                line_break.clone()
            });
        }
        self.after(attributes.last_token(), &after_attribute_tokens);
    }

    fn arrange_nested_attributes(
        &mut self,
        if_config: IfConfigDeclSyntax<'a>,
        line_break: &Token<'a>,
        should_group: bool,
    ) {
        for clause in if_config.clauses().iter() {
            let nested = clause
                .elements()
                .and_then(|elements| elements.as_::<AttributeListSyntax<'a>>());
            if let Some(nested) = nested {
                self.arrange_attributes(nested, true, line_break, should_group);
            }
        }
    }

    pub fn arrange_parameter_clause(
        &mut self,
        left_paren: TokenSyntax<'a>,
        parameters: impl SyntaxCollection<'a>,
        right_paren: TokenSyntax<'a>,
        forces_break_before_right_paren: bool,
    ) {
        if parameters.is_empty() {
            return;
        }
        let consistency = self.argument_list_consistency();
        self.after(
            left_paren,
            &[Token::brk(BreakKind::OPEN, 0), Token::Open(consistency)],
        );
        let close = BreakKind::Close {
            must_break: forces_break_before_right_paren,
        };
        self.before(right_paren, &[Token::brk(close, 0), Token::Close]);
    }

    pub fn arrange_delimiters(
        &mut self,
        left: impl Into<Option<TokenSyntax<'a>>>,
        right: impl Into<Option<TokenSyntax<'a>>>,
        style: GroupBreakStyle,
    ) {
        self.after(left, &[Token::brk(BreakKind::OPEN, 0), Token::Open(style)]);
        self.before(right, &[Token::brk(BreakKind::CLOSE, 0), Token::Close]);
    }

    pub fn close_list_element(
        &mut self,
        node: Syntax<'a>,
        trailing_comma: Option<TokenSyntax<'a>>,
    ) {
        match trailing_comma {
            Some(comma) => self.after(comma, &[Token::Close, Token::brk(BreakKind::Same, 1)]),
            None => self.after(node.last_token(), &[Token::Close]),
        }
    }

    pub fn arrange_parameter(
        &mut self,
        node: Syntax<'a>,
        attributes: Option<AttributeListSyntax<'a>>,
        second_name: Option<TokenSyntax<'a>>,
        colon: Option<TokenSyntax<'a>>,
        trailing_comma: Option<TokenSyntax<'a>>,
    ) {
        self.before(node.first_token(), &[Token::OPEN]);
        if let Some(attributes) = attributes {
            self.arrange_attribute_list(attributes, false);
        }
        self.before(
            second_name,
            &[Token::break_newlines(BreakKind::Continue, LAST_RESORT)],
        );
        self.after(colon, &[Token::BREAK]);
        self.close_list_element(node, trailing_comma);
    }

    pub fn arrange_body(&mut self, body: impl Into<Braced<'a>>) {
        self.arrange_braces_and_contents(body, true, NewlineBehavior::ELECTIVE);
    }

    pub fn arrange_braces_and_contents(
        &mut self,
        node: impl Into<Braced<'a>>,
        should_reset_before_left_brace: bool,
        open_brace_newline_behavior: NewlineBehavior,
    ) {
        let node = node.into();
        if should_reset_before_left_brace {
            self.before(
                node.left_brace,
                &[Token::break_newlines(BreakKind::Reset, LAST_RESORT)],
            );
        }
        self.arrange_contents(&node, open_brace_newline_behavior);
    }

    fn arrange_contents(&mut self, node: &Braced<'a>, newlines: NewlineBehavior) {
        let is_empty = node.is_completely_empty();
        let size = usize::from(!is_empty);
        let open = Token::Break {
            kind: BreakKind::OPEN,
            size,
            newlines,
        };
        let close = Token::brk(BreakKind::CLOSE, size);
        if is_empty {
            self.after(node.left_brace, &[open]);
            self.before(node.right_brace, &[close]);
        } else {
            self.after(node.left_brace, &[open, Token::OPEN]);
            self.before(node.right_brace, &[close, Token::Close]);
        }
    }

    pub fn arrange_accessor_block(&mut self, block: AccessorBlockSyntax<'a>) {
        let (left_brace, right_brace) = (block.left_brace(), block.right_brace());
        let accessors = block.accessors();
        if let Some(accessors) = accessors.as_::<AccessorDeclListSyntax<'a>>() {
            self.before(left_brace, &[Token::brk(BreakKind::Reset, 1)]);
            let braced = Braced::new(left_brace, accessors, right_brace);
            self.arrange_contents(&braced, NewlineBehavior::ELECTIVE);
        } else {
            let getter = CodeBlockItemListSyntax::cast_unchecked(accessors);
            self.arrange_body(Braced::new(left_brace, getter, right_brace));
        }
    }

    pub fn arrange_continuation(&mut self, node: Syntax<'a>, open_size: usize) {
        self.before(node.first_token(), &[Token::brk(CONTINUATION, open_size)]);
        self.after(node.last_token(), &[Token::brk(LOOSE_CLOSE, 0)]);
    }

    pub fn arrange_trailing_closure(&mut self, closure: Option<ClosureExprSyntax<'a>>) {
        self.before(
            closure.map(|closure| closure.left_brace()),
            &[Token::break_newlines(BreakKind::Same, LAST_RESORT)],
        );
    }

    pub fn arrange_function_call_argument_list(&mut self, list: &ArgumentList<'a>) {
        let arguments = list.arguments;
        if !arguments.is_empty() {
            let mut after_left_delimiter = vec![Token::brk(BreakKind::OPEN, 0)];
            let close = BreakKind::Close {
                must_break: list.forces_break_before_right_delimiter,
            };
            let mut before_right_delimiter = vec![Token::brk(close, 0)];
            if should_group_around_argument_list(arguments) {
                after_left_delimiter.push(Token::Open(self.argument_list_consistency()));
                before_right_delimiter.push(Token::Close);
            }
            self.after(list.left_delimiter, &after_left_delimiter);
            self.before(list.right_delimiter, &before_right_delimiter);
        }

        let should_group = !is_compact_single_function_call_argument(arguments);
        for argument in arguments.iter() {
            self.mark_closing_delimiter(argument.trailing_comma());
            self.arrange_as_function_call_argument(argument, should_group);
        }
    }

    fn arrange_as_function_call_argument(
        &mut self,
        node: LabeledExprSyntax<'a>,
        should_group: bool,
    ) {
        if should_group {
            self.before(node.first_token(), &[Token::OPEN]);
        }
        let mut additional_end_tokens = Vec::new();
        if let Some(colon) = node.colon() {
            let expression = node.expression();
            let mut tokens_after_colon = vec![if starts_with_open_delimiter(*expression) {
                Token::SPACE
            } else {
                Token::BREAK
            }];
            if leftmost_multiline_string_literal(expression).is_some() {
                tokens_after_colon.push(Token::brk(BreakKind::OPEN, 0));
                additional_end_tokens.push(Token::brk(LOOSE_CLOSE, 0));
            }
            self.after(colon, &tokens_after_colon);
        }

        if let Some(trailing_comma) = node.trailing_comma() {
            self.before(trailing_comma, &additional_end_tokens);
            let same = Token::brk(BreakKind::Same, 1);
            if should_group {
                self.after(trailing_comma, &[Token::Close, same]);
            } else {
                self.after(trailing_comma, &[same]);
            }
        } else if should_group {
            additional_end_tokens.push(Token::Close);
            self.after(node.last_token(), &additional_end_tokens);
        }
    }

    pub fn mark_comma_delimited_region<C: SyntaxCollection<'a>>(
        &mut self,
        list: C,
        trailing_comma: impl FnOnce(C::Element) -> Option<TokenSyntax<'a>>,
        last_node_for_trailing_comma: impl FnOnce(C::Element) -> Syntax<'a>,
        is_collection: bool,
    ) {
        let (Some(first), Some(last)) = (list.first(), list.last()) else {
            return;
        };
        let trailing_comma = trailing_comma(last);
        self.ignored_tokens
            .extend(trailing_comma.map(|comma| comma.id()));
        self.before(
            first.syntax().first_token(),
            &[Token::CommaDelimitedRegionStart],
        );
        self.after(
            last_node_for_trailing_comma(last).last_token(),
            &[Token::CommaDelimitedRegionEnd {
                is_collection,
                has_trailing_comma: trailing_comma.is_some(),
                is_single_element: list.len() == 1,
            }],
        );
    }
}
