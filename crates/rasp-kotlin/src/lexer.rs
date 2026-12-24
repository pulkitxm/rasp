mod chars;

use crate::budget::Budget;
use crate::kind::{
    ABSTRACT_KEYWORD, ACTUAL_KEYWORD, ALL_KEYWORD, AND, ANDAND, ANNOTATION_KEYWORD, ARROW,
    AS_KEYWORD, AS_SAFE, AT, BAD_CHARACTER, BLOCK_COMMENT, BREAK_KEYWORD, BY_KEYWORD,
    CATCH_KEYWORD, CHARACTER_LITERAL, CLASS_KEYWORD, CLOSING_QUOTE, COLON, COLONCOLON, COMMA,
    COMPANION_KEYWORD, CONST_KEYWORD, CONSTRUCTOR_KEYWORD, CONTEXT_KEYWORD, CONTINUE_KEYWORD,
    CONTRACT_KEYWORD, CROSSINLINE_KEYWORD, DANGLING_NEWLINE, DATA_KEYWORD, DELEGATE_KEYWORD, DIV,
    DIVEQ, DO_KEYWORD, DOT, DOUBLE_ARROW, DOUBLE_SEMICOLON, DYNAMIC_KEYWORD, ELSE_KEYWORD,
    ENUM_KEYWORD, EOL_COMMENT, EQ, EQEQ, EQEQEQ, ERROR_KEYWORD, ESCAPE_SEQUENCE, EXCL, EXCLEQ,
    EXCLEQEQEQ, EXPECT_KEYWORD, EXTERNAL_KEYWORD, FALSE_KEYWORD, FIELD_IDENTIFIER, FIELD_KEYWORD,
    FILE_KEYWORD, FINAL_KEYWORD, FINALLY_KEYWORD, FLOAT_LITERAL, FOR_KEYWORD, FUN_KEYWORD,
    GET_KEYWORD, GT, GTEQ, HASH, IDENTIFIER, IF_KEYWORD, IMPORT_KEYWORD, IN_KEYWORD, INFIX_KEYWORD,
    INIT_KEYWORD, INLINE_KEYWORD, INNER_KEYWORD, INTEGER_LITERAL, INTERFACE_KEYWORD,
    INTERNAL_KEYWORD, INTERPOLATION_PREFIX, IS_KEYWORD, KDOC, Kind, KindSet, LATEINIT_KEYWORD,
    LBRACE, LBRACKET, LONG_TEMPLATE_ENTRY_END, LONG_TEMPLATE_ENTRY_START, LPAR, LT, LTEQ, MINUS,
    MINUSEQ, MINUSMINUS, MUL, MULTEQ, NOINLINE_KEYWORD, NOT_IN, NOT_IS, NULL_KEYWORD,
    OBJECT_KEYWORD, OPEN_KEYWORD, OPEN_QUOTE, OPERATOR_KEYWORD, OR, OROR, OUT_KEYWORD,
    OVERRIDE_KEYWORD, PACKAGE_KEYWORD, PARAM_KEYWORD, PERC, PERCEQ, PLUS, PLUSEQ, PLUSPLUS,
    PRIVATE_KEYWORD, PROPERTY_KEYWORD, PROTECTED_KEYWORD, PUBLIC_KEYWORD, QUEST, RANGE,
    RANGE_UNTIL, RBRACE, RBRACKET, RECEIVER_KEYWORD, REGULAR_STRING_PART, REIFIED_KEYWORD,
    RESERVED, RETURN_KEYWORD, RPAR, SEALED_KEYWORD, SEMICOLON, SET_KEYWORD, SETPARAM_KEYWORD,
    SHEBANG_COMMENT, SHORT_TEMPLATE_ENTRY_START, SUPER_KEYWORD, SUSPEND_KEYWORD, TAILREC_KEYWORD,
    THIS_KEYWORD, THROW_KEYWORD, TRUE_KEYWORD, TRY_KEYWORD, TYPEALIAS_KEYWORD, TYPEOF_KEYWORD,
    VAL_KEYWORD, VALUE_KEYWORD, VAR_KEYWORD, VARARG_KEYWORD, WHEN_KEYWORD, WHERE_KEYWORD,
    WHILE_KEYWORD, WHITE_SPACE,
};

pub use chars::is_java_letter;
use chars::{is_identifier_part, is_letter};

