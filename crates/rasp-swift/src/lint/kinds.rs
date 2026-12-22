use super::file::File;
use crate::syntax::{
    AttributeSyntax, DeclModifierSyntax, ExpressionSegmentSyntax, FunctionParameterSyntax,
    IdentifierTypeSyntax, IfConfigClauseSyntax, IfConfigDeclSyntax, LabeledExprSyntax,
    OperatorDeclSyntax, PlatformVersionItemSyntax, PlatformVersionSyntax,
    PrecedenceGroupAssociativitySyntax, PrecedenceGroupRelationSyntax,
    SimpleStringLiteralExprSyntax, StringLiteralExprSyntax, Syntax, SyntaxCollection, SyntaxKind,
    TokenKind, TokenSyntax, TriviaPiece,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Anchor,
    Argument,
    Attribute,
    Comment,
    DocComment,
    Identifier,
    Keyword,
    Number,
    Operator,
    Placeholder,
    PoundDirective,
    String,
    Type,
}

impl Kind {
    pub fn is_known_name(name: &str) -> bool {
        Self::from_name(name).is_some()
            || matches!(
                name.to_lowercase().as_str(),
                "comment.mark" | "comment.url" | "doccomment.field" | "objectliteral" | "parameter"
            )
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name.to_lowercase().as_str() {
            "argument" => Self::Argument,
            "attribute.builtin" | "attribute.id" => Self::Attribute,
            "comment" => Self::Comment,
            "doccomment" => Self::DocComment,
            "identifier" => Self::Identifier,
            "keyword" => Self::Keyword,
            "number" => Self::Number,
            "operator" => Self::Operator,
            "placeholder" => Self::Placeholder,
            "buildconfig.id" | "buildconfig.keyword" | "pounddirective.keyword" => {
                Self::PoundDirective
            }
            "string" => Self::String,
            "string_interpolation_anchor" => Self::Anchor,
            "typeidentifier" => Self::Type,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct KindRange {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

pub fn kind_ranges(file: &File<'_>) -> Vec<KindRange> {
    let tokens = file.tokens.iter().filter_map(|token| {
        Some(KindRange {
            start: token.start_position(),
            end: token.end_position_before_trailing_trivia(),
            kind: kind_of_token(*token)?,
        })
    });
    let comments = file.comments.iter().map(|comment| KindRange {
        start: comment.start,
        end: comment.end(),
        kind: match comment.piece {
            TriviaPiece::DocLineComment(_) | TriviaPiece::DocBlockComment(_) => Kind::DocComment,
            _ => Kind::Comment,
        },
    });
    let plain = file
        .nodes::<SimpleStringLiteralExprSyntax<'_>>()
        .map(|string| KindRange {
            start: string.start_position(),
            end: string.end_position_before_trailing_trivia(),
            kind: Kind::String,
        });
    let strings = file
        .nodes::<StringLiteralExprSyntax<'_>>()
        .flat_map(ranges_of_string);
    let mut ranges: Vec<_> = tokens.chain(comments).chain(plain).chain(strings).collect();
    ranges.sort_by_key(|range| range.start);
    ranges
}

fn ranges_of_string(string: StringLiteralExprSyntax<'_>) -> Vec<KindRange> {
    let mut ranges = Vec::new();
    let mut start = string.start_position();
    let mut push = |start, end, kind| {
        if start < end {
            ranges.push(KindRange { start, end, kind });
        }
    };
    for segment in string.segments().iter() {
        let Some(expression) = segment.as_::<ExpressionSegmentSyntax<'_>>() else {
            continue;
        };
        push(start, expression.start_position(), Kind::String);
        for parenthesis in [expression.left_paren(), expression.right_paren()] {
            let position = parenthesis.start_position();
            start = parenthesis.end_position_before_trailing_trivia();
            push(position, start, Kind::Anchor);
        }
    }
    let end = string.end_position_before_trailing_trivia();
    push(start, end, Kind::String);
    ranges
}

fn kind_of_token(token: TokenSyntax<'_>) -> Option<Kind> {
    if let Some((kind, is_forced)) = kind_from_position(*token)
        && (is_forced || token.token_kind() == TokenKind::Identifier)
    {
        return Some(kind);
    }
    if token.text().starts_with("<#") && token.text().ends_with("#>") {
        return Some(Kind::Placeholder);
    }
    Some(match token.token_kind() {
        TokenKind::AtSign => Kind::Attribute,
        TokenKind::BinaryOperator
        | TokenKind::ColonColon
        | TokenKind::PostfixOperator
        | TokenKind::PrefixOperator => Kind::Operator,
        TokenKind::DollarIdentifier | TokenKind::Identifier => Kind::Identifier,
        TokenKind::FloatLiteral | TokenKind::IntegerLiteral => Kind::Number,
        TokenKind::Keyword | TokenKind::PoundSourceLocation => Kind::Keyword,
        TokenKind::PoundIf
        | TokenKind::PoundElseif
        | TokenKind::PoundElse
        | TokenKind::PoundEndif => Kind::PoundDirective,
        TokenKind::RegexLiteralPattern if !is_in_extended_regex(token) => Kind::Identifier,
        TokenKind::RegexSlash if !is_in_extended_regex(token) => Kind::Operator,
        _ => return None,
    })
}

fn is_in_extended_regex(token: TokenSyntax<'_>) -> bool {
    token
        .parent()
        .and_then(Syntax::first_token)
        .is_some_and(|first| first.token_kind() == TokenKind::RegexPoundDelimiter)
}

fn kind_from_position(node: Syntax<'_>) -> Option<(Kind, bool)> {
    node.ancestors_or_self().find_map(|node| {
        let index = node.index_in_parent();
        Some(match (node.parent()?.kind(), index) {
            (SyntaxKind::Attribute, AttributeSyntax::ATTRIBUTE_NAME) => (Kind::Attribute, true),
            (SyntaxKind::DeclModifier, DeclModifierSyntax::NAME) => (Kind::Attribute, false),
            (SyntaxKind::PlatformVersionItem, PlatformVersionItemSyntax::PLATFORM_VERSION)
            | (SyntaxKind::PlatformVersion, PlatformVersionSyntax::PLATFORM)
            | (
                SyntaxKind::PrecedenceGroupAssociativity,
                PrecedenceGroupAssociativitySyntax::ASSOCIATIVITY_LABEL,
            )
            | (
                SyntaxKind::PrecedenceGroupRelation,
                PrecedenceGroupRelationSyntax::HIGHER_THAN_OR_LOWER_THAN_LABEL,
            ) => (Kind::Keyword, false),
            (
                SyntaxKind::IfConfigClause,
                IfConfigClauseSyntax::POUND_KEYWORD | IfConfigClauseSyntax::CONDITION,
            )
            | (SyntaxKind::IfConfigDecl, IfConfigDeclSyntax::POUND_ENDIF) => {
                (Kind::PoundDirective, false)
            }
            (SyntaxKind::IdentifierType, IdentifierTypeSyntax::NAME) => (Kind::Type, false),
            (SyntaxKind::OperatorDecl, OperatorDeclSyntax::NAME) => (Kind::Operator, false),
            (SyntaxKind::FunctionParameter, FunctionParameterSyntax::FIRST_NAME)
            | (SyntaxKind::LabeledExpr, LabeledExprSyntax::LABEL) => (Kind::Argument, false),
            _ => return None,
        })
    })
}
