macro_rules! kinds {
    ($($variant:ident $name:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[repr(u8)]
        pub enum Kind { $($variant),* }

        impl Kind {
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];

            #[must_use]
            pub const fn name(self) -> &'static str {
                match self { $(Self::$variant => $name),* }
            }

            #[must_use]
            pub fn parse(name: &str) -> Option<Self> {
                match name { $($name => Some(Self::$variant),)* _ => None }
            }
        }
    };
}

kinds! {
    True "true", False "false", Nil "nil", Int "int", Float "float", Str "str", Dstr "dstr",
    Sym "sym", Dsym "dsym", Xstr "xstr", Regopt "regopt", Regexp "regexp", Array "array",
    Splat "splat", Pair "pair", Kwsplat "kwsplat", Hash "hash", Irange "irange", Erange "erange",
    Self_ "self", Lvar "lvar", Ivar "ivar", Cvar "cvar", Gvar "gvar", Const "const",
    Defined "defined?", Lvasgn "lvasgn", Ivasgn "ivasgn", Cvasgn "cvasgn", Gvasgn "gvasgn",
    Casgn "casgn", Mlhs "mlhs", Masgn "masgn", OpAsgn "op_asgn", AndAsgn "and_asgn",
    Ensure "ensure", Rescue "rescue", ArgExpr "arg_expr", OrAsgn "or_asgn", BackRef "back_ref",
    NthRef "nth_ref", MatchWithLvasgn "match_with_lvasgn", MatchCurrentLine "match_current_line",
    Module "module", Class "class", Sclass "sclass", Def "def", Defs "defs", Undef "undef",
    Alias "alias", Args "args", Cbase "cbase", Arg "arg", Optarg "optarg", Restarg "restarg",
    Blockarg "blockarg", BlockPass "block_pass", Kwarg "kwarg", Kwoptarg "kwoptarg",
    Kwrestarg "kwrestarg", Kwnilarg "kwnilarg", Blocknilarg "blocknilarg", Send "send",
    Csend "csend", Super "super", Zsuper "zsuper", Yield "yield", Block "block",
    And "and", Not "not", Or "or", If "if", When "when", Case "case", While "while",
    Until "until", WhilePost "while_post", UntilPost "until_post", For "for", Break "break",
    Next "next", Redo "redo", Return "return", Begin "begin", Kwbegin "kwbegin", Retry "retry",
    Preexe "preexe", Postexe "postexe", Iflipflop "iflipflop", Eflipflop "eflipflop",
    Shadowarg "shadowarg", Complex "complex", Rational "rational", Numblock "numblock",
    Itblock "itblock", CaseMatch "case_match", InPattern "in_pattern",
    MatchPattern "match_pattern", MatchPatternP "match_pattern_p", Pin "pin",
    MatchAlt "match_alt", MatchAs "match_as", MatchRest "match_rest", MatchVar "match_var",
    ArrayPattern "array_pattern", ArrayPatternWithTail "array_pattern_with_tail",
    HashPattern "hash_pattern", ConstPattern "const_pattern", FindPattern "find_pattern",
    MatchNilPattern "match_nil_pattern", EmptyElse "empty_else", IfGuard "if_guard",
    UnlessGuard "unless_guard", ForwardArg "forward_arg", ForwardArgs "forward_args",
    ForwardedArgs "forwarded_args", ForwardedRestarg "forwarded_restarg",
    ForwardedKwrestarg "forwarded_kwrestarg", Resbody "resbody", ErrorNode "error",
}

