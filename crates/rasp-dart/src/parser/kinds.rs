use crate::token::TokenKind::{self, *};

pub(super) const ASSIGNMENT: u8 = 1;
pub(super) const CASCADE: u8 = 2;
pub(super) const CONDITIONAL: u8 = 3;
pub(super) const IF_NULL: u8 = 4;
pub(super) const LOGICAL_OR: u8 = 5;
pub(super) const LOGICAL_AND: u8 = 6;
pub(super) const EQUALITY: u8 = 7;
pub(super) const RELATIONAL: u8 = 8;
pub(super) const BITWISE_OR: u8 = 9;
pub(super) const BITWISE_XOR: u8 = 10;
pub(super) const BITWISE_AND: u8 = 11;
pub(super) const SHIFT: u8 = 12;
pub(super) const ADDITIVE: u8 = 13;
pub(super) const MULTIPLICATIVE: u8 = 14;
pub(super) const PREFIX: u8 = 15;
pub(super) const POSTFIX: u8 = 16;
pub(super) const SELECTOR: u8 = 17;

pub(super) fn precedence(kind: TokenKind) -> u8 {
    match kind {
        Eq | StarEq | SlashEq | TildeSlashEq | PercentEq | PlusEq | MinusEq | LtLtEq | GtGtEq
        | GtGtGtEq | AmpEq | CaretEq | BarEq | AmpAmpEq | BarBarEq | QuestionQuestionEq => {
            ASSIGNMENT
        }
        PeriodPeriod | QuestionPeriodPeriod => CASCADE,
        Question => CONDITIONAL,
        QuestionQuestion => IF_NULL,
        BarBar => LOGICAL_OR,
        AmpAmp => LOGICAL_AND,
        EqEq | BangEq => EQUALITY,
        Lt | LtEq | Gt | GtEq | KwIs | KwAs => RELATIONAL,
        Bar => BITWISE_OR,
        Caret => BITWISE_XOR,
        Amp => BITWISE_AND,
        LtLt | GtGt | GtGtGt => SHIFT,
        Plus | Minus => ADDITIVE,
        Star | Slash | TildeSlash | Percent => MULTIPLICATIVE,
        Tilde => PREFIX,
        PlusPlus | MinusMinus => POSTFIX,
        Period | QuestionPeriod | OpenParen | OpenBracket | Index => SELECTOR,
        _ => 0,
    }
}

pub(super) fn is_built_in(kind: TokenKind) -> bool {
    matches!(
        kind,
        KwAbstract
            | KwAs
            | KwAugment
            | KwCovariant
            | KwDeferred
            | KwDynamic
            | KwExport
            | KwExtension
            | KwExternal
            | KwFactory
            | KwFunction
            | KwGet
            | KwImplements
            | KwImport
            | KwInterface
            | KwLate
            | KwLibrary
            | KwMixin
            | KwOperator
            | KwPart
            | KwRequired
            | KwSet
            | KwStatic
            | KwTypedef
    )
}

pub(super) fn is_pseudo(kind: TokenKind) -> bool {
    matches!(
        kind,
        KwAsync
            | KwAwait
            | KwBase
            | KwHide
            | KwInout
            | KwNative
            | KwOf
            | KwOn
            | KwOut
            | KwPatch
            | KwSealed
            | KwShow
            | KwSource
            | KwSync
            | KwWhen
            | KwYield
    )
}

pub(super) fn is_identifier(kind: TokenKind) -> bool {
    kind == Identifier || is_pseudo(kind) || is_built_in(kind)
}

pub(super) fn is_word(kind: TokenKind) -> bool {
    kind == Identifier || kind.is_keyword()
}

pub(super) fn is_modifier_keyword(kind: TokenKind) -> bool {
    matches!(
        kind,
        KwAbstract
            | KwAugment
            | KwConst
            | KwCovariant
            | KwExternal
            | KwFinal
            | KwLate
            | KwRequired
            | KwStatic
            | KwVar
    )
}

pub(super) fn is_top_level_keyword(kind: TokenKind) -> bool {
    matches!(
        kind,
        KwClass
            | KwEnum
            | KwExport
            | KwExtension
            | KwImport
            | KwLibrary
            | KwMixin
            | KwPart
            | KwTypedef
    )
}

pub(super) fn is_definable_operator(kind: TokenKind) -> bool {
    matches!(
        kind,
        Amp | Bar
            | Caret
            | EqEq
            | Gt
            | GtEq
            | GtGt
            | GtGtGt
            | Index
            | IndexEq
            | Lt
            | LtEq
            | LtLt
            | Minus
            | Percent
            | Plus
            | Slash
            | Star
            | Tilde
            | TildeSlash
    )
}

pub(super) fn is_binary_operator(kind: TokenKind) -> bool {
    matches!(
        kind,
        Amp | AmpAmp
            | Bar
            | BarBar
            | Caret
            | EqEq
            | BangEq
            | Gt
            | GtEq
            | GtGt
            | GtGtGt
            | Lt
            | LtEq
            | LtLt
            | Minus
            | Percent
            | Plus
            | QuestionQuestion
            | Slash
            | Star
            | TildeSlash
    )
}

pub(super) fn starts_function_body(kind: TokenKind) -> bool {
    matches!(kind, OpenBrace | Arrow | KwAsync | KwSync)
}

pub(super) fn is_closer(kind: TokenKind) -> bool {
    matches!(kind, Gt | GtGt | GtEq | GtGtGt | GtGtEq | GtGtGtEq)
}

pub(super) fn after_first_angle(kind: TokenKind) -> TokenKind {
    match kind {
        GtGt => Gt,
        GtEq => Eq,
        GtGtGt => GtGt,
        GtGtEq => GtEq,
        GtGtGtEq => GtGtEq,
        other => other,
    }
}
