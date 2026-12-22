/*! The token stream of the formatter, ported from `clang/lib/Format/FormatTokenLexer.cpp`, the
on and off comments of `clang/lib/Format/Format.cpp` and `clang/lib/Format/BreakableToken.cpp`, and
the pattern syntax of `llvm/lib/Support/regcomp.c`, of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::fmt::Write as _;

use regex::bytes::Regex;
use rustc_hash::FxHashMap;

use crate::encoding::column_width_with_tabs;
use crate::kinds::{Kind, LangOpts, Pp, TT};
use crate::raw_lexer::{RawLexer, is_horizontal_whitespace, is_vertical_whitespace, is_whitespace};
use crate::style::{FormatStyle, LanguageKind};
use crate::token::{Arenas, FormatToken, OptTok, Tok};

const CONFLICT_MARKER_KIND: Kind = Kind::CodeCompletion;

fn is_clang_format_on_off(comment: &str, on: bool) -> bool {
    let (block, line) = if on {
        ("/* clang-format on */", "// clang-format on")
    } else {
        ("/* clang-format off */", "// clang-format off")
    };
    comment == block
        || comment
            .strip_prefix(line)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
}

#[must_use]
pub fn is_clang_format_on(comment: &str) -> bool {
    is_clang_format_on_off(comment, true)
}

#[must_use]
pub fn is_clang_format_off(comment: &str) -> bool {
    is_clang_format_on_off(comment, false)
}

fn trim_start(text: &str) -> &str {
    text.trim_start_matches([' ', '\t', '\n', '\x0b', '\x0c', '\r'])
}

pub fn switches_formatting(tok: &FormatToken<'_>) -> bool {
    let content = trim_start(tok.text.get().get(2..).unwrap_or_default());
    content.starts_with("clang-format on") || content.starts_with("clang-format off")
}

const REPEAT_MAX: u32 = 255;

struct PosixPattern<'a> {
    bytes: &'a [u8],
    pos: usize,
    out: String,
}

