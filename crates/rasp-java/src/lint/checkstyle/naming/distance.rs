use super::type_anchor;
use crate::arena::Arena;
use crate::ast::{Data, Flags, Id, Variable};
use crate::lint::{File, Finding};
use crate::token::TokenKind;
use std::collections::HashMap;

pub(crate) struct Limits<'a> {
    pub allowed: usize,
    pub takes_final: bool,
    pub ignores: &'a dyn Fn(&str) -> bool,
}

fn is_counted(file: &File<'_>, id: Id) -> bool {
    !matches!(file.data(id), Data::Variable(_) | Data::EmptyStatement)
}

fn opens_scope(file: &File<'_>, id: Id) -> bool {
    match file.data(id) {
        Data::Block { .. } | Data::Synchronized { .. } => true,
        Data::Labeled { body, .. } => matches!(file.data(*body), Data::Block { .. }),
        _ => false,
    }
}

fn anchor(file: &File<'_>, id: Id, variable: &Variable<'_>) -> u32 {
    let modifiers = &file.ast[variable.modifiers];
    match variable.ty {
        Some(ty) if modifiers.start == modifiers.end => type_anchor(file, ty),
        _ => file.ast[id].start,
    }
}

fn is_final(file: &File<'_>, variable: &Variable<'_>) -> bool {
    matches!(file.data(variable.modifiers),
        Data::Modifiers { flags, .. } if flags.contains(Flags::FINAL))
}

fn joined(file: &File<'_>, start: u32, end: u32) -> String {
    let tokens = file.tokens(start, end).iter();
    tokens.map(|token| file.token_text(*token)).collect()
}

fn receiver(file: &File<'_>, id: Id) -> Option<String> {
    let Data::ExpressionStatement { expr } = file.data(id) else {
        return None;
    };
    let Data::MethodInvocation { select, .. } = file.data(*expr) else {
        return None;
    };
    let Data::MemberSelect { expr, .. } = file.data(*select) else {
        return None;
    };
    let mut names = Vec::new();
    let mut at = *expr;
    let first = loop {
        let node = &file.ast[at];
        match &node.data {
            Data::MemberSelect { expr, name } => {
                names.push(*name);
                at = *expr;
            }
            Data::MethodInvocation { .. } => break "(".to_owned(),
            Data::Parenthesized { .. } if names.is_empty() => break "(".to_owned(),
            Data::ArrayAccess { .. } => break "[".to_owned(),
            Data::NewClass { ty, .. } | Data::NewArray { ty: Some(ty), .. } => {
                break joined(file, node.start, file.ast[*ty].end);
            }
            _ => break joined(file, node.start, node.end),
        }
    };
    names.push(&first);
    names.reverse();
    Some(names.join("."))
}

struct Statements<'f, 's> {
    file: &'f File<'s>,
    ids: &'f [Id],
    counted: Arena<usize>,
    breaks: Arena<usize>,
    receivers: Option<Vec<(Option<String>, usize)>>,
}

impl<'f, 's> Statements<'f, 's> {
    fn new(file: &'f File<'s>, ids: &'f [Id]) -> Self {
        let mut counted = Vec::with_capacity(ids.len());
        let mut breaks = Vec::with_capacity(ids.len());
        let (mut count, mut broken) = (0, 0);
        for (index, id) in ids.iter().enumerate() {
            counted.push(count);
            breaks.push(broken);
            let modifiers = |id: &Id| match file.data(*id) {
                Data::Variable(variable) => Some(variable.modifiers),
                _ => None,
            };
            let own = modifiers(id);
            let before_comma = own.is_some() && ids.get(index + 1).and_then(modifiers) == own;
            let is_empty = matches!(file.data(*id), Data::EmptyStatement);
            broken += usize::from(before_comma || is_empty);
            count += usize::from(is_counted(file, *id));
        }
        Self {
            file,
            ids,
            counted: counted.into(),
            breaks: breaks.into(),
            receivers: None,
        }
    }

    fn receivers(&mut self) -> &[(Option<String>, usize)] {
        self.receivers.get_or_insert_with(|| {
            let mut all: Vec<(Option<String>, usize)> = Vec::new();
            for id in self.ids.iter().filter(|id| is_counted(self.file, **id)) {
                let receiver = receiver(self.file, *id);
                let start = match all.last() {
                    Some((before, start)) if *before == receiver => *start,
                    _ => all.len(),
                };
                all.push((receiver, start));
            }
            all
        })
    }

    fn sets_up_one_object(&mut self, own: usize, user: usize) -> bool {
        if self.breaks[own] != self.breaks[user] {
            return false;
        }
        let (first, last) = (self.counted[own], self.counted[user]);
        let Some(&user_id) = self.ids.get(user) else {
            return false;
        };
        let is_variable = matches!(self.file.data(user_id), Data::Variable(_));
        let used_by = receiver(self.file, user_id);
        match self.receivers().get(last.saturating_sub(1)) {
            Some((Some(receiver), start)) => {
                *start <= first && (is_variable || used_by.as_ref() == Some(receiver))
            }
            _ => false,
        }
    }
}

pub(super) fn usage_distance(file: &File<'_>, found: &mut Vec<Finding>) {
    let limits = Limits {
        allowed: 3,
        takes_final: false,
        ignores: &|_| false,
    };
    distant_uses(file, &limits, found);
}

#[expect(
    clippy::similar_names,
    reason = "the names follow the terms of the grammar"
)]
pub(crate) fn distant_uses(file: &File<'_>, limits: &Limits<'_>, found: &mut Vec<Finding>) {
    let mut uses: HashMap<&str, Vec<u32>> = HashMap::new();
    for token in &file.lexed.tokens {
        if matches!(token.kind, TokenKind::Identifier | TokenKind::Underscore) {
            let places = uses.entry(file.token_text(*token)).or_default();
            places.push(token.start);
        }
    }
    for (_, node) in file.nodes() {
        let (Data::Block { statements, .. } | Data::Case { statements, .. }) = &node.data else {
            continue;
        };
        if statements.len() <= limits.allowed + 1 {
            continue;
        }
        let mut all = Statements::new(file, statements);
        for (own, id) in statements.iter().enumerate() {
            let Data::Variable(variable) = file.data(*id) else {
                continue;
            };
            let end = file.ast[*id].end;
            let place = uses.get(variable.name).and_then(|places| {
                let next = places.partition_point(|at| *at < end);
                places.get(next).copied()
            });
            let Some(place) = place else {
                continue;
            };
            let user = statements.partition_point(|id| file.ast[*id].end <= place);
            let Some(user_id) = statements.get(user) else {
                continue;
            };
            let redeclared = matches!(file.data(*user_id),
                Data::Variable(other) if file.offset_of(other.name) == Some(place));
            if redeclared
                || all.counted[user] - all.counted[own] < limits.allowed
                || opens_scope(file, *user_id)
                || (is_final(file, variable) && !limits.takes_final)
                || (limits.ignores)(variable.name)
                || all.sets_up_one_object(own, user)
            {
                continue;
            }
            let message = format!("Declare `{}` closer to its first use", variable.name);
            let at = anchor(file, *id, variable);
            found.push(file.token_finding("VariableDeclarationUsageDistance", at, message));
        }
    }
}
