use super::arena::{NONE, RuleId};
use super::cost;

pub(super) const UNSPLIT: u32 = 0;
pub(super) const MUST_SPLIT: i64 = -1;
const FULL_SPLIT: i64 = -2;
const ANY_VALUE: u32 = 100_000;

#[derive(Clone, Copy, Debug)]
pub(super) enum RuleKind {
    Simple,
    Positional {
        arguments: u32,
        leading: u32,
        trailing: u32,
    },
    Named {
        arguments: u32,
    },
    Combinator {
        combinators: u32,
    },
    TypeArgument {
        arguments: u32,
    },
}

impl RuleKind {
    pub(super) const fn value_count(self) -> u32 {
        match self {
            Self::Simple => 2,
            Self::Positional {
                arguments,
                leading,
                trailing,
            } => arguments + 1 + (arguments > 1) as u32 + (leading > 0 || trailing > 0) as u32,
            Self::Named { .. } => 3,
            Self::Combinator { combinators } => {
                if combinators == 2 {
                    5
                } else {
                    3
                }
            }
            Self::TypeArgument { arguments } => {
                if arguments == 1 {
                    2
                } else {
                    arguments + 2
                }
            }
        }
    }

    pub(super) const fn is_split(self, value: u32, slot: u32) -> bool {
        if value == UNSPLIT {
            return false;
        }
        match self {
            Self::Simple => true,
            Self::Positional {
                arguments,
                leading,
                trailing,
            } => {
                if value == 1 {
                    slot == 0
                } else if value <= arguments {
                    slot == arguments - value + 1
                } else if value == arguments + 1 {
                    slot == NONE || (slot >= leading && slot + trailing < arguments)
                } else {
                    true
                }
            }
            Self::Named { .. } => value != 1 || slot == 0,
            Self::Combinator { combinators } => match value {
                1 => slot == 0,
                2 => slot == 0 || slot == 1,
                3 if combinators == 2 => slot == 0 || slot == 2,
                _ => true,
            },
            Self::TypeArgument { arguments } => {
                value + 1 == self.value_count() || slot == arguments - value
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Constraint {
    pub(super) other: RuleId,
    pub(super) min: u32,
    pub(super) max: u32,
    pub(super) value: i64,
}

impl Constraint {
    pub(super) fn resolve(self, full: u32) -> i64 {
        if self.value == FULL_SPLIT {
            i64::from(full)
        } else {
            self.value
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Rule {
    pub(super) kind: RuleKind,
    pub(super) cost: u32,
    pub(super) hardened: bool,
    pub(super) splits_on_inner_rules: bool,
    pub(super) index: Option<u32>,
    pub(super) owner: u32,
    pub(super) node: u32,
    pub(super) constraints: Vec<Constraint>,
}

impl Rule {
    pub(super) const fn new(kind: RuleKind, cost: u32) -> Self {
        Self {
            kind,
            cost,
            hardened: false,
            splits_on_inner_rules: true,
            index: None,
            owner: 0,
            node: 0,
            constraints: Vec::new(),
        }
    }

    pub(super) const fn simple(cost: u32) -> Self {
        Self::new(RuleKind::Simple, cost)
    }

    pub(super) const fn combinator() -> Self {
        Self::new(RuleKind::Combinator { combinators: 0 }, cost::NORMAL)
    }

    pub(super) const fn type_argument() -> Self {
        Self::new(RuleKind::TypeArgument { arguments: 0 }, cost::TYPE_ARGUMENT)
    }

    pub(super) fn positional(
        blocks: Option<RuleId>,
        count: u32,
        leading: u32,
        trailing: u32,
    ) -> Self {
        let mut rule = Self::new(
            RuleKind::Positional {
                arguments: 0,
                leading,
                trailing,
            },
            cost::NORMAL,
        );
        let Some(blocks) = blocks else {
            return rule;
        };
        if leading > 0 {
            rule.add_constraint(1, blocks, i64::from(UNSPLIT));
        }
        if leading > 0 || trailing > 0 {
            rule.add_constraint(count + 1, blocks, 1);
        }
        for argument in 0..leading {
            rule.add_constraint(count - argument + 1, blocks, i64::from(UNSPLIT));
        }
        for argument in count - trailing..count {
            rule.add_constraint(count - argument + 1, blocks, i64::from(UNSPLIT));
        }
        rule
    }

    pub(super) fn named(blocks: Option<RuleId>, leading: u32, trailing: u32) -> Self {
        let mut rule = Self::new(RuleKind::Named { arguments: 0 }, cost::NORMAL);
        if let Some(blocks) = blocks
            && (leading > 0 || trailing > 0)
        {
            rule.add_constraint(1, blocks, i64::from(UNSPLIT));
        }
        rule
    }

    pub(super) fn add_argument(&mut self) -> u32 {
        match &mut self.kind {
            RuleKind::Positional { arguments, .. }
            | RuleKind::Named { arguments }
            | RuleKind::TypeArgument { arguments } => {
                *arguments += 1;
                *arguments - 1
            }
            RuleKind::Simple | RuleKind::Combinator { .. } => NONE,
        }
    }

    pub(super) fn add_combinator(&mut self) {
        if let RuleKind::Combinator { combinators } = &mut self.kind {
            *combinators += 1;
        }
    }

    pub(super) const fn combinators(&self) -> u32 {
        match self.kind {
            RuleKind::Combinator { combinators } => combinators,
            _ => 0,
        }
    }

    pub(super) const fn value_count(&self) -> u32 {
        self.kind.value_count()
    }

    pub(super) const fn fully_split_value(&self) -> u32 {
        self.kind.value_count() - 1
    }

    pub(super) fn constrain(&self, value: u32, other: RuleId, full: u32) -> Option<i64> {
        if value == UNSPLIT {
            return None;
        }
        self.constraints
            .iter()
            .find(|constraint| {
                constraint.other == other && constraint.min <= value && value <= constraint.max
            })
            .map(|constraint| constraint.resolve(full))
    }

    fn add_constraint(&mut self, value: u32, other: RuleId, other_value: i64) {
        self.add_range_constraint(value, value, other, other_value);
    }

    fn add_range_constraint(&mut self, min: u32, max: u32, other: RuleId, value: i64) {
        self.constraints.push(Constraint {
            other,
            min,
            max,
            value,
        });
    }

    pub(super) fn constrain_when_split(&mut self, other: RuleId) {
        self.add_range_constraint(1, ANY_VALUE, other, FULL_SPLIT);
    }

    pub(super) fn add_named_constraints(&mut self, full: u32, named: RuleId) {
        self.add_constraint(full, named, FULL_SPLIT);
        self.add_range_constraint(1, full, named, MUST_SPLIT);
    }
}