impl PosixPattern<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn rest(&self) -> &[u8] {
        self.bytes.get(self.pos..).unwrap_or_default()
    }

    fn eat(&mut self, text: &[u8]) -> bool {
        let found = self.rest().starts_with(text);
        if found {
            self.pos += text.len();
        }
        found
    }

    fn push(&mut self, byte: u8) {
        let _ = write!(self.out, "\\x{byte:02x}");
    }

    fn alternatives(&mut self, in_group: bool) -> Option<()> {
        loop {
            let mut is_empty = true;
            while self
                .peek()
                .is_some_and(|byte| byte != b'|' && !(in_group && byte == b')'))
            {
                is_empty &= !self.repeated()?;
            }
            if is_empty {
                return None;
            }
            if !self.eat(b"|") {
                return Some(());
            }
            self.out.push('|');
        }
    }

    fn starts_repetition(&self) -> bool {
        match self.peek() {
            Some(b'*' | b'+' | b'?') => true,
            Some(b'{') => self.rest().get(1).is_some_and(u8::is_ascii_digit),
            _ => false,
        }
    }

    fn repeated(&mut self) -> Option<bool> {
        self.out.push_str("(?:");
        let is_anchor = self.atom()?;
        self.out.push(')');
        if !self.starts_repetition() {
            return Some(true);
        }
        if is_anchor {
            return None;
        }
        let byte = self.peek()?;
        self.pos += 1;
        let mut keeps_atom = true;
        if byte == b'{' {
            keeps_atom = self.counted()?;
        } else {
            self.out.push(char::from(byte));
        }
        (!self.starts_repetition()).then_some(keeps_atom)
    }

    fn count(&mut self) -> Option<u32> {
        let mut count = 0;
        let mut digits = 0;
        while let Some(byte @ b'0'..=b'9') = self.peek()
            && count <= REPEAT_MAX
        {
            count = count * 10 + u32::from(byte - b'0');
            digits += 1;
            self.pos += 1;
        }
        (digits > 0 && count <= REPEAT_MAX).then_some(count)
    }

    fn counted(&mut self) -> Option<bool> {
        let low = self.count()?;
        let mut high = Some(low);
        if self.eat(b",") {
            high = None;
            if self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                high = Some(self.count()?);
            }
        }
        if !self.eat(b"}") || high.is_some_and(|high| high < low) {
            return None;
        }
        let _ = match high {
            Some(high) => write!(self.out, "{{{low},{high}}}"),
            None => write!(self.out, "{{{low},}}"),
        };
        Some(high != Some(0))
    }

    fn atom(&mut self) -> Option<bool> {
        let byte = self.peek()?;
        self.pos += 1;
        match byte {
            b'(' => {
                self.out.push('(');
                if self.peek()? != b')' {
                    self.alternatives(true)?;
                }
                if !self.eat(b")") {
                    return None;
                }
                self.out.push(')');
            }
            b'^' => {
                self.out.push('^');
                return Some(true);
            }
            b'$' => self.out.push('$'),
            b')' | b'|' | b'*' | b'+' | b'?' => return None,
            b'.' => self.out.push('.'),
            b'[' => self.bracket()?,
            b'\\' => {
                let escaped = self.peek()?;
                self.pos += 1;
                if matches!(escaped, b'1'..=b'9' | b'g') {
                    return None;
                }
                self.push(escaped);
            }
            b'{' if self.peek().is_some_and(|next| next.is_ascii_digit()) => return None,
            _ => self.push(byte),
        }
        Some(false)
    }

    fn bracket(&mut self) -> Option<()> {
        if self.eat(b"[:<:]]") {
            self.out.push_str("\\b{start}");
            return Some(());
        }
        if self.eat(b"[:>:]]") {
            self.out.push_str("\\b{end}");
            return Some(());
        }
        let mut set = [false; 256];
        let invert = self.eat(b"^");
        if self.eat(b"]") {
            set[usize::from(b']')] = true;
        } else if self.eat(b"-") {
            set[usize::from(b'-')] = true;
        }
        while self.peek().is_some_and(|byte| byte != b']') && !self.rest().starts_with(b"-]") {
            self.bracket_term(&mut set)?;
        }
        if self.eat(b"-") {
            set[usize::from(b'-')] = true;
        }
        if !self.eat(b"]") {
            return None;
        }
        if set.iter().all(|&member| member == invert) {
            self.out.push_str("[^\\x00-\\xff]");
            return Some(());
        }
        self.out.push('[');
        for (byte, &member) in (0..=u8::MAX).zip(&set) {
            if member != invert {
                self.push(byte);
            }
        }
        self.out.push(']');
        Some(())
    }

    fn bracket_term(&mut self, set: &mut [bool; 256]) -> Option<()> {
        if self.eat(b"[:") {
            let class = CLASSES.iter().find(|(name, _)| {
                self.rest()
                    .strip_prefix(name.as_bytes())
                    .is_some_and(|rest| rest.starts_with(b":]"))
            })?;
            self.pos += class.0.len() + 2;
            for (byte, member) in (0..=u8::MAX).zip(set.iter_mut()) {
                *member |= class.1(byte);
            }
            return Some(());
        }
        if self.eat(b"[=") {
            let byte = self.collating_element(b"=]")?;
            set[usize::from(byte)] = true;
            return Some(());
        }
        if self.peek() == Some(b'-') {
            return None;
        }
        let start = self.bracket_symbol()?;
        let mut end = start;
        if self.peek() == Some(b'-') && self.rest().get(1).is_some_and(|&byte| byte != b']') {
            self.pos += 1;
            end = if self.eat(b"-") {
                b'-'
            } else {
                self.bracket_symbol()?
            };
        }
        let (start, end) = (start.cast_signed(), end.cast_signed());
        if start > end {
            return None;
        }
        for byte in start..=end {
            set[usize::from(byte.cast_unsigned())] = true;
        }
        Some(())
    }

    fn bracket_symbol(&mut self) -> Option<u8> {
        if self.eat(b"[.") {
            return self.collating_element(b".]");
        }
        let byte = self.peek()?;
        self.pos += 1;
        Some(byte)
    }

    fn collating_element(&mut self, end: &[u8]) -> Option<u8> {
        let byte = self.peek()?;
        self.pos += 1;
        self.eat(end).then_some(byte)
    }
}

const CLASSES: [(&str, fn(u8) -> bool); 12] = [
    ("alnum", |byte| byte.is_ascii_alphanumeric()),
    ("alpha", |byte| byte.is_ascii_alphabetic()),
    ("blank", |byte| matches!(byte, b' ' | b'\t')),
    ("cntrl", |byte| byte != 0 && byte.is_ascii_control()),
    ("digit", |byte| byte.is_ascii_digit()),
    ("graph", |byte| byte.is_ascii_graphic()),
    ("lower", |byte| byte.is_ascii_lowercase()),
    ("print", |byte| byte.is_ascii_graphic() || byte == b' '),
    ("punct", |byte| byte.is_ascii_punctuation()),
    ("space", is_whitespace),
    ("upper", |byte| byte.is_ascii_uppercase()),
    ("xdigit", |byte| byte.is_ascii_hexdigit()),
];

