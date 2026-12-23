use lib_ruby_parser::DiagnosticMessage as Message;

use crate::source::to_u32;
use crate::tokens::Token;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxError {
    pub begin: u32,
    pub end: u32,
    pub message: String,
}

pub(crate) const TOO_DEEP: &str = "nested more than ";

impl SyntaxError {
    pub(crate) fn is_too_deep(&self) -> bool {
        self.message.starts_with(TOO_DEEP)
    }

    pub(crate) fn new((begin, end): (u32, u32), message: impl Into<String>) -> Self {
        Self {
            begin,
            end,
            message: message.into(),
        }
    }

    fn unexpected(lexed: &Lexed<'_>, from: u32, last: u32, version: u16) -> Self {
        let first = lexed.furthest.partition_point(|begin| *begin < from);
        let token = lexed.tokens[first..]
            .iter()
            .find(|token| token.begin >= from && token.kind != "tCOMMENT");
        let Some(token) = token else {
            return Self::new((last, last), "unexpected token $end");
        };
        let mut begin = token.begin;
        let kind = match token.kind {
            "tBACKSLASH" | "tSP" => {
                return Self::new(
                    (begin, begin + 1),
                    "bare backslash only allowed before newline",
                );
            }
            "tBDOT2" if version < 27 => "tDOT2",
            "tBDOT3" if version < 27 => "tDOT3",
            "tANDDOT" if version < 23 => "error",
            "tSTRING_DEND" => "tRCURLY",
            "tLABEL_END" if version < 22 => {
                begin = token.end - 1;
                "tCOLON"
            }
            kind => kind,
        };
        Self::new((begin, token.end), format!("unexpected token {kind}"))
    }

