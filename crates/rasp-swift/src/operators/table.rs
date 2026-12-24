#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PrecedenceGroup {
    Assignment,
    FunctionArrow,
    Ternary,
    LogicalDisjunction,
    LogicalConjunction,
    Comparison,
    NilCoalescing,
    Casting,
    RangeFormation,
    Addition,
    Multiplication,
    BitwiseShift,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Associativity {
    None,
    Left,
    Right,
}

impl PrecedenceGroup {
    pub const fn associativity(self) -> Associativity {
        match self {
            Self::Assignment | Self::FunctionArrow | Self::Ternary | Self::NilCoalescing => {
                Associativity::Right
            }
            Self::LogicalDisjunction
            | Self::LogicalConjunction
            | Self::Addition
            | Self::Multiplication => Associativity::Left,
            Self::Comparison | Self::Casting | Self::RangeFormation | Self::BitwiseShift => {
                Associativity::None
            }
        }
    }

    pub const fn is_assignment(self) -> bool {
        matches!(self, Self::Assignment)
    }
}

pub fn infix_precedence_group(name: &str) -> Option<PrecedenceGroup> {
    Some(match name {
        "<<" | "&<<" | ">>" | "&>>" => PrecedenceGroup::BitwiseShift,
        "*" | "&*" | "/" | "%" | "&" => PrecedenceGroup::Multiplication,
        "+" | "&+" | "-" | "&-" | "|" | "^" => PrecedenceGroup::Addition,
        "..." | "..<" => PrecedenceGroup::RangeFormation,
        "??" => PrecedenceGroup::NilCoalescing,
        "<" | "<=" | ">" | ">=" | "==" | "!=" | "===" | "!==" | "~=" => PrecedenceGroup::Comparison,
        "&&" => PrecedenceGroup::LogicalConjunction,
        "||" => PrecedenceGroup::LogicalDisjunction,
        "*=" | "&*=" | "/=" | "%=" | "+=" | "&+=" | "-=" | "&-=" | "<<=" | "&<<=" | ">>="
        | "&>>=" | "&=" | "^=" | "|=" => PrecedenceGroup::Assignment,
        _ => return None,
    })
}