#[must_use]
pub fn posix_regex(pattern: &str, ignore_case: bool) -> Option<Regex> {
    let mut parser = PosixPattern {
        bytes: pattern.as_bytes(),
        pos: 0,
        out: String::from(if ignore_case { "(?si-u)" } else { "(?s-u)" }),
    };
    parser.alternatives(false)?;
    if parser.pos != pattern.len() {
        return None;
    }
    Regex::new(&parser.out).ok()
}

fn matches_regex(regex: Option<&Regex>, text: &str) -> bool {
    regex.is_some_and(|regex| regex.is_match(text.as_bytes()))
}

fn count_leading_whitespace(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut cur = 0;
    while let Some(&byte) = bytes.get(cur) {
        if is_whitespace(byte) {
            cur += 1;
        } else if byte == b'\\' {
            let mut ahead = cur + 1;
            while bytes
                .get(ahead)
                .is_some_and(|&next| is_horizontal_whitespace(next))
            {
                ahead += 1;
            }
            if !bytes
                .get(ahead)
                .is_some_and(|&next| is_vertical_whitespace(next))
            {
                break;
            }
            cur = ahead + 1;
        } else {
            break;
        }
    }
    cur
}

#[derive(Clone, Copy)]
enum FormatOff {
    None,
    CurrentLine,
    NextLine,
}

pub struct FormatTokenLexer<'a, 's> {
    arenas: &'a Arenas<'a>,
    code: &'a str,
    base_offset: u32,
    style: &'s FormatStyle,
    raw: RawLexer<'a>,
    stashed: Option<Tok<'a>>,
    is_first_token: bool,
    column: u32,
    trailing_whitespace: u32,
    tokens: Vec<Tok<'a>>,
    first_in_line_index: usize,
    formatting_disabled: bool,
    macros: FxHashMap<&'s str, TT>,
    names: FxHashMap<&'s str, TT>,
    macro_block_begin: Option<Regex>,
    macro_block_end: Option<Regex>,
}

fn name_map<const N: usize>(lists: [(&[String], TT); N]) -> FxHashMap<&str, TT> {
    let mut map = FxHashMap::default();
    for (names, kind) in lists {
        for name in names {
            map.entry(name.as_str()).or_insert(kind);
        }
    }
    map
}

impl<'a, 's> FormatTokenLexer<'a, 's> {
    pub fn new(arenas: &'a Arenas<'a>, code: &'a str, column: u32, style: &'s FormatStyle) -> Self {
        let mut raw = RawLexer::new(code, LangOpts::new(style));
        raw.set_keep_whitespace(true);
        Self {
            arenas,
            code,
            base_offset: 0,
            style,
            raw,
            stashed: None,
            is_first_token: true,
            column,
            trailing_whitespace: 0,
            tokens: Vec::with_capacity(code.len() / 4 + 1),
            first_in_line_index: 0,
            formatting_disabled: false,
            macros: name_map([
                (&style.for_each_macros, TT::ForEachMacro),
                (&style.if_macros, TT::IfMacro),
                (&style.attribute_macros, TT::AttributeMacro),
                (&style.statement_macros, TT::StatementMacro),
                (&style.typename_macros, TT::TypenameMacro),
                (&style.namespace_macros, TT::NamespaceMacro),
                (&style.whitespace_sensitive_macros, TT::UntouchableMacroFunc),
                (
                    &style.statement_attribute_like_macros,
                    TT::StatementAttributeLikeMacro,
                ),
            ]),
            names: name_map([
                (
                    &style.macros_skipped_by_remove_parentheses,
                    TT::FunctionLikeMacro,
                ),
                (&style.template_names, TT::TemplateName),
                (&style.type_names, TT::TypeName),
                (&style.variable_templates, TT::VariableTemplate),
            ]),
            macro_block_begin: posix_regex(&style.macro_block_begin, false),
            macro_block_end: posix_regex(&style.macro_block_end, false),
        }
    }

