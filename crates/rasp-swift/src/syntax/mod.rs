mod keyword;
mod keyword_index;
mod kinds;
mod nodes;
mod rewriter;
mod token;
mod tree;
mod trivia;

pub use keyword::Keyword;
pub use kinds::Kinds;
pub use nodes::*;
pub use rewriter::{SyntaxRewriter, SyntaxVisitor, VisitorContinueKind, walk};
pub use token::TokenKind;
pub use tree::{
    Raw, RawData, RawNode, RawToken, Syntax, SyntaxCollection, SyntaxNode, SyntaxNodeOfKind,
    TokenSyntax,
};
pub use trivia::{Trivia, TriviaPiece, escaped, trivia_len, trivia_text};

macro_rules! define_keywords {
    ($($name:ident $text:literal $lexer:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[repr(u8)]
        pub enum Keyword {
            $($name,)*
        }

        impl Keyword {
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];

            pub const fn text(self) -> &'static str {
                match self {
                    $(Self::$name => $text,)*
                }
            }

            pub const fn is_lexer_classified(self) -> bool {
                match self {
                    $(Self::$name => $lexer,)*
                }
            }

            pub fn from_text(text: &str) -> Option<Self> {
                $crate::syntax::keyword_index::keyword_named(text)
            }
        }
    };
}

macro_rules! define_node_struct {
    ($name:ident, |$kind:ident| $test:expr) => {
        #[derive(Clone, Copy, PartialEq, Eq)]
        pub struct $name<'a>($crate::syntax::Syntax<'a>);

        impl<'a> $crate::syntax::SyntaxNode<'a> for $name<'a> {
            fn can_cast($kind: SyntaxKind) -> bool {
                $test
            }

            fn cast_unchecked(node: $crate::syntax::Syntax<'a>) -> Self {
                Self(node)
            }

            fn syntax(self) -> $crate::syntax::Syntax<'a> {
                self.0
            }
        }

        impl<'a> std::ops::Deref for $name<'a> {
            type Target = $crate::syntax::Syntax<'a>;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        impl std::fmt::Debug for $name<'_> {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                std::fmt::Debug::fmt(&self.0, f)
            }
        }
    };
}

macro_rules! define_getter {
    ($get:ident $idx:ident $child:ident required) => {
        pub fn $get(self) -> $child<'a> {
            self.0
                .child_as::<$child<'a>>(Self::$idx)
                .expect("a required child is present")
        }
    };
    ($get:ident $idx:ident $child:ident optional) => {
        pub fn $get(self) -> Option<$child<'a>> {
            self.0.child_as::<$child<'a>>(Self::$idx)
        }
    };
}

macro_rules! define_nodes {
    (
        $($section:ident $base:ident {
            $($kind:ident $name:ident {
                $($get:ident $idx:ident $index:literal $child:ident $presence:ident;)*
            })*
        })*
        ; collection { $($ckind:ident $cname:ident $element:ident;)* }
    ) => {
        use $crate::syntax::{Syntax, SyntaxCollection, TokenSyntax};

        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[repr(u16)]
        pub enum SyntaxKind {
            Token,
            $($($kind,)*)*
            $($ckind,)*
        }

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[allow(non_camel_case_types, reason = "named after the sections of the table")]
        enum Section {
            token,
            $($section,)*
            collection,
        }

        impl SyntaxKind {
            const fn section(self) -> Section {
                match self {
                    Self::Token => Section::token,
                    $($(Self::$kind => Section::$section,)*)*
                    $(Self::$ckind => Section::collection,)*
                }
            }

            pub const fn name(self) -> &'static str {
                match self {
                    Self::Token => "Token",
                    $($(Self::$kind => stringify!($kind),)*)*
                    $(Self::$ckind => stringify!($ckind),)*
                }
            }

            pub fn is_collection(self) -> bool {
                self.section() == Section::collection
            }
        }

        $(define_node_struct!($base, |kind| kind.section() == Section::$section);)*

        $($(
            define_node_struct!($name, |kind| kind == SyntaxKind::$kind);

            impl<'a> $crate::syntax::SyntaxNodeOfKind<'a> for $name<'a> {
                const KIND: SyntaxKind = SyntaxKind::$kind;
            }

            impl<'a> $name<'a> {
                $(
                    pub const $idx: usize = $index;
                    define_getter!($get $idx $child $presence);
                )*
            }
        )*)*

        $(
            define_node_struct!($cname, |kind| kind == SyntaxKind::$ckind);

            impl<'a> $crate::syntax::SyntaxNodeOfKind<'a> for $cname<'a> {
                const KIND: SyntaxKind = SyntaxKind::$ckind;
            }

            impl<'a> SyntaxCollection<'a> for $cname<'a> {
                type Element = $element<'a>;
            }
        )*
    };
}

use {define_getter, define_keywords, define_node_struct, define_nodes};