pub const SOFT_KEYWORDS: KindSet = KindSet::new(&[
    FILE_KEYWORD,
    IMPORT_KEYWORD,
    WHERE_KEYWORD,
    BY_KEYWORD,
    GET_KEYWORD,
    SET_KEYWORD,
    ABSTRACT_KEYWORD,
    ENUM_KEYWORD,
    CONTRACT_KEYWORD,
    OPEN_KEYWORD,
    INNER_KEYWORD,
    OVERRIDE_KEYWORD,
    PRIVATE_KEYWORD,
    PUBLIC_KEYWORD,
    INTERNAL_KEYWORD,
    PROTECTED_KEYWORD,
    CATCH_KEYWORD,
    FINALLY_KEYWORD,
    OUT_KEYWORD,
    FINAL_KEYWORD,
    VARARG_KEYWORD,
    REIFIED_KEYWORD,
    DYNAMIC_KEYWORD,
    COMPANION_KEYWORD,
    CONSTRUCTOR_KEYWORD,
    INIT_KEYWORD,
    SEALED_KEYWORD,
    FIELD_KEYWORD,
    PROPERTY_KEYWORD,
    RECEIVER_KEYWORD,
    PARAM_KEYWORD,
    SETPARAM_KEYWORD,
    DELEGATE_KEYWORD,
    ALL_KEYWORD,
    LATEINIT_KEYWORD,
    DATA_KEYWORD,
    INLINE_KEYWORD,
    NOINLINE_KEYWORD,
    TAILREC_KEYWORD,
    EXTERNAL_KEYWORD,
    ANNOTATION_KEYWORD,
    CROSSINLINE_KEYWORD,
    CONST_KEYWORD,
    OPERATOR_KEYWORD,
    INFIX_KEYWORD,
    SUSPEND_KEYWORD,
    EXPECT_KEYWORD,
    ACTUAL_KEYWORD,
    VALUE_KEYWORD,
    CONTEXT_KEYWORD,
    ERROR_KEYWORD,
]);

pub const HARD_KEYWORDS: KindSet = KindSet::new(&[
    PACKAGE_KEYWORD,
    AS_KEYWORD,
    TYPEALIAS_KEYWORD,
    CLASS_KEYWORD,
    INTERFACE_KEYWORD,
    THIS_KEYWORD,
    SUPER_KEYWORD,
    VAL_KEYWORD,
    VAR_KEYWORD,
    FUN_KEYWORD,
    FOR_KEYWORD,
    NULL_KEYWORD,
    TRUE_KEYWORD,
    FALSE_KEYWORD,
    IS_KEYWORD,
    IN_KEYWORD,
    THROW_KEYWORD,
    RETURN_KEYWORD,
    BREAK_KEYWORD,
    CONTINUE_KEYWORD,
    OBJECT_KEYWORD,
    IF_KEYWORD,
    ELSE_KEYWORD,
    WHILE_KEYWORD,
    DO_KEYWORD,
    TRY_KEYWORD,
    WHEN_KEYWORD,
    NOT_IN,
    NOT_IS,
    AS_SAFE,
    TYPEOF_KEYWORD,
]);

fn keyword_a_to_d(word: &str) -> Kind {
    match word {
        "abstract" => ABSTRACT_KEYWORD,
        "actual" => ACTUAL_KEYWORD,
        "all" => ALL_KEYWORD,
        "annotation" => ANNOTATION_KEYWORD,
        "as" => AS_KEYWORD,
        "break" => BREAK_KEYWORD,
        "by" => BY_KEYWORD,
        "catch" => CATCH_KEYWORD,
        "class" => CLASS_KEYWORD,
        "companion" => COMPANION_KEYWORD,
        "const" => CONST_KEYWORD,
        "constructor" => CONSTRUCTOR_KEYWORD,
        "context" => CONTEXT_KEYWORD,
        "continue" => CONTINUE_KEYWORD,
        "contract" => CONTRACT_KEYWORD,
        "crossinline" => CROSSINLINE_KEYWORD,
        "data" => DATA_KEYWORD,
        "delegate" => DELEGATE_KEYWORD,
        "do" => DO_KEYWORD,
        "dynamic" => DYNAMIC_KEYWORD,
        _ => IDENTIFIER,
    }
}