impl Kind {
    #[must_use]
    pub fn group(self) -> Option<&'static str> {
        Some(match self {
            Self::Def | Self::Defs => "any_def",
            Self::Arg
            | Self::Optarg
            | Self::Restarg
            | Self::Kwarg
            | Self::Kwoptarg
            | Self::Kwrestarg
            | Self::Blockarg
            | Self::ForwardArg
            | Self::Shadowarg => "argument",
            Self::True | Self::False => "boolean",
            Self::Int | Self::Float | Self::Rational | Self::Complex => "numeric",
            Self::Str | Self::Dstr | Self::Xstr => "any_str",
            Self::Sym | Self::Dsym => "any_sym",
            Self::Irange | Self::Erange => "range",
            Self::Send | Self::Csend => "call",
            Self::Block | Self::Numblock | Self::Itblock => "any_block",
            Self::MatchPattern | Self::MatchPatternP => "any_match_pattern",
            _ => return None,
        })
    }

    #[must_use]
    pub const fn is_call(self) -> bool {
        matches!(self, Self::Send | Self::Csend)
    }
    #[must_use]
    pub const fn is_any_block(self) -> bool {
        matches!(self, Self::Block | Self::Numblock | Self::Itblock)
    }
    #[must_use]
    pub const fn is_any_def(self) -> bool {
        matches!(self, Self::Def | Self::Defs)
    }
    #[must_use]
    pub const fn is_any_str(self) -> bool {
        matches!(self, Self::Str | Self::Dstr | Self::Xstr)
    }
    #[must_use]
    pub const fn is_any_sym(self) -> bool {
        matches!(self, Self::Sym | Self::Dsym)
    }
    #[must_use]
    pub const fn is_boolean(self) -> bool {
        matches!(self, Self::True | Self::False)
    }
    #[must_use]
    pub const fn is_numeric(self) -> bool {
        matches!(
            self,
            Self::Int | Self::Float | Self::Rational | Self::Complex
        )
    }
    #[must_use]
    pub const fn is_range(self) -> bool {
        matches!(self, Self::Irange | Self::Erange)
    }
    #[must_use]
    pub const fn is_argument(self) -> bool {
        matches!(
            self,
            Self::Arg
                | Self::Optarg
                | Self::Restarg
                | Self::Kwarg
                | Self::Kwoptarg
                | Self::Kwrestarg
                | Self::Blockarg
                | Self::ForwardArg
                | Self::Shadowarg
        )
    }
    #[must_use]
    pub const fn is_any_match_pattern(self) -> bool {
        matches!(self, Self::MatchPattern | Self::MatchPatternP)
    }
    #[must_use]
    pub const fn is_loop(self) -> bool {
        matches!(
            self,
            Self::While | Self::Until | Self::WhilePost | Self::UntilPost | Self::For
        )
    }
    #[must_use]
    pub const fn is_post_condition_loop(self) -> bool {
        matches!(self, Self::WhilePost | Self::UntilPost)
    }
    #[must_use]
    pub const fn is_truthy_literal(self) -> bool {
        matches!(
            self,
            Self::Str
                | Self::Dstr
                | Self::Xstr
                | Self::Int
                | Self::Float
                | Self::Sym
                | Self::Dsym
                | Self::Array
                | Self::Hash
                | Self::Regexp
                | Self::True
                | Self::Irange
                | Self::Erange
                | Self::Complex
                | Self::Rational
                | Self::Regopt
        )
    }
    #[must_use]
    pub const fn is_falsey_literal(self) -> bool {
        matches!(self, Self::False | Self::Nil)
    }
    #[must_use]
    pub const fn is_literal(self) -> bool {
        self.is_truthy_literal() || self.is_falsey_literal()
    }
    #[must_use]
    pub const fn is_composite_literal(self) -> bool {
        matches!(
            self,
            Self::Dstr
                | Self::Xstr
                | Self::Dsym
                | Self::Array
                | Self::Hash
                | Self::Irange
                | Self::Erange
                | Self::Regexp
        )
    }
    #[must_use]
    pub const fn is_basic_literal(self) -> bool {
        self.is_literal() && !self.is_composite_literal()
    }
    #[must_use]
    pub const fn is_mutable_literal(self) -> bool {
        matches!(
            self,
            Self::Str
                | Self::Dstr
                | Self::Xstr
                | Self::Array
                | Self::Hash
                | Self::Regexp
                | Self::Irange
                | Self::Erange
        )
    }
    #[must_use]
    pub const fn is_immutable_literal(self) -> bool {
        self.is_literal() && !self.is_mutable_literal()
    }
    #[must_use]
    pub const fn is_equals_asgn(self) -> bool {
        matches!(
            self,
            Self::Lvasgn | Self::Ivasgn | Self::Cvasgn | Self::Gvasgn | Self::Casgn | Self::Masgn
        )
    }
    #[must_use]
    pub const fn is_shorthand_asgn(self) -> bool {
        matches!(self, Self::OpAsgn | Self::OrAsgn | Self::AndAsgn)
    }
    #[must_use]
    pub const fn is_assignment(self) -> bool {
        self.is_equals_asgn() || self.is_shorthand_asgn()
    }
    #[must_use]
    pub const fn is_basic_conditional(self) -> bool {
        matches!(self, Self::If | Self::While | Self::Until)
    }
    #[must_use]
    pub const fn is_conditional(self) -> bool {
        self.is_basic_conditional() || matches!(self, Self::Case | Self::CaseMatch)
    }
    #[must_use]
    pub const fn is_variable(self) -> bool {
        matches!(self, Self::Ivar | Self::Gvar | Self::Cvar | Self::Lvar)
    }
    #[must_use]
    pub const fn is_reference(self) -> bool {
        matches!(self, Self::NthRef | Self::BackRef)
    }
    #[must_use]
    pub const fn is_operator_keyword(self) -> bool {
        matches!(self, Self::And | Self::Or)
    }
}
