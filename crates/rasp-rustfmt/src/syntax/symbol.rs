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
        enum Keyword { $($kw,)* }

        #[expect(non_camel_case_types, reason = "variants are named after the symbols they index")]
        #[expect(clippy::upper_case_acronyms, reason = "variants are named after the symbols they index")]
        enum Name { $($sym,)* }

        const KEYWORDS: &[&str] = &[$($kw_text,)*];

        #[expect(non_upper_case_globals, reason = "constants are named after keywords")]
        pub(crate) mod kw {
            use super::{Keyword, Symbol};
            $(pub(crate) const $kw: Symbol = Symbol(Keyword::$kw as u32);)*
        }

        #[expect(non_upper_case_globals, reason = "constants are named after symbols")]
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
        Fn: "Fn",
        FnMut: "FnMut",
        FnOnce: "FnOnce",
        allow: "allow",
        and: "and",
        associated_const_equality: "associated_const_equality",
        async_for_loop: "async_for_loop",
        async_trait_bounds: "async_trait_bounds",
        att_syntax: "att_syntax",
        attribute: "attribute",
        auto_traits: "auto_traits",
        automatically_derived: "automatically_derived",
        bikeshed: "bikeshed",
        block: "block",
        bool: "bool",
        builtin_syntax: "builtin_syntax",
        cfg: "cfg",
        cfg_attr: "cfg_attr",
        char: "char",
        clobber_abi: "clobber_abi",
        closure_lifetime_binder: "closure_lifetime_binder",
        const_block_items: "const_block_items",
        const_closures: "const_closures",
        const_trait_impl: "const_trait_impl",
        contracts_internals: "contracts_internals",
        coroutines: "coroutines",
        cr: "cr",
        decl_macro: "decl_macro",
        default_field_values: "default_field_values",
        deny: "deny",
        deprecated: "deprecated",
        deref: "deref",
        derive: "derive",
        doc: "doc",
        drop: "drop",
        dummy: "<!dummy!>",
        ergonomic_clones: "ergonomic_clones",
        exists: "exists",
        expect: "expect",
        explicit_tail_calls: "explicit_tail_calls",
        expr: "expr",
        expr_2021: "expr_2021",
        f128: "f128",
        f16: "f16",
        f32: "f32",
        f64: "f64",
        field_of: "field_of",
        final_associated_functions: "final_associated_functions",
        fn_delegation: "fn_delegation",
        forall: "forall",
        forbid: "forbid",
        frontmatter: "frontmatter",
        gca_min_const_items: "gca_min_const_items",
        gen_blocks: "gen_blocks",
        generic_const_items: "generic_const_items",
        guard: "guard",
        guard_patterns: "guard_patterns",
        hidden: "hidden",
        i128: "i128",
        i16: "i16",
        i32: "i32",
        i64: "i64",
        i8: "i8",
        ident: "ident",
        impl_restriction: "impl_restriction",
        import: "import",
        include: "include",
        inlateout: "inlateout",
        inout: "inout",
        is: "is",
        isize: "isize",
        item: "item",
        keyword: "keyword",
        label: "label",
        lateout: "lateout",
        lifetime: "lifetime",
        literal: "literal",
        macro_use: "macro_use",
        may_unwind: "may_unwind",
        meta: "meta",
        min_specialization: "min_specialization",
        more_qualified_paths: "more_qualified_paths",
        move_expr: "move_expr",
        mut_ref: "mut_ref",
        mut_restriction: "mut_restriction",
        named_fn_trait_parameters: "named_fn_trait_parameters",
        negative_bounds: "negative_bounds",
        negative_impls: "negative_impls",
        never_patterns: "never_patterns",
        nomem: "nomem",
        noreturn: "noreturn",
        nostack: "nostack",
        not: "not",
        note: "note",
        null: "null",
        of: "of",
        offset_of: "offset_of",
        options: "options",
        or: "or",
        out: "out",
        pat: "pat",
        pat_param: "pat_param",
        path: "path",
        pin_ergonomics: "pin_ergonomics",
        postfix_match: "postfix_match",
        preserves_flags: "preserves_flags",
        proc_macro: "proc_macro",
        proc_macro_attribute: "proc_macro_attribute",
        proc_macro_derive: "proc_macro_derive",
        public: "public",
        pure: "pure",
        readonly: "readonly",
        require: "require",
        return_type_notation: "return_type_notation",
        rustc_doc_primitive: "rustc_doc_primitive",
        rustc_splat: "rustc_splat",
        specialization: "specialization",
        stmt: "stmt",
        super_let: "super_let",
        sym: "sym",
        trait_alias: "trait_alias",
        try_blocks: "try_blocks",
        try_blocks_heterogeneous: "try_blocks_heterogeneous",
        tt: "tt",
        ty: "ty",
        type_ascribe: "type_ascribe",
        u128: "u128",
        u16: "u16",
        u32: "u32",
        u64: "u64",
        u8: "u8",
        underscore_imports: "underscore_imports",
        unnamed_enum_variants: "unnamed_enum_variants",
        unsafe_binders: "unsafe_binders",
        unsafe_fields: "unsafe_fields",
        unwrap_binder: "unwrap_binder",
        using: "using",
        usize: "usize",
        var: "var",
        vis: "vis",
        warn: "warn",
        where_clause_attrs: "where_clause_attrs",
        wrap_binder: "wrap_binder",
        yeet_expr: "yeet_expr",
        yield_expr: "yield_expr",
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
            let index = PREDEFINED_COUNT + interner.texts.len() as u32;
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
                    .get((self.0 - PREDEFINED_COUNT) as usize)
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