fn keyword_e_to_i(word: &str) -> Kind {
    match word {
        "else" => ELSE_KEYWORD,
        "enum" => ENUM_KEYWORD,
        "error" => ERROR_KEYWORD,
        "expect" => EXPECT_KEYWORD,
        "external" => EXTERNAL_KEYWORD,
        "false" => FALSE_KEYWORD,
        "field" => FIELD_KEYWORD,
        "file" => FILE_KEYWORD,
        "final" => FINAL_KEYWORD,
        "finally" => FINALLY_KEYWORD,
        "for" => FOR_KEYWORD,
        "fun" => FUN_KEYWORD,
        "get" => GET_KEYWORD,
        "if" => IF_KEYWORD,
        "import" => IMPORT_KEYWORD,
        "in" => IN_KEYWORD,
        "infix" => INFIX_KEYWORD,
        "init" => INIT_KEYWORD,
        "inline" => INLINE_KEYWORD,
        "inner" => INNER_KEYWORD,
        "interface" => INTERFACE_KEYWORD,
        "internal" => INTERNAL_KEYWORD,
        "is" => IS_KEYWORD,
        _ => IDENTIFIER,
    }
}

fn keyword_l_to_r(word: &str) -> Kind {
    match word {
        "lateinit" => LATEINIT_KEYWORD,
        "noinline" => NOINLINE_KEYWORD,
        "null" => NULL_KEYWORD,
        "object" => OBJECT_KEYWORD,
        "open" => OPEN_KEYWORD,
        "operator" => OPERATOR_KEYWORD,
        "out" => OUT_KEYWORD,
        "override" => OVERRIDE_KEYWORD,
        "package" => PACKAGE_KEYWORD,
        "param" => PARAM_KEYWORD,
        "private" => PRIVATE_KEYWORD,
        "property" => PROPERTY_KEYWORD,
        "protected" => PROTECTED_KEYWORD,
        "public" => PUBLIC_KEYWORD,
        "receiver" => RECEIVER_KEYWORD,
        "reified" => REIFIED_KEYWORD,
        "return" => RETURN_KEYWORD,
        _ => IDENTIFIER,
    }
}

fn keyword_s_to_w(word: &str) -> Kind {
    match word {
        "sealed" => SEALED_KEYWORD,
        "set" => SET_KEYWORD,
        "setparam" => SETPARAM_KEYWORD,
        "super" => SUPER_KEYWORD,
        "suspend" => SUSPEND_KEYWORD,
        "tailrec" => TAILREC_KEYWORD,
        "this" => THIS_KEYWORD,
        "throw" => THROW_KEYWORD,
        "true" => TRUE_KEYWORD,
        "try" => TRY_KEYWORD,
        "typealias" => TYPEALIAS_KEYWORD,
        "typeof" => TYPEOF_KEYWORD,
        "val" => VAL_KEYWORD,
        "value" => VALUE_KEYWORD,
        "var" => VAR_KEYWORD,
        "vararg" => VARARG_KEYWORD,
        "when" => WHEN_KEYWORD,
        "where" => WHERE_KEYWORD,
        "while" => WHILE_KEYWORD,
        _ => IDENTIFIER,
    }
}

pub fn keyword(word: &str) -> Kind {
    if !(2..=11).contains(&word.len()) {
        return IDENTIFIER;
    }
    match word.as_bytes().first() {
        Some(b'a'..=b'd') => keyword_a_to_d(word),
        Some(b'e'..=b'i') => keyword_e_to_i(word),
        Some(b'l'..=b'r') => keyword_l_to_r(word),
        Some(b's'..=b'w') => keyword_s_to_w(word),
        _ => IDENTIFIER,
    }
}

#[derive(Default)]
pub struct Tokens {
    pub kinds: Vec<Kind>,
    pub soft: Vec<Kind>,
    pub starts: Vec<u32>,
}

impl Tokens {
    pub fn clear(&mut self) {
        self.kinds.clear();
        self.soft.clear();
        self.starts.clear();
    }

    pub const fn len(&self) -> usize {
        self.kinds.len()
    }

    pub const fn memory(&self) -> usize {
        (self.kinds.capacity() + self.soft.capacity()) * size_of::<Kind>()
            + self.starts.capacity() * size_of::<u32>()
    }

    pub fn push(&mut self, kind: Kind, start: usize) {
        self.push_with_soft(kind, IDENTIFIER, start);
    }