    pub fn lex(mut self) -> Vec<Tok<'a>> {
        let mut format_off = FormatOff::None;
        let format_off_regex = posix_regex(&self.style.one_line_format_off_regex, false);
        loop {
            let tok = self.next_token();
            self.tokens.push(tok);
            self.update_format_off(&mut format_off, format_off_regex.as_ref(), tok);
            if self.style.is_text_proto() {
                self.parse_python_comment(tok);
            }
            self.merge_previous_tokens();
            let Some(&last) = self.tokens.last() else {
                break;
            };
            if last.newlines_before.get() > 0 || last.is_multiline.get() {
                self.first_in_line_index = self.tokens.len() - 1;
            }
            if last.is(Kind::Eof) {
                if self.style.insert_newline_at_eof && last.newlines_before.get() == 0 {
                    last.newlines_before.set(1);
                    last.original_column.set(0);
                }
                break;
            }
        }
        self.tokens
    }

    fn update_format_off(&self, state: &mut FormatOff, regex: Option<&Regex>, tok: Tok<'a>) {
        let newlines_before = tok.newlines_before.get();
        match state {
            FormatOff::NextLine => {
                if newlines_before > 1 {
                    *state = FormatOff::None;
                } else {
                    tok.finalized.set(true);
                    *state = FormatOff::CurrentLine;
                }
                return;
            }
            FormatOff::CurrentLine => {
                if newlines_before == 0 {
                    tok.finalized.set(true);
                    return;
                }
                *state = FormatOff::None;
            }
            FormatOff::None => {}
        }
        if self.formatting_disabled || !matches_regex(regex, tok.text.get()) {
            return;
        }
        if tok.is(Kind::Comment) && (newlines_before > 0 || self.tokens.len() == 1) {
            tok.finalized.set(true);
            *state = FormatOff::NextLine;
        } else {
            for token in self.tokens.iter().rev() {
                token.finalized.set(true);
                if token.newlines_before.get() > 0 {
                    break;
                }
            }
            *state = FormatOff::CurrentLine;
        }
    }

    fn back(&self, distance: usize) -> Option<Tok<'a>> {
        let index = self.tokens.len().checked_sub(distance)?;
        self.tokens.get(index).copied()
    }

    fn offset(&self, tok: Tok<'a>) -> usize {
        tok.loc.get().wrapping_sub(self.base_offset) as usize
    }

    fn joined_text(&self, first: Tok<'a>, last: Tok<'a>) -> &'a str {
        self.code
            .get(self.offset(first)..self.offset(last) + last.text.get().len())
            .unwrap_or_else(|| first.text.get())
    }

    fn merge_previous_tokens(&mut self) {
        let _ = self.merge_t_macro()
            || self.merge_conflict_markers()
            || self.merge_less_less()
            || self.merge_greater_greater()
            || self.merge_for_each()
            || (matches!(self.style.language, LanguageKind::Cpp | LanguageKind::ObjC)
                && self.merge_user_defined_literal())
            || self.merge_ns_string_literal();
    }

    fn merge_ns_string_literal(&mut self) -> bool {
        let (Some(at), Some(string)) = (self.back(2), self.back(1)) else {
            return false;
        };
        if at.is_not(Kind::At) || string.is_not(Kind::StringLiteral) {
            return false;
        }
        at.kind.set(Kind::StringLiteral);
        at.text.set(self.joined_text(at, string));
        at.column_width
            .set(at.column_width.get() + string.column_width.get());
        at.set_type(TT::ObjCStringLiteral);
        self.tokens.pop();
        true
    }

    fn merge_for_each(&mut self) -> bool {
        let (Some(first), Some(each)) = (self.back(2), self.back(1)) else {
            return false;
        };
        if first.is_not(Kind::KwFor) || each.is_not(Kind::Identifier) || each.text.get() != "each" {
            return false;
        }
        first.set_type(TT::ForEachMacro);
        first.kind.set(Kind::KwFor);
        first.text.set(self.joined_text(first, each));
        first
            .column_width
            .set(first.column_width.get() + each.column_width.get());
        self.tokens.pop();
        true
    }

    fn merge_less_less(&mut self) -> bool {
        let (Some(first), Some(second), Some(after)) = (self.back(3), self.back(2), self.back(1))
        else {
            return false;
        };
        if first.is_not(Kind::Less) || second.is_not(Kind::Less) {
            return false;
        }
        if second.has_whitespace_before() {
            return false;
        }
        let before = self.back(4);
        if before.is(Kind::Less) {
            return false;
        }
        if before.is_none_or_not(Kind::KwOperator) && after.is(Kind::Less) {
            return false;
        }
        first.kind.set(Kind::Lessless);
        first.text.set("<<");
        first.column_width.set(first.column_width.get() + 1);
        self.tokens.remove(self.tokens.len() - 2);
        true
    }

    fn merge_greater_greater(&mut self) -> bool {
        let (Some(first), Some(second)) = (self.back(2), self.back(1)) else {
            return false;
        };
        if first.is_not(Kind::Greater) || second.is_not(Kind::Greater) {
            return false;
        }
        if second.has_whitespace_before() {
            return false;
        }
        if self.back(3).is_some_not(Kind::KwOperator) {
            return false;
        }
        first.kind.set(Kind::Greatergreater);
        first.text.set(">>");
        first.column_width.set(first.column_width.get() + 1);
        self.tokens.pop();
        true
    }

    fn merge_user_defined_literal(&mut self) -> bool {
        let (Some(literal), Some(suffix)) = (self.back(2), self.back(1)) else {
            return false;
        };
        if suffix.has_whitespace_before() || suffix.text.get() != "$" {
            return false;
        }
        if !literal.kind.get().is_literal() || !literal.text.get().ends_with('_') {
            return false;
        }
        literal.text.set(self.joined_text(literal, suffix));
        literal.column_width.set(literal.column_width.get() + 1);
        self.tokens.pop();
        true
    }

    fn parse_python_comment(&mut self, hash: Tok<'a>) {
        if hash.is_none_of((Kind::Hash, Kind::Hashhash)) {
            return;
        }
        let from = self.raw.position().saturating_sub(hash.text.get().len());
        let line = self.code.get(from..).unwrap_or_default();
        let line = line.split_once('\n').map_or(line, |(line, _)| line);
        hash.set_type(TT::LineComment);
        hash.kind.set(Kind::Comment);
        hash.text.set(line);
        self.reset_raw(from + line.len());
    }

    fn merge_t_macro(&mut self) -> bool {
        let (Some(name), Some(open), Some(string), Some(last)) =
            (self.back(4), self.back(3), self.back(2), self.back(1))
        else {
            return false;
        };
        if last.is_not(Kind::RParen)
            || string.is_not(Kind::StringLiteral)
            || string.is_multiline.get()
            || open.is_not(Kind::LParen)
            || name.text.get() != "_T"
        {
            return false;
        }
        string.text.set(self.joined_text(name, last));
        string.is_first.set(name.is_first.get());
        string
            .last_newline_offset
            .set(name.last_newline_offset.get());
        string.ws_start.set(name.ws_start.get());
        string.ws_end.set(name.ws_end.get());
        string.original_column.set(name.original_column.get());
        string.column_width.set(column_width_with_tabs(
            string.text.get(),
            string.original_column.get(),
            self.style.tab_width,
        ));
        string.newlines_before.set(name.newlines_before.get());
        string
            .has_unescaped_newline
            .set(name.has_unescaped_newline.get());
        self.tokens.truncate(self.tokens.len() - 4);
        self.tokens.push(string);
        if self.first_in_line_index >= self.tokens.len() {
            self.first_in_line_index = self.tokens.len() - 1;
        }
        true
    }

    fn merge_conflict_markers(&mut self) -> bool {
        let Some(last) = self.back(1) else {
            return false;
        };
        if last.newlines_before.get() == 0 && last.is_not(Kind::Eof) {
            return false;
        }
        let Some(&first) = self.tokens.get(self.first_in_line_index) else {
            return false;
        };
        let bytes = self.code.as_bytes();
        let first_offset = first
            .start_of_non_whitespace()
            .wrapping_sub(self.base_offset) as usize;
        let line_offset = bytes
            .get(..first_offset.min(bytes.len()))
            .and_then(|before| before.iter().rposition(|&byte| byte == b'\n'))
            .map_or(0, |index| index + 1);
        let line = bytes.get(line_offset..).unwrap_or_default();
        let kind = match line.first() {
            Some(b'<' | b'>' | b'|' | b'=') => {
                let length = line
                    .iter()
                    .position(|byte| matches!(byte, b' ' | b'\n'))
                    .unwrap_or(line.len());
                match &line[..length] {
                    b"<<<<<<<" | b">>>>" => TT::ConflictStart,
                    b"|||||||" | b"=======" | b"====" => TT::ConflictAlternative,
                    b">>>>>>>" | b"<<<<" => TT::ConflictEnd,
                    _ => return false,
                }
            }
            _ => return false,
        };
        self.tokens.truncate(self.first_in_line_index + 1);
        first.set_type(kind);
        first.kind.set(CONFLICT_MARKER_KIND);
        self.tokens.push(last);
        true
    }

    fn stashed_token(&self, previous: Tok<'a>) -> Tok<'a> {
        let tok = self.arenas.new_token();
        let loc = previous
            .loc
            .get()
            .wrapping_add(previous.len.get())
            .wrapping_sub(1);
        tok.kind.set(previous.kind.get());
        tok.len.set(previous.len.get());
        tok.loc.set(loc);
        tok.ws_start.set(loc);
        tok.ws_end.set(loc);
        tok.text.set(previous.text.get());
        tok.column_width.set(1);
        tok.original_column
            .set(previous.original_column.get().wrapping_add(1));
        tok
    }

    fn reset_raw(&mut self, offset: usize) {
        self.raw.seek(offset);
        self.trailing_whitespace = 0;
    }

    fn truncate_token(&mut self, tok: Tok<'a>, new_len: usize) {
        let text = tok.text.get();
        self.reset_raw(self.raw.position().saturating_sub(text.len()) + new_len);
        tok.text.set(text.get(..new_len).unwrap_or(text));
        tok.column_width.set(column_width_with_tabs(
            tok.text.get(),
            tok.original_column.get(),
            self.style.tab_width,
        ));
        tok.len.set(new_len as u32);
    }

    fn read_raw_token(&mut self, tok: Tok<'a>) {
        let raw = self.raw.lex();
        let start = raw.start as usize;
        let text = self
            .code
            .get(start..start + raw.len as usize)
            .unwrap_or_default();
        tok.kind.set(raw.kind);
        tok.loc.set(raw.start.wrapping_add(self.base_offset));
        tok.len.set(raw.len);
        tok.text.set(text);
        if raw.kind == Kind::Unknown && text.starts_with('"') {
            tok.kind.set(Kind::StringLiteral);
            tok.is_unterminated_literal.set(true);
        }
        if self.style.is_proto() && raw.kind == Kind::CharConstant {
            tok.kind.set(Kind::StringLiteral);
        }
        let is_comment = raw.kind == Kind::Comment;
        if is_comment && is_clang_format_on(text) {
            self.formatting_disabled = false;
        }
        tok.finalized.set(self.formatting_disabled);
        if is_comment && is_clang_format_off(text) {
            self.formatting_disabled = true;
        }
    }

    fn consume_whitespace(&mut self, tok: Tok<'a>, whitespace_length: u32) {
        let text = tok.text.get().as_bytes();
        let mut in_escape = false;
        for (index, &byte) in text.iter().enumerate() {
            let next = text.get(index + 1);
            match byte {
                b'\r' if next == Some(&b'\n') => {}
                b'\r' | b'\n' => {
                    tok.newlines_before.set(tok.newlines_before.get() + 1);
                    if in_escape {
                        in_escape = false;
                    } else {
                        tok.has_unescaped_newline.set(true);
                    }
                    tok.last_newline_offset
                        .set(whitespace_length + index as u32 + 1);
                    self.column = 0;
                }
                0x0c => {
                    if self.style.keep_form_feed
                        && !tok.has_form_feed_before.get()
                        && index > 0
                        && text[index - 1] == b'\n'
                        && (next == Some(&b'\n')
                            || (next == Some(&b'\r') && text.get(index + 2) == Some(&b'\n')))
                    {
                        tok.has_form_feed_before.set(true);
                    }
                    self.column = 0;
                }
                0x0b => self.column = 0,
                b' ' => self.column = self.column.wrapping_add(1),
                b'\t' => {
                    let tab_width = self.style.tab_width;
                    if tab_width != 0 {
                        self.column = self
                            .column
                            .wrapping_add(tab_width - self.column % tab_width);
                    }
                }
                b'\\' => in_escape = true,
                _ => {}
            }
        }
    }

    fn truncate_continued_comment(&mut self, tok: Tok<'a>) {
        let text = tok.text.get();
        let mut from = 0;
        while let Some(found) = text.get(from..).and_then(|rest| rest.find('\\')) {
            let pos = from + found + 1;
            if text.as_bytes().get(pos) == Some(&b'\n')
                && text
                    .get(pos + 1..)
                    .is_some_and(|rest| trim_start(rest).starts_with("//"))
            {
                self.truncate_token(tok, pos);
                return;
            }
            from = pos;
        }
    }

    fn next_token(&mut self) -> Tok<'a> {
        if let Some(previous) = self.stashed.take() {
            return self.stashed_token(previous);
        }
        let tok = self.arenas.new_token();
        self.read_raw_token(tok);
        let whitespace_start = tok.loc.get().wrapping_sub(self.trailing_whitespace);
        tok.is_first.set(self.is_first_token);
        self.is_first_token = false;

        let mut whitespace_length = self.trailing_whitespace;
        while tok.is_not(Kind::Eof) {
            let leading = count_leading_whitespace(tok.text.get());
            if leading == 0 {
                break;
            }
            if leading < tok.text.get().len() {
                self.truncate_token(tok, leading);
            }
            self.consume_whitespace(tok, whitespace_length);
            whitespace_length += tok.text.get().len() as u32;
            self.read_raw_token(tok);
        }

        if tok.is(Kind::Unknown) {
            tok.set_type(TT::ImplicitStringLiteral);
        }

        let is_cpp = self.style.is_cpp();
        if is_cpp && tok.text.get().starts_with("//") {
            self.truncate_continued_comment(tok);
        }

        tok.ws_start.set(whitespace_start);
        tok.ws_end
            .set(whitespace_start.wrapping_add(whitespace_length));
        tok.original_column.set(self.column);

        self.trailing_whitespace = 0;
        match tok.kind.get() {
            Kind::Comment => {
                let untrimmed = tok.text.get();
                let text = untrimmed.trim_end_matches([' ', '\t', '\x0b', '\x0c']);
                tok.text.set(text);
                self.trailing_whitespace = (untrimmed.len() - text.len()) as u32;
            }
            Kind::RawIdentifier => {
                let word = self.raw.lang.word(tok.text.get());
                tok.set_word(word);
                tok.kind.set(word.kind);
            }
            kind @ (Kind::Greatergreater | Kind::Lessless) => {
                tok.kind.set(if kind == Kind::Greatergreater {
                    Kind::Greater
                } else {
                    Kind::Less
                });
                tok.text.set(tok.text.get().get(..1).unwrap_or_default());
                self.column = self.column.wrapping_add(1);
                self.stashed = Some(tok);
            }
            _ => {}
        }

        self.measure(tok);
        if is_cpp && tok.has_ident.get() {
            self.apply_names(tok);
        }
        tok
    }

    fn measure(&mut self, tok: Tok<'a>) {
        let text = tok.text.get();
        let tab_width = self.style.tab_width;
        let Some((first_line, _)) = text.split_once('\n') else {
            tok.column_width
                .set(column_width_with_tabs(text, self.column, tab_width));
            self.column = self.column.wrapping_add(tok.column_width.get());
            return;
        };
        tok.is_multiline.set(true);
        tok.column_width
            .set(column_width_with_tabs(first_line, self.column, tab_width));
        let last_line = text.rsplit_once('\n').map_or(text, |(_, line)| line);
        tok.last_line_column_width
            .set(column_width_with_tabs(last_line, 0, tab_width));
        self.column = tok.last_line_column_width.get();
    }

    fn apply_names(&self, tok: Tok<'a>) {
        let text = tok.text.get();
        if let Some(&kind) = self.macros.get(text)
            && !self.tokens.last().is_some_and(|last| last.is(Pp::Define))
        {
            tok.set_type(kind);
            if kind == TT::IfMacro {
                tok.kind.set(Kind::KwIf);
            }
        } else if tok.is(Kind::Identifier) {
            if matches_regex(self.macro_block_begin.as_ref(), text) {
                tok.set_type(TT::MacroBlockBegin);
            } else if matches_regex(self.macro_block_end.as_ref(), text) {
                tok.set_type(TT::MacroBlockEnd);
            } else if let Some(&kind) = self.names.get(text) {
                tok.set_finalized_type(kind);
            }
        }
    }
}

