use std::fmt::Write as _;

use super::characters::write_indentation;
use super::comment::{Comment, CommentKind};
use super::config::{Configuration, Indent};
use super::lengths::token_lengths;
use super::token::{
    BreakKind, GroupBreakStyle, NewlineBehavior, OpenBreakKind, PrinterControlKind, Token,
};

const POSITION: &str = "SwiftSyntax.AbsolutePosition";

pub fn dump_tokens(configuration: &Configuration, tokens: &[Token<'_>]) -> String {
    let lengths = token_lengths(configuration, tokens);
    let mut debug_indent = Vec::new();
    let mut out = String::new();
    for (index, (token, length)) in tokens.iter().zip(lengths).enumerate() {
        if *token == Token::Close {
            debug_indent.pop();
        }
        write_indentation(&debug_indent, &mut out);
        write_debug_token(token, length, index, &debug_indent, &mut out)
            .expect("writing to a string does not fail");
        out.push('\n');
        if matches!(token, Token::Open(_)) {
            debug_indent.push(Indent::Spaces(2));
        }
    }
    out
}

fn write_debug_token(
    token: &Token<'_>,
    length: usize,
    index: usize,
    indent: &[Indent],
    out: &mut String,
) -> std::fmt::Result {
    match token {
        Token::Syntax(text) => {
            write!(out, "[SYNTAX \"{text}\" Length: {length} Idx: {index}]")
        }
        Token::Break {
            kind,
            size,
            newlines,
        } => write!(
            out,
            "[BREAK Kind: {} Size: {size} Length: {length} NL: {} Idx: {index}]",
            break_kind_description(*kind),
            newline_description(*newlines)
        ),
        Token::Open(style) => {
            let style = match style {
                GroupBreakStyle::Consistent => "Consistent",
                GroupBreakStyle::Inconsistent => "Inconsistent",
            };
            write!(out, "[OPEN {style} Length: {length} Idx: {index}]")
        }
        Token::Close => write!(out, "[CLOSE Idx: {index}]"),
        Token::Space { size, flexible } => write!(
            out,
            "[SPACE Size: {size} Flexible: {flexible} Length: {length} Idx: {index}]"
        ),
        Token::Comment {
            comment,
            was_end_of_line,
        } => {
            let kind = comment_kind_description(comment);
            writeln!(
                out,
                "[COMMENT {kind} Length: {length} EOL: {was_end_of_line} Idx: {index}]"
            )?;
            write_indentation(indent, out);
            out.push_str(&comment.print(indent, true));
            Ok(())
        }
        Token::Verbatim(verbatim) => {
            writeln!(out, "[VERBATIM Length: {length} Idx: {index}]")?;
            out.push_str(&verbatim.print(indent));
            Ok(())
        }
        Token::PrinterControl(kind) => write!(
            out,
            "[PRINTER CONTROL Kind: {} Idx: {index}]",
            printer_control_description(*kind)
        ),
        Token::CommaDelimitedRegionStart => write!(out, "[COMMA DELIMITED START Idx: {index}]"),
        Token::CommaDelimitedRegionEnd { .. } => write!(out, "[COMMA DELIMITED END Idx: {index}]"),
        Token::ContextualBreakingStart => write!(out, "[START BREAKING CONTEXT Idx: {index}]"),
        Token::ContextualBreakingEnd => write!(out, "[END BREAKING CONTEXT Idx: {index}]"),
        Token::EnableFormatting(None) => write!(out, "[ENABLE FORMATTING utf8 offset: nil]"),
        Token::EnableFormatting(Some(position)) => write!(
            out,
            "[ENABLE FORMATTING utf8 offset: Optional({POSITION}(utf8Offset: {position}))]"
        ),
        Token::DisableFormatting(position) => write!(
            out,
            "[DISABLE FORMATTING utf8 offset: AbsolutePosition(utf8Offset: {position})]"
        ),
    }
}

const fn comment_kind_description(comment: &Comment) -> &'static str {
    match comment.kind {
        CommentKind::Line => "Line",
        CommentKind::DocLine => "DocLine",
        CommentKind::Block => "Block",
        CommentKind::DocBlock => "DocBlock",
    }
}

const fn break_kind_description(kind: BreakKind) -> &'static str {
    match kind {
        BreakKind::Open(OpenBreakKind::Block) => "open(kind: SwiftFormat.OpenBreakKind.block)",
        BreakKind::Open(OpenBreakKind::Continuation) => {
            "open(kind: SwiftFormat.OpenBreakKind.continuation)"
        }
        BreakKind::Close { must_break: true } => "close(mustBreak: true)",
        BreakKind::Close { must_break: false } => "close(mustBreak: false)",
        BreakKind::Continue => "continue",
        BreakKind::Same => "same",
        BreakKind::Reset => "reset",
        BreakKind::Contextual => "contextual",
    }
}

fn newline_description(newlines: NewlineBehavior) -> String {
    match newlines {
        NewlineBehavior::Elective {
            ignores_discretionary,
        } => format!("elective(ignoresDiscretionary: {ignores_discretionary})"),
        NewlineBehavior::Soft {
            count,
            discretionary,
        } => format!("soft(count: {count}, discretionary: {discretionary})"),
        NewlineBehavior::Hard { count } => format!("hard(count: {count})"),
        NewlineBehavior::Escaped => "escaped".to_owned(),
    }
}

const fn printer_control_description(kind: PrinterControlKind) -> &'static str {
    match kind {
        PrinterControlKind::DisableBreaking {
            allow_discretionary: true,
        } => "disableBreaking(allowDiscretionary: true)",
        PrinterControlKind::DisableBreaking {
            allow_discretionary: false,
        } => "disableBreaking(allowDiscretionary: false)",
        PrinterControlKind::EnableBreaking => "enableBreaking",
    }
}
