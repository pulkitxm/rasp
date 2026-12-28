/*! The formatting token, ported from `clang/lib/Format/FormatToken.h` and
`clang/lib/Format/FormatToken.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rustc_hash::FxHashSet;
use typed_arena::Arena;

use crate::budget;
use crate::kinds::{Kind, Kw, LangOpts, ObjC, Pp, Prec, TT, WordInfo, bin_op_precedence};
use crate::line::{AnnotatedLine, Line};
use crate::macros::Gap;
use crate::style::{BracedListStyle, FormatStyle, LanguageKind};

pub type Tok<'a> = &'a FormatToken<'a>;

pub struct Arenas<'a> {
    pub tokens: Arena<FormatToken<'a>>,
    pub lines: Arena<AnnotatedLine<'a>>,
    pub strings: Arena<String>,
}

impl Default for Arenas<'_> {
    fn default() -> Self {
        Self {
            tokens: Arena::new(),
            lines: Arena::new(),
            strings: Arena::new(),
        }
    }
}

impl<'a> Arenas<'a> {
    pub fn new_token(&'a self) -> Tok<'a> {
        budget::reserve(2 * size_of::<FormatToken<'_>>());
        self.tokens.alloc(FormatToken::default())
    }

    pub fn string(&'a self, text: String) -> &'a str {
        self.strings.alloc(text).as_str()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlockKind {
    #[default]
    Unknown,
    Block,
    BracedInit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PackingKind {
    BinPacked,
    OnePerLine,
    #[default]
    Inconclusive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Decision {
    #[default]
    Unformatted,
    Continue,
    Break,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacroRole {
    ExpandedArg,
    UnexpandedArg,
    Hidden,
}

#[derive(Clone)]
pub struct MacroExpansion<'a> {
    pub role: MacroRole,
    pub expanded_from: Vec<Tok<'a>>,
    pub start_of_expansion: u32,
    pub end_of_expansion: u32,
}

#[derive(Debug, Clone, Default)]
pub struct ColumnFormat {
    pub columns: u32,
    pub total_width: u32,
    pub line_count: u32,
    pub column_sizes: Vec<u32>,
}

#[derive(Default)]
pub struct CommaSeparatedList<'a> {
    pub commas: RefCell<Vec<Tok<'a>>>,
    pub item_lengths: RefCell<Vec<u32>>,
    pub formats: RefCell<Vec<ColumnFormat>>,
    pub has_nested_braced_list: Cell<bool>,
}

#[derive(Default)]
#[repr(C, align(64))]
pub struct FormatToken<'a> {
    pub kind: Cell<Kind>,
    token_type: Cell<TT>,
    pub parent_bracket: Cell<Kind>,
    pub block_kind: Cell<BlockKind>,
    pub decision: Cell<Decision>,
    pub packing_kind: Cell<PackingKind>,
    pub forced_precedence: Cell<Prec>,
    pub brace_count: Cell<i8>,
    pub has_ident: Cell<bool>,
    pub has_unescaped_newline: Cell<bool>,
    pub is_multiline: Cell<bool>,
    pub is_first: Cell<bool>,
    pub must_break_before: Cell<bool>,
    pub must_break_before_finalized: Cell<bool>,
    pub is_unterminated_literal: Cell<bool>,
    pub can_break_before: Cell<bool>,
    pub closes_template_declaration: Cell<bool>,
    pub starts_binary_expression: Cell<bool>,
    pub ends_binary_expression: Cell<bool>,
    pub part_of_multi_variable_decl_stmt: Cell<bool>,
    pub continues_line_comment_section: Cell<bool>,
    pub finalized: Cell<bool>,
    pub closes_requires_clause: Cell<bool>,
    pub ends_cpp_attribute_group: Cell<bool>,
    pub has_enum_trailing_comma_handled: Cell<bool>,
    type_is_finalized: Cell<bool>,
    pub starts_column: Cell<bool>,
    pub array_initializer_line_start: Cell<bool>,
    pub is_array_initializer: Cell<bool>,
    pub optional: Cell<bool>,
    pub is_quoted: Cell<bool>,
    pub kept_gap: Cell<Option<Gap>>,
    pub might_be_function_decl_paren: Cell<bool>,
    pub has_form_feed_before: Cell<bool>,
    pub first_after_pp_line: Cell<bool>,
    pub macro_parent: Cell<bool>,
    pub word: Cell<WordInfo>,
    pub column_width: Cell<u32>,
    pub spaces_required_before: Cell<u32>,
    pub previous: Cell<Option<Tok<'a>>>,
    pub next: Cell<Option<Tok<'a>>>,
    pub ws_start: Cell<u32>,
    pub ws_end: Cell<u32>,
    pub newlines_before: Cell<u32>,
    pub total_length: Cell<u32>,
    pub split_penalty: Cell<u32>,
    pub nesting_level: Cell<u32>,
    pub binding_strength: Cell<u32>,
    pub indent_level: Cell<u32>,
    pub applied_indent_level: Cell<u32>,
    pub unbreakable_tail_length: Cell<u32>,
    pub fake_r_parens: Cell<u32>,
    pub last_line_column_width: Cell<u32>,
    pub matching_paren: Cell<Option<Tok<'a>>>,
    pub fake_l_parens: RefCell<Vec<Prec>>,
    pub loc: Cell<u32>,
    pub len: Cell<u32>,
    pub last_newline_offset: Cell<u32>,
    pub original_column: Cell<u32>,
    pub text: Cell<&'a str>,
    pub children: RefCell<Vec<Line<'a>>>,
    pub macro_ctx: RefCell<Option<Box<MacroExpansion<'a>>>>,
    pub role: RefCell<Option<Rc<CommaSeparatedList<'a>>>>,
    pub next_operator: Cell<Option<Tok<'a>>>,
    pub operator_index: Cell<u32>,
    pub parameter_count: Cell<u32>,
    pub block_parameter_count: Cell<u32>,
    pub parameter_index: Cell<u32>,
    pub newlines: Cell<Option<u32>>,
    pub longest_objc_selector_name: Cell<u32>,
    pub objc_selector_name_parts: Cell<u32>,
    pub line: Cell<Option<Line<'a>>>,
}

pub trait Match: Copy {
    fn hit(self, tok: &FormatToken<'_>) -> bool;
}

impl Match for Kind {
    fn hit(self, tok: &FormatToken<'_>) -> bool {
        tok.kind.get() == self
    }
}

impl Match for TT {
    fn hit(self, tok: &FormatToken<'_>) -> bool {
        tok.token_type.get() == self
    }
}

impl Match for ObjC {
    fn hit(self, tok: &FormatToken<'_>) -> bool {
        tok.word.get().objc == self
    }
}

impl Match for Pp {
    fn hit(self, tok: &FormatToken<'_>) -> bool {
        tok.has_ident.get() && tok.word.get().pp == self
    }
}

impl Match for Kw {
    fn hit(self, tok: &FormatToken<'_>) -> bool {
        self != Self::None && tok.has_ident.get() && tok.word.get().kw == self
    }
}

impl Match for BlockKind {
    fn hit(self, tok: &FormatToken<'_>) -> bool {
        tok.block_kind.get() == self
    }
}

impl Match for PackingKind {
    fn hit(self, tok: &FormatToken<'_>) -> bool {
        tok.packing_kind.get() == self
    }
}

impl<T: Match> Match for &[T] {
    fn hit(self, tok: &FormatToken<'_>) -> bool {
        self.iter().any(|item| item.hit(tok))
    }
}

pub trait Sequence: Copy {
    const LEN: usize;
    fn at(self, index: usize, tok: &FormatToken<'_>) -> bool;
}

macro_rules! tuples {
    ($($name:ident $index:tt),+) => {
        impl<$($name: Match),+> Match for ($($name,)+) {
            fn hit(self, tok: &FormatToken<'_>) -> bool {
                $(self.$index.hit(tok))||+
            }
        }

        impl<$($name: Match),+> Sequence for ($($name,)+) {
            const LEN: usize = [$(stringify!($name)),+].len();

            fn at(self, index: usize, tok: &FormatToken<'_>) -> bool {
                match index {
                    $($index => self.$index.hit(tok),)+
                    _ => false,
                }
            }
        }
    };
}

tuples!(A 0);
tuples!(A 0, B 1);
tuples!(A 0, B 1, C 2);
tuples!(A 0, B 1, C 2, D 3);
tuples!(A 0, B 1, C 2, D 3, E 4);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23, Y 24);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23, Y 24, Z 25);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23, Y 24, Z 25, Aa 26);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23, Y 24, Z 25, Aa 26, Bb 27);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23, Y 24, Z 25, Aa 26, Bb 27, Cc 28);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23, Y 24, Z 25, Aa 26, Bb 27, Cc 28, Dd 29);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23, Y 24, Z 25, Aa 26, Bb 27, Cc 28, Dd 29, Ee 30);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23, Y 24, Z 25, Aa 26, Bb 27, Cc 28, Dd 29, Ee 30, Ff 31);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23, Y 24, Z 25, Aa 26, Bb 27, Cc 28, Dd 29, Ee 30, Ff 31, Gg 32);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23, Y 24, Z 25, Aa 26, Bb 27, Cc 28, Dd 29, Ee 30, Ff 31, Gg 32, Hh 33);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23, Y 24, Z 25, Aa 26, Bb 27, Cc 28, Dd 29, Ee 30, Ff 31, Gg 32, Hh 33, Ii 34);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23, Y 24, Z 25, Aa 26, Bb 27, Cc 28, Dd 29, Ee 30, Ff 31, Gg 32, Hh 33, Ii 34, Jj 35);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23, Y 24, Z 25, Aa 26, Bb 27, Cc 28, Dd 29, Ee 30, Ff 31, Gg 32, Hh 33, Ii 34, Jj 35, Kk 36);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23, Y 24, Z 25, Aa 26, Bb 27, Cc 28, Dd 29, Ee 30, Ff 31, Gg 32, Hh 33, Ii 34, Jj 35, Kk 36, Ll 37);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23, Y 24, Z 25, Aa 26, Bb 27, Cc 28, Dd 29, Ee 30, Ff 31, Gg 32, Hh 33, Ii 34, Jj 35, Kk 36, Ll 37, Mm 38);
tuples!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15, Q 16, R 17, S 18, T 19, U 20, V 21, W 22, X 23, Y 24, Z 25, Aa 26, Bb 27, Cc 28, Dd 29, Ee 30, Ff 31, Gg 32, Hh 33, Ii 34, Jj 35, Kk 36, Ll 37, Mm 38, Nn 39);

const QT_PROPERTY_KEYWORDS: [&str; 16] = [
    "BINDABLE",
    "CONSTANT",
    "DESIGNABLE",
    "FINAL",
    "MEMBER",
    "NOTIFY",
    "OVERRIDE",
    "READ",
    "REQUIRED",
    "RESET",
    "REVISION",
    "SCRIPTABLE",
    "STORED",
    "USER",
    "VIRTUAL",
    "WRITE",
];

const CPP_NON_KEYWORD_TYPES: [&str; 14] = [
    "clock_t",
    "int16_t",
    "int32_t",
    "int64_t",
    "int8_t",
    "intptr_t",
    "ptrdiff_t",
    "size_t",
    "time_t",
    "uint16_t",
    "uint32_t",
    "uint64_t",
    "uint8_t",
    "uintptr_t",
];

const NEARBY: usize = 256;

type Codes<'i, 't> = std::iter::Peekable<&'i mut dyn Iterator<Item = &'t str>>;

fn is_word(code: &str) -> bool {
    code.starts_with(|c: char| c.is_alphanumeric() || c == '_')
}

fn skip_a_group(codes: &mut Codes<'_, '_>) -> bool {
    let mut depth = 0_usize;
    for code in codes.by_ref() {
        match code {
            ")" | "]" | "}" => depth += 1,
            "(" | "[" | "{" => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn skip_angles(codes: &mut Codes<'_, '_>) -> bool {
    let mut depth = 0_usize;
    while let Some(&code) = codes.peek() {
        match code {
            ")" | "]" | "}" => {
                if !skip_a_group(codes) {
                    return false;
                }
                continue;
            }
            "(" | "[" | "{" | ";" => return false,
            "<" => depth = depth.saturating_sub(1),
            _ if is_closing_angle(code) => depth += code.len(),
            _ => {}
        }
        codes.next();
        if depth == 0 {
            return true;
        }
    }
    false
}

fn skip_a_declarator(codes: &mut Codes<'_, '_>) -> bool {
    if codes.peek() == Some(&"]") && !skip_a_group(codes) {
        return false;
    }
    loop {
        match codes.peek() {
            Some(&")") => return skip_a_group(codes),
            Some(&code) if is_closing_angle(code) => {
                if !skip_angles(codes) {
                    return false;
                }
                if codes.next_if(|code| is_word(code)).is_none() {
                    return false;
                }
            }
            Some(&code) if is_word(code) => {
                codes.next();
            }
            _ => return false,
        }
        if codes.next_if_eq(&"::").is_none()
            || !codes
                .peek()
                .is_some_and(|code| is_word(code) || is_closing_angle(code))
        {
            return true;
        }
    }
}

pub fn is_a_declaration<'t>(codes: impl Iterator<Item = &'t str>) -> bool {
    let mut codes = codes.take(NEARBY).peekable();
    let is_specifier = |code: &str| {
        matches!(
            code,
            "const"
                | "volatile"
                | "restrict"
                | "static"
                | "extern"
                | "register"
                | "auto"
                | "typedef"
                | "inline"
                | "__inline"
                | "__inline__"
                | "constexpr"
                | "thread_local"
                | "_Thread_local"
                | "__thread"
                | "_Noreturn"
                | "struct"
                | "union"
                | "enum"
                | "void"
                | "char"
                | "short"
                | "int"
                | "long"
                | "float"
                | "double"
                | "signed"
                | "unsigned"
                | "bool"
                | "_Bool"
                | "_Complex"
                | "_Atomic"
                | "_BitInt"
                | "typeof"
                | "typeof_unqual"
                | "__typeof"
                | "__typeof__"
                | "__auto_type"
                | "__int128"
                | "alignas"
                | "_Alignas"
                | "static_assert"
                | "_Static_assert"
                | "__attribute__"
                | "__attribute"
                | "__extension__"
        )
    };
    let Some(first) = codes.next() else {
        return false;
    };
    if matches!(first, "volatile" | "inline")
        && codes
            .peek()
            .is_some_and(|next| matches!(*next, "asm" | "_asm" | "__asm" | "__asm__"))
    {
        return false;
    }
    if is_specifier(first) {
        return true;
    }
    if first == "[" {
        return codes.next() == Some("[")
            && codes.next().is_some_and(is_word)
            && matches!(codes.next(), Some("]" | "(" | "::" | ","));
    }
    if !is_word(first) || is_a_statement_word(first) {
        return false;
    }
    let is_a_name = |code: &str| is_word(code) && !is_a_statement_word(code);
    match codes.next() {
        Some("*" | "<") => true,
        Some("(") => {
            let is_a_declarator = codes.peek().is_some_and(|code| matches!(*code, "*" | "^"));
            let mut depth = 1_usize;
            for code in codes.by_ref() {
                match code {
                    "(" => depth += 1,
                    ")" => depth -= 1,
                    _ => {}
                }
                if depth == 0 {
                    break;
                }
            }
            codes.next().is_some_and(|next| {
                next == "*" || is_a_name(next) || is_a_declarator && matches!(next, "(" | "[")
            })
        }
        Some(next) => is_a_name(next),
        None => false,
    }
}

pub fn is_a_declaration_with_a_scope<'t>(codes: impl Iterator<Item = &'t str>) -> bool {
    let mut codes = codes
        .take(NEARBY)
        .skip_while(|code| *code == "::")
        .peekable();
    if matches!(
        codes.peek(),
        Some(&("using" | "typename" | "class" | "asm" | "__asm" | "__asm__"))
    ) {
        return true;
    }
    while let Some(word) = codes.next_if(|code| is_word(code)) {
        if codes.next_if_eq(&"::").is_none() {
            return is_a_declaration(std::iter::once(word).chain(codes));
        }
    }
    is_a_declaration(codes)
}

fn is_a_statement_word(code: &str) -> bool {
    matches!(
        code,
        "if" | "else"
            | "for"
            | "while"
            | "do"
            | "switch"
            | "case"
            | "default"
            | "break"
            | "continue"
            | "return"
            | "goto"
            | "asm"
            | "__asm"
            | "__asm__"
            | "sizeof"
            | "try"
            | "throw"
            | "delete"
            | "new"
            | "using"
            | "co_return"
            | "co_yield"
            | "co_await"
            | "and"
            | "or"
            | "not"
            | "xor"
            | "bitand"
            | "bitor"
            | "compl"
            | "and_eq"
            | "or_eq"
            | "xor_eq"
            | "not_eq"
            | "is"
            | "as"
    )
}

pub fn starts_a_declaration<'t>(backwards: impl Iterator<Item = Option<&'t str>>) -> bool {
    let mut backwards = backwards.take(NEARBY).map(Option::unwrap_or_default);
    let backwards: &mut dyn Iterator<Item = &'t str> = &mut backwards;
    let mut codes = backwards.peekable();
    if !skip_a_declarator(&mut codes) {
        return false;
    }
    let mut has_type = false;
    let mut is_first = true;
    let mut follows_a_declarator = false;
    while let Some(&code) = codes.peek() {
        let is_before_the_name = std::mem::take(&mut is_first);
        match code {
            ")" | "]" => {
                if !skip_a_group(&mut codes) {
                    return false;
                }
                let next = codes.peek().copied().unwrap_or_default();
                if is_before_the_name
                    && !names_a_type_of_an_expression(next)
                    && !names_a_macro(next)
                {
                    return false;
                }
                continue;
            }
            "" | ";" | "{" | "}" | "else" | "do" => return has_type,
            "(" => {
                codes.next();
                let next = codes.next().unwrap_or_default();
                return has_type && matches!(next, "if" | "for" | "while" | "switch" | "constexpr");
            }
            "return" | "co_return" | "co_yield" | "co_await" | "throw" | "new" | "delete"
            | "goto"
                if !follows_a_declarator =>
            {
                return false;
            }
            "," if is_before_the_name => {
                follows_a_declarator = true;
                has_type = true;
            }
            _ if follows_a_declarator => {}
            _ if is_closing_angle(code) => {
                if !skip_angles(&mut codes) {
                    return false;
                }
                continue;
            }
            _ if is_word(code) => has_type = true,
            "*" | "&" | "&&" => {}
            "::" | "..." | ":" if has_type => {}
            _ => return false,
        }
        codes.next();
    }
    has_type
}

pub fn follows_a_result_type<'t>(backwards: impl Iterator<Item = Option<&'t str>>) -> bool {
    let mut backwards = backwards.take(NEARBY).map(Option::unwrap_or_default);
    let backwards: &mut dyn Iterator<Item = &'t str> = &mut backwards;
    let mut codes = backwards.peekable();
    match codes.peek().copied().unwrap_or_default() {
        "::" | "~" => true,
        "*" | "&" | "&&" => {
            while let Some(&code) = codes.peek() {
                match code {
                    "*" | "&" | "&&" | "::" => {}
                    "" | ";" | "{" | "}" | ":" => return true,
                    _ if is_closing_angle(code) => {
                        if !skip_angles(&mut codes) {
                            return false;
                        }
                        continue;
                    }
                    _ if is_word(code) && !starts_an_expression(code) => {}
                    _ => return false,
                }
                codes.next();
            }
            true
        }
        code if is_closing_angle(code) => {
            skip_angles(&mut codes) && codes.next() != Some("template")
        }
        code => {
            is_word(code)
                && code.contains(|c: char| c.is_lowercase())
                && !starts_an_expression(code)
                && !says_nothing_about_a_type(code)
        }
    }
}

fn starts_an_expression(word: &str) -> bool {
    matches!(
        word,
        "return"
            | "throw"
            | "co_return"
            | "co_yield"
            | "co_await"
            | "else"
            | "do"
            | "case"
            | "new"
            | "and"
            | "or"
            | "xor"
            | "not"
    )
}

fn says_nothing_about_a_type(word: &str) -> bool {
    matches!(
        word,
        "static"
            | "typedef"
            | "const"
            | "inline"
            | "__inline"
            | "__inline__"
            | "__forceinline"
            | "extern"
            | "export"
            | "constexpr"
            | "consteval"
            | "constinit"
            | "volatile"
            | "friend"
            | "mutable"
            | "thread_local"
            | "_Thread_local"
            | "__thread"
            | "_Noreturn"
            | "register"
            | "__extension__"
            | "virtual"
            | "explicit"
    )
}

fn names_a_type_of_an_expression(word: &str) -> bool {
    matches!(
        word,
        "decltype"
            | "typeof"
            | "__typeof__"
            | "__typeof"
            | "typeof_unqual"
            | "__typeof_unqual__"
            | "_Atomic"
            | "alignas"
            | "__attribute__"
            | "__declspec"
    )
}

pub fn is_in_angles<'t>(backwards: impl Iterator<Item = Option<&'t str>>) -> bool {
    let mut depth = 0_usize;
    let mut closed = 0_usize;
    for code in backwards.take(NEARBY).map(Option::unwrap_or_default) {
        match code {
            ")" | "]" | "}" => depth += 1,
            "(" | "[" | "{" if depth > 0 => depth -= 1,
            _ if depth > 0 => {}
            "" | ";" | "(" | "[" | "{" => return false,
            "<" if closed == 0 => return true,
            "<" => closed -= 1,
            _ if is_closing_angle(code) => closed += code.len(),
            _ => {}
        }
    }
    false
}

pub fn holds_an_angle<'t>(codes: impl Iterator<Item = &'t str>) -> bool {
    let mut depth = 0_usize;
    for code in codes {
        match code {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            _ if depth == 0 && (code == "<" || is_closing_angle(code)) => return true,
            _ => {}
        }
    }
    false
}

fn is_closing_angle(code: &str) -> bool {
    !code.is_empty() && code.bytes().all(|byte| byte == b'>')
}

pub fn may_name_a_macro(word: &str) -> bool {
    word.starts_with(|c: char| c.is_alphabetic() || c == '_' || c == '$')
        && !matches!(
            word,
            "if" | "while"
                | "for"
                | "switch"
                | "return"
                | "co_return"
                | "co_await"
                | "co_yield"
                | "throw"
                | "catch"
                | "case"
                | "else"
                | "do"
                | "goto"
        )
}

pub fn is_a_hint(attribute: &str) -> bool {
    matches!(
        attribute,
        "likely" | "unlikely" | "__likely__" | "__unlikely__"
    )
}

pub fn is_behind_parameters(word: &str) -> bool {
    matches!(
        word,
        "const" | "volatile" | "noexcept" | "override" | "final"
    )
}

pub fn is_decltype(name: &str) -> bool {
    matches!(name, "decltype" | "__decltype")
}

pub fn takes_a_type(name: &str) -> bool {
    is_decltype(name)
        || matches!(
            name,
            "typeof"
                | "__typeof__"
                | "__typeof"
                | "typeof_unqual"
                | "__typeof_unqual"
                | "__typeof_unqual__"
                | "__attribute__"
                | "__attribute"
        )
}

pub fn may_need_double_parentheses(name: &str) -> bool {
    names_a_macro(name)
        || name
            .split('_')
            .any(|part| part.len() > 1 && part.bytes().all(|byte| byte.is_ascii_uppercase()))
}

pub fn names_a_macro(name: &str) -> bool {
    let mut has_letter = false;
    for byte in name.bytes() {
        if byte.is_ascii_lowercase() {
            return false;
        }
        has_letter |= byte.is_ascii_uppercase();
    }
    has_letter
}

impl<'a> FormatToken<'a> {
    pub fn is(&self, what: impl Match) -> bool {
        what.hit(self)
    }

    pub fn is_not(&self, what: impl Match) -> bool {
        !what.hit(self)
    }

    pub fn is_one_of(&self, what: impl Match) -> bool {
        what.hit(self)
    }

    pub fn is_none_of(&self, what: impl Match) -> bool {
        !what.hit(self)
    }

    pub fn prev(&self) -> Option<Tok<'a>> {
        self.previous.get()
    }

    pub fn nxt(&self) -> Option<Tok<'a>> {
        self.next.get()
    }

    pub fn matching(&self) -> Option<Tok<'a>> {
        self.matching_paren.get()
    }

    pub fn same(&self, other: &FormatToken<'_>) -> bool {
        std::ptr::addr_eq(std::ptr::from_ref(self), std::ptr::from_ref(other))
    }

    pub fn get_type(&self) -> TT {
        self.token_type.get()
    }

    fn is_unexpanded_arg(&self) -> bool {
        self.macro_ctx
            .borrow()
            .as_ref()
            .is_some_and(|ctx| ctx.role == MacroRole::UnexpandedArg)
    }

    pub fn set_type(&self, tt: TT) {
        if !self.is_unexpanded_arg() {
            self.token_type.set(tt);
        }
    }

    pub fn set_finalized_type(&self, tt: TT) {
        if !self.is_unexpanded_arg() {
            self.token_type.set(tt);
            self.type_is_finalized.set(true);
        }
    }

    pub fn overwrite_fixed_type(&self, tt: TT) {
        if !self.is_unexpanded_arg() {
            self.type_is_finalized.set(false);
            self.set_type(tt);
        }
    }

    pub fn is_type_finalized(&self) -> bool {
        self.type_is_finalized.get()
    }

    pub fn set_word(&self, word: WordInfo) {
        self.word.set(word);
        self.has_ident.set(true);
    }

    pub fn end_loc(&self) -> u32 {
        self.loc.get() + self.len.get()
    }

    pub fn is_if(&self) -> bool {
        self.is_if_with(true)
    }

    pub fn is_if_with(&self, allow_constexpr_macro: bool) -> bool {
        self.is(Kind::KwIf)
            || self.ends_sequence((Kind::KwConstexpr, Kind::KwIf))
            || (self.ends_sequence((Kind::Identifier, Kind::KwIf)) && allow_constexpr_macro)
    }

    pub fn is_loop(&self) -> bool {
        self.is((Kind::KwFor, Kind::KwWhile))
    }

    pub fn closes_scope_after_block(&self) -> bool {
        if self.is(BlockKind::Block) {
            return true;
        }
        self.closes_scope()
            && self
                .prev()
                .is_some_and(FormatToken::closes_scope_after_block)
    }

    pub fn starts_sequence<S: Sequence>(&self, sequence: S) -> bool {
        let mut tok: &FormatToken<'a> = self;
        let mut index = 0;
        loop {
            while tok.is(Kind::Comment)
                && let Some(next) = tok.nxt()
            {
                tok = next;
            }
            if !sequence.at(index, tok) {
                return false;
            }
            index += 1;
            if index == S::LEN {
                return true;
            }
            match tok.nxt() {
                Some(next) => tok = next,
                None => return false,
            }
        }
    }

    pub fn ends_sequence<S: Sequence>(&self, sequence: S) -> bool {
        let mut tok: &FormatToken<'a> = self;
        let mut index = 0;
        loop {
            while tok.is(Kind::Comment)
                && let Some(previous) = tok.prev()
            {
                tok = previous;
            }
            if !sequence.at(index, tok) {
                return false;
            }
            index += 1;
            if index == S::LEN {
                return true;
            }
            match tok.prev() {
                Some(previous) => tok = previous,
                None => return false,
            }
        }
    }

    pub fn is_string_literal(&self) -> bool {
        self.kind.get().is_string_literal()
    }

    pub fn is_attribute(&self) -> bool {
        self.is((Kind::KwUuAttribute, Kind::KwUuDeclspec, TT::AttributeMacro))
    }

    pub fn is_access_specifier_keyword(&self) -> bool {
        self.is((Kind::KwPublic, Kind::KwProtected, Kind::KwPrivate))
    }

    pub fn is_access_specifier(&self, colon_required: bool) -> bool {
        self.is_access_specifier_keyword()
            && (!colon_required || self.next_non_comment().is(Kind::Colon))
    }

    pub fn can_be_pointer_or_reference_qualifier(&self) -> bool {
        self.is((
            Kind::KwConst,
            Kind::KwRestrict,
            Kind::KwVolatile,
            Kind::KwUNonnull,
            Kind::KwUNullable,
            Kind::KwUNullUnspecified,
            Kind::KwUuPtr32,
            Kind::KwUuPtr64,
            Kind::KwUuFuncref,
        )) || self.is_attribute()
    }

    pub fn is_qt_property(&self) -> bool {
        QT_PROPERTY_KEYWORDS.binary_search(&self.text.get()).is_ok()
    }

    pub fn is_type_name(&self, lang: &LangOpts) -> bool {
        self.is(TT::TypeName)
            || self.kind.get().is_simple_type_specifier(lang)
            || ((lang.cxx_operator_names || lang.c11)
                && self.is(Kind::Identifier)
                && CPP_NON_KEYWORD_TYPES
                    .binary_search(&self.text.get())
                    .is_ok())
    }

    pub fn is_type_or_identifier(&self, lang: &LangOpts) -> bool {
        self.is_type_name(lang) || self.is((Kind::KwAuto, Kind::Identifier))
    }

    pub fn is_objc_access_specifier(&self) -> bool {
        self.is(Kind::At)
            && self
                .nxt()
                .is((ObjC::Public, ObjC::Protected, ObjC::Package, ObjC::Private))
    }

    pub fn is_objc_lifetime_qualifier(&self, style: &FormatStyle) -> bool {
        style.language == LanguageKind::ObjC
            && self.is(Kind::Identifier)
            && matches!(
                self.text.get().strip_prefix("__"),
                Some("autoreleasing" | "strong" | "weak" | "unsafe_unretained")
            )
    }

    pub fn opens_scope(&self) -> bool {
        (self.is(TT::DictLiteral) && self.is(Kind::Less))
            || self.is((
                Kind::LParen,
                Kind::LBrace,
                Kind::LSquare,
                TT::TemplateOpener,
            ))
    }

    pub fn closes_scope(&self) -> bool {
        (self.is(TT::DictLiteral) && self.is(Kind::Greater))
            || self.is((
                Kind::RParen,
                Kind::RBrace,
                Kind::RSquare,
                TT::TemplateCloser,
            ))
    }

    pub fn is_member_access(&self) -> bool {
        self.is((Kind::Arrow, Kind::Period, Kind::Arrowstar))
            && !self.is((
                TT::DesignatedInitializerPeriod,
                TT::TrailingReturnArrow,
                TT::LambdaArrow,
            ))
    }

    pub fn is_pointer_or_reference(&self) -> bool {
        self.is((Kind::Star, Kind::Amp, Kind::Ampamp))
    }

    pub fn is_placement_operator(&self) -> bool {
        self.is((Kind::KwNew, Kind::KwDelete))
    }

    pub fn is_unary_operator(&self) -> bool {
        self.is((
            Kind::Plus,
            Kind::Plusplus,
            Kind::Minus,
            Kind::Minusminus,
            Kind::Exclaim,
            Kind::Tilde,
            Kind::KwSizeof,
            Kind::KwAlignof,
        ))
    }

    pub fn is_binary_operator(&self) -> bool {
        self.precedence() > Prec::Comma
    }

    pub fn is_trailing_comment(&self) -> bool {
        self.is(Kind::Comment)
            && (self.is(TT::LineComment)
                || self.nxt().is_none_or(|next| next.newlines_before.get() > 0))
    }

    pub fn is_function_like_keyword(&self) -> bool {
        self.is_attribute()
            || self.is((
                Kind::KwThrow,
                Kind::KwTypeid,
                Kind::KwReturn,
                Kind::KwSizeof,
                Kind::KwAlignof,
                Kind::KwAlignas,
                Kind::KwDecltype,
                Kind::KwNoexcept,
                Kind::KwStaticAssert,
                Kind::KwUAtomic,
                Kind::KwTransformTypeTrait,
                Kind::KwRequires,
            ))
    }

    pub fn is_label_string(&self) -> bool {
        if !self.is(Kind::StringLiteral) {
            return false;
        }
        let mut content = self.text.get();
        content = content.strip_prefix(['"', '\'']).unwrap_or(content);
        content = content.strip_suffix(['"', '\'']).unwrap_or(content);
        let content = trim(content);
        content.len() > 1 && content.ends_with([':', '='])
    }

    pub fn start_of_non_whitespace(&self) -> u32 {
        self.ws_end.get()
    }

    pub fn has_whitespace_before(&self) -> bool {
        self.ws_start.get() != self.ws_end.get()
    }

    pub fn precedence(&self) -> Prec {
        match self.forced_precedence.get() {
            Prec::Unknown => bin_op_precedence(self.kind.get()),
            forced => forced,
        }
    }

    pub fn get_previous(&self, what: impl Match) -> Option<Tok<'a>> {
        let mut tok = self.prev();
        while let Some(current) = tok
            && !current.is(what)
        {
            tok = current.prev();
        }
        tok
    }

    pub fn previous_non_comment(&self) -> Option<Tok<'a>> {
        let mut tok = self.prev();
        while let Some(current) = tok
            && current.is(Kind::Comment)
        {
            tok = current.prev();
        }
        tok
    }

    pub fn next_non_comment(&self) -> Option<Tok<'a>> {
        let mut tok = self.nxt();
        while let Some(current) = tok
            && current.is(Kind::Comment)
        {
            tok = current.nxt();
        }
        tok
    }

    pub fn is_possible_macro(&self, allow_following_coloncolon: bool) -> bool {
        if !self.is(Kind::Identifier) || self.text.get().len() == 1 {
            return false;
        }
        if self.previous_non_comment().is(Kind::Coloncolon) {
            return false;
        }
        if !allow_following_coloncolon && self.next_non_comment().is(Kind::Coloncolon) {
            return false;
        }
        !self
            .text
            .get()
            .bytes()
            .any(|byte| byte.is_ascii_lowercase())
    }

    pub fn is_block_indented_init_r_brace(&self, style: &FormatStyle) -> bool {
        if style.cpp11_braced_list_style == BracedListStyle::Block
            || !style.break_before_close_bracket_braced_list
        {
            return false;
        }
        self.matching().is_some_and(|l_brace| {
            l_brace.is(BlockKind::BracedInit) || l_brace.prev().is(Kind::Equal)
        })
    }

    pub fn opens_block_or_block_type_list(&self, style: &FormatStyle) -> bool {
        self.is((TT::ArrayInitializerLSquare, TT::ProtoExtensionLSquare))
            || (self.is(Kind::LBrace)
                && (self.is((BlockKind::Block, TT::DictLiteral))
                    || (style.cpp11_braced_list_style == BracedListStyle::Block
                        && self.nesting_level.get() == 0)))
            || (self.is(Kind::Less) && style.is_proto())
    }

    pub fn is_cpp_structured_binding(&self, is_cpp: bool) -> bool {
        if !is_cpp || !self.is(Kind::LSquare) {
            return false;
        }
        let mut tok = self.previous_non_comment();
        while let Some(current) = tok
            && current.is((Kind::KwConst, Kind::KwVolatile, Kind::Amp, Kind::Ampamp))
        {
            tok = current.previous_non_comment();
        }
        tok.is(Kind::KwAuto)
    }

    pub fn closes_block_or_block_type_list(&self, style: &FormatStyle) -> bool {
        self.matching()
            .is_some_and(|opener| opener.opens_block_or_block_type_list(style))
    }

    pub fn is_line_comment(&self) -> bool {
        self.is(Kind::Comment) && !self.text.get().starts_with("/*")
    }

    pub fn is_return_type_prefix_specifier(&self) -> bool {
        self.is((
            Kind::KwStatic,
            Kind::KwExtern,
            Kind::KwInline,
            Kind::KwVirtual,
            Kind::KwConstexpr,
            Kind::KwConsteval,
            Kind::KwFriend,
            Kind::KwExport,
            Kind::KwUNoreturn,
            Kind::KwUuForceinline,
        ))
    }

    pub fn copy_from(&self, other: &Self) {
        macro_rules! copy {
            ($($field:ident)+) => { $(self.$field.set(other.$field.get());)+ };
        }
        copy!(kind text has_ident word loc len ws_start ws_end has_unescaped_newline is_multiline
            is_first must_break_before must_break_before_finalized is_unterminated_literal
            can_break_before closes_template_declaration starts_binary_expression
            ends_binary_expression part_of_multi_variable_decl_stmt continues_line_comment_section
            finalized closes_requires_clause ends_cpp_attribute_group
            has_enum_trailing_comma_handled block_kind decision packing_kind type_is_finalized
            token_type forced_precedence newlines_before newlines last_newline_offset column_width
            last_line_column_width spaces_required_before parameter_count block_parameter_count
            parent_bracket total_length original_column unbreakable_tail_length binding_strength
            nesting_level indent_level applied_indent_level split_penalty
            longest_objc_selector_name objc_selector_name_parts parameter_index fake_r_parens
            operator_index next_operator matching_paren previous next starts_column
            array_initializer_line_start is_array_initializer optional is_quoted kept_gap
            might_be_function_decl_paren has_form_feed_before first_after_pp_line brace_count
            macro_parent);
        self.role.borrow_mut().clone_from(&other.role.borrow());
        self.fake_l_parens
            .borrow_mut()
            .clone_from(&other.fake_l_parens.borrow());
        self.children
            .borrow_mut()
            .clone_from(&other.children.borrow());
        self.macro_ctx
            .borrow_mut()
            .clone_from(&other.macro_ctx.borrow());
    }
}

impl<'a> FormatToken<'a> {
    pub fn namespace_token(&'a self) -> Option<Tok<'a>> {
        let mut tok = Some(self);
        if self.is(Kind::Comment) {
            tok = self.next_non_comment();
        }
        if let Some(current) = tok
            && current.is((Kind::KwInline, Kind::KwExport))
        {
            tok = current.next_non_comment();
        }
        tok.filter(|current| current.is((Kind::KwNamespace, TT::NamespaceMacro)))
    }
}

pub trait OptTok<'a>: Copy {
    fn get(self) -> Option<Tok<'a>>;

    fn is(self, what: impl Match) -> bool {
        self.get().is_some_and(|tok| tok.is(what))
    }

    fn is_some_not(self, what: impl Match) -> bool {
        self.get().is_some_and(|tok| !tok.is(what))
    }

    fn is_none_or_not(self, what: impl Match) -> bool {
        !self.get().is_some_and(|tok| tok.is(what))
    }

    fn is_tok(self, other: &FormatToken<'_>) -> bool {
        self.get().is_some_and(|tok| tok.same(other))
    }
}

impl<'a> OptTok<'a> for Option<Tok<'a>> {
    fn get(self) -> Option<Tok<'a>> {
        self
    }
}

#[derive(Default)]
pub struct TokenSet(FxHashSet<usize>);

impl TokenSet {
    pub fn insert(&mut self, tok: Tok<'_>) -> bool {
        self.0.insert(std::ptr::from_ref(tok).addr())
    }

    pub fn insert_open(&mut self, tok: Tok<'_>) {
        if !tok.finalized.get() {
            self.insert(tok);
        }
    }

    pub fn contains(&self, tok: Tok<'_>) -> bool {
        self.0.contains(&std::ptr::from_ref(tok).addr())
    }

    pub fn keeps(&self, tok: Tok<'_>) -> bool {
        tok.finalized.get() && !self.contains(tok)
    }
}

pub fn same_tok(left: Option<Tok<'_>>, right: Option<Tok<'_>>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(left), Some(right)) => left.same(right),
        _ => false,
    }
}

pub fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\x0b', '\x0c', '\r'])
}

pub fn continues_line_comment(
    tok: &FormatToken<'_>,
    previous: Option<Tok<'_>>,
    min_column_token: Option<Tok<'_>>,
) -> bool {
    let (Some(previous), Some(min_column_token)) = (previous, min_column_token) else {
        return false;
    };
    let min_continue_column =
        min_column_token.original_column.get() + u32::from(!min_column_token.is_line_comment());
    tok.is_line_comment()
        && tok.newlines_before.get() == 1
        && previous.is_line_comment()
        && tok.original_column.get() >= min_continue_column
}