pub fn lex_macro_definition<'a>(
    arenas: &'a Arenas<'a>,
    text: &'a str,
    base_offset: u32,
    style: &FormatStyle,
) -> Vec<Tok<'a>> {
    let mut lexer = FormatTokenLexer::new(arenas, text, 0, style);
    lexer.base_offset = base_offset;
    lexer.lex()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::LanguageStandard;

    fn style(language: LanguageKind) -> FormatStyle {
        FormatStyle {
            language,
            standard: LanguageStandard::Latest,
            tab_width: 8,
            ..FormatStyle::default()
        }
    }

    fn texts<'a>(arenas: &'a Arenas<'a>, code: &'a str, style: &FormatStyle) -> Vec<&'a str> {
        let tokens = FormatTokenLexer::new(arenas, code, 0, style).lex();
        tokens.iter().map(|tok| tok.text.get()).collect()
    }

    #[test]
    fn merges() {
        let arenas = Arenas::default();
        let cpp = style(LanguageKind::Cpp);
        assert_eq!(
            texts(&arenas, "a<<b >> c operator>>(", &cpp),
            ["a", "<<", "b", ">", ">", "c", "operator", ">>", "(", ""]
        );
        assert_eq!(
            texts(&arenas, "f(_T(\"x\")) @\"y\" for each", &cpp),
            ["f", "(", "_T(\"x\")", ")", "@\"y\"", "for each", ""]
        );
    }

    #[test]
    fn whitespace() {
        let arenas = Arenas::default();
        let code = "a \\\n\t\n  b // c  \n// d \\\n// e\nf";
        let tokens = FormatTokenLexer::new(&arenas, code, 0, &style(LanguageKind::Cpp)).lex();
        let b = tokens[1];
        assert_eq!(b.newlines_before.get(), 2);
        assert!(b.has_unescaped_newline.get());
        assert_eq!(b.last_newline_offset.get(), 5);
        assert_eq!(b.original_column.get(), 2);
        assert_eq!((b.ws_start.get(), b.ws_end.get()), (1, 8));
        assert_eq!(tokens[2].text.get(), "// c");
        assert_eq!(tokens[3].text.get(), "// d \\");
        assert_eq!(tokens[3].ws_start.get(), 14);
        assert_eq!(tokens[4].text.get(), "// e");
        assert_eq!(tokens[5].newlines_before.get(), 1);
    }

    #[test]
    fn conflict_markers() {
        let arenas = Arenas::default();
        let code = "a;\n<<<<<<< HEAD\nb;\n=======\nc;\n>>>>>>> x\nd;";
        let tokens = FormatTokenLexer::new(&arenas, code, 0, &style(LanguageKind::Cpp)).lex();
        let kinds: Vec<TT> = tokens.iter().map(|tok| tok.get_type()).collect();
        assert_eq!(kinds[2], TT::ConflictStart);
        assert_eq!(kinds[5], TT::ConflictAlternative);
        assert_eq!(kinds[8], TT::ConflictEnd);
        assert_eq!(tokens.len(), 12);
    }

    #[test]
    fn python_comment() {
        let arenas = Arenas::default();
        assert_eq!(
            texts(
                &arenas,
                "a: 'b' ## it's\nc: 1 #",
                &style(LanguageKind::TextProto)
            ),
            ["a", ":", "'b'", "## it's", "c", ":", "1", "#", ""]
        );
    }

    #[test]
    fn macros_and_regions() {
        let arenas = Arenas::default();
        let mut style = style(LanguageKind::Cpp);
        style.for_each_macros = vec!["EACH".into(), "BOTH".into()];
        style.if_macros = vec!["BOTH".into(), "KJ_IF".into()];
        style.macro_block_begin = "^BEGIN_[[:upper:]]+$".into();
        style.one_line_format_off_regex = "// NOFMT".into();
        let code = "EACH BOTH KJ_IF BEGIN_X BEGIN_x\n#define EACH\na b // NOFMT\nc\n// NOFMT\nd";
        let tokens = FormatTokenLexer::new(&arenas, code, 0, &style).lex();
        let kinds: Vec<TT> = tokens.iter().map(|tok| tok.get_type()).collect();
        assert_eq!(
            kinds[..5],
            [
                TT::ForEachMacro,
                TT::ForEachMacro,
                TT::IfMacro,
                TT::MacroBlockBegin,
                TT::Unknown,
            ]
        );
        assert_eq!(tokens[2].kind.get(), Kind::KwIf);
        assert_eq!(kinds[7], TT::Unknown);
        let finalized: Vec<bool> = tokens.iter().map(|tok| tok.finalized.get()).collect();
        assert_eq!(finalized[8..], [true, true, true, false, true, true, true]);
    }

    #[test]
    fn macro_definition_offsets() {
        let arenas = Arenas::default();
        let tokens = lex_macro_definition(
            &arenas,
            "A(x)=x >> _T(\"y\")",
            100,
            &style(LanguageKind::Cpp),
        );
        let last = tokens[tokens.len() - 2];
        assert_eq!(last.text.get(), "_T(\"y\")");
        assert_eq!(last.ws_end.get(), 110);
        assert_eq!(tokens[7].loc.get(), 108);
    }

    #[test]
    fn posix_patterns() {
        for (pattern, text, expected) in [
            ("^(a|b)+$", "abab", true),
            ("\\d", "1", false),
            ("\\d", "d", true),
            ("[]a-c]x{2,}", "]xx", true),
            ("[^[:digit:]]", "12", false),
            ("a{", "a{", true),
            ("[a&&b]", "&", true),
            ("[[:<:]]b", "a b", true),
        ] {
            let regex = posix_regex(pattern, false);
            assert_eq!(matches_regex(regex.as_ref(), text), expected, "{pattern}");
        }
        for pattern in [
            "", "a|", "(", "a)", "a**", "^*", "(a)\\1", "[a", "a{2,1}", "a{0}",
        ] {
            assert!(posix_regex(pattern, false).is_none(), "{pattern}");
        }
    }

    #[test]
    fn on_off_comments() {
        assert!(is_clang_format_off("// clang-format off: why"));
        assert!(is_clang_format_on("/* clang-format on */"));
        assert!(!is_clang_format_off("// clang-format off why"));
        assert!(!is_clang_format_off("//clang-format off"));
    }
}
