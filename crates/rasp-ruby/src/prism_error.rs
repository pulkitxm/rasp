use crate::source::Source;
use crate::syntax_error::SyntaxError;
use crate::tokens::Token;

const CLASS_NAME: &str = "class or module name must be a constant literal";
const CLASS_HEADER: &str = "unexpected `end`, expecting ';' or '\\n'";

pub(crate) fn translate_first(errors: &mut Vec<SyntaxError>, tokens: &[Token], src: &Source) {
    let tokens: Vec<_> = tokens
        .iter()
        .filter(|token| token.kind != "tCOMMENT")
        .copied()
        .collect();
    let Some(first) = errors.first_mut() else {
        return;
    };
    let mut is_header = false;
    if first.message.starts_with("unexpected token ") {
        let is_end = first.message.ends_with("$end");
        let error = if is_end {
            at_end(&tokens, (first.begin, first.end))
        } else {
            let index = tokens.iter().position(|token| token.begin >= first.begin);
            index.and_then(|index| unexpected(&tokens, index, src))
        };
        if let Some(error) = error {
            is_header = error.message == CLASS_HEADER;
            *first = error;
        }
    }
    let begin = first.begin;
    errors.retain(|error| error.begin >= begin);
    if let Some(opening) = unclosed(&tokens).filter(|error| !is_header && error.begin < begin) {
        errors.insert(0, opening);
    }
}

fn at_end(tokens: &[Token], end: (u32, u32)) -> Option<SyntaxError> {
    let previous = tokens.iter().rfind(|token| token.kind != "tNL")?;
    let (span, message) = match (previous.kind, open_bracket(tokens)) {
        ("tDOT" | "tANDDOT", _) => (
            end,
            "unexpected end-of-input; expecting a message to send to the receiver",
        ),
        ("tCOLON2", _) => (end, "expected a constant after the `::` operator"),
        ("tEQL", _) => (
            (previous.begin, previous.end),
            "expected an expression after `=`",
        ),
        ("tCOMMA", Some(Bracket::Array)) => (
            (previous.begin, previous.end),
            "expected an expression for the array element",
        ),
        (_, Some(Bracket::Arguments)) => (
            end,
            "unexpected end-of-input; expected a `)` to close the arguments",
        ),
        (_, Some(Bracket::Array)) => (
            end,
            "unexpected end-of-input; expected a `]` to close the array",
        ),
        (_, Some(Bracket::Group)) => (end, "expected a matching `)`"),
        _ => return None,
    };
    Some(SyntaxError::new(span, message))
}

