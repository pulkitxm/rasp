/*! Ported from `compiler/rustc_span/src/symbol.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;
use std::sync::LazyLock;

use rustc_hash::FxBuildHasher;

use crate::syntax::session::{Edition, current_edition};
use crate::syntax::span::{DUMMY_SP, Span};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Symbol(u32);

macro_rules! symbols {
    (kw { $($kw:ident: $kw_text:literal,)* } sym { $($sym:ident: $sym_text:literal,)* }) => {
        #[expect(dead_code, reason = "reserved words are recognized by their place in this list")]
        enum Keyword { $($kw,)* }

        #[expect(non_camel_case_types, reason = "variants are named after the symbols they index")]
        enum Name { $($sym,)* }

        const KEYWORDS: &[&str] = &[$($kw_text,)*];

        #[expect(dead_code, reason = "reserved words are recognized by their place in this list")]
        #[expect(non_upper_case_globals, reason = "constants are named after keywords")]
        pub(crate) mod kw {
            use super::{Keyword, Symbol};
            $(pub(crate) const $kw: Symbol = Symbol(Keyword::$kw as u32);)*
        }

        #[expect(non_upper_case_globals, reason = "constants are named after symbols")]
        #[expect(clippy::cast_possible_truncation, reason = "a constant cannot use `try_from`")]
        pub(crate) mod sym {
            use super::{KEYWORDS, Name, Symbol};
            $(pub(crate) const $sym: Symbol = Symbol(KEYWORDS.len() as u32 + Name::$sym as u32);)*
        }

        const PREDEFINED: &[&str] = &[$($kw_text,)* $($sym_text,)*];
    };
}

symbols! {
    kw {
        DollarCrate: "$crate",
        PathRoot: "{{root}}",
        Underscore: "_",
        As: "as",
        Break: "break",
        Const: "const",
        Continue: "continue",
        Crate: "crate",
        Else: "else",
        Enum: "enum",
        Extern: "extern",
        False: "false",
        Fn: "fn",
        For: "for",
        If: "if",
        Impl: "impl",
        In: "in",
        Let: "let",
        Loop: "loop",
        Match: "match",
        Mod: "mod",
        Move: "move",
        Mut: "mut",
        Pub: "pub",
        Ref: "ref",
        Return: "return",
        SelfLower: "self",
        SelfUpper: "Self",
        Static: "static",
        Struct: "struct",
        Super: "super",
        Trait: "trait",
        True: "true",
        Type: "type",
        Unsafe: "unsafe",
        Use: "use",
        Where: "where",
        While: "while",
        Abstract: "abstract",
        Become: "become",
        Box: "box",
        Do: "do",
        Final: "final",
        Macro: "macro",
        Override: "override",
        Priv: "priv",
        Typeof: "typeof",
        Unsized: "unsized",
        Virtual: "virtual",
        Yield: "yield",
        Async: "async",
        Await: "await",
        Dyn: "dyn",
        Gen: "gen",
        Try: "try",
        StaticLifetime: "'static",
        UnderscoreLifetime: "'_",
        Auto: "auto",
        Builtin: "builtin",
        Catch: "catch",
        ContractEnsures: "contract_ensures",
        ContractRequires: "contract_requires",
        Default: "default",
        MacroRules: "macro_rules",
        Pin: "pin",
        Raw: "raw",
        Reuse: "reuse",
        Safe: "safe",
        Union: "union",
        Yeet: "yeet",
    }
    sym {
        empty: "",
        C: "C",
        bikeshed: "bikeshed",
        cfg_attr: "cfg_attr",
        deref: "deref",
        derive: "derive",
        doc: "doc",
        f128: "f128",
        f16: "f16",
        f32: "f32",
        f64: "f64",
        field_of: "field_of",
        i128: "i128",
        i16: "i16",
        i32: "i32",
        i64: "i64",
        i8: "i8",
        isize: "isize",
        macro_use: "macro_use",
        offset_of: "offset_of",
        type_ascribe: "type_ascribe",
        u128: "u128",
        u16: "u16",
        u32: "u32",
        u64: "u64",
        u8: "u8",
        underscore_imports: "underscore_imports",
        unwrap_binder: "unwrap_binder",
        usize: "usize",
        wrap_binder: "wrap_binder",
    }
}

type FxMap<K> = HashMap<K, u32, FxBuildHasher>;

static PREDEFINED_INDICES: LazyLock<FxMap<&'static str>> = LazyLock::new(|| {
    (0..)
        .zip(PREDEFINED)
        .map(|(index, text)| (*text, index))
        .collect()
});

#[derive(Default)]
struct Interner {
    indices: FxMap<Rc<str>>,
    texts: Vec<Rc<str>>,
}

thread_local! {
    static INTERNER: RefCell<Interner> = RefCell::default();
}

pub(crate) fn clear_interner() {
    INTERNER.with_borrow_mut(|interner| *interner = Interner::default());
}

#[derive(Clone, Debug)]
pub(crate) enum SymbolText {
    Predefined(&'static str),
    Interned(Rc<str>),
}

impl std::ops::Deref for SymbolText {
    type Target = str;

    fn deref(&self) -> &str {
        match self {
            Self::Predefined(text) => text,
            Self::Interned(text) => text,
        }
    }
}

impl fmt::Display for SymbolText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&**self, f)
    }
}

impl PartialEq<str> for SymbolText {
    fn eq(&self, other: &str) -> bool {
        **self == *other
    }
}

impl PartialEq<&str> for SymbolText {
    fn eq(&self, other: &&str) -> bool {
        **self == **other
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a constant cannot use `try_from`"
)]
const PREDEFINED_COUNT: u32 = PREDEFINED.len() as u32;

impl Symbol {
    pub(crate) fn intern(text: &str) -> Self {
        if let Some(index) = PREDEFINED_INDICES.get(text) {
            return Self(*index);
        }
        INTERNER.with_borrow_mut(|interner| {
            if let Some(index) = interner.indices.get(text) {
                return Self(*index);
            }
            let index =
                PREDEFINED_COUNT.plus(u32::try_from(interner.texts.len()).unwrap_or(u32::MAX));
            let text: Rc<str> = Rc::from(text);
            interner.texts.push(Rc::clone(&text));
            interner.indices.insert(text, index);
            Self(index)
        })
    }

    pub(crate) fn as_str(self) -> SymbolText {
        match PREDEFINED.get(self.0 as usize) {
            Some(text) => SymbolText::Predefined(text),
            None => INTERNER.with_borrow(|interner| {
                interner
                    .texts
                    .get(self.0.saturating_sub(PREDEFINED_COUNT) as usize)
                    .map_or(SymbolText::Predefined(""), |text| {
                        SymbolText::Interned(Rc::clone(text))
                    })
            }),
        }
    }

    fn is_special(self) -> bool {
        self <= kw::Underscore
    }

    fn is_used_keyword_always(self) -> bool {
        self >= kw::As && self <= kw::While
    }

    fn is_unused_keyword_always(self) -> bool {
        self >= kw::Abstract && self <= kw::Yield
    }

    fn is_used_keyword_conditional(self) -> bool {
        (self >= kw::Async && self <= kw::Dyn) && current_edition() >= Edition::Edition2018
    }

    fn is_unused_keyword_conditional(self) -> bool {
        self == kw::Gen && current_edition() >= Edition::Edition2024
            || self == kw::Try && current_edition() >= Edition::Edition2018
    }

    pub(crate) fn is_reserved(self) -> bool {
        self.is_special()
            || self.is_used_keyword_always()
            || self.is_unused_keyword_always()
            || self.is_used_keyword_conditional()
            || self.is_unused_keyword_conditional()
    }

    pub(crate) fn is_path_segment_keyword(self) -> bool {
        self == kw::Super
            || self == kw::SelfLower
            || self == kw::SelfUpper
            || self == kw::Crate
            || self == kw::PathRoot
            || self == kw::DollarCrate
    }

    pub(crate) fn is_bool_lit(self) -> bool {
        self == kw::True || self == kw::False
    }

    pub(crate) fn can_be_raw(self) -> bool {
        self != sym::empty && self != kw::Underscore && !self.is_path_segment_keyword()
    }
}

impl fmt::Debug for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&*self.as_str(), f)
    }
}

impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&*self.as_str(), f)
    }
}

#[derive(Clone, Copy, Eq)]
pub(crate) struct Ident {
    pub(crate) name: Symbol,
    pub(crate) span: Span,
}

impl Ident {
    pub(crate) fn new(name: Symbol, span: Span) -> Self {
        Self { name, span }
    }

    pub(crate) fn with_dummy_span(name: Symbol) -> Self {
        Self::new(name, DUMMY_SP)
    }

    pub(crate) fn as_str(&self) -> SymbolText {
        self.name.as_str()
    }

    fn without_first_quote(self) -> Self {
        self.as_str()
            .strip_prefix('\'')
            .map_or(self, |name| Self::new(Symbol::intern(name), self.span))
    }

    pub(crate) fn is_reserved(self) -> bool {
        self.name.is_reserved()
    }

    pub(crate) fn is_path_segment_keyword(self) -> bool {
        self.name.is_path_segment_keyword()
    }

    pub(crate) fn is_raw_guess(self) -> bool {
        self.name.can_be_raw() && self.is_reserved()
    }

    fn is_raw_lifetime_guess(self) -> bool {
        if self.as_str() == "'" {
            return false;
        }
        let name = self.without_first_quote().name;
        name != self.name
            && name.can_be_raw()
            && name.is_reserved()
            && ![kw::Underscore, kw::Static].contains(&name)
    }
}

impl PartialEq for Ident {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl std::hash::Hash for Ident {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.name.hash(state);
    }
}

impl fmt::Debug for Ident {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl fmt::Display for Ident {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_raw_lifetime_guess() {
            write!(f, "'r#{}", self.without_first_quote().name)
        } else if self.is_raw_guess() {
            write!(f, "r#{}", self.name)
        } else {
            write!(f, "{}", self.name)
        }
    }
}
