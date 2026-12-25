use super::{Rule, SUPERFLUOUS_DISABLE_COMMAND};

pub const RULE: Rule = Rule::warning(SUPERFLUOUS_DISABLE_COMMAND, |_, _, _| {});