fn unexpected(tokens: &[Token], index: usize, src: &Source) -> Option<SyntaxError> {
    let token = tokens[index];
    let text = src.slice(token.begin as usize, token.end as usize);
    let start = (
        token.begin,
        match token.kind {
            "tSYMBOL" | "tSTRING" => token.begin + 1,
            _ => token.end,
        },
    );
    let Some(previous) = index.checked_sub(1).map(|index| tokens[index]) else {
        return Some(SyntaxError::new(start, format!("unexpected token {text}")));
    };
    let last = (previous.begin, previous.end);
    let gap = (previous.end, previous.end + 1);
    let name = name(token.kind, text);
    let before = &tokens[..index];
    let bracket = open_bracket(before);
    let line = before
        .iter()
        .rposition(|token| starts_statement(token.kind))
        .map_or(0, |index| index + 1);
    let statement = &before[line..];
    if let [.., Token { kind, .. }, _] = before
        && matches!(*kind, "kCLASS" | "kMODULE")
        && previous.kind != "tCONSTANT"
    {
        return Some(SyntaxError::new(last, CLASS_NAME));
    }
    let is_class = statement
        .first()
        .is_some_and(|token| token.kind == "kCLASS");
    let is_continued = previous.kind == "tNL" && !matches!(bracket, None | Some(Bracket::Group));
    let arguments = format!("unexpected {name}; expected a `)` to close the arguments");
    let (span, message) = match (previous.kind, bracket) {
        ("kCLASS" | "kMODULE", _) => (last, CLASS_NAME.to_owned()),
        (kind, _) if !is_continued && (starts_statement(kind) || kind == "tPIPE") => {
            (start, format!("unexpected token {text}"))
        }
        ("tDOT" | "tANDDOT", _) => (
            start,
            format!("unexpected {name}; expecting a message to send to the receiver"),
        ),
        ("tCOLON2", _) => (
            gap,
            "expected a constant after the `::` operator".to_owned(),
        ),
        ("tEQL", Some(Bracket::Parameters)) => (
            last,
            "expected a default value for the parameter".to_owned(),
        ),
        ("tEQL", _) => (last, "expected an expression after `=`".to_owned()),
        ("tLT", None) if is_class => (last, "expected a superclass after `<`".to_owned()),
        (
            "tPLUS" | "tMINUS" | "tSTAR2" | "tDIVIDE" | "tPERCENT" | "tLT" | "tGT" | "tLEQ"
            | "tGEQ" | "tEQ" | "tNEQ" | "tMATCH" | "tNMATCH" | "tANDOP" | "tOROP" | "tLSHFT"
            | "tRSHFT",
            _,
        ) => (
            start,
            format!("unexpected {name}; expected an expression after the operator"),
        ),
        ("tCOMMA", None) if token.kind == "tCOMMA" => (
            (statement[0].begin, previous.end),
            "unexpected write target".to_owned(),
        ),
        ("tCOMMA", None) => (last, format!("unexpected {name}; expected an argument")),
        ("tCOMMA", Some(Bracket::Arguments)) if token.kind == "tCOMMA" => (
            start,
            "unexpected ','; expected a `]` to close the array".to_owned(),
        ),
        ("tCOMMA", Some(Bracket::Array)) => (
            last,
            "expected an expression for the array element".to_owned(),
        ),
        ("tRBRACK" | "tINTEGER" | "tSTRING" | "tSTRING_END", _) if token.kind == "tEQL" => {
            (start, "unexpected '='; target cannot be written".to_owned())
        }
        (_, Some(Bracket::Parameters)) => (
            start,
            format!("unexpected {name}; expected a `)` to close the parameters"),
        ),
        (kind, _) if !is_continued && !ends_expression(kind) => return None,
        (_, Some(Bracket::Arguments)) => (start, arguments),
        (_, Some(Bracket::Array)) => (
            gap,
            format!("unexpected {name}; expected a `,` separator for the array elements"),
        ),
        (_, Some(Bracket::Index)) => (gap, "expected a matching `]`".to_owned()),
        (_, Some(Bracket::Group)) => (gap, "expected a matching `)`".to_owned()),
        (_, Some(Bracket::Hash(begin))) => (
            (begin, begin + 1),
            "expected a `}` to close the hash literal".to_owned(),
        ),
        (_, None) if is_class && statement.iter().any(|token| token.kind == "tLT") => {
            (gap, CLASS_HEADER.to_owned())
        }
        (_, None) => {
            let clause = statement
                .iter()
                .rfind(|token| matches!(token.kind, "kIF" | "kUNLESS" | "kELSIF" | "kFOR"));
            let message = match clause.map(|token| token.kind) {
                Some("kIF" | "kUNLESS" | "kELSIF") => "expected `then` or `;` or '\\n'".to_owned(),
                Some("kFOR") => format!(
                    "unexpected {name}; expected a 'do', newline, or ';' after the 'for' loop \
                     collection"
                ),
                _ => format!("unexpected {name}, expecting end-of-input"),
            };
            (start, message)
        }
    };
    Some(SyntaxError::new(span, message))
}

fn starts_statement(previous: &str) -> bool {
    matches!(
        previous,
        "tNL"
            | "tSEMI"
            | "kDO"
            | "kDO_BLOCK"
            | "kDO_COND"
            | "kDO_LAMBDA"
            | "kELSE"
            | "kBEGIN"
            | "kENSURE"
            | "kTHEN"
            | "tLCURLY"
    )
}

fn name(kind: &str, text: &str) -> String {
    let name = match kind {
        "tIDENTIFIER" => "local variable or method",
        "tFID" => "method name",
        "tCONSTANT" => "constant",
        "tIVAR" => "instance variable",
        "tGVAR" => "global variable",
        "tCVAR" => "class variable",
        "tINTEGER" => "integer",
        "tFLOAT" => "float",
        "tRATIONAL" => "rational",
        "tIMAGINARY" => "imaginary",
        "tLABEL" => "label",
        "tNL" => "newline",
        "tCHARACTER" => "character literal",
        "tSTRING" | "tSTRING_BEG" => "string literal",
        "tSYMBOL" | "tSYMBEG" => "symbol literal",
        "tREGEXP_BEG" => "regular expression beginning",
        "tXSTRING_BEG" => "backtick string literal",
        "tBACK_REF" => "back reference",
        "tNTH_REF" => "numbered reference",
        "tDOT2" | "tDOT3" | "tLSHFT" | "tRSHFT" | "tSTAR" | "tDSTAR" => text,
        _ => return format!("'{text}'"),
    };
    name.to_owned()
}

fn ends_expression(kind: &str) -> bool {
    matches!(
        kind,
        "tIDENTIFIER"
            | "tFID"
            | "tCONSTANT"
            | "tIVAR"
            | "tGVAR"
            | "tCVAR"
            | "tINTEGER"
            | "tFLOAT"
            | "tRATIONAL"
            | "tIMAGINARY"
            | "tCHARACTER"
            | "tSTRING"
            | "tSTRING_END"
            | "tSYMBOL"
            | "tREGEXP_OPT"
            | "tBACK_REF"
            | "tNTH_REF"
            | "tRPAREN"
            | "tRBRACK"
            | "tRCURLY"
            | "kEND"
            | "kNIL"
            | "kSELF"
            | "kTRUE"
            | "kFALSE"
            | "k__FILE__"
            | "k__LINE__"
            | "k__ENCODING__"
    )
}