    fn push_with_soft(&mut self, kind: Kind, soft: Kind, start: usize) {
        self.kinds.push(kind);
        self.soft.push(soft);
        self.starts.push(offset(start));
    }

    pub fn finish(&mut self, end: usize) {
        self.starts.push(offset(end));
    }
}

pub fn offset(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Code,
    LongTemplate,
    UnmatchedBacktick,
    Text,
    RawText,
}

#[derive(Clone, Copy)]
struct State {
    mode: Mode,
    braces: u32,
    prefix: usize,
}

struct Lexer<'a, 't> {
    text: &'a str,
    bytes: &'a [u8],
    base: usize,
    position: usize,
    state: State,
    states: Vec<State>,
    out: &'t mut Tokens,
}

pub fn lex(text: &str, base: usize, out: &mut Tokens, limits: &mut Budget) {
    let mut lexer = Lexer {
        text,
        bytes: text.as_bytes(),
        base,
        position: 0,
        state: State {
            mode: Mode::Code,
            braces: 0,
            prefix: 0,
        },
        states: Vec::new(),
        out,
    };
    while lexer.position < lexer.bytes.len() && limits.step(|| lexer.out.memory()).is_ok() {
        match lexer.state.mode {
            Mode::Text => lexer.text_token(false),
            Mode::RawText => lexer.text_token(true),
            Mode::Code | Mode::LongTemplate | Mode::UnmatchedBacktick => lexer.code_token(),
        }
    }
    lexer.out.finish(base + text.len());
}

pub fn run_length(bytes: &[u8], start: usize, byte: u8) -> usize {
    bytes
        .iter()
        .skip(start)
        .take_while(|current| **current == byte)
        .count()
}

pub fn quoted_name_end(bytes: &[u8], quote: usize) -> Option<usize> {
    let name = bytes.get(quote + 1..)?;
    let length = name.iter().position(|byte| matches!(byte, b'`' | b'\n'))?;
    (length > 0 && name.get(length) == Some(&b'`')).then_some(quote + length + 2)
}

impl Lexer<'_, '_> {
    fn byte(&self, position: usize) -> u8 {
        self.bytes.get(position).copied().unwrap_or(0)
    }

    fn starts_with(&self, prefix: &[u8]) -> bool {
        self.bytes
            .get(self.position..)
            .is_some_and(|rest| rest.starts_with(prefix))
    }

    fn char_at(&self, position: usize) -> Option<char> {
        self.text.get(position..)?.chars().next()
    }

    fn emit(&mut self, kind: Kind, end: usize) {
        self.out.push(kind, self.base + self.position);
        self.position = end;
    }

    fn emit_length(&mut self, kind: Kind, length: usize) {
        self.emit(kind, self.position + length);
    }

    fn push_state(&mut self, mode: Mode, prefix: usize) {
        self.states.push(self.state);
        self.state = State {
            mode,
            braces: 0,
            prefix,
        };
    }

    fn pop_state(&mut self) {
        if let Some(state) = self.states.pop() {
            self.state = state;
        }
    }

    fn identifier_part_end(&self, mut position: usize) -> usize {
        loop {
            let byte = self.byte(position);
            if byte.is_ascii_alphanumeric() || byte == b'_' {
                position += 1;
            } else if byte < 0x80 {
                return position;
            } else {
                match self.char_at(position) {
                    Some(c) if is_identifier_part(c) => position += c.len_utf8(),
                    _ => return position,
                }
            }
        }
    }

    fn plain_identifier_end(&self, position: usize) -> Option<usize> {
        let byte = self.byte(position);
        if byte < 0x80 {
            if !byte.is_ascii_alphabetic() && byte != b'_' {
                return None;
            }
            return Some(self.identifier_part_end(position + 1));
        }
        let c = self.char_at(position)?;
        is_letter(c).then(|| self.identifier_part_end(position + c.len_utf8()))
    }

    fn escaped_identifier_end(&self, position: usize) -> Option<usize> {
        if self.byte(position) != b'`' {
            return None;
        }
        quoted_name_end(self.bytes, position)
    }

    fn identifier_end(&self, position: usize) -> Option<usize> {
        self.plain_identifier_end(position)
            .or_else(|| self.escaped_identifier_end(position))
    }