    pub(crate) fn from_diagnostic(
        message: &Message,
        text: &str,
        mut span: (u32, u32),
        lexed: &Lexed<'_>,
        last: u32,
        version: u16,
    ) -> Self {
        let message = match message {
            Message::UnexpectedToken { .. } => {
                return Self::unexpected(lexed, span.0, last, version);
            }
            Message::UnknownTypeOfPercentString {} => {
                format!("{text}: unknown type of percent-literal")
            }
            Message::UnterminatedList {}
            | Message::UnterminatedRegexp {}
            | Message::UnterminatedString {}
            | Message::UnterminatedQuotedString {} => {
                let begin = unterminated_literal(lexed.tokens, span.0).unwrap_or(span.0);
                span = (begin, begin + 1);
                match message {
                    Message::UnterminatedRegexp {} if version >= 33 => {
                        "unterminated regexp meets end of file; expected a closing delimiter"
                    }
                    _ => "unterminated string meets end of file",
                }
                .to_owned()
            }
            Message::UnterminatedHeredoc { .. } => {
                let opening = lexed.tokens.iter().rfind(|token| {
                    is_opening(token) && (token.begin..=token.end).contains(&span.0)
                });
                let begin = opening.map_or(span.0, |token| token.begin);
                span = (begin, begin + 1);
                "unterminated string meets end of file".to_owned()
            }
            Message::UnterminatedHeredocId {} => {
                span.1 = span.0 + 1;
                "unterminated heredoc id".to_owned()
            }
            Message::InvalidEscapeCharacter {} => "invalid escape character syntax".to_owned(),
            Message::InvalidOctalDigit {} => {
                let digit = text.find(['8', '9']).unwrap_or(0);
                span.0 += to_u32(digit);
                span.1 = span.0 + 1;
                "invalid octal digit".to_owned()
            }
            Message::EmbeddedDocumentMeetsEof {} => "embedded document meets end of file \
                 (and they embark on a romantic journey)"
                .to_owned(),
            Message::InvalidChar { c } => format!("unexpected `{}'", char::from(*c)),
            Message::IvarWithoutId {} if version >= 33 => {
                span.1 = span.0 + 1;
                "'@' without identifiers is not allowed as an instance variable name".to_owned()
            }
            Message::CvarWithoutId {} if version >= 33 => {
                span.1 = span.0 + 2;
                "'@@' without identifiers is not allowed as a class variable name".to_owned()
            }
            Message::GvarWithoutId {} if version >= 33 => {
                span.1 = span.0 + 1;
                "'$' without identifiers is not allowed as a global variable name".to_owned()
            }
            Message::GvarWithoutId {}
            | Message::InvalidGvarName { .. }
            | Message::IvarWithoutId {}
            | Message::CvarWithoutId {} => {
                span.1 = span.0 + 1;
                format!("unexpected `{}'", text.get(..1).unwrap_or_default())
            }
            Message::InvalidIvarName { .. } => {
                format!("`{text}' is not allowed as an instance variable name")
            }
            Message::InvalidCvarName { .. } => {
                format!("`{text}' is not allowed as a class variable name")
            }
            Message::UnknownRegexOptions { options } => {
                span.0 += 1;
                format!("unknown regexp options: {options}")
            }
            Message::BeginNotAtTopLevel {} => "BEGIN in method".to_owned(),
            Message::AliasNthRef {} => {
                "cannot define an alias for a back-reference variable".to_owned()
            }
            Message::ClassOrModuleNameMustBeConstant {} => {
                "class or module name must be a constant literal".to_owned()
            }
            Message::NoSuchLocalVariable { var_name } => {
                format!("no such local variable: `{var_name}'")
            }
            Message::NumparamUsed {} => {
                "numbered parameter is already used in an outer scope".to_owned()
            }
            Message::CircularArgumentReference { arg_name } => {
                format!("circular argument reference {arg_name}")
            }
            Message::CantAssignToSelf {}
            | Message::CantAssignToNil {}
            | Message::CantAssignToTrue {}
            | Message::CantAssignToFalse {}
            | Message::CantAssignToFile {}
            | Message::CantAssignToLine {}
            | Message::CantAssignToEncoding {} => "cannot assign to a keyword".to_owned(),
            Message::CantAssignToNumparam { numparam } => {
                format!("cannot assign to numbered parameter {numparam}")
            }
            Message::CantSetVariable { .. } => {
                "cannot assign to a back-reference variable".to_owned()
            }
            Message::BlockAndBlockArgGiven {} => {
                "both block argument and literal block are passed".to_owned()
            }
            Message::ReservedForNumparam { numparam } => {
                format!("{numparam} is reserved for numbered parameter")
            }
            Message::KeyMustBeValidAsLocalVariable {} => {
                format!("`{text}' is not allowed as a local variable name")
            }
            Message::DuplicateVariableName {} => format!("duplicate variable name {text}"),
            Message::DuplicateKeyName {} => {
                format!("duplicate hash pattern key {}", text.trim_end_matches(':'))
            }
            Message::RegexError { error } => error.clone(),
            Message::VoidValueExpression {} => "unexpected void value expression".to_owned(),
            Message::SingletonLiteral {} => {
                "cannot define a singleton method for a literal".to_owned()
            }
            Message::DuplicatedArgumentName {} => "duplicate argument name".to_owned(),
            message => message.render(),
        };
        Self::new(span, message)
    }

    pub(crate) fn widened(mut self, last: u32) -> Self {
        if self.begin == self.end {
            if self.end < last {
                self.end += 1;
            } else {
                self.begin = self.begin.saturating_sub(1);
            }
        }
        self
    }
}

pub(crate) struct Lexed<'t> {
    tokens: &'t [Token],
    furthest: Vec<u32>,
}

impl<'t> Lexed<'t> {
    pub(crate) fn new(tokens: &'t [Token]) -> Self {
        let furthest = tokens.iter().scan(0, |furthest: &mut u32, token| {
            *furthest = (*furthest).max(token.begin);
            Some(*furthest)
        });
        Self {
            tokens,
            furthest: furthest.collect(),
        }
    }
}

fn is_opening(token: &Token) -> bool {
    token.kind.ends_with("_BEG") || token.kind == "tSYMBEG"
}

fn unterminated_literal(tokens: &[Token], from: u32) -> Option<u32> {
    let mut open = Vec::new();
    for token in tokens {
        if is_opening(token) {
            open.push(token.begin);
        } else if token.kind == "tSTRING" && token.end >= from {
            return Some(token.begin);
        } else if matches!(token.kind, "tSTRING_END" | "tLABEL_END") {
            let begin = open.pop();
            if token.end >= from {
                return begin;
            }
        }
    }
    open.pop()
}