#[derive(Clone, Copy)]
enum Bracket {
    Arguments,
    Parameters,
    Group,
    Array,
    Index,
    Hash(u32),
}

fn open_bracket(tokens: &[Token]) -> Option<Bracket> {
    let mut open = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let is_definition = || {
            tokens[..index]
                .iter()
                .rev()
                .take(4)
                .skip(1)
                .any(|token| token.kind == "kDEF")
        };
        open.push(match token.kind {
            "tLPAREN2" if is_definition() => Some(Bracket::Parameters),
            "tLPAREN2" => Some(Bracket::Arguments),
            "tLPAREN" | "tLPAREN_ARG" => Some(Bracket::Group),
            "tLBRACK" => Some(Bracket::Array),
            "tLBRACK2" => Some(Bracket::Index),
            "tLBRACE" => Some(Bracket::Hash(token.begin)),
            "tLCURLY" | "tLAMBEG" | "tSTRING_DBEG" => None,
            "kDEF" if is_endless(&tokens[index + 1..]) => continue,
            kind if expected_end(kind).is_some() => None,
            "tRPAREN" | "tRBRACK" | "tRCURLY" | "tSTRING_DEND" | "kEND" => {
                open.pop();
                continue;
            }
            _ => continue,
        });
    }
    open.last().copied().flatten()
}

fn unclosed(tokens: &[Token]) -> Option<SyntaxError> {
    let is_brace = |token: &Token| {
        matches!(
            token.kind,
            "tLCURLY" | "tLAMBEG" | "tLBRACE" | "tSTRING_DBEG"
        )
    };
    let mut open: Vec<Token> = Vec::new();
    let mut lambda = None;
    let mut unclosed = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let is_closed = match token.kind {
            "tLAMBDA" => {
                lambda = Some(*token);
                continue;
            }
            "kDO_LAMBDA" => {
                let Token { kind, .. } = *token;
                open.push(
                    lambda
                        .take()
                        .map_or(*token, |lambda| Token { kind, ..lambda }),
                );
                continue;
            }
            "kDEF" if is_endless(&tokens[index + 1..]) => continue,
            "kEND" => open.iter().rposition(|token| !is_brace(token)),
            "tRCURLY" | "tSTRING_DEND" => open.iter().rposition(is_brace),
            _ => {
                if token.kind == "tSTRING_DBEG" || expected_end(token.kind).is_some() {
                    open.push(*token);
                }
                continue;
            }
        };
        if let Some(index) = is_closed {
            unclosed.extend(open.drain(index..).skip(1));
        }
    }
    unclosed.extend(open);
    unclosed
        .into_iter()
        .filter_map(|token| {
            let message = format!("expected {}", expected_end(token.kind)?);
            Some(SyntaxError::new((token.begin, token.end), message))
        })
        .min_by_key(|error| error.begin)
}

fn is_endless(tokens: &[Token]) -> bool {
    let is_dot = |token: &Token| matches!(token.kind, "tDOT" | "tCOLON2");
    let name = if tokens.get(1).is_some_and(is_dot) {
        3
    } else {
        1
    };
    let mut rest = tokens.iter().skip(name).peekable();
    if rest
        .peek()
        .is_some_and(|token| token.kind.starts_with("tLPAREN"))
    {
        let mut depth = 0;
        rest.find(|token| {
            match token.kind {
                "tLPAREN" | "tLPAREN2" | "tLPAREN_ARG" => depth += 1,
                "tRPAREN" => depth -= 1,
                _ => {}
            }
            depth == 0
        });
    }
    rest.next().is_some_and(|token| token.kind == "tEQL")
}

fn expected_end(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "kCLASS" => "an `end` to close the `class` statement",
        "kMODULE" => "an `end` to close the `module` statement",
        "kDEF" => "an `end` to close the `def` statement",
        "kIF" | "kUNLESS" => "an `end` to close the conditional clause",
        "kWHILE" => "an `end` to close the `while` statement",
        "kUNTIL" => "an `end` to close the `until` statement",
        "kFOR" => "an `end` to close the `for` loop",
        "kCASE" => "an `end` to close the `case` statement",
        "kBEGIN" => "an `end` to close the `begin` statement",
        "kDO" | "kDO_BLOCK" => "a block beginning with `do` to end with `end`",
        "kDO_LAMBDA" => "a lambda block beginning with `do` to end with `end`",
        "tLCURLY" => "a block beginning with `{` to end with `}`",
        "tLAMBEG" => "a lambda block beginning with `{` to end with `}`",
        "tLBRACE" => "a `}` to close the hash literal",
        _ => return None,
    })
}