    fn code_token(&mut self) {
        let start = self.position;
        match self.byte(start) {
            b' ' | b'\n' | b'\t' | 0x0c => {
                let mut end = start + 1;
                while matches!(self.byte(end), b' ' | b'\n' | b'\t' | 0x0c) {
                    end += 1;
                }
                self.emit(WHITE_SPACE, end);
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.word(),
            b'0'..=b'9' => self.number(),
            b'"' => self.open_quote(0),
            b'$' => self.dollar(),
            b'\'' => self.character(),
            b'`' => {
                if let Some(end) = self.escaped_identifier_end(start) {
                    self.emit(IDENTIFIER, end);
                } else {
                    self.emit_length(BAD_CHARACTER, 1);
                    self.push_state(Mode::UnmatchedBacktick, 0);
                }
            }
            b'/' => self.slash(),
            b'.' => self.dot(),
            b'!' => self.exclamation(),
            b'{' => {
                self.state.braces += 1;
                self.emit_length(LBRACE, 1);
            }
            b'}' => self.closing_brace(),
            b'#' => {
                let end = self.line_end(start);
                if start == 0 && self.byte(1) == b'!' && end < self.bytes.len() {
                    self.emit(SHEBANG_COMMENT, end);
                } else {
                    self.emit_length(HASH, 1);
                }
            }
            0..=0x7f => self.operator(),
            _ => self.other(),
        }
    }

    fn line_end(&self, position: usize) -> usize {
        self.bytes
            .iter()
            .skip(position)
            .position(|byte| *byte == b'\n')
            .map_or(self.bytes.len(), |length| position + length)
    }

    fn word(&mut self) {
        let end = self.identifier_part_end(self.position + 1);
        let start = self.position;
        let mut kind = self.text.get(start..end).map_or(BAD_CHARACTER, keyword);
        if kind == AS_KEYWORD && self.byte(end) == b'?' {
            self.emit(AS_SAFE, end + 1);
            return;
        }
        let mut soft = IDENTIFIER;
        if SOFT_KEYWORDS.contains(kind) {
            soft = kind;
            kind = IDENTIFIER;
        }
        self.out.push_with_soft(kind, soft, self.base + start);
        self.position = end;
    }

    fn other(&mut self) {
        let start = self.position;
        if let Some(end) = self.plain_identifier_end(start) {
            self.emit(IDENTIFIER, end);
        } else {
            let length = self.char_at(start).map_or(1, char::len_utf8);
            self.emit_length(BAD_CHARACTER, length);
        }
    }

    fn open_quote(&mut self, prefix: usize) {
        if prefix > 0 {
            self.emit_length(INTERPOLATION_PREFIX, prefix);
        }
        let raw = self.starts_with(b"\"\"\"");
        let mode = if raw { Mode::RawText } else { Mode::Text };
        self.push_state(mode, prefix.max(1));
        self.emit_length(OPEN_QUOTE, if raw { 3 } else { 1 });
    }

    fn dollar(&mut self) {
        let start = self.position;
        let count = run_length(self.bytes, start, b'$');
        if self.byte(start + count) == b'"' {
            self.open_quote(count);
        } else if let Some(end) = self.identifier_end(start + 1) {
            self.emit(FIELD_IDENTIFIER, end);
        } else {
            self.emit_length(BAD_CHARACTER, 1);
            for _ in 2..count {
                self.emit_length(BAD_CHARACTER, 1);
            }
        }
    }

    fn character(&mut self) {
        let mut end = self.position + 1;
        loop {
            match self.byte(end) {
                b'\'' => {
                    end += 1;
                    break;
                }
                b'\\' => {
                    end += 1;
                    match self.bytes.get(end) {
                        None | Some(b'\n') => break,
                        Some(_) => end += 1,
                    }
                }
                b'\n' => break,
                _ if end >= self.bytes.len() => break,
                _ => end += 1,
            }
        }
        self.emit(CHARACTER_LITERAL, end);
    }

    fn slash(&mut self) {
        let start = self.position;
        match self.byte(start + 1) {
            b'/' => self.emit(EOL_COMMENT, self.line_end(start)),
            b'*' => self.block_comment(),
            b'=' => self.emit_length(DIVEQ, 2),
            _ => self.emit_length(DIV, 1),
        }
    }

    fn block_comment(&mut self) {
        let start = self.position;
        if self.starts_with(b"/**/") {
            self.emit_length(BLOCK_COMMENT, 4);
            return;
        }
        let documentation = self.starts_with(b"/**");
        let (kind, mut end) = if documentation {
            (KDOC, start + 3)
        } else {
            (BLOCK_COMMENT, start + 2)
        };
        let mut depth = 0_usize;
        while end < self.bytes.len() {
            match (self.byte(end), self.byte(end + 1)) {
                (b'/', b'*') => {
                    depth += 1;
                    end += 2;
                }
                (b'*', b'/') => {
                    end += 2;
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                }
                _ => end += 1,
            }
        }
        self.emit(kind, end);
    }

    fn dot(&mut self) {
        let start = self.position;
        if self.byte(start + 1).is_ascii_digit() {
            let end = self.fraction_end(start);
            self.emit(FLOAT_LITERAL, end);
        } else if self.byte(start + 1) != b'.' {
            self.emit_length(DOT, 1);
        } else {
            match self.byte(start + 2) {
                b'.' => self.emit_length(RESERVED, 3),
                b'<' => self.emit_length(RANGE_UNTIL, 3),
                _ => self.emit_length(RANGE, 2),
            }
        }
    }

    fn exclamation(&mut self) {
        let start = self.position;
        match (self.byte(start + 1), self.byte(start + 2)) {
            (b'=', b'=') => self.emit_length(EXCLEQEQEQ, 3),
            (b'=', _) => self.emit_length(EXCLEQ, 2),
            (b'i', b'n' | b's') => match self.bytes.get(start + 3) {
                Some(_) => self.negated_word(),
                None => self.emit_length(self.negated_kind(), 3),
            },
            _ => self.emit_length(EXCL, 1),
        }
    }

    fn negated_kind(&self) -> Kind {
        if self.byte(self.position + 2) == b'n' {
            NOT_IN
        } else {
            NOT_IS
        }
    }

    fn negated_word(&mut self) {
        match self.char_at(self.position + 3) {
            Some(c) if is_identifier_part(c) => self.emit_length(EXCL, c.len_utf16()),
            _ => self.emit_length(self.negated_kind(), 3),
        }
    }

    fn closing_brace(&mut self) {
        if self.state.mode != Mode::LongTemplate {
            self.emit_length(RBRACE, 1);
        } else if self.state.braces == 0 {
            self.emit_length(LONG_TEMPLATE_ENTRY_END, 1);
            self.pop_state();
        } else {
            self.state.braces -= 1;
            self.emit_length(RBRACE, 1);
        }
    }

    fn operator(&mut self) {
        let start = self.position;
        let next = self.byte(start + 1);
        let (kind, length) = match (self.byte(start), next) {
            (b'=', b'=') if self.byte(start + 2) == b'=' => (EQEQEQ, 3),
            (b'=', b'=') => (EQEQ, 2),
            (b'=', b'>') => (DOUBLE_ARROW, 2),
            (b'=', _) => (EQ, 1),
            (b'+', b'+') => (PLUSPLUS, 2),
            (b'+', b'=') => (PLUSEQ, 2),
            (b'+', _) => (PLUS, 1),
            (b'-', b'-') => (MINUSMINUS, 2),
            (b'-', b'=') => (MINUSEQ, 2),
            (b'-', b'>') => (ARROW, 2),
            (b'-', _) => (MINUS, 1),
            (b'<', b'=') => (LTEQ, 2),
            (b'<', _) => (LT, 1),
            (b'>', b'=') => (GTEQ, 2),
            (b'>', _) => (GT, 1),
            (b'&', b'&') => (ANDAND, 2),
            (b'&', _) => (AND, 1),
            (b'|', b'|') => (OROR, 2),
            (b'|', _) => (OR, 1),
            (b'*', b'=') => (MULTEQ, 2),
            (b'*', _) => (MUL, 1),
            (b'%', b'=') => (PERCEQ, 2),
            (b'%', _) => (PERC, 1),
            (b':', b':') => (COLONCOLON, 2),
            (b':', _) => (COLON, 1),
            (b';', b';') => (DOUBLE_SEMICOLON, 2),
            (b';', _) => (SEMICOLON, 1),
            (b'[', _) => (LBRACKET, 1),
            (b']', _) => (RBRACKET, 1),
            (b'(', _) => (LPAR, 1),
            (b')', _) => (RPAR, 1),
            (b'?', _) => (QUEST, 1),
            (b',', _) => (COMMA, 1),
            (b'@', _) => (AT, 1),
            _ => (BAD_CHARACTER, 1),
        };
        self.emit_length(kind, length);
    }

    fn digits_end(&self, mut position: usize, accepts: fn(u8) -> bool) -> usize {
        while accepts(self.byte(position)) || self.byte(position) == b'_' {
            position += 1;
        }
        position
    }

    fn integer_suffix_end(&self, mut position: usize) -> usize {
        if matches!(self.byte(position), b'u' | b'U') {
            position += 1;
        }
        if matches!(self.byte(position), b'l' | b'L') {
            position += 1;
        }
        position
    }

    fn exponent_end(&self, position: usize) -> usize {
        if !matches!(self.byte(position), b'e' | b'E') {
            return position;
        }
        let mut end = position + 1;
        if matches!(self.byte(end), b'+' | b'-') {
            end += 1;
        }
        self.digits_end(end, |byte| byte.is_ascii_digit())
    }

    fn fraction_end(&self, dot: usize) -> usize {
        let digits = self.digits_end(dot + 1, |byte| byte.is_ascii_digit());
        let end = self.exponent_end(digits);
        if matches!(self.byte(end), b'f' | b'F') {
            end + 1
        } else {
            end
        }
    }

    fn number(&mut self) {
        let start = self.position;
        if self.byte(start) == b'0' {
            let accepts: Option<fn(u8) -> bool> = match self.byte(start + 1) {
                b'x' | b'X' => Some(|byte| byte.is_ascii_hexdigit()),
                b'b' | b'B' => Some(|byte| byte.is_ascii_digit()),
                _ => None,
            };
            if let Some(accepts) = accepts {
                let digits = self.digits_end(start + 2, accepts);
                self.emit(INTEGER_LITERAL, self.integer_suffix_end(digits));
                return;
            }
        }
        let digits = self.digits_end(start, |byte| byte.is_ascii_digit());
        if self.byte(digits) == b'.' && self.byte(digits + 1).is_ascii_digit() {
            self.emit(FLOAT_LITERAL, self.fraction_end(digits));
            return;
        }
        let exponent = self.exponent_end(digits);
        if matches!(self.byte(exponent), b'f' | b'F') {
            self.emit(FLOAT_LITERAL, exponent + 1);
        } else if exponent > digits {
            self.emit(FLOAT_LITERAL, exponent);
        } else {
            self.emit(INTEGER_LITERAL, self.integer_suffix_end(digits));
        }
    }

    fn text_token(&mut self, raw: bool) {
        let start = self.position;
        match self.byte(start) {
            b'"' => self.text_quote(raw),
            b'$' => self.text_dollar(),
            b'\n' | b'\\' if raw => self.emit_length(REGULAR_STRING_PART, 1),
            b'\n' => {
                self.pop_state();
                self.emit_length(DANGLING_NEWLINE, 0);
            }
            b'\\' => self.text_escape(),
            _ => {
                let end = self
                    .bytes
                    .iter()
                    .skip(start)
                    .position(|byte| matches!(byte, b'"' | b'$' | b'\n' | b'\\'))
                    .map_or(self.bytes.len(), |length| start + length);
                self.emit(REGULAR_STRING_PART, end);
            }
        }
    }

    fn text_quote(&mut self, raw: bool) {
        if !raw {
            self.pop_state();
            self.emit_length(CLOSING_QUOTE, 1);
            return;
        }
        match run_length(self.bytes, self.position, b'"') {
            3 => {
                self.pop_state();
                self.emit_length(CLOSING_QUOTE, 3);
            }
            count if count > 3 => self.emit_length(REGULAR_STRING_PART, count - 3),
            _ => self.emit_length(REGULAR_STRING_PART, 1),
        }
    }

    fn text_escape(&mut self) {
        let start = self.position;
        if matches!(self.bytes.get(start + 1), None | Some(b'\n')) {
            self.emit_length(BAD_CHARACTER, 1);
            return;
        }
        let digits = self.bytes.get(start + 2..start + 6);
        if self.byte(start + 1) == b'u'
            && digits.is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit))
        {
            self.emit_length(ESCAPE_SEQUENCE, 6);
            return;
        }
        let length = self.char_at(start + 1).map_or(1, char::len_utf8);
        self.emit_length(ESCAPE_SEQUENCE, 1 + length);
    }

    fn text_dollar(&mut self) {
        let start = self.position;
        let count = run_length(self.bytes, start, b'$');
        let after = start + count;
        let long = self.byte(after) == b'{';
        let name = if long {
            None
        } else {
            self.identifier_end(after)
        };
        let required = self.state.prefix;
        if (!long && name.is_none()) || count < required {
            self.emit_length(REGULAR_STRING_PART, count);
        } else if count > required {
            self.emit_length(REGULAR_STRING_PART, count - required);
        } else if let Some(end) = name {
            self.emit_length(SHORT_TEMPLATE_ENTRY_START, count);
            self.short_template_name(end);
        } else {
            self.emit_length(LONG_TEMPLATE_ENTRY_START, count + 1);
            self.push_state(Mode::LongTemplate, 0);
        }
    }

    fn short_template_name(&mut self, end: usize) {
        let start = self.position;
        let word = self.text.get(start..end).map_or(BAD_CHARACTER, keyword);
        if word == THIS_KEYWORD {
            self.emit(THIS_KEYWORD, end);
            return;
        }
        let soft = if SOFT_KEYWORDS.contains(word) {
            word
        } else {
            IDENTIFIER
        };
        self.out.push_with_soft(IDENTIFIER, soft, self.base + start);
        self.position = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(text: &str) -> Vec<(Kind, &str)> {
        let mut out = Tokens::default();
        lex(text, 0, &mut out, &mut crate::budget::Budget::default());
        assert_eq!(out.starts.len(), out.kinds.len() + 1, "{text:?}");
        out.kinds
            .iter()
            .zip(out.starts.windows(2))
            .map(|(kind, range)| {
                let part = text.get(range[0] as usize..range[1] as usize);
                (*kind, part.unwrap())
            })
            .collect()
    }

    #[test]
    fn unfinished_code_is_split_at_whole_characters() {
        for (text, expected) in [
            ("", vec![]),
            ("'\\\u{e9}", vec![(CHARACTER_LITERAL, "'\\\u{e9}")]),
            ("'\\", vec![(CHARACTER_LITERAL, "'\\")]),
            ("/*\u{e9}/", vec![(BLOCK_COMMENT, "/*\u{e9}/")]),
            ("/**", vec![(KDOC, "/**")]),
            (
                "`\u{e9}",
                vec![(BAD_CHARACTER, "`"), (IDENTIFIER, "\u{e9}")],
            ),
            ("\u{1f600}", vec![(BAD_CHARACTER, "\u{1f600}")]),
            (
                "\"\\u12\u{e9}",
                vec![
                    (OPEN_QUOTE, "\""),
                    (ESCAPE_SEQUENCE, "\\u"),
                    (REGULAR_STRING_PART, "12\u{e9}"),
                ],
            ),
            (
                "\"\\\u{1f600}\n",
                vec![
                    (OPEN_QUOTE, "\""),
                    (ESCAPE_SEQUENCE, "\\\u{1f600}"),
                    (DANGLING_NEWLINE, ""),
                    (WHITE_SPACE, "\n"),
                ],
            ),
            (
                "\"\"\"\"\"",
                vec![
                    (OPEN_QUOTE, "\"\"\""),
                    (REGULAR_STRING_PART, "\""),
                    (REGULAR_STRING_PART, "\""),
                ],
            ),
            (
                "0x\u{e9}",
                vec![(INTEGER_LITERAL, "0x"), (IDENTIFIER, "\u{e9}")],
            ),
            ("!is\u{e9}", vec![(EXCL, "!"), (IDENTIFIER, "is\u{e9}")]),
            (
                "!is\u{1d49c}",
                vec![(EXCL, "!i"), (IDENTIFIER, "s\u{1d49c}")],
            ),
        ] {
            assert_eq!(tokens(text), expected, "{text:?}");
        }
    }

    #[test]
    fn runs_and_names_outside_the_text_are_empty() {
        for start in [2, 3, usize::MAX - 1] {
            assert_eq!(run_length(b"``", start, b'`'), 0);
            assert_eq!(quoted_name_end(b"``", start), None);
        }
        assert_eq!(quoted_name_end(b"``", 0), None);
        assert_eq!(quoted_name_end(b"`a\n`", 0), None);
        assert_eq!(quoted_name_end("`\u{e9}`".as_bytes(), 0), Some(4));
    }
}
